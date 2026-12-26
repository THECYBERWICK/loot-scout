// Asks the stores what is free, for one country. Reading the answers is up to the rules.
import { ask } from "./rules.js";

const AGENT = "LootScout/1.0 (checks for free games twice a day)";

const lists = (cc) => ({
  epic: `https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=en-US&country=${cc}&allowCountries=${cc}`,
  steam: `https://store.steampowered.com/search/results/?query&start=0&count=50&maxprice=free&specials=1&infinite=1&cc=${cc}&l=english`,
  xbox: "https://www.xbox.com/en-US/games/browse/DynamicChannel.GameDeals?orderby=DiscountPercentage+desc",
  weekend: "https://news.xbox.com/en-us/tag/free-play-days/feed/",
  gog: `https://catalog.gog.com/v1/catalog?limit=48&price=between:0,0&discounted=eq:true&productType=in:game,pack&countryCode=${cc}&locale=en-US&currencyCode=USD`,
  gamerpower: "https://www.gamerpower.com/api/giveaways?type=game",
});

/** Counts the requests one run makes. Cloudflare's free plan allows 50, and every redirect is one. */
export class Purse {
  left = 48;

  async send(url, init) {
    if (this.left <= 0) throw new Error("no requests left in this run");
    this.left--;
    return fetch(url, { redirect: "manual", signal: AbortSignal.timeout(15_000), ...init });
  }

  /** Follows redirects by hand, so each one is counted. */
  async text(url, cookie) {
    for (let hops = 0; hops < 4; hops++) {
      const r = await this.send(url, { headers: { "user-agent": AGENT, ...(cookie && { cookie }) } });
      const next = r.status >= 300 && r.status < 400 && r.headers.get("location");
      if (r.ok) return r.text();
      await r.body?.cancel();
      if (!next) throw new Error(`it answered ${r.status}`);
      url = new URL(next, url).href;
    }
    throw new Error("it kept sending us elsewhere");
  }
}

/** Where a GamerPower link ends up. Null if it goes nowhere or GamerPower won't say. */
async function follow(url, purse) {
  for (let hops = 0; hops < 3; hops++) {
    const r = await purse.send(url, { headers: { "user-agent": AGENT } });
    await r.body?.cancel();
    const next = r.headers.get("location");
    if (!next) return null;
    url = new URL(next, url).href;
    if (!/(^|\.)gamerpower\.com$/.test(new URL(url).hostname)) return url;
  }
  return null;
}

/**
 * One look at every store. What doesn't fit in this run's requests is left out, and the
 * rules then say it is still pending.
 */
export async function look(cc, now, known, leads, purse) {
  const pages = {};
  await Promise.all(Object.entries(lists(cc)).map(async ([store, url]) => {
    pages[store] = await purse.text(url).catch((e) => (console.warn(`${store}: ${e.message}`), null));
  }));
  const more = ask({ do: "need", now, steam: pages.steam, gamerpower: pages.gamerpower, known });

  // Steam's search says what is free; two more pages say what it is and until when.
  const steam = {};
  const seen = new Set(known.map((g) => g.id));
  for (const app of more.steam.sort((a, b) => seen.has(`steam:${a}`) - seen.has(`steam:${b}`))) {
    if (purse.left < 5) break;
    steam[app] = await Promise.all([
      purse.text(`https://store.steampowered.com/api/appdetails?appids=${app}&cc=${cc}&l=english`).catch(() => null),
      purse.text(`https://store.steampowered.com/app/${app}/?cc=${cc}&l=english`, more.steam_cookie).catch(() => ""),
    ]);
  }

  // GamerPower links to itself; find the store page behind each link. One that can't be
  // followed still works for people, so it is left as it is and tried again next time.
  const found = {};
  const links = more.links.filter(([id]) => !(id in leads));
  while (links.length && purse.left >= 5) {
    await Promise.all(links.splice(0, 5).map(async ([id, url]) => {
      const page = await follow(url, purse).catch(() => null);
      if (page) found[id] = page;
    }));
  }
  return { pages, steam, leads: found };
}
