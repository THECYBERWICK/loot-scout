// Runs the server in Cloudflare's own runtime, on this computer.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import esbuild from "esbuild";
import { convertV4MiniflareOptions, Miniflare } from "miniflare";
const here = (p) => fileURLToPath(new URL(p, import.meta.url));

export async function start(world, { entry = "clocked.js", country = "US" } = {}) {
  const built = await esbuild.build({ entryPoints: [here(entry)], bundle: true, format: "esm", write: false, external: ["cloudflare:workers", "*.wasm"], logLevel: "error" });
  const mf = new Miniflare(convertV4MiniflareOptions({
    modules: [
      { type: "ESModule", path: "index.js", contents: built.outputFiles[0].text },
      { type: "CompiledWasm", path: "core.wasm", contents: readFileSync(here("../src/core.wasm")) },
    ],
    compatibilityDate: "2026-07-01",
    durableObjects: { SCOUT: { className: "Scout", useSQLite: true } },
    outboundService: world.answer,
  }));
  const call = async (path, body, cf = { country }) => {
    const r = await mf.dispatchFetch(`https://loot.test${path}`, body === undefined ? { cf } : { cf, method: "POST", body: typeof body === "string" ? body : JSON.stringify(body), headers: { "content-type": "application/json" } });
    const text = await r.text();
    let json;
    try { json = JSON.parse(text); } catch { json = text; }
    return { status: r.status, json };
  };
  /** Lets time run until then, one alarm after another, and says how many requests each one made. */
  const until = async (at) => {
    const runs = [];
    for (let n = 0; n < 60; n++) {
      const before = world.asked.length;
      const { json } = await call(`/test/step?at=${at}`);
      if (!json.ran) return { runs, next: json.next };
      runs.push(world.asked.length - before);
    }
    throw new Error(`the alarm keeps ringing: ${runs}`);
  };
  const rows = async (q) => (await call(`/test/rows?q=${encodeURIComponent(q)}`)).json;
  return { mf, call, until, rows, stop: () => mf.dispose() };
}
