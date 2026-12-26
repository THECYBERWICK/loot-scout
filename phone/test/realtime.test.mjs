// Nothing turned by hand: the real clock and Cloudflare's own alarm. Takes up to a minute and a half.
import { test } from "node:test";
import assert from "node:assert/strict";
import { World } from "./fake.mjs";
import { start } from "./start.mjs";

test("a phone hears about a new game at the minute it asked for", { timeout: 150_000 }, async () => {
  const world = new World();
  const server = await start(world, { entry: "../src/index.js" });
  const p = world.phone();
  await server.call("/api/games");
  const at = new Date(Math.ceil((Date.now() + 5000) / 60000) * 60000);
  const r = await server.call("/api/phone", { sub: p.sub, zone: "UTC", h24: true, settings: { times: [[at.getUTCHours(), at.getUTCMinutes()], [(at.getUTCHours() + 12) % 24, 0]] }, marks: {} });
  assert.equal(r.json.next * 1000, at.getTime());
  // A game that is new and still free whatever day this test runs.
  const epic = JSON.parse(world.epic.replaceAll("Harbor Lights", "The Lantern Road"));
  for (const g of epic.data.Catalog.searchStore.elements) for (const set of g.promotions?.promotionalOffers ?? []) for (const o of set.promotionalOffers) Object.assign(o, { startDate: new Date(Date.now() - 864e5).toISOString(), endDate: new Date(Date.now() + 5 * 864e5).toISOString() });
  world.epic = JSON.stringify(epic);
  // The list from a moment ago counts as fresh, so make the server look again.
  await server.stop();
  const again = await start(world, { entry: "../src/index.js" });
  await again.call("/api/phone", { sub: p.sub, zone: "UTC", h24: true, settings: { times: [[at.getUTCHours(), at.getUTCMinutes()], [(at.getUTCHours() + 12) % 24, 0]] }, marks: {} });
  while (!p.got.length && Date.now() < at.getTime() + 30_000) await new Promise((r) => setTimeout(r, 250));
  const late = (Date.now() - at.getTime()) / 1000;
  await again.stop();
  assert.equal(p.got.length, 1);
  assert.match(p.got[0].notification.title, /free right now|The Lantern Road is free/);
  assert.ok(late < 10, `${late} s late`);
  console.log(`arrived ${late.toFixed(1)} s after the minute: ${p.got[0].notification.title}`);
});
