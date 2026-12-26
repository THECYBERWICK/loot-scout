// The real server with a clock the tests can turn.
import real from "../src/index.js";
import { Scout as Real } from "../src/scout.js";

export class Scout extends Real {
  clock = 1_798_182_000;
  woke = Infinity;
  now() {
    return this.clock;
  }
  wake(at) {
    this.woke = Math.min(this.woke, at);
  }
  /** Runs one alarm, at the time it was set for, if one is due by then. */
  async step(clock) {
    if (this.woke > clock) {
      this.clock = clock;
      return { ran: false, next: this.woke };
    }
    this.clock = Math.max(this.clock, this.woke);
    this.woke = Infinity;
    await this.alarm();
    return { ran: true, next: this.woke };
  }
  rows(sql) {
    return [...this.ctx.storage.sql.exec(sql)];
  }
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const scout = env.SCOUT.getByName("scout");
    if (url.pathname === "/test/step") return Response.json(await scout.step(Number(url.searchParams.get("at"))));
    if (url.pathname === "/test/rows") return Response.json(await scout.rows(url.searchParams.get("q")));
    return real.fetch(request, env);
  },
};
