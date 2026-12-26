const $ = (s) => document.querySelector(s);

// ---- what this phone keeps ----

const load = (name) => {
  try {
    return JSON.parse(localStorage.getItem(name));
  } catch {
    return null;
  }
};
const store = (name, what) => {
  try {
    localStorage.setItem(name, JSON.stringify(what));
  } catch {} // private browsing: it works until the page closes
};

const kept = load("mine") ?? {};
const mine = {
  /** Game → { s: "opened" | "claimed" | "skipped", at, game } */
  marks: {},
  /** Notifications were turned on here. */
  push: false,
  /** Panels put away with "Not now". */
  away: [],
  ...kept,
  settings: { off: ["small"], times: [[9, 30], [19, 30]], dlc: false, weekends: false, gamepass: false, last_chance: true, min_worth: 0, ...kept.settings },
};
const keep = () => store("mine", mine);

let list = load("list"); // the server's last answer
let page = "free";
let checking = false;
let trouble = ""; // why the last check didn't work: "offline" or "server"
let spot = null; // the game a notification was about
let asked = 0; // when the server was last asked

const agent = navigator.userAgent;
const tablet = navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1;
const kind = /iPhone|iPad|iPod/.test(agent) || tablet ? "apple" : /Android/.test(agent) ? "android" : "computer";
const device = tablet || /iPad/.test(agent) ? "iPad" : "iPhone";
const installed = matchMedia("(display-mode: standalone)").matches || navigator.standalone === true;
const canPush = "serviceWorker" in navigator && "PushManager" in window && "Notification" in window;

/** Builds an element. Store text only ever goes in as text. */
function h(tag, props, ...kids) {
  const [name, ...classes] = tag.split(".");
  const el = document.createElement(name || "div");
  if (classes.length) el.className = classes.join(" ");
  for (const [k, v] of Object.entries(props || {})) {
    if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (k === "style") for (const [p, x] of Object.entries(v)) el.style.setProperty(p, x);
    else if (v !== null && v !== undefined && v !== false) el.setAttribute(k, v === true ? "" : v);
  }
  el.append(...kids.flat().filter((x) => x !== null && x !== undefined && x !== false && x !== ""));
  return el;
}
/** A word with the sign the phone shows beside it, kept on one line. */
function signed(word, d) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  if (d === DOTS || d === KEBAB) svg.classList.add("dots");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", d);
  svg.append(path);
  return h("span.signed", null, word, svg);
}

// ---- words ----

const STORES = {
  epic: { name: "Epic Games", short: "Epic", how: "Press Get on Epic's page. If it warns that the game won't run on your phone, press Continue: it still goes to your library. Then press Place Order. The total should say $0.00." },
  steam: { name: "Steam", short: "Steam", how: "Press Add to Account on the Steam page." },
  xbox: { name: "Xbox", short: "Xbox", how: "Press Get on the Xbox page. The price should say Free." },
  gog: { name: "GOG", short: "GOG", how: "Press Go to giveaway, then Add to library. GOG signs you up for its emails when you do." },
  ubisoft: { name: "Ubisoft", short: "Ubisoft", how: "Follow the steps on the store's page." },
  playstation: { name: "PlayStation", short: "PlayStation", how: "Press Add to Library on the PlayStation page." },
  small: { name: "a smaller store", short: "its store", how: "Follow the steps on the store's page." },
};
const shop = (g) => g.shop || STORES[g.store].name;
const shopShort = (g) => (g.shop ? g.shop.replace(/^the /, "") : STORES[g.store].short);
const many = (n, one, more = one + "s") => `${n} ${n === 1 ? one : more}`;
const both = (a, b) => (a === b ? a : `${a} and ${b}`);
const named = (all) => (all.length < 2 ? all.join() : `${all.slice(0, -1).join(", ")} and ${all[all.length - 1]}`);

const seconds = () => Date.now() / 1000;
const clock = (d) => d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
const midnight = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate());
const daysAhead = (d) => Math.round((midnight(d) - midnight(new Date())) / 864e5);
const weekday = (d) => d.toLocaleDateString(undefined, { weekday: "long" });
const date = (d, month = "long") => d.toLocaleDateString(undefined, { month, day: "numeric" });
const times = () => both(...[...mine.settings.times].sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(([hh, mm]) => clock(new Date(2000, 0, 1, hh, mm))));

/** "9:00 AM tomorrow", "Thursday", "January 4" */
function when(ts, exact = true) {
  const d = new Date(ts * 1000);
  const n = daysAhead(d);
  if (n <= 0) return exact ? `${clock(d)} today` : "the end of today";
  if (n === 1) return exact ? `${clock(d)} tomorrow` : "tomorrow";
  if (n < 7) return exact ? `${clock(d)} on ${weekday(d)}` : weekday(d);
  return date(d);
}
function left(ts) {
  const m = Math.floor((ts - seconds()) / 60);
  if (m < 60) return `${many(Math.max(m, 1), "minute")} left`;
  if (m < 48 * 60) return `${many(Math.floor(m / 60), "hour")} left`;
  return `${many(Math.floor(m / 1440), "day")} left`;
}
function ago(ts) {
  const m = Math.floor((seconds() - ts) / 60);
  if (m < 1) return "just now";
  if (m < 60) return `${m} min ago`;
  if (m < 24 * 60) return `${many(Math.floor(m / 60), "hour")} ago`;
  return `on ${date(new Date(ts * 1000))}`;
}

// ---- answers ----

/** Notes what the owner did about a game, and gives back a way to undo it. */
function mark(g, s) {
  const before = mine.marks[g.key];
  const { key, title, store, shop, art, worth, worth_text, end, kind } = g;
  if (s) mine.marks[key] = { s, at: Math.floor(seconds()), game: { key, title, store, shop, art, worth, worth_text, end, kind } };
  else delete mine.marks[key];
  answered();
  return () => {
    if (before) mine.marks[key] = before;
    else delete mine.marks[key];
    answered();
  };
}
function answered() {
  keep();
  draw();
  tellServer();
}

function got(g) {
  const undo = mark(g, "claimed");
  say(`${g.title} claimed`, undo);
}
function skip(g) {
  const undo = mark(g, "skipped");
  say(`${g.title} skipped`, undo);
}

let quiet;
function say(text, undo) {
  clearTimeout(quiet);
  const hush = () => $("#said").replaceChildren();
  $("#said").replaceChildren(h("div", null, h("span", null, text), h("button.link", { onclick: () => { hush(); undo?.(); } }, undo ? "Undo" : "OK")));
  quiet = setTimeout(hush, 6000);
}

/**
 * Takes in answers given on a notification. One about a game that isn't on this list yet
 * stays put for the next list, unless this list is `fresh`. True if none had to wait.
 */
async function collectAnswers(fresh) {
  if (!("caches" in window)) return true;
  const box = await caches.open("answers");
  let done = true;
  for (const request of await box.keys()) {
    const key = decodeURIComponent(new URL(request.url).search.slice(1));
    const s = await (await box.match(request)).text();
    const g = list?.games.find((x) => x.key === key) ?? mine.marks[key]?.game;
    if (g) mark(g, s);
    else if (!fresh) {
      done = false;
      continue;
    }
    await box.delete(request);
  }
  return done;
}

// ---- the server ----

async function post(path, what, more) {
  const r = await fetch(path, { method: "POST", body: JSON.stringify(what), ...more });
  if (!r.ok) throw Object.assign(new Error((await r.json().catch(() => ({}))).error ?? "it didn't answer"), { status: r.status });
  return r.json();
}

async function check(again) {
  if (checking) return;
  checking = true;
  draw();
  try {
    const r = await fetch(again ? "/api/games?now" : "/api/games", { signal: AbortSignal.timeout?.(45_000) });
    if (!r.ok) throw new Error(r.status);
    list = await r.json();
    store("list", list);
    trouble = "";
    asked = Date.now();
  } catch {
    trouble = navigator.onLine ? "server" : "offline";
  }
  checking = false;
  await collectAnswers(!trouble);
  if (spot && !trouble && !sorted().free.some((g) => g.key === spot)) {
    if (!mine.marks[spot]) say("That one isn't free any more");
    spot = null;
  }
  tidy();
  draw();
  if (!trouble) tellServer(0);
}

/** Forgets answers about offers that are long gone. Claimed games stay. */
function tidy() {
  const live = new Set(list?.games.map((g) => g.key));
  for (const [key, m] of Object.entries(mine.marks)) {
    if (m.s !== "claimed" && !live.has(key) && seconds() - m.at > 30 * 86400) delete mine.marks[key];
  }
  keep();
}

const unbase = (s) => Uint8Array.from(atob(s.replaceAll("-", "+").replaceAll("_", "/")), (c) => c.charCodeAt(0));
const same = (a, b) => a.byteLength === b.length && new Uint8Array(a).every((x, i) => x === b[i]);

/** This phone's notification address, made anew if it is missing or belongs to another server. */
async function subscription() {
  const { pushManager } = await navigator.serviceWorker.ready;
  const key = unbase(list.key);
  const had = await pushManager.getSubscription();
  const madeFor = had?.options?.applicationServerKey;
  if (had && (!madeFor || same(madeFor, key))) return had;
  await had?.unsubscribe();
  return pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
}

const everything = (sub) => ({
  sub: sub.toJSON(),
  zone: Intl.DateTimeFormat().resolvedOptions().timeZone,
  h24: !new Intl.DateTimeFormat(undefined, { hour: "numeric" }).resolvedOptions().hour12,
  settings: mine.settings,
  marks: Object.fromEntries(Object.entries(mine.marks).map(([key, m]) => [key, m.s])),
});

let soon = null;
/** Lets the server know about settings and answers, a moment after the last change. */
function tellServer(wait = 700) {
  clearTimeout(soon);
  soon = pushState() === "on" && list ? setTimeout(tellNow, wait) : null;
}
async function tellNow() {
  clearTimeout(soon);
  soon = null;
  try {
    await post("/api/phone", everything(await subscription()), { keepalive: true });
  } catch (e) {
    console.warn("the server didn't get that, the next check sends it again", e);
  }
}

function pushState() {
  if (!canPush) return kind === "apple" && !installed ? "install" : "never";
  if (Notification.permission === "denied") return "blocked";
  return mine.push && Notification.permission === "granted" ? "on" : "off";
}

let turning = false;
async function turnOn() {
  if (turning) return;
  turning = true;
  draw();
  try {
    // The question has to come straight from the tap, or iPhones refuse to ask it.
    if ((await Notification.requestPermission()) === "granted") {
      if (!list) await check();
      if (!list) throw new Error("offline");
      await post("/api/phone", { ...everything(await subscription()), hello: true });
      mine.push = true;
      keep();
    }
  } catch (e) {
    console.error(e);
    say(navigator.onLine ? "That didn't work. Try again in a minute." : "You're offline. Try again when you have a signal.");
  }
  turning = false;
  draw();
}

async function turnOff() {
  mine.push = false;
  keep();
  draw();
  try {
    const sub = await (await navigator.serviceWorker.ready).pushManager.getSubscription();
    if (sub) {
      await post("/api/leave", { endpoint: sub.endpoint }).catch(() => {}); // if it can't hear us, it finds out when the next one bounces
      await sub.unsubscribe();
    }
  } catch (e) {
    console.error(e);
  }
}

async function sample() {
  try {
    await post("/api/sample", { endpoint: (await subscription()).endpoint });
  } catch (e) {
    console.error(e);
    say(navigator.onLine ? "That didn't work. Try again in a minute." : "You're offline. Try again when you have a signal.");
  }
}

// ---- pieces ----

function tier(g) {
  const w = g.worth || 0;
  return `var(--${w >= 30 ? "legendary" : w >= 20 ? "epic" : w >= 10 ? "rare" : w >= 5 ? "uncommon" : "common"})`;
}

function art(g, fuse) {
  const box = h("div.art");
  if (g.art) {
    const img = h("img", { src: g.art, alt: "", draggable: "false" });
    img.onerror = () => img.replaceWith(h("div.noart", null, g.title));
    box.append(img);
  } else box.append(h("div.noart", null, g.title));
  if (!fuse) return box;
  const start = g.start || g.since;
  const part = g.end ? Math.min(1, Math.max(0.015, (g.end - seconds()) / Math.max(g.end - start, 1))) : 1;
  return h("div.poster", null, box, h("div.fuse", { style: { "--tier": tier(g) } }, h("i", { style: { width: `${part * 100}%` } })));
}

const price = (g) => g.worth_text && h("span.price", { style: { "--tier": tier(g) }, title: "Usual price" }, g.worth_text);

/** A real link, so the phone can open the store's own app if there is one. */
function toStore(g, look, words, then) {
  return h(`a.${look}`, { href: g.url, target: "_blank", rel: "noopener noreferrer", onclick: () => then && setTimeout(then) }, words);
}

function actions(g, main) {
  if (g.status === "opened") {
    return h("div.how", null,
      h("p", null, `${STORES[g.store].how} Then come back here.`),
      h("div.actions", null,
        h("button.go", { onclick: () => got(g) }, "I got it"),
        toStore(g, "quiet", `Open ${shopShort(g)} again`),
        h("button.link", { onclick: () => mark(g, null) }, "Not now")));
  }
  const weekend = g.kind === "weekend";
  return h("div.actions", null,
    toStore(g, main ? "go" : "quiet", weekend ? `See it on ${shopShort(g)}` : `Claim on ${shopShort(g)}`, !weekend && (() => mark(g, "opened"))),
    h("button.link", { onclick: () => skip(g), "aria-label": `Skip ${g.title}` }, "Skip"));
}

/** Narrows the letters until a long title fits on one line; past that, it wraps. */
function fit(el) {
  el.style.whiteSpace = "nowrap";
  for (let w = 100; w >= 72; w -= 4) {
    el.style.fontStretch = `${w}%`;
    if (el.scrollWidth <= el.clientWidth) return;
  }
  el.style.whiteSpace = "";
}

function lead(g) {
  const title = h("h2", null, g.title);
  requestAnimationFrame(() => fit(title));
  const until = g.end ? `, free until ${when(g.end, g.end_exact)}` : ", free";
  return h("article.lead", null,
    art(g, true),
    h("div.left", null, g.end ? left(g.end) : ""),
    title,
    h("p.facts", null, price(g), `${g.kind === "dlc" ? "Add-on on" : "On"} ${shop(g)}${until}`),
    actions(g, true));
}

function row(g) {
  const bits = [shop(g).replace(/^(a|the) /, (w) => w[0].toUpperCase() + w.slice(1))];
  if (g.kind === "dlc") bits.push("add-on");
  if (g.end) bits.push(left(g.end));
  if (g.gamepass) bits.push("needs Game Pass");
  const open = g.status === "opened";
  return h("article.row", null,
    h("div.pic", null, art(g, true)),
    h("div", null, h("h3", null, g.title), h("p.facts", null, price(g), bits.join(", "))),
    open ? h("div") : actions(g),
    open && actions(g));
}

const SHARE = "M12 15V3.5M8 7l4-4 4 4M6.5 10.5H5v10h14v-10h-1.5";
const DOTS = "M5 12h.01M12 12h.01M19 12h.01";
const KEBAB = "M12 5v.01M12 12v.01M12 19v.01";
const PLUS = "M4 4h16v16H4zM12 8v8M8 12h8";

let offer = null; // Android's own install question, once Chrome is ready to ask it
const gone = (what) => mine.away.includes(what);
const notNow = (what) => h("button.link", { onclick: () => { mine.away.push(what); keep(); draw(); } }, "Not now");

function installSteps() {
  if (kind === "android") {
    return h("ol", null, h("li", null, "Open your browser's ", signed("menu", KEBAB)), h("li", null, "Tap Add to Home screen, then Install"), h("li", null, "Open Loot Scout from its new icon"));
  }
  // Safari 26 moved Share behind the dots on iPhones. Its version is the only honest number in there.
  const safari = Number(/Version\/(\d+)/.exec(agent)?.[1] ?? 0);
  const dots = safari >= 26 && !tablet;
  return h("ol", null,
    dots ? h("li", null, "Tap the ", signed("dots", DOTS), " beside the address, then ", signed("Share", SHARE)) : h("li", null, "Tap ", signed("Share", SHARE), safari ? " in Safari's bar" : " by the address"),
    h("li", null, "Scroll down and tap Add to Home ", signed("Screen", PLUS)),
    h("li", null, "Tap Add, then open Loot Scout from its new icon"));
}
const installHelp = () => kind === "apple" && h("p.small", null, "No Add to Home Screen in the list? Open this page in Safari first.");

function panel() {
  if (kind === "computer" && !installed) {
    const code = h("div.code");
    import("/qr.js").then(({ draw }) => code.append(draw(location.origin))).catch(() => code.remove());
    return h("div.panel", null, h("h2", null, "Loot Scout is made for your phone"), h("p", null, "Point your phone's camera at this code to open it there."), code,
      h("p.small", null, "There's also ", h("a", { href: "https://github.com/THECYBERWICK/loot-scout", target: "_blank", rel: "noopener noreferrer" }, "Loot Scout for Windows"), "."));
  }
  if (!installed && !gone("install")) {
    if (kind === "apple") {
      return h("div.panel", null, h("h2", null, "Put Loot Scout on your Home Screen"), h("p", null, `${device}s only let it send notifications from there.`), installSteps(), installHelp(), h("div.actions", null, notNow("install")));
    }
    // Chrome has its own Install button to offer, but only after half a minute.
    return h("div.panel", null, h("h2", null, "Put Loot Scout on your phone"), h("p", null, "It gets its own icon and opens like any other app."),
      !offer && installSteps(), h("div.actions", null, offer && h("button.go", { onclick: install }, "Install"), notNow("install")));
  }
  const state = pushState();
  if (state === "off" && !gone("push")) {
    return h("div.panel", null, h("h2", null, "Hear about it when a game is free"), h("p", null, `Loot Scout checks the stores at ${times()} and tells you if there's something new.`),
      h("div.actions", null, h("button.go", { onclick: turnOn, disabled: turning }, turning ? "Turning on…" : "Turn on notifications"), notNow("push")));
  }
  if (state === "blocked" && mine.push) return h("div.panel", null, h("h2", null, "Notifications are blocked"), h("p", null, unblock()));
  return null;
}
const unblock = () => (kind === "apple"
  ? `Allow them in your ${device}'s Settings, under Notifications, then Loot Scout.`
  : "Allow them in your phone's settings, under Apps, then Loot Scout, then Notifications.");

async function install() {
  const question = offer;
  offer = null;
  await question.prompt();
  const { outcome } = await question.userChoice;
  if (outcome === "accepted") say("Installed. Open Loot Scout from its new icon.");
  draw();
}

// ---- pages ----

const shelf = (g) => (g.kind === "dlc" ? 2 : g.store === "small" ? 1 : 0);

function sorted() {
  const s = mine.settings;
  const live = (list?.games ?? []).filter((g) => !s.off.includes(g.store) && (!g.end || g.end > seconds())).map((g) => ({ ...g, status: mine.marks[g.key]?.s ?? "new" }));
  const open = (g) => g.status === "new" || g.status === "opened";
  const keep = (g) => g.kind === "game" || (g.kind === "dlc" && s.dlc);
  const worth = (g) => g.worth === null || g.worth === undefined || g.worth >= s.min_worth;
  // Full games on the big stores first, then small stores, then add-ons; dearest first within each.
  const best = (a, b) => (b.key === spot) - (a.key === spot) || shelf(a) - shelf(b) || (b.worth || 0) - (a.worth || 0) || (a.end || 9e12) - (b.end || 9e12);
  return {
    free: live.filter((g) => open(g) && ((keep(g) && worth(g) && (!g.gamepass || s.gamepass)) || (g.key === spot && g.kind !== "weekend"))).sort(best),
    weekend: live.filter((g) => open(g) && g.kind === "weekend" && (!g.gamepass || s.gamepass)),
    skipped: live.filter((g) => g.status === "skipped"),
    addons: s.dlc ? 0 : live.filter((g) => open(g) && g.kind === "dlc").length,
  };
}

function freePage() {
  const { free, weekend, skipped, addons } = sorted();
  const [first, ...others] = free;
  const out = [panel()];

  const down = (list?.failed ?? []).map((s) => ({ epic: "Epic", steam: "Steam", xbox: "Xbox", weekend: "Xbox Wire", gog: "GOG", gamerpower: "GamerPower" })[s]);
  const nobody = down.length === 6;
  const upset = trouble && (trouble === "offline" ? "You're offline" : "Loot Scout's server isn't answering");
  const old = upset && (list ? `${upset}, so this is the last list it got.` : `${upset}.`);
  const missing = upset || !down.length ? "" : nobody ? "None of the stores answered last time, so this list may be old." : `${named(down)} didn't answer last time, so something may be missing.`;

  const checked = h("div.checked", null, h("span", null, checking ? "Checking…" : list?.checked ? `Checked ${ago(list.checked)}` : ""), h("button.link", { onclick: () => check(true), disabled: checking }, "Check now"));
  if (first) {
    const games = free.filter((g) => g.kind !== "dlc").length;
    const count = [games && many(games, "game"), free.length > games && many(free.length - games, "add-on")].filter(Boolean).join(" and ");
    out.push(h("h1", null, `${count} ${free.length === 1 ? "is" : "are"} free right now`), checked);
    if (old || missing) out.push(h("p.sub", null, old || missing));
    out.push(lead(first));
  } else {
    const looking = checking && !list && !trouble;
    const never = !looking && !list?.checked; // not one good list yet
    const words = looking ? "Asking Epic, Steam, Xbox and GOG. This takes a few seconds."
      : old || (never && "None of them answered. Try again in a few minutes.") || (pushState() === "on" ? `The next check is at ${when(nextCheck())}. You'll get a notification when something turns up.` : "Check back later, or turn on notifications to hear when something turns up.");
    out.push(h("div.empty", null, h("h1", null, looking ? "Looking for free games" : !never ? "Nothing free right now" : trouble ? "Couldn't get the list" : "Couldn't reach the stores"), h("p.sub", null, words, !never && missing && ` ${missing}`), never && h("div.actions", null, h("button.go", { onclick: () => check(true), disabled: checking }, checking ? "Trying…" : "Try again"))), !looking && !never && checked);
  }

  const section = (title, rows) => rows.length && out.push(h("section", null, h("h2", null, title), rows));
  ["Also free", "Smaller stores", "Add-ons"].forEach((title, n) => section(title, others.filter((g) => shelf(g) === n).map(row)));
  section("Free to play for a few days", weekend.map(row));
  section("Coming up", (list?.soon ?? []).filter((g) => g.start > seconds()).map((g) => h("div.plain", null, h("span", null, `${g.title} on ${STORES[g.store].short}`), h("span", null, when(g.start)))));

  if (addons) out.push(h("p.note", null, `${many(addons, "free add-on")} hidden. `, h("button.link", { onclick: () => set({ dlc: true }) }, "Show add-ons")));
  if (skipped.length) out.push(h("p.note", null, `Skipped: ${skipped.map((g) => g.title).join(", ")}. `, h("button.link", { onclick: () => { for (const g of skipped) delete mine.marks[g.key]; answered(); } }, "Bring back")));
  if (list?.games.length) out.push(h("p.credit", null, "Some listings come from ", gamerpower(), "."));
  return out;
}
const gamerpower = () => h("a", { href: "https://www.gamerpower.com/", target: "_blank", rel: "noopener" }, "GamerPower.com");

function nextCheck() {
  const now = new Date();
  const at = [0, 1].flatMap((day) => mine.settings.times.map(([hh, mm]) => new Date(now.getFullYear(), now.getMonth(), now.getDate() + day, hh, mm)));
  return Math.min(...at.filter((d) => d > now)) / 1000;
}

function claimedPage() {
  const all = Object.values(mine.marks);
  const mineNow = all.filter((m) => m.s === "claimed").sort((a, b) => b.at - a.at);
  const unsure = all.filter((m) => m.s === "opened" && m.game.end && m.game.end <= seconds());
  const total = mineNow.reduce((n, m) => n + (m.game.worth || 0), 0);
  const tile = (g, kids) => h("article", null, art(g), h("h3", null, g.title), kids);
  const out = [];
  if (unsure.length) {
    out.push(h("h1", null, "Did you get these?"), h("div.wall", null, unsure.map(({ game }) => tile(game,
      h("div.actions", null, h("button.go", { onclick: () => got(game) }, "I got it"), h("button.link", { onclick: () => mark(game, null) }, "No"))))));
  }
  if (!mineNow.length) {
    if (!unsure.length) out.push(h("div.empty", null, h("h1", null, "Nothing claimed yet"), h("p.sub", null, "Games you claim show up here, with what they would have cost.")));
    return out;
  }
  out.push(h("h1", null, `${many(mineNow.length, "game")} claimed${total ? `, worth $${total.toFixed(2)}` : ""}`));
  out.push(h("div.wall", null, mineNow.map(({ game, at }) => tile(game, [
    h("p.facts", null, price(game), `${shopShort(game)}, ${date(new Date(at * 1000), "short")}`),
    h("button.link", { onclick: () => { const undo = mark(game, null); say(`${game.title} taken off the list`, undo); } }, "I didn't get this one"),
  ]))));
  return out;
}

function set(patch) {
  Object.assign(mine.settings, patch);
  answered();
}

function settingsPage() {
  const s = mine.settings;
  const line = (name, control, about) => h("div.set", null, h("span", null, name), control, about && h("small", null, about));
  const flip = (name, on, change, about) => line(name, h("button.switch", { role: "switch", "aria-checked": String(on), "aria-label": name, onclick: () => change(!on) }), about);
  const from = (id, name, about) => flip(name, !s.off.includes(id), (on) => set({ off: on ? s.off.filter((x) => x !== id) : [...s.off, id] }), about);
  const pad = (n) => String(n).padStart(2, "0");
  const time = (i) => h("input", {
    type: "time", value: `${pad(s.times[i][0])}:${pad(s.times[i][1])}`, "aria-label": i ? "Second check" : "First check",
    onchange: (e) => {
      if (!e.target.value) return;
      const t = s.times.map((x) => [...x]);
      t[i] = e.target.value.split(":").map(Number);
      set({ times: t });
    },
  });
  const least = h("select", { "aria-label": "Smallest usual price", onchange: (e) => set({ min_worth: Number(e.target.value) }) },
    [[0, "Any price"], [5, "$5 or more"], [10, "$10 or more"], [20, "$20 or more"]].map(([v, t]) => h("option", { value: v, selected: s.min_worth === v }, t)));

  const state = pushState();
  const wide = line("Check the stores every day at", h("div.pair", null, time(0), time(1)));
  wide.classList.add("wide");
  const push = {
    install: () => [h("p.sub", null, "To get notifications, put Loot Scout on your Home Screen and open it from there:"), h("div.panel", null, installSteps(), installHelp())],
    never: () => [h("p.sub", null, kind === "apple" ? `Notifications need ${tablet ? "iPadOS" : "iOS"} 16.4 or newer.` : "This browser can't show notifications. Chrome can.")],
    blocked: () => [h("p.sub", null, `Notifications are blocked. ${unblock()}`)],
    off: () => [flip("Notifications", false, turnOn, turning ? "Turning on…" : `At ${times()}, if there's something new.`)],
    on: () => [flip("Notifications", true, turnOff, `At ${times()}, if there's something new.`), wide,
      flip("Remind me before a game I haven't claimed runs out", s.last_chance, (on) => set({ last_chance: on })),
      flip("Xbox free weekends", s.weekends, (on) => set({ weekends: on }), "Games you can play for a few days but not keep. They are listed either way."),
      line("See what a notification looks like", h("button.quiet", { onclick: sample }, "Send one"))],
  }[state]();

  return [h("h1", null, "Settings"),
    h("section", null, h("h2", null, "Notifications"), push),
    h("section", null, h("h2", null, "Stores"),
      from("epic", "Epic Games"),
      from("steam", "Steam"),
      from("xbox", "Xbox and Microsoft Store"),
      from("gog", "GOG"),
      from("ubisoft", "Ubisoft, EA and Battle.net"),
      from("playstation", "PlayStation"),
      from("small", "Smaller stores", "itch.io, IndieGala and others. Mostly tiny games.")),
    h("section", null, h("h2", null, "What to look for"),
      line("Games that usually cost", least),
      flip("Free add-ons", s.dlc, (on) => set({ dlc: on }), "Extra content that only works if you have the game."),
      flip("I have Game Pass", s.gamepass, (on) => set({ gamepass: on }), "Includes offers that need a membership.")),
    h("section", null, h("h2", null, "Good to know"),
      h("p.note", null, "Steam and Epic ban apps that press their buttons for you, and can close accounts over it. So Loot Scout takes you to the right page and the last tap is yours."),
      h("p.note", null, "What you claim on your PC doesn't show up here, because phones can't see your game libraries."),
      h("p.note", null, "With notifications on, Loot Scout's server keeps your phone's notification address, country and time zone, these settings, and which games you claimed or skipped. It doesn't know who you are, and turning notifications off deletes it all.")),
    h("p.credit", null, "Loot Scout for phones 1.0. Some listings come from ", gamerpower(), ". There's also ", h("a", { href: "https://github.com/THECYBERWICK/loot-scout", target: "_blank", rel: "noopener noreferrer" }, "an app for Windows"), ". ", h("a", { href: "/licenses.txt", target: "_blank" }, "Licenses")),
  ];
}

// ---- drawing ----

function draw() {
  const n = sorted().free.filter((g) => g.status === "new").length;
  for (const b of document.querySelectorAll("nav button")) {
    b.toggleAttribute("aria-current", b.dataset.page === page);
    if (b.dataset.page !== "free") continue;
    b.classList.toggle("waiting", n > 0);
    b.setAttribute("aria-label", n ? `Free now, ${many(n, "game")}` : "Free now");
  }
  const main = $("#main");
  // Keep the keyboard where it was when a tap redraws the page.
  const all = () => [...main.querySelectorAll("a, button, input, select")];
  const at = all().indexOf(document.activeElement);
  main.replaceChildren(...{ free: freePage, claimed: claimedPage, settings: settingsPage }[page]().flat().filter(Boolean));
  if (at >= 0) all()[at]?.focus({ preventScroll: true });
}

function go(to) {
  page = to;
  draw();
  scrollTo(0, 0);
}

/** A notification was tapped: put its game on top. */
function show(key) {
  spot = key;
  go("free");
  // The app may have been open since before this game was found.
  if (!list?.games.some((g) => g.key === key) || Date.now() - asked > 60_000) check();
}

for (const b of document.querySelectorAll("nav button")) b.addEventListener("click", () => go(b.dataset.page));

addEventListener("beforeinstallprompt", (e) => {
  e.preventDefault();
  offer = e;
  draw();
});
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "hidden") {
    if (soon) tellNow(); // no time left to wait for another change
  } else if (Date.now() - asked > 5 * 60_000) check();
  else draw();
});
// The words "9 hours left" go stale if the page stays open.
setInterval(() => document.visibilityState === "visible" && page !== "settings" && draw(), 60_000);
let width = innerWidth;
addEventListener("resize", () => {
  if (innerWidth === width) return;
  width = innerWidth;
  document.querySelectorAll(".lead h2").forEach(fit);
});

if ("serviceWorker" in navigator) {
  navigator.serviceWorker.register("/sw.js");
  navigator.serviceWorker.addEventListener("message", async (e) => {
    if (e.data.answers) (await collectAnswers()) || check();
    else if ("show" in e.data) e.data.show ? show(e.data.show) : go("free");
  });
}

spot = new URLSearchParams(location.search).get("game");
if (location.search) history.replaceState(null, "", "/");
document.fonts?.ready.then(() => document.querySelectorAll(".lead h2").forEach(fit));
draw();
check();
