// Shows notifications while the app is closed, and lets it open without a signal.
const VERSION = "c203cc1dba58";
const FILES = ["/", "/app.css", "/app.js", "/archivo.woff2", "/manifest.webmanifest", "/icons/192.png", "/icons/apple.png", "/icons/badge.png"];

addEventListener("install", (e) => e.waitUntil((async () => {
  await (await caches.open(VERSION)).addAll(FILES.map((f) => new Request(f, { cache: "reload" })));
  await skipWaiting();
})()));

addEventListener("activate", (e) => e.waitUntil((async () => {
  for (const name of await caches.keys()) if (name !== VERSION && name !== "answers") await caches.delete(name);
  await clients.claim();
})()));

addEventListener("fetch", (e) => {
  const url = new URL(e.request.url);
  if (e.request.method !== "GET" || url.origin !== location.origin || url.pathname.startsWith("/api/")) return;
  e.respondWith(caches.match(e.request, { cacheName: VERSION, ignoreSearch: true }).then((kept) => kept ?? fetch(e.request)));
});

addEventListener("push", (e) => {
  // Every message has to show something, so there is a fallback for one that can't be read.
  let n = { title: "Loot Scout", body: "Open the app to see what's free.", navigate: "/" };
  try {
    n = e.data.json().notification;
  } catch {}
  const { title, navigate, data, ...rest } = n;
  e.waitUntil(registration.showNotification(title, { ...rest, data: { ...data, navigate }, icon: "/icons/192.png", badge: "/icons/badge.png" }));
});

const MEANS = { claim: "opened", got: "claimed", skip: "skipped" };

addEventListener("notificationclick", (e) => {
  const { keys = [], url, navigate = "/" } = e.notification.data ?? {};
  e.notification.close();
  const jobs = [];
  if (e.action === "claim" && url) jobs.push(clients.openWindow(url));
  else if (!MEANS[e.action]) jobs.push(open(navigate));
  if (MEANS[e.action]) jobs.push(answer(keys, MEANS[e.action]));
  e.waitUntil(Promise.all(jobs));
});

/** Brings the app up at the game the notification was about. */
async function open(address) {
  const [app] = await clients.matchAll({ type: "window" });
  if (!app) return clients.openWindow(address);
  app.postMessage({ show: new URL(address, location.origin).searchParams.get("game") });
  return app.focus();
}

/** Leaves the answer where the app will find it, and tells the server so it stops asking. */
async function answer(keys, status) {
  const box = await caches.open("answers");
  for (const k of keys) await box.put(`/answer?${encodeURIComponent(k)}`, new Response(status));
  for (const app of await clients.matchAll({ type: "window" })) app.postMessage({ answers: true });
  const sub = await registration.pushManager.getSubscription();
  if (sub) await fetch("/api/mark", { method: "POST", body: JSON.stringify({ endpoint: sub.endpoint, marks: Object.fromEntries(keys.map((k) => [k, status])) }) }).catch(() => {});
}
