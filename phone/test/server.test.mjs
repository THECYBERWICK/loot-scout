// What the phone server does, in Cloudflare's own runtime.
import { test, beforeEach, afterEach } from "node:test";
import assert from "node:assert/strict";
import { World } from "./fake.mjs";
import { start } from "./start.mjs";

const NOW = 1_798_182_000; // 2026-12-25 07:00 UTC, midnight in Denver
const HOUR = 3600;
const MORNING = NOW + 9.5 * HOUR;
const EVENING = NOW + 19.5 * HOUR;

let world, server;
beforeEach(async () => {
  world = new World();
  server = await start(world);
});
afterEach(() => server.stop());

const games = async (cf) => (await server.call("/api/games", undefined, cf)).json;
const body = (p, more) => ({ sub: p.sub, zone: "America/Denver", h24: false, settings: {}, marks: {}, ...more });
const join = (p, more, cf) => server.call("/api/phone", body(p, more), cf);
const titles = (l) => l.map((g) => g.title);
/** Only new games from here on: everything on the list has been seen. */
async function joined(more, service) {
  const p = world.phone(service);
  await games();
  assert.equal((await join(p, more)).status, 200);
  return p;
}
const newEpicGame = () => (world.epic = world.epic.replaceAll("Harbor Lights", "The Lantern Road"));

// ---- the list ----

test("the list has every store in it, ready to show", async () => {
  const l = await games();
  assert.ok(titles(l.games).includes("Salt & Iron"));
  assert.ok(titles(l.games).includes("Harbor Lights"));
  assert.deepEqual(l.failed, []);
  assert.equal(l.checked, NOW);
  assert.match(l.key, /^[\w-]{87}$/, "the key phones sign up with");
  const salt = l.games.find((g) => g.title === "Salt & Iron");
  assert.equal(salt.key, "steam:game:saltiron");
  assert.equal(salt.end, 1_799_082_000);
});

test("opening the app twice asks the stores once", async () => {
  await Promise.all([games(), games(), games()]);
  const n = world.asked.length;
  await games();
  assert.equal(world.asked.length, n);
  assert.equal(world.count("catalog.gog.com"), 1);
});

test("an old list is refreshed when someone opens the app", async () => {
  await games();
  await server.call(`/test/step?at=${NOW + HOUR}`);
  assert.equal((await games()).checked, NOW + HOUR);
});

test("each country gets its own prices", async () => {
  await games({ country: "DE" });
  assert.ok(world.asked.some((u) => u.includes("country=DE")) && world.asked.some((u) => u.includes("cc=DE")));
  await games({ country: "T1" });
  assert.ok(world.asked.some((u) => u.includes("country=US")), "Tor has no country");
});

test("a store that is down is named, and its games stay", async () => {
  await games();
  world.down.add("store-site-backend-static.ak.epicgames.com");
  await server.call(`/test/step?at=${NOW + HOUR}`);
  const l = await games();
  assert.deepEqual(l.failed, ["epic"]);
  assert.ok(titles(l.games).includes("Harbor Lights"));
});

test("with every store down the last list stays, with its age", async () => {
  await games();
  for (const h of ["store-site-backend-static.ak.epicgames.com", "store.steampowered.com", "www.xbox.com", "news.xbox.com", "catalog.gog.com", "www.gamerpower.com"]) world.down.add(h);
  await server.call(`/test/step?at=${NOW + HOUR}`);
  const l = await games();
  assert.equal(l.checked, NOW);
  assert.equal(l.failed.length, 6);
  assert.ok(titles(l.games).includes("Harbor Lights"));
});

test("GamerPower's links are replaced by the store's, now or once GamerPower lets us", async () => {
  const from = (l) => l.games.filter((g) => g.source === "gamerpower").map((g) => new URL(g.url).hostname);
  world.leadsTo = null;
  assert.ok(from(await games()).every((h) => h === "www.gamerpower.com"), "they still work, by way of GamerPower");
  world.leadsTo = "https://www.gog.com/en/game/memoria";
  await server.until(NOW + HOUR);
  const later = await games();
  assert.ok(from(later).length > 1 && from(later).every((h) => h === "www.gog.com"), `${from(later)}`);
  const asked = world.asked.filter((u) => u.includes("/open/")).length;
  await server.until(NOW + 2 * HOUR);
  await games();
  assert.equal(world.asked.filter((u) => u.includes("/open/")).length, asked, "and are not looked up again");
});

test("a long list is read in several runs, each within Cloudflare's 50 requests", async () => {
  const steam = JSON.parse(world.steam);
  const row = /<a [^>]*data-ds-appid="555001"[\s\S]*?<\/a>/.exec(steam.results_html)[0];
  steam.results_html += Array.from({ length: 30 }, (_, n) => row.replaceAll("555001", String(600000 + n)).replace("Salt &amp; Iron", `Game ${n}`)).join("");
  world.steam = JSON.stringify(steam);
  await joined();
  const first = world.asked.length;
  assert.ok(first <= 50, `${first} in the first run`);
  const { runs } = await server.until(NOW + 60);
  assert.ok(runs.length >= 1 && runs.every((n) => n <= 50), `${runs}`);
  assert.equal(titles((await games()).games).filter((t) => t.startsWith("Game ")).length, 30);
});

// ---- joining ----

test("turning notifications on answers with one, sealed so only that phone can read it", async () => {
  const p = world.phone();
  await games();
  const r = await join(p, { hello: true });
  assert.equal(r.status, 200);
  assert.equal(r.json.next, MORNING);
  assert.equal(p.got.length, 1);
  const [m] = p.got;
  assert.equal(m.web_push, 8030);
  assert.equal(m.notification.title, "Notifications are on");
  assert.equal(m.notification.body, "You'll hear at 9:30 AM or 7:30 PM when a new game is free.");
  assert.equal(m.notification.navigate, "https://loot.test/");
  assert.ok(m.pass.good, "signed with our key");
  assert.equal(m.pass.key, (await games()).key);
  assert.equal(m.pass.aud, "https://fcm.googleapis.com");
  assert.equal(m.pass.sub, "https://loot.test");
  assert.ok(m.pass.exp > NOW && m.pass.exp <= NOW + 24 * HOUR);
  assert.equal(m.head["content-encoding"], "aes128gcm");
  assert.ok(Number(m.head.ttl) > 0);
});

test("times read the way the phone shows them", async () => {
  const p = world.phone();
  await join(p, { hello: true, h24: true, settings: { times: [[7, 5], [21, 0]] } });
  assert.equal(p.got[0].notification.body, "You'll hear at 7:05 or 21:00 when a new game is free.");
});

test("a phone its own service doesn't know is refused, not kept", async () => {
  const p = world.phone();
  p.status = 410;
  const r = await join(p, { hello: true });
  assert.equal(r.status, 400);
  assert.deepEqual(await server.rows("SELECT * FROM phones"), []);
});

test("only real notification services are ever contacted", async () => {
  for (const endpoint of ["https://evil.example/x", "http://fcm.googleapis.com/x", "https://fcm.googleapis.com.evil.example/x", "https://fcm.googleapis.com:8443/x", "nonsense"]) {
    const p = world.phone();
    const r = await server.call("/api/phone", body({ sub: { ...p.sub, endpoint } }));
    assert.equal(r.status, 400, endpoint);
  }
  for (const s of ["https://web.push.apple.com/", "https://updates.push.services.mozilla.com/wpush/v2/", "https://wns2-by3p.notify.windows.com/w/"]) {
    assert.equal((await join(world.phone(s))).status, 200, s);
  }
});

test("nonsense from a phone is refused without breaking anything", async () => {
  const p = world.phone();
  for (const bad of ["{", "[]", "null", body(p, { zone: "Mars/Olympus" }), body(p, { zone: undefined }), body(p, { zone: 7 }), body(p, { settings: { off: ["nowhere"] } }), body(p, { marks: { x: "eaten" } }), body({ sub: { endpoint: p.endpoint, keys: { p256dh: "AAAA", auth: "AAAA" } } }), body({ sub: null }), "x".repeat(300_000)]) {
    const r = await server.call("/api/phone", bad);
    assert.ok(r.status >= 400 && r.status < 500, `${r.status} for ${JSON.stringify(bad).slice(0, 80)}`);
    assert.equal(typeof r.json.error, "string");
  }
  assert.equal((await server.call("/api/nothing")).status, 404);
  assert.equal((await join(p)).status, 200);
});

// ---- telling ----

test("a new game is told at the phone's own time, once", async () => {
  const p = await joined();
  await server.until(MORNING);
  assert.equal(p.got.length, 0, "nothing new yet");
  newEpicGame();
  await server.until(EVENING);
  assert.equal(p.got.length, 1);
  const n = p.got[0].notification;
  assert.equal(n.title, "The Lantern Road is free on Epic Games");
  assert.match(n.body, /^Usually \$19\.99\. Free until .* Want to claim it\?$/);
  assert.equal(n.navigate, "https://loot.test/?game=epic%3Agame%3Athelanternroad");
  assert.deepEqual(n.data, { keys: ["epic:game:thelanternroad"], url: "https://store.epicgames.com/en-US/p/harbor-lights-1a2b3c" });
  await server.until(EVENING + 24 * HOUR);
  assert.equal(p.got.filter((m) => m.notification.title.includes("Lantern Road is free")).length, 1);
});

test("phones hear at their own local time", async () => {
  await joined();
  const tokyo = world.phone();
  const r = await join(tokyo, { zone: "Asia/Tokyo" });
  assert.equal(r.json.next, NOW + 3.5 * HOUR, "it is 4 PM in Tokyo, so 7:30 PM is next");
});

for (const [season, day, utc] of [["spring", Date.UTC(2027, 2, 13, 23), Date.UTC(2027, 2, 14, 15, 30)], ["autumn", Date.UTC(2027, 10, 6, 22), Date.UTC(2027, 10, 7, 16, 30)]]) {
  test(`9:30 stays 9:30 when the clocks change in ${season}`, async () => {
    await server.until(day / 1000); // the afternoon before, with nobody signed up yet
    await joined();
    await server.until(day / 1000 + 4 * HOUR); // past the evening check
    const [{ next }] = await server.rows("SELECT next FROM phones");
    assert.equal(new Date(next * 1000).toISOString(), new Date(utc).toISOString());
  });
}

test("stores a phone turned off stay quiet", async () => {
  const p = await joined({ settings: { off: ["epic"] } });
  newEpicGame();
  await server.until(EVENING);
  assert.deepEqual(p.got.filter((m) => m.notification.title.includes("Epic")), []);
});

test("Apple gets the plain kind, Google the kind with buttons and a picture", async () => {
  const iphone = await joined({}, "https://web.push.apple.com/");
  const android = await joined();
  newEpicGame();
  await server.until(MORNING);
  const [a, g] = [iphone.got[0].notification, android.got[0].notification];
  assert.equal(a.title, g.title);
  assert.deepEqual(Object.keys(a).sort(), ["body", "data", "lang", "navigate", "tag", "title"]);
  assert.deepEqual(g.actions.map((x) => [x.action, x.title]), [["claim", "Claim"], ["skip", "Skip"]]);
  assert.match(g.image, /^https:\/\//);
});

test("claimed and skipped games get no last call, others do", async () => {
  world.deadline = "Dec 25 @ 2:00pm.";
  const quiet = await joined({ marks: { "steam:game:saltiron": "claimed" } });
  const skipped = await joined();
  const other = await joined();
  assert.equal((await server.call("/api/mark", { endpoint: skipped.endpoint, marks: { "steam:game:saltiron": "skipped" } })).status, 200);
  await server.until(MORNING);
  const last = (p) => p.got.filter((m) => m.notification.title === "Last chance for Salt & Iron").length;
  assert.deepEqual([last(quiet), last(skipped), last(other)], [0, 0, 1]);
});

test("the message stops being delivered when the offer ends", async () => {
  world.deadline = "Dec 25 @ 2:00pm.";
  const p = await joined();
  await server.until(MORNING);
  const m = p.got.find((x) => x.notification.title.startsWith("Last chance"));
  assert.equal(Number(m.head.ttl), 1_798_232_400 - MORNING);
});

test("a phone that is gone is forgotten", async () => {
  const p = await joined();
  newEpicGame();
  p.status = 410;
  await server.until(MORNING);
  assert.deepEqual(await server.rows("SELECT endpoint FROM phones"), []);
  assert.deepEqual(await server.rows("SELECT id FROM post"), []);
});

test("a notification service having a bad minute gets another try", async () => {
  const p = await joined();
  newEpicGame();
  p.status = 503;
  await server.until(MORNING);
  assert.equal(p.got.length, 0);
  p.status = 201;
  await server.until(MORNING + HOUR);
  assert.equal(p.got.length, 1);
});

test("it gives up on a message nobody can receive", async () => {
  const p = await joined();
  newEpicGame();
  p.status = 503;
  await server.until(MORNING + 48 * HOUR);
  assert.deepEqual(await server.rows("SELECT id FROM post WHERE body LIKE '%Lantern Road is free%'"), []);
});

test("when no store answers, phones wait a little and then hear", async () => {
  const p = await joined();
  newEpicGame();
  const all = ["store-site-backend-static.ak.epicgames.com", "store.steampowered.com", "www.xbox.com", "news.xbox.com", "catalog.gog.com", "www.gamerpower.com"];
  all.forEach((h) => world.down.add(h));
  await server.until(MORNING);
  assert.equal(p.got.length, 0);
  world.down.clear();
  await server.until(MORNING + HOUR);
  assert.equal(p.got.length, 1);
});

test("hundreds of phones are all told, within Cloudflare's 50 requests a run", async () => {
  await games();
  const phones = Array.from({ length: 130 }, () => world.phone());
  for (const p of phones) assert.equal((await join(p)).status, 200);
  newEpicGame();
  const { runs } = await server.until(MORNING);
  assert.ok(runs.every((n) => n <= 50), `${runs}`);
  assert.ok(phones.every((p) => p.got.length === 1));
  assert.equal(world.asked.filter((u) => u.includes("freeGamesPromotions")).length, 2, "one look at the stores serves everyone");
});

// ---- leaving, trying it out, coming back ----

test("a test notification shows the best game on the list", async () => {
  const p = await joined();
  assert.equal((await server.call("/api/sample", { endpoint: p.endpoint })).status, 200);
  assert.equal(p.got.length, 1);
  assert.match(p.got[0].notification.title, / is free on /);
});

test("turning notifications off deletes everything about the phone", async () => {
  const p = await joined();
  assert.equal((await server.call("/api/leave", { endpoint: p.endpoint })).status, 200);
  assert.deepEqual(await server.rows("SELECT * FROM phones"), []);
  newEpicGame();
  await server.until(EVENING);
  assert.equal(p.got.length, 0);
  assert.equal((await server.call("/api/sample", { endpoint: p.endpoint })).status, 404);
});

test("opening the app again updates the same phone", async () => {
  const p = await joined();
  await join(p, { settings: { times: [[12, 0], [18, 0]] } });
  const all = await server.rows("SELECT next FROM phones");
  assert.deepEqual(all, [{ next: NOW + 12 * HOUR }]);
});

test("with nobody signed up the server sleeps", async () => {
  await games();
  const { runs } = await server.until(NOW + 30 * 24 * HOUR);
  assert.deepEqual(runs, []);
});
