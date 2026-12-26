// Serves the app's files the way Cloudflare does, headers included, on this computer.
import http from "node:http";
import { readFileSync, existsSync } from "node:fs";
import { extname } from "node:path";
import { fileURLToPath } from "node:url";
const root = fileURLToPath(new URL("../public", import.meta.url));
const types = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2", ".png": "image/png", ".jpg": "image/jpeg", ".webmanifest": "application/manifest+json" };
const extra = Object.fromEntries(readFileSync(`${root}/_headers`, "utf8").split("\n").filter((l) => l.startsWith("  ")).map((l) => l.trim().split(/:\s+(.*)/s).slice(0, 2)));

/** `api` gets the path and body of every /api request and gives back { status, json }. */
export async function site(api) {
  const server = http.createServer(async (q, r) => {
    const url = new URL(q.url, "http://x");
    if (url.pathname.startsWith("/api/")) {
      let body = "";
      for await (const part of q) body += part;
      const { status, json } = await api(url.pathname + url.search, q.method === "POST" ? body : undefined);
      r.writeHead(status, { "content-type": "application/json", "cache-control": "no-store" });
      return r.end(JSON.stringify(json));
    }
    const file = root + (url.pathname === "/" ? "/index.html" : url.pathname);
    if (!existsSync(file)) return r.writeHead(404).end();
    r.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream", "cache-control": "public, max-age=0, must-revalidate", ...extra });
    r.end(readFileSync(file));
  });
  await new Promise((go) => server.listen(0, "127.0.0.1", go));
  return { url: `http://localhost:${server.address().port}`, stop: () => new Promise((go) => (server.closeAllConnections(), server.close(go))) };
}
