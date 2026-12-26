// The front door. The app's own files are served by Cloudflare without running any of this.
export { Scout } from "./scout.js";

const json = (what, status = 200) => Response.json(what, { status, headers: { "cache-control": "no-store" } });

export default {
  async fetch(request, env) {
    const { pathname, searchParams, origin } = new URL(request.url);
    const scout = env.SCOUT.getByName("scout");
    // Cloudflare knows the visitor's country, except for a few like Tor (T1) and unknown (XX).
    const where = request.cf?.country ?? "";
    const country = /^[A-Z]{2}$/.test(where) && where !== "XX" ? where : "US";

    if (request.method === "GET" && pathname === "/api/games") return json(await scout.games(country, searchParams.has("now")));
    if (request.method !== "POST") return json({ error: "nothing here" }, 404);

    const text = await request.text();
    if (text.length > 200_000) return json({ error: "too much" }, 413);
    let said;
    try {
      said = JSON.parse(text);
    } catch {
      said = null;
    }
    if (typeof said !== "object" || said === null) return json({ error: "that isn't JSON" }, 400);
    const { status = 200, ...answer } = await ({
      "/api/phone": () => scout.join(country, origin, said),
      "/api/mark": () => scout.mark(said.endpoint, said.marks),
      "/api/sample": () => scout.sample(said.endpoint),
      "/api/leave": () => scout.leave(said.endpoint),
    }[pathname] ?? (() => ({ status: 404, error: "nothing here" })))();
    return json(answer, status);
  },
};
