"use strict";
const host = window.chrome.webview;
const $ = (s) => document.querySelector(s);
const send = (cmd, more) => host.postMessage({ cmd, ...more });

let view = null; // what the app last told us
let page = "free";
let checking = false;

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

// ---- words ----

const STORES = {
  epic: { name: "Epic Games", short: "Epic", how: "Press Get on Epic's page, then Place Order. The total should say $0.00." },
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

const clock = (d) => d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
const midnight = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate());
const daysAhead = (d) => Math.round((midnight(d) - midnight(new Date())) / 864e5);
const weekday = (d) => d.toLocaleDateString(undefined, { weekday: "long" });
const date = (d) => d.toLocaleDateString(undefined, { month: "long", day: "numeric" });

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
  const m = Math.floor((ts * 1000 - Date.now()) / 6e4);
  if (m < 60) return `${many(Math.max(m, 1), "minute")} left`;
  if (m < 48 * 60) return `${many(Math.floor(m / 60), "hour")} left`;
  return `${many(Math.floor(m / 1440), "day")} left`;
}
function ago(ts) {
  const m = Math.floor((Date.now() / 1000 - ts) / 60);
  if (m < 1) return "just now";
  if (m < 60) return `${m} min ago`;
  if (m < 24 * 60) return `${many(Math.floor(m / 60), "hour")} ago`;
  return `on ${date(new Date(ts * 1000))}`;
}
const seconds = (ms) => (ms < 1000 ? "less than a second" : many(Math.round(ms / 1000), "second"));
function span(s) {
  if (s < 5400) return many(Math.max(1, Math.round(s / 60)), "minute");
  if (s < 129600) return many(Math.round(s / 3600), "hour");
  return many(Math.round(s / 86400), "day");
}
const money = (n) => `$${n.toFixed(2)}`;

// ---- pieces ----

function tier(g) {
  const w = g.worth || 0;
  return `var(--${w >= 30 ? "legendary" : w >= 20 ? "epic" : w >= 10 ? "rare" : w >= 5 ? "uncommon" : "common"})`;
}

function art(g, fuse) {
  const box = h("div.art");
  if (g.art) {
    const img = h("img", { src: `https://art.lootscout.example/${encodeURIComponent(g.art)}`, alt: "", draggable: "false" });
    img.onerror = () => img.replaceWith(h("div.noart", null, g.title));
    box.append(img);
  } else box.append(h("div.noart", null, g.title));
  if (!fuse) return box;
  const start = g.start || g.first_seen;
  const part = g.end ? Math.min(1, Math.max(0.015, (g.end - Date.now() / 1000) / Math.max(g.end - start, 1))) : 1;
  return h("div", null, box, h("div.fuse", { style: { "--tier": tier(g) } }, h("i", { style: { width: `${part * 100}%` } })));
}

const price = (g) => g.worth_text && h("span.price", { style: { "--tier": tier(g) }, title: "Usual price" }, g.worth_text);

function actions(g, main) {
  if (g.status === "opened") {
    const watched = g.store === "epic" || g.store === "steam";
    return h("div.how", null,
      h("p", null, `${STORES[g.store].how} ${watched ? "This page updates by itself once it's in your library." : "Then come back here."}`),
      h("div.actions", null,
        h("button.go", { onclick: () => send("got", { id: g.id }) }, "I got it"),
        h("button.quiet", { onclick: () => send("claim", { id: g.id }) }, `Open ${shopShort(g)} again`),
        h("button.link", { onclick: () => send("undo", { id: g.id }) }, "Not now")));
  }
  const weekend = g.kind === "weekend";
  return h("div.actions", null,
    h(main ? "button.go" : "button.quiet", { onclick: () => send(weekend ? "visit" : "claim", { id: g.id }) }, weekend ? `See it on ${shopShort(g)}` : `Claim on ${shopShort(g)}`),
    h("button.link", { onclick: () => send("skip", { id: g.id }), "aria-label": `Skip ${g.title}` }, "Skip"));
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
    h("div", null, h("h3", { title: g.title }, g.title), h("p.facts", null, price(g), bits.join(", "))),
    open ? h("div") : actions(g),
    open && actions(g));
}

// ---- pages ----

const shelf = (g) => (g.kind === "dlc" ? 2 : g.store === "small" ? 1 : 0);

function sorted() {
  const s = view.settings;
  const live = view.items.filter((g) => !s.off.includes(g.store) && (!g.end || g.end > Date.now() / 1000));
  const open = (g) => g.status === "new" || g.status === "opened";
  const keep = (g) => g.kind === "game" || (g.kind === "dlc" && s.dlc);
  const worth = (g) => g.worth === null || g.worth === undefined || g.worth >= s.min_worth;
  // Full games on the big stores first, then small stores, then add-ons; dearest first within each.
  const best = (a, b) => shelf(a) - shelf(b) || (b.worth || 0) - (a.worth || 0) || (a.end || 9e12) - (b.end || 9e12);
  const free = live.filter((g) => open(g) && keep(g) && worth(g) && (!g.gamepass || s.gamepass)).sort(best);
  return {
    free,
    weekend: live.filter((g) => open(g) && g.kind === "weekend" && (!g.gamepass || s.gamepass)),
    owned: live.filter((g) => g.status === "owned" && keep(g)),
    skipped: live.filter((g) => g.status === "skipped"),
    addons: s.dlc ? 0 : live.filter((g) => open(g) && g.kind === "dlc").length,
  };
}

function freePage() {
  const { free, weekend, owned, skipped, addons } = sorted();
  const out = [];
  if (!view.welcomed) {
    const [a, b] = view.settings.times.map(([hh, mm]) => clock(new Date(2000, 0, 1, hh, mm)));
    out.push(h("div.welcome", null,
      h("p", null, `Loot Scout looks for free games every day at ${a} and ${b}, and tells you when it finds one. It stays by the clock when you close this window.`),
      h("button.quiet", { onclick: () => send("welcomed") }, "Got it")));
  }
  const first = free[0];
  const side = h("div.side");
  const section = (title, ...rows) => rows.flat().length && side.append(h("section", null, h("h2", null, title), ...rows.flat()));
  ["Also free", "Smaller stores", "Add-ons"].forEach((title, n) => section(title, free.slice(1).filter((g) => shelf(g) === n).map(row)));
  section("Free to play for a few days", weekend.map(row));
  section("Coming up", view.soon.map((g) => h("div.plain", null, h("span", null, `${g.title} on ${STORES[g.store].short}`), h("span", null, when(g.start)))));

  const notes = [];
  if (addons) notes.push(h("p.note", null, `${many(addons, "free add-on")} hidden. `, h("button.link", { onclick: () => send("settings", { set: { dlc: true } }) }, "Show add-ons")));
  if (owned.length) notes.push(h("p.note", null, `Already in your library: ${owned.map((g) => g.title).join(", ")}.`));
  if (skipped.length) notes.push(h("p.note", null, `Skipped: ${skipped.map((g) => g.title).join(", ")}. `, h("button.link", { onclick: () => skipped.forEach((g) => send("undo", { id: g.id })) }, "Bring back")));
  side.append(...notes);

  const down = view.failed.map(([s]) => ({ epic: "Epic", steam: "Steam", xbox: "Xbox", weekend: "Xbox Wire", gog: "GOG", gamerpower: "GamerPower" })[s]);
  const trouble = !view.last_ok && view.last_try
    ? "Check your internet connection, then press Check now."
    : down.length ? `${down.join(" and ")} didn't answer last time, so something may be missing. The next check tries again.` : "";

  if (first) {
    const games = free.filter((g) => g.kind !== "dlc").length;
    const count = [games && many(games, "game"), free.length > games && many(free.length - games, "add-on")].filter(Boolean).join(" and ");
    out.push(h("h1", null, `${count} ${free.length === 1 ? "is" : "are"} free right now`));
    if (trouble) out.push(h("p.sub", null, trouble));
    out.push(h("div.shelf", null, lead(first), side));
  } else {
    const looking = checking && !view.last_ok;
    out.push(h("div.shelf", null,
      h("div.empty", null,
        h("h1", null, looking ? "Looking for free games" : view.last_ok ? "Nothing free right now" : "Couldn't reach the stores"),
        h("p.sub", null, looking ? "Asking Epic, Steam, Xbox and GOG. This takes a few seconds." : trouble || `The next check is at ${when(view.next_check)}. You'll get a notification when something turns up.`)),
      side));
  }
  if (view.items.some((g) => g.source === "gamerpower") || first) {
    out.push(h("p.credit", null, "Some listings come from ", h("button.link", { onclick: () => send("link", { to: "gamerpower" }) }, "GamerPower.com"), "."));
  }
  return out;
}

function claimedPage() {
  const now = Date.now() / 1000;
  const mine = view.items.filter((g) => g.status === "claimed").sort((a, b) => b.changed - a.changed);
  const unsure = view.items.filter((g) => g.status === "opened" && g.end && g.end <= now);
  const total = mine.reduce((n, g) => n + (g.worth || 0), 0);
  const tile = (g, kids) => h("article", null, art(g), h("h3", null, g.title), kids);
  const out = [];
  if (unsure.length) {
    out.push(h("h2", null, "Did you get these?"), h("div.wall", { style: { "margin-bottom": "36px" } }, unsure.map((g) => tile(g,
      h("div.actions", null, h("button.go", { onclick: () => send("got", { id: g.id }) }, "I got it"), h("button.link", { onclick: () => send("forget", { id: g.id }) }, "No"))))));
  }
  if (!mine.length) {
    out.push(h("div.empty", null, h("h1", null, "Nothing claimed yet"), h("p.sub", null, "Games you claim show up here, with what they would have cost.")));
    return out;
  }
  out.push(h("h1", null, `${many(mine.length, "game")} claimed${total ? `, worth ${money(total)}` : ""}`));
  out.push(h("div.wall", null, mine.map((g) => tile(g, [
    h("p.facts", null, price(g), `${shopShort(g)}, ${date(new Date(g.changed * 1000))}`),
    h("div.actions", null, h("button.link", { onclick: () => send(g.end && g.end > now ? "undo" : "forget", { id: g.id }) }, "I didn't get this one")),
  ]))));
  return out;
}

function settingsPage() {
  const s = view.settings;
  const set = (patch) => send("settings", { set: patch });
  const line = (name, control, about) => h("div.set", null, h("span", null, name), control, about && h("small", null, about));
  const flip = (name, on, change, about) => line(name, h("button.switch", { role: "switch", "aria-checked": String(on), "aria-label": name, onclick: () => change(!on) }), about);
  const store = (id, name, about) => flip(name, !s.off.includes(id), (on) => set({ off: on ? s.off.filter((x) => x !== id) : [...s.off, id] }), about);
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

  return [h("div.settings", null,
    h("section", null, h("h2", null, "Stores"),
      store("epic", "Epic Games"),
      store("steam", "Steam"),
      store("xbox", "Xbox and Microsoft Store"),
      store("gog", "GOG"),
      store("ubisoft", "Ubisoft, EA and Battle.net"),
      store("playstation", "PlayStation"),
      store("small", "Smaller stores", "itch.io, IndieGala and others. Mostly tiny games.")),
    h("section", null, h("h2", null, "Checks"),
      line("Check every day at", h("div.pair", null, time(0), time(1)), "A check takes a few seconds and waits until you leave a full-screen game."),
      flip("Start with Windows", s.autostart, (on) => set({ autostart: on }))),
    h("section", null, h("h2", null, "What to look for"),
      line("Games that usually cost", least),
      flip("Free add-ons", s.dlc, (on) => set({ dlc: on }), "Extra content that only works if you have the game."),
      flip("I have Game Pass", s.gamepass, (on) => set({ gamepass: on }), "Includes offers that need a membership.")),
    h("section", null, h("h2", null, "Notifications"),
      flip("Remind me before a game I haven't claimed runs out", s.last_chance, (on) => set({ last_chance: on })),
      flip("Xbox free weekends", s.weekends, (on) => set({ weekends: on }), "Games you can play for a few days but not keep. They are listed either way."),
      line("See what a notification looks like", h("button.quiet", { onclick: () => send("sample") }, "Show one"), "If nothing appears, Windows has notifications or Loot Scout switched off, or Do Not Disturb is on.")),
    h("section", null, h("h2", null, "Claiming"),
      flip("Open games in the store's own app", s.use_apps, (on) => set({ use_apps: on }), "Off opens your browser instead."),
      h("p.note", null, "Steam and Epic ban apps that press their buttons for you, and can close accounts over it. So Loot Scout takes you to the right page and the last click is yours.")),
    h("section", null, h("h2", null, "This PC"),
      line("While it waits", h("span.fact", null, view.agent ? `${(view.agent.memory / 1048576).toFixed(1)} MB of memory` : "Not running"),
        view.agent && `It has used ${seconds(view.agent.cpu_ms)} of processor time in the ${span(view.agent.up_s)} since it started.`),
      line("Stop until I open it again", h("button.quiet", { onclick: () => send("quit") }, "Stop now"), "Closes the icon by the clock. No more checks until you start Loot Scout again."),
      line("Remove from this PC", h("button.quiet", { onclick: (e) => {
        if (e.target.dataset.sure) return send("remove");
        e.target.dataset.sure = "1";
        e.target.textContent = "Press again to remove";
      } }, "Remove"), "Takes Loot Scout out of Start and startup. You can then delete its folder.")),
    h("p.note", null, `Loot Scout ${view.version}. Some listings come from `, h("button.link", { onclick: () => send("link", { to: "gamerpower" }) }, "GamerPower.com"), "."))];
}

// ---- drawing ----

function bar() {
  const n = sorted().free.length;
  for (const b of document.querySelectorAll("nav button")) {
    b.toggleAttribute("aria-current", b.dataset.page === page);
    if (b.dataset.page !== "free") continue;
    b.replaceChildren("Free now", ...(n ? [h("span.count", null, String(n))] : []));
    b.setAttribute("aria-label", n ? `Free now, ${many(n, "game")}` : "Free now");
  }
  $("#status").textContent = checking ? "" : view.last_ok ? `Checked ${ago(view.last_ok)}` : "";
  $("#check").disabled = checking;
  $("#check").textContent = checking ? "Checking…" : "Check now";
}

function draw() {
  if (!view) return;
  bar();
  const main = $("#main");
  const at = main.scrollTop;
  // Keep the keyboard where it was when a click redraws the page.
  const spot = [...main.querySelectorAll("button, input, select")].indexOf(document.activeElement);
  main.replaceChildren(...{ free: freePage, claimed: claimedPage, settings: settingsPage }[page]());
  main.scrollTop = at;
  if (spot >= 0) main.querySelectorAll("button, input, select")[spot]?.focus({ preventScroll: true });
}

function go(p) {
  page = p;
  $("#main").scrollTop = 0;
  draw();
  if (p === "settings") send("ready");
}

document.querySelectorAll("nav button").forEach((b) => b.addEventListener("click", () => go(b.dataset.page)));
$("#check").addEventListener("click", () => send("check"));
host.addEventListener("message", (e) => {
  view = e.data;
  checking = view.checking;
  draw();
});
// The words "9 hours left" go stale if the window stays open.
setInterval(() => document.visibilityState === "visible" && page !== "settings" && draw(), 60000);
let width = innerWidth;
addEventListener("resize", () => { if (innerWidth !== width) { width = innerWidth; document.querySelectorAll(".lead h2").forEach(fit); } });
send("ready");
