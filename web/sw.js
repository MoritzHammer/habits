// Service Worker: Shell offline, Daten zuerst vom Netz. Bei Änderungen unter web/ die Version erhöhen.
const VERSION = "v5";
const SHELL = `habits-shell-${VERSION}`;
const DATA = `habits-data-${VERSION}`;
const PRECACHE = [
  "/", "/css/style.css", "/manifest.webmanifest", "/icons/icon.svg", "/icons/icon-192.png",
  "/js/ui-boot.js", "/js/app.js", "/js/util.js", "/js/api.js", "/js/prefs.js", "/js/haptics.js", "/js/fx.js", "/js/ui.js",
  "/js/longpress.js", "/js/today.js", "/js/habits.js", "/js/habit-editor.js", "/js/stats.js", "/js/calendar.js", "/js/lock.js", "/js/settings.js", "/widget/render.js",
  "/fonts/big-shoulders-display-latin.woff2", "/fonts/instrument-sans-latin.woff2",
];

self.addEventListener("install", (e) => {
  e.waitUntil(caches.open(SHELL).then((c) => c.addAll(PRECACHE)).then(() => self.skipWaiting()));
});

self.addEventListener("activate", (e) => {
  e.waitUntil(
    caches.keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== SHELL && k !== DATA).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

const READABLE_API = ["/api/today", "/api/habits", "/api/stats", "/api/widget-data", "/api/categories", "/api/goals", "/api/calendar", "/api/settings"];

self.addEventListener("fetch", (e) => {
  const req = e.request;
  const url = new URL(req.url);
  if (req.method !== "GET" || url.origin !== location.origin) return;
  if (url.pathname.startsWith("/api/") || url.pathname.startsWith("/widget/")) {
    if (!READABLE_API.includes(url.pathname)) return;
    e.respondWith(
      fetch(req)
        .then((res) => {
          if (res.ok) { const copy = res.clone(); caches.open(DATA).then((c) => c.put(req, copy)); }
          return res;
        })
        .catch(() => caches.match(req).then((hit) => hit || new Response(JSON.stringify({ error: "Offline." }), { status: 503, headers: { "Content-Type": "application/json" } }))),
    );
    return;
  }
  if (req.mode === "navigate") {
    e.respondWith(fetch(req).catch(() => caches.match("/")));
    return;
  }
  // Statische Dateien: Cache zuerst, im Hintergrund aktualisieren.
  e.respondWith(
    caches.match(req).then((hit) => {
      const net = fetch(req).then((res) => {
        if (res.ok) { const copy = res.clone(); caches.open(SHELL).then((c) => c.put(req, copy)); }
        return res;
      }).catch(() => hit);
      return hit || net;
    }),
  );
});
