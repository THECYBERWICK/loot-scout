// The one long-lived piece: it keeps a list per country, knows which phones want to hear
// what and when, and wakes itself up for them. Everything it decides comes from the rules.
import { DurableObject } from "cloudflare:workers";
import { ask } from "./rules.js";
import { look, Purse } from "./stores.js";
import * as push from "./push.js";

const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
/** A list this old is looked up again before anyone sees it. */
const FRESH = 30 * MINUTE;
/** How soon "Check now" goes back to the stores. */
const AGAIN = 5 * MINUTE;
/** A long Steam list is read over a few runs, and then it has to do. */
const ROUNDS = 4;
/** Plenty for the free plan's daily requests. */
const MOST_PHONES = 5000;

const no = (status, error) => ({ status, error });

/** Seconds that this zone's clocks are ahead of UTC at that moment. */
function offsetAt(zone, at) {
  const parts = new Intl.DateTimeFormat("en-US", { timeZone: zone, timeZoneName: "longOffset" }).formatToParts(at * 1000);
  const [, sign, h, m] = /GMT([+-])(\d\d):(\d\d)/.exec(parts.find((p) => p.type === "timeZoneName").value) ?? [];
  return sign ? (sign === "-" ? -1 : 1) * (h * HOUR + m * MINUTE) : 0;
}

/** The rules plan with today's offset. If the clocks change before then, the time moves along. */
function onTheClock(next, zone, offset, now) {
  const moved = next + offset - offsetAt(zone, next);
  return moved > now ? moved : next;
}

export class Scout extends DurableObject {
  #jobs = new Map(); // country → the check that is running

  constructor(ctx, env) {
    super(ctx, env);
    ctx.storage.sql.exec(`
      CREATE TABLE IF NOT EXISTS lists (country TEXT PRIMARY KEY, data TEXT, checked INTEGER, tried INTEGER, fails INTEGER, rounds INTEGER);
      CREATE TABLE IF NOT EXISTS leads (id TEXT PRIMARY KEY, url TEXT, at INTEGER);
      CREATE TABLE IF NOT EXISTS phones (endpoint TEXT PRIMARY KEY, p256dh TEXT, auth TEXT, home TEXT, country TEXT, zone TEXT, h24 INTEGER, settings TEXT, memory TEXT, next INTEGER, fails INTEGER);
      CREATE INDEX IF NOT EXISTS due ON phones (next);
      CREATE TABLE IF NOT EXISTS post (id INTEGER PRIMARY KEY, endpoint TEXT, body TEXT, until INTEGER, at INTEGER, tries INTEGER);
      CREATE TABLE IF NOT EXISTS keys (id INTEGER PRIMARY KEY, kept TEXT);`);
  }

  // The tests turn this clock.
  now() {
    return Math.floor(Date.now() / 1000);
  }
  wake(at) {
    this.ctx.storage.setAlarm(at * 1000);
  }

  #all = (sql, ...args) => this.ctx.storage.sql.exec(sql, ...args).toArray();
  #one = (sql, ...args) => this.#all(sql, ...args)[0];
  #list = (country) => {
    const l = this.#one("SELECT * FROM lists WHERE country = ?", country);
    return l && { ...l, ...JSON.parse(l.data) };
  };
  #phone = (endpoint) => this.#one("SELECT * FROM phones WHERE endpoint = ?", String(endpoint));

  /** Made on first use and kept for good: phones sign up with the public half. */
  #keys() {
    return (this.keys ??= (async () => {
      let kept = this.#one("SELECT kept FROM keys")?.kept;
      if (!kept) {
        const made = await push.makeKeys();
        this.#all("INSERT OR IGNORE INTO keys VALUES (1, ?)", made);
        kept = this.#one("SELECT kept FROM keys").kept;
      }
      return push.openKeys(kept);
    })());
  }

  // ---- what the app asks for ----

  async games(country, again) {
    const l = this.#list(country);
    if (!l || this.now() - l.tried >= (again || l.fails ? AGAIN : FRESH)) {
      await this.#check(country, new Purse());
      this.#plan();
    }
    const { now, soon, failed, checked } = this.#list(country);
    return { games: now, soon, failed, checked, key: (await this.#keys()).public };
  }

  /** A phone opened the app: take over its settings and answers. `hello` greets a new one. */
  async join(country, home, said) {
    const sub = await push.address(said?.sub);
    if (!sub) return no(400, "that is not a notification address");
    if (typeof said.zone !== "string") return no(400, "which time zone?");
    const known = this.#phone(sub.endpoint);
    if (!known && this.#one("SELECT COUNT(*) AS n FROM phones").n >= MOST_PHONES) return no(503, "this server is full");
    let r, next;
    const now = this.now();
    try {
      const offset = offsetAt(said.zone, now);
      const list = this.#list(country)?.now ?? [];
      r = ask({ do: "join", now, offset, list, settings: said.settings, marks: said.marks, memory: JSON.parse(known?.memory ?? "{}") });
      next = onTheClock(r.next, said.zone, offset, now);
    } catch (e) {
      return no(400, e.message);
    }
    const settings = JSON.stringify(r.settings);
    const h24 = said.h24 ? 1 : 0;
    this.#all("INSERT OR REPLACE INTO phones VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)", sub.endpoint, sub.p256dh, sub.auth, home, country, said.zone, h24, settings, JSON.stringify(r.memory), next, known?.fails ?? 0);
    if (said.hello) {
      const [m] = ask({ do: "hello", h24: !!h24, settings: r.settings }).messages;
      const status = await this.#push(this.#phone(sub.endpoint), this.#letter(m, sub.endpoint, home), now + HOUR, new Purse());
      if (status < 200 || status > 299) {
        this.#forget(sub.endpoint);
        return no(400, `the notification service answered ${status}`);
      }
    }
    this.#plan();
    return { next };
  }

  /** Claimed or skipped from a notification, without opening the app. */
  async mark(endpoint, marks) {
    const p = this.#phone(endpoint);
    if (!p) return no(404, "this phone isn't signed up");
    const memory = JSON.parse(p.memory);
    const had = Object.fromEntries(Object.entries(memory).filter(([, m]) => m.s).map(([k, m]) => [k, m.s]));
    try {
      const r = ask({ do: "join", now: this.now(), offset: 0, list: [], settings: JSON.parse(p.settings), marks: { ...had, ...marks }, memory });
      this.#all("UPDATE phones SET memory = ? WHERE endpoint = ?", JSON.stringify(r.memory), p.endpoint);
      return {};
    } catch (e) {
      return no(400, e.message);
    }
  }

  async sample(endpoint) {
    const p = this.#phone(endpoint);
    if (!p) return no(404, "this phone isn't signed up");
    const now = this.now();
    const [m] = ask({ do: "sample", now, offset: offsetAt(p.zone, now), h24: !!p.h24, list: this.#list(p.country)?.now ?? [], settings: JSON.parse(p.settings), memory: JSON.parse(p.memory) }).messages;
    const status = await this.#push(p, this.#letter(m, p.endpoint, p.home), now + HOUR, new Purse());
    return status >= 200 && status < 300 ? {} : no(502, `the notification service answered ${status}`);
  }

  async leave(endpoint) {
    this.#forget(String(endpoint));
    return {};
  }

  #forget(endpoint) {
    this.#all("DELETE FROM phones WHERE endpoint = ?", endpoint);
    this.#all("DELETE FROM post WHERE endpoint = ?", endpoint);
  }

  // ---- what it does by itself ----

  /** Cloudflare calls this when the time set by `wake` has come. */
  async alarm() {
    try {
      await this.#turn(new Purse());
      this.#plan();
    } catch (e) {
      console.error("this run went wrong", e);
      this.wake(this.now() + 5 * MINUTE);
    }
  }

  /** Wakes for the next phone, message or unfinished list, or sleeps if there is none. */
  #plan() {
    const { at } = this.#one("SELECT MIN(at) AS at FROM (SELECT MIN(next) AS at FROM phones UNION ALL SELECT MIN(at) FROM post UNION ALL SELECT 0 FROM lists WHERE rounds > 0)");
    if (at !== null) this.wake(Math.max(at, this.now()));
  }

  /** One run has only so many requests, so it does one country and leaves the rest to the next. */
  async #turn(purse) {
    const now = this.now();
    const due = this.#one("SELECT country FROM phones WHERE next <= ? ORDER BY next", now) ?? this.#one("SELECT country FROM lists WHERE rounds > 0");
    if (due) {
      const { country } = due;
      const l = this.#list(country);
      if (!l || l.rounds || now - l.checked >= FRESH) {
        await this.#check(country, purse);
        const { rounds, fails } = this.#list(country);
        if (rounds) return;
        if (fails && fails < 4) {
          this.#all("UPDATE phones SET next = ? WHERE country = ? AND next <= ?", now + fails * 10 * MINUTE, country, now);
          return;
        }
      }
      this.#tell(country, now);
    }
    await this.#deliver(purse);
  }

  #check(country, purse) {
    let job = this.#jobs.get(country);
    if (!job) {
      job = this.#look(country, purse).finally(() => this.#jobs.delete(country));
      this.#jobs.set(country, job);
    }
    return job;
  }

  async #look(country, purse) {
    const now = this.now();
    const was = this.#list(country) ?? { now: [], soon: [], checked: 0, fails: 0, rounds: 0 };
    this.#all("DELETE FROM leads WHERE at < ?", now - 30 * DAY);
    const leads = Object.fromEntries(this.#all("SELECT id, url FROM leads").map((l) => [l.id, l.url]));
    const found = await look(country, now, was.now, leads, purse);
    for (const [id, url] of Object.entries(found.leads)) this.#all("INSERT OR REPLACE INTO leads VALUES (?, ?, ?)", id, url, now);
    const r = ask({ do: "gather", now, pages: found.pages, steam_pages: found.steam, leads: { ...leads, ...found.leads }, known: was.now });

    const alive = r.ok.length > 0;
    const soon = r.ok.includes("epic") ? r.soon : was.soon.filter((g) => g.start > now);
    const rounds = r.pending && was.rounds < ROUNDS ? was.rounds + 1 : 0;
    const data = JSON.stringify({ now: r.now, soon, failed: r.failed.map(([store]) => store) });
    this.#all("INSERT OR REPLACE INTO lists VALUES (?, ?, ?, ?, ?, ?)", country, data, alive ? now : was.checked, now, alive ? 0 : was.fails + 1, rounds);
  }

  /** Decides what each phone that is due should hear, and puts it in the post. */
  #tell(country, now) {
    const list = this.#list(country).now;
    for (const p of this.#all("SELECT * FROM phones WHERE country = ? AND next <= ? LIMIT 250", country, now)) {
      let next = now + DAY;
      let { memory } = p;
      let messages = [];
      try {
        const offset = offsetAt(p.zone, now);
        const r = ask({ do: "tell", now, offset, h24: !!p.h24, list, settings: JSON.parse(p.settings), memory: JSON.parse(memory) });
        next = onTheClock(r.next, p.zone, offset, now);
        memory = JSON.stringify(r.memory);
        messages = r.messages;
      } catch (e) {
        console.error("couldn't work out what to tell a phone", e);
      }
      // Both or neither: a crash in between would tell it twice, or never.
      this.ctx.storage.transactionSync(() => {
        this.#all("UPDATE phones SET next = ?, memory = ? WHERE endpoint = ?", next, memory, p.endpoint);
        for (const m of messages) this.#all("INSERT INTO post VALUES (NULL, ?, ?, ?, ?, 0)", p.endpoint, this.#letter(m, p.endpoint, p.home), m.until, now);
      });
    }
  }

  async #deliver(purse) {
    const now = this.now();
    this.#all("DELETE FROM post WHERE until <= ?", now);
    while (purse.left > 0) {
      const batch = this.#all("SELECT post.*, p256dh, auth, home, fails FROM post JOIN phones USING (endpoint) WHERE at <= ? ORDER BY id LIMIT ?", now, Math.min(5, purse.left));
      if (!batch.length) return;
      await Promise.all(batch.map(async (m) => {
        const status = await this.#push(m, m.body, m.until, purse);
        if (status === 404 || status === 410) return this.#forget(m.endpoint);
        if (status === 0 || status === 429 || status >= 500) {
          // 1, 4, 16 minutes and so on, until the offer is over.
          return this.#all("UPDATE post SET tries = tries + 1, at = ? WHERE id = ?", now + MINUTE * 4 ** m.tries, m.id);
        }
        this.#all("DELETE FROM post WHERE id = ?", m.id);
        const fails = status < 300 ? 0 : m.fails + 1;
        if (fails >= 5) return this.#forget(m.endpoint);
        if (fails !== m.fails) this.#all("UPDATE phones SET fails = ? WHERE endpoint = ?", fails, m.endpoint);
      }));
    }
  }

  /**
   * The notification itself, in the form that iPhones show without any code of ours running.
   * Other phones hand it to the app's service worker, which can do buttons and a picture.
   */
  #letter(m, endpoint, home) {
    const [key] = m.keys;
    const page = (what) => `${home}/?${what}=${encodeURIComponent(key)}`;
    const single = m.keys.length === 1;
    const navigate = single ? page("game") : `${home}/`;
    const n = { title: m.title, body: m.body, lang: "en", tag: single ? `${m.kind} ${key}` : m.kind, navigate, data: { keys: m.keys.slice(0, 20), url: m.url } };
    if (!push.isApple(endpoint)) {
      if (m.art) n.image = m.art;
      const buttons = { new: [["claim", "Claim"], ["skip", "Skip"]], last: [["claim", "Claim"], ["skip", "Skip"]], did: [["got", "Yes, got it"], ["claim", "Open it again"]] }[m.kind];
      if (single && buttons) n.actions = buttons.map(([action, title]) => ({ action, title, navigate: page(action === "claim" ? "game" : action) }));
    }
    return JSON.stringify({ web_push: 8030, notification: n });
  }

  /** Hands one message to the phone's notification service. 0 means no answer. */
  async #push(phone, letter, until, purse) {
    try {
      const pass = await push.passport(phone.endpoint, phone.home, await this.#keys(), this.now());
      const r = await purse.send(phone.endpoint, {
        method: "POST",
        headers: { authorization: pass, "content-encoding": "aes128gcm", "content-type": "application/octet-stream", ttl: String(Math.max(until - this.now(), 60)), urgency: "high" },
        body: await push.seal(letter, phone),
      });
      await r.body?.cancel();
      if (!r.ok) console.warn(`a notification service answered ${r.status}`);
      return r.status;
    } catch (e) {
      console.warn(`a notification didn't go out: ${e.message}`);
      return 0;
    }
  }
}
