// The app in a phone-sized Chrome, talking to the real server.
import { test, before, after, beforeEach, afterEach } from "node:test";
import assert from "node:assert/strict";
import { chromium } from "playwright-core";
import { World } from "./fake.mjs";
import { start } from "./start.mjs";
import { site } from "./site.mjs";

const NOW = 1_798_182_000;
const HOUR = 3600;
const PIXEL = { viewport: { width: 412, height: 915 }, isMobile: true, hasTouch: true, userAgent: "Mozilla/5.0 (Linux; Android 16; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Mobile Safari/537.36" };
const SALT = "steam:game:saltiron";

let browser, world, server, web, ctx, page, phone, faults;
before(async () => (browser = await chromium.launch({ channel: "chrome", args: ["--disable-background-networking"] })));
after(() => browser.close());

beforeEach(async () => {
  world = new World();
  server = await start(world);
  web = await site(server.call);
  phone = world.phone();
  faults = [];
  ctx = await browser.newContext({ ...PIXEL, colorScheme: "dark", timezoneId: "America/Denver", locale: "en-US", permissions: ["notifications"] });
  await ctx.route((url) => url.hostname !== "localhost", (r) => (r.request().resourceType() === "image" ? r.abort() : r.fulfill({ contentType: "text/html", body: "<title>the store</title>" })));
  page = await open();
});
afterEach(async () => {
  await ctx.close();
  await web.stop();
  await server.stop();
  assert.deepEqual(faults, []);
});

async function open(path = "/", ready = "Checked just now", installed = true) {
  const p = await ctx.newPage();
  if (installed) await p.addInitScript(() => Object.defineProperty(navigator, "standalone", { value: true }));
  p.on("pageerror", (e) => faults.push(e.message));
  p.on("console", (m) => /Refused|violates|Uncaught/.test(m.text()) && faults.push(m.text()));
  await p.clock.setFixedTime(new Date(NOW * 1000));
  // Chrome would sign up with Google here. The stand-in phone does the rest for real.
  await p.addInitScript((sub) => {
    const made = (key) => ({ ...sub, options: { applicationServerKey: key.buffer ?? key }, toJSON: () => sub, unsubscribe: async () => (localStorage.removeItem("testsub"), true) });
    const had = () => (localStorage.testsub ? made(Uint8Array.from(JSON.parse(localStorage.testsub))) : null);
    PushManager.prototype.getSubscription = async () => had();
    PushManager.prototype.subscribe = async ({ userVisibleOnly, applicationServerKey }) => {
      if (!userVisibleOnly || applicationServerKey.length !== 65) throw new Error("a browser would refuse this");
      localStorage.testsub = JSON.stringify([...applicationServerKey]);
      return had();
    };
  }, phone.sub);
  await p.goto(web.url + path);
  await p.getByText(ready).waitFor();
  return p;
}
const press = (name, where = page) => where.getByRole("button", { name, exact: true }).click();
const tab = (name) => page.locator(`nav [data-page=${name}]`).click();
const lead = () => page.locator(".lead h2").innerText();
const row = (title) => page.locator(".row", { hasText: title });
const turnOn = async () => {
  await press("Turn on notifications");
  await page.getByText("Hear about it when a game is free").waitFor({ state: "detached" });
};
const memory = async () => JSON.parse((await server.rows("SELECT memory FROM phones"))[0].memory);
async function until(what, ms = 5000) {
  for (const end = Date.now() + ms; ; await new Promise((r) => setTimeout(r, 50))) {
    try {
      return await what();
    } catch (e) {
      if (Date.now() > end) throw e;
    }
  }
}
/** The app's background part, and what it is showing. */
async function background() {
  const sw = ctx.serviceWorkers()[0] ?? (await ctx.waitForEvent("serviceworker"));
  await until(async () => assert.equal(await sw.evaluate(() => registration.active?.state), "activated"));
  return sw;
}
async function deliver(message) {
  const sw = await background();
  await sw.evaluate((text) => dispatchEvent(new PushEvent("push", { data: text })), JSON.stringify(message));
  return until(async () => {
    const shown = await sw.evaluate(async () => (await registration.getNotifications()).map((n) => ({ title: n.title, body: n.body, icon: n.icon, tag: n.tag, data: n.data, actions: n.actions.map((a) => a.action) })));
    assert.equal(shown.length, 1);
    return shown[0];
  });
}
const tapNotification = async (action = "") => {
  const sw = await background();
  await sw.evaluate(async ([action, endpoint]) => {
    PushManager.prototype.getSubscription = async () => ({ endpoint });
    // Only a real finger may open a window, so note down where it would have gone.
    self.went = [];
    clients.openWindow = async (to) => void went.push(to);
    const [n] = await registration.getNotifications();
    dispatchEvent(new NotificationEvent("notificationclick", { notification: n, action }));
  }, [action, phone.endpoint]);
  return () => sw.evaluate(() => self.went);
};

// ---- the list ----

test("the best game is on top, with a link that goes to the store", async () => {
  const { json } = await server.call("/api/games");
  const shown = json.games.filter((g) => g.store !== "small" && g.kind === "game" && !g.gamepass && (!g.end || g.end > NOW));
  assert.equal(await page.locator("h1").innerText(), `${shown.length} games are free right now`);
  assert.deepEqual((await page.locator(".lead h2, .row h3").allInnerTexts()).slice(0, shown.length).sort(), shown.map((g) => g.title).sort());
  const first = await lead();
  const link = page.locator(".lead a.go");
  assert.match(await link.getAttribute("href"), /^https:\/\/(store\.epicgames\.com|store\.steampowered\.com|www\.xbox\.com|www\.gog\.com)\//);
  assert.equal(await link.getAttribute("target"), "_blank");
  assert.ok(first.length > 2);
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), 412, "nothing sticks out");
});

test("claiming opens the store, asks if it worked, and keeps the game", async () => {
  const [store] = await Promise.all([ctx.waitForEvent("page"), row("Salt & Iron").getByRole("link", { name: "Claim on Steam" }).click()]);
  assert.equal(store.url(), "https://store.steampowered.com/app/555001/");
  await store.close();
  await row("Salt & Iron").getByText("Press Add to Account on the Steam page.").waitFor();
  await press("I got it", row("Salt & Iron"));
  await page.getByText("Salt & Iron claimed").waitFor();
  assert.equal(await row("Salt & Iron").count(), 0);
  await tab("claimed");
  assert.equal(await page.locator("h1").innerText(), "1 game claimed, worth $14.99");
  await page.reload();
  await page.getByText("Checked just now").waitFor();
  await tab("claimed");
  assert.equal(await page.locator("h1").innerText(), "1 game claimed, worth $14.99", "still there after a restart");
});

test("a wrong tap can be undone", async () => {
  await press("Skip Salt & Iron");
  assert.equal(await row("Salt & Iron").count(), 0);
  await press("Undo");
  assert.equal(await row("Salt & Iron").count(), 1);
  await press("Skip Salt & Iron");
  await press("Bring back");
  assert.equal(await row("Salt & Iron").count(), 1);
});

test("filters change the list at once", async () => {
  await tab("settings");
  await page.getByRole("switch", { name: "Steam" }).click();
  await tab("free");
  assert.equal(await row("Salt & Iron").count(), 0);
});

test("in a browser it says how to install, and offers Android's button once there is one", async () => {
  await page.close();
  page = await open("/", "Checked just now", false);
  await page.getByText("Tap Add to Home screen, then Install").waitFor();
  await page.evaluate(() => {
    const e = Object.assign(new Event("beforeinstallprompt"), { prompt: async () => (window.asked = true), userChoice: Promise.resolve({ outcome: "accepted" }) });
    dispatchEvent(e);
  });
  await press("Install");
  await page.getByText("Installed. Open Loot Scout from its new icon.").waitFor();
  assert.ok(await page.evaluate(() => window.asked));
});

test("Not now puts a panel away for good", async () => {
  await page.close();
  page = await open("/", "Checked just now", false);
  await press("Not now", page.locator(".panel"));
  await page.getByText("Hear about it when a game is free").waitFor();
  await press("Not now", page.locator(".panel"));
  assert.equal(await page.locator(".panel").count(), 0);
  await page.reload();
  await page.getByText("Checked just now").waitFor();
  assert.equal(await page.locator(".panel").count(), 0);
});

// ---- notifications ----

test("turning notifications on signs the phone up and greets it", async () => {
  await turnOn();
  assert.equal(phone.got[0].notification.title, "Notifications are on");
  const [p] = await server.rows("SELECT zone, country, next FROM phones");
  assert.deepEqual(p, { zone: "America/Denver", country: "US", next: NOW + 9.5 * HOUR });
  await tab("settings");
  assert.equal(await page.getByRole("switch", { name: "Notifications" }).getAttribute("aria-checked"), "true");
});

test("settings and answers reach the server", async () => {
  await turnOn();
  await tab("settings");
  await page.getByRole("switch", { name: "GOG" }).click();
  await page.getByLabel("First check").fill("08:15");
  await page.getByLabel("First check").blur();
  await until(async () => {
    const [p] = await server.rows("SELECT settings, next FROM phones");
    assert.deepEqual(JSON.parse(p.settings).off, ["small", "gog"]);
    assert.equal(p.next, NOW + 8.25 * HOUR);
  });
  await tab("free");
  await press("Skip Salt & Iron");
  await until(async () => assert.equal((await memory())[SALT].s, "skipped"));
});

test("an answer gets through even if the app is put away right after", async () => {
  await turnOn();
  await press("Skip Salt & Iron");
  await page.evaluate(() => {
    Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
  });
  await until(async () => assert.equal((await memory())[SALT].s, "skipped"), 500);
});

test("turning notifications off deletes the phone from the server", async () => {
  await turnOn();
  await tab("settings");
  await page.getByRole("switch", { name: "Notifications" }).click();
  await until(async () => assert.deepEqual(await server.rows("SELECT * FROM phones"), []));
  assert.equal(await page.getByRole("switch", { name: "Notifications" }).getAttribute("aria-checked"), "false");
});

test("the test notification arrives and shows", async () => {
  await turnOn();
  await tab("settings");
  await press("Send one");
  await until(async () => assert.equal(phone.got.length, 2));
  const n = await deliver(phone.got[1]);
  assert.equal(n.title, phone.got[1].notification.title);
  assert.equal(n.icon, `${web.url}/icons/192.png`);
  assert.deepEqual(n.actions, ["claim", "skip"]);
});

/** Turns notifications on, puts a new game on Epic, and lets the evening come. */
async function evening() {
  await turnOn();
  world.epic = world.epic.replaceAll("Harbor Lights", "The Lantern Road");
  await server.until(NOW + 10 * HOUR);
  return deliver(phone.got.at(-1));
}
const ROAD = "epic:game:thelanternroad";

test("tapping a notification opens the app with its game on top", async () => {
  const n = await evening();
  assert.equal(n.title, "The Lantern Road is free on Epic Games");
  await page.close();
  const went = await tapNotification();
  const [to] = await until(async () => (assert.equal((await went()).length, 1), went()));
  assert.equal(to, `https://loot.test/?game=${encodeURIComponent(ROAD)}`);
  page = await open(new URL(to).pathname + new URL(to).search);
  assert.equal(await lead(), "The Lantern Road");
  assert.equal(page.url(), `${web.url}/`, "a reload later doesn't jump back");
});

test("tapping it while the app is open brings the game up there", async () => {
  await evening();
  await tab("settings");
  await tapNotification();
  await until(async () => assert.equal(await lead(), "The Lantern Road"));
});

test("Claim on the notification goes straight to the store", async () => {
  await evening();
  const went = await tapNotification("claim");
  await until(async () => assert.deepEqual(await went(), ["https://store.epicgames.com/en-US/p/harbor-lights-1a2b3c"]));
  await until(async () => assert.equal((await memory())[ROAD].s, "opened"));
  await until(async () => assert.equal(await row("The Lantern Road").or(page.locator(".lead", { hasText: "The Lantern Road" })).getByRole("button", { name: "I got it" }).count(), 1, "the app asks if it worked"));
});

test("Skip on the notification is remembered with the app closed", async () => {
  await evening();
  await page.close();
  await tapNotification("skip");
  await until(async () => assert.equal((await memory())[ROAD].s, "skipped", "the server knows without the app"));
  page = await open();
  await page.getByText("Skipped: The Lantern Road.").waitFor();
  assert.equal(await page.getByRole("heading", { name: "The Lantern Road" }).count(), 0);
});

// ---- when things don't answer ----

const EVERYONE = ["store-site-backend-static.ak.epicgames.com", "store.steampowered.com", "www.xbox.com", "news.xbox.com", "catalog.gog.com", "www.gamerpower.com"];

test("no answer from any store is not the same as nothing free", async () => {
  await server.stop();
  server = await start(world);
  EVERYONE.forEach((h) => world.down.add(h));
  await web.stop();
  web = await site(server.call);
  page = await open("/", "Couldn't reach the stores");
  assert.equal(await page.getByText("Nothing free").count(), 0);
  world.down.clear();
  await server.until(NOW + 6 * 60);
  await press("Try again");
  await row("Salt & Iron").waitFor();
});

test("it says which stores are missing", async () => {
  ["store.steampowered.com", "www.xbox.com", "catalog.gog.com"].forEach((h) => world.down.add(h));
  await server.until(NOW + HOUR);
  await press("Check now");
  await page.getByText("Steam, Xbox and GOG didn't answer last time, so something may be missing.").waitFor();
  EVERYONE.forEach((h) => world.down.add(h));
  await server.until(NOW + 2 * HOUR);
  await press("Check now");
  await page.getByText("None of the stores answered last time, so this list may be old.").waitFor();
});


test("without a signal it still opens, with the last list", async () => {
  await background();
  await ctx.setOffline(true);
  await page.reload();
  await page.getByText("You're offline, so this is the last list it got.").waitFor();
  assert.equal(await row("Salt & Iron").count(), 1);
  await ctx.setOffline(false);
  await press("Check now");
  await page.getByText("You're offline").waitFor({ state: "detached" });
});

test("phones notice a new version", async () => {
  const { execSync } = await import("node:child_process");
  const { readFileSync } = await import("node:fs");
  const files = new URL("../public/", import.meta.url).pathname;
  const stamp = execSync("find . -type f ! -name sw.js | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -c1-12", { cwd: files }).toString().trim();
  assert.ok(readFileSync(`${files}sw.js`, "utf8").includes(`const VERSION = "${stamp}";`), "run build.sh");
});
