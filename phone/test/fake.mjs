// Stand-ins for the stores and for Apple's and Google's notification services.
import { createECDH, createPublicKey, randomBytes, verify } from "node:crypto";
import { readFileSync } from "node:fs";
import { decrypt } from "http_ece";

const data = (name) => readFileSync(new URL(`../../tests/data/${name}`, import.meta.url), "utf8");
const b64 = (b) => Buffer.from(b).toString("base64url");

/** What the stores say today. Tests change it as they go. */
export class World {
  down = new Set(); // hosts that don't answer
  asked = []; // every address the server fetched
  deadline = "Jan 4, 2027 @ 10:00am.";
  epic = data("epic_regular.json");
  steam = data("steam_search.json");
  phones = new Map(); // endpoint → FakePhone
  leadsTo = "https://store.steampowered.com/app/555001/"; // null when GamerPower turns us away

  answer = async (request) => {
    const url = new URL(request.url);
    this.asked.push(request.url);
    const phone = this.phones.get(request.url);
    if (phone) return phone.receive(request);
    if (this.down.has(url.hostname)) return new Response("busy", { status: 503 });
    const page = (body, type = "text/html") => new Response(body, { headers: { "content-type": type } });
    const at = url.hostname + url.pathname;
    if (at.startsWith("store-site-backend-static.ak.epicgames.com/")) return page(this.epic, "application/json");
    if (at === "store.steampowered.com/search/results/") return page(this.steam, "application/json");
    if (at === "store.steampowered.com/api/appdetails") {
      const file = { 222621: "steam_details_dlc.json", 555001: "steam_details_game.json" }[url.searchParams.get("appids")];
      return file ? page(data(file), "application/json") : page("null", "application/json");
    }
    let m;
    if ((m = /^store\.steampowered\.com\/app\/(\d+)\/$/.exec(at))) return new Response(null, { status: 302, headers: { location: `https://store.steampowered.com/app/${m[1]}/Name/` } });
    // Steam writes its deadlines on the clock the cookie names. The one here is Denver's.
    if (/^store\.steampowered\.com\/app\/\d+\/Name\/$/.test(at)) return page(request.headers.get("cookie") === "timezoneOffset=-25200,0" ? data("steam_page.html").replace("%s", this.deadline) : "");
    if (at.startsWith("www.xbox.com/")) return page(data("xbox_deals.html"));
    if (at.startsWith("news.xbox.com/")) return page(data("xbox_weekend.xml"));
    if (at.startsWith("catalog.gog.com/")) return page(data("gog.json"), "application/json");
    if (at === "www.gamerpower.com/api/giveaways") return page(data("gamerpower.json"), "application/json");
    if (at.startsWith("www.gamerpower.com/open/")) return this.leadsTo ? new Response(null, { status: 302, headers: { location: this.leadsTo } }) : new Response("Just a moment", { status: 403 });
    return new Response(`nobody lives at ${at}`, { status: 404 });
  };

  phone(service = "https://fcm.googleapis.com/fcm/send/") {
    const p = new FakePhone(service + b64(randomBytes(20)));
    this.phones.set(p.endpoint, p);
    return p;
  }
  count = (host) => this.asked.filter((u) => new URL(u).hostname === host).length;
}

/** Reads its notifications the way a real browser does, so a wrong byte anywhere shows up. */
export class FakePhone {
  got = [];
  status = 201;
  #ecdh = createECDH("prime256v1");
  #auth = randomBytes(16);
  constructor(endpoint) {
    this.endpoint = endpoint;
    this.#ecdh.generateKeys();
  }
  get sub() {
    return { endpoint: this.endpoint, expirationTime: null, keys: { p256dh: b64(this.#ecdh.getPublicKey()), auth: b64(this.#auth) } };
  }
  async receive(request) {
    const body = Buffer.from(await request.arrayBuffer());
    if (this.status !== 201) return new Response("no", { status: this.status });
    const text = decrypt(body, { version: "aes128gcm", privateKey: this.#ecdh, authSecret: b64(this.#auth) }).toString();
    const head = Object.fromEntries(request.headers);
    this.got.push({ ...JSON.parse(text), head, pass: this.#passport(head.authorization), size: body.length });
    return new Response(null, { status: 201 });
  }
  /** The signature that proves the message comes from our server. */
  #passport(line) {
    const [, t, k] = /^vapid t=([^,]+), k=(.+)$/.exec(line);
    const raw = Buffer.from(k, "base64url");
    const key = createPublicKey({ key: { kty: "EC", crv: "P-256", x: b64(raw.subarray(1, 33)), y: b64(raw.subarray(33)) }, format: "jwk" });
    const [h, c, s] = t.split(".");
    const good = verify("sha256", Buffer.from(`${h}.${c}`), { key, dsaEncoding: "ieee-p1363" }, Buffer.from(s, "base64url"));
    return { good, key: k, ...JSON.parse(Buffer.from(h, "base64url")), ...JSON.parse(Buffer.from(c, "base64url")) };
  }
}
