// Service Worker: Shell offline, Daten zuerst vom Netz. Bei Änderungen unter web/ die Version erhöhen.
const VERSION = "v67";
const SHELL = `habits-shell-${VERSION}`;
const DATA = `habits-data-${VERSION}`;
const PRECACHE = [
  "/", "/kit/css/tokens.css", "/css/app-tokens.css", "/css/app.css", "/css/components.css", "/css/views.css", "/manifest.webmanifest", "/icons/icon.svg", "/icons/icon-dark.svg", "/icons/icon-light.svg", "/icons/favicon.svg", "/icons/favicon-dark.svg", "/icons/favicon-light.svg", "/icons/apple-touch-icon.png", "/icons/icon-192.png",
  "/js/ui-boot.js", "/kit/js/api.js", "/kit/js/dom.js", "/kit/js/ui.js", "/js/app.js", "/js/util.js", "/js/api.js", "/js/prefs.js", "/js/haptics.js", "/js/fx.js", "/js/ui.js",
  "/js/longpress.js", "/js/today.js", "/js/today-notices.js", "/js/entry-sheets.js", "/js/members-sheet.js", "/js/offline-queue.js", "/js/habits.js", "/js/habit-editor.js", "/js/backfill.js", "/js/stats.js", "/js/timer.js", "/js/healthmap.js", "/js/importers.js", "/js/calendar.js", "/js/lock.js", "/js/mood.js", "/js/motivation.js", "/js/motivation-fields.js", "/js/review.js", "/js/settings.js", "/js/datacare.js", "/js/settings-ui.js", "/js/settings-notify.js", "/js/settings-access.js", "/js/settings-subs.js", "/js/daytypes.js", "/js/search.js", "/js/library-link.js", "/js/shortcuts.js", "/js/session.js", "/js/shell.js", "/js/more-menu.js", "/js/groups.js", "/js/cheer.js", "/js/goals.js", "/js/onboarding.js", "/js/tour.js", "/js/background.js", "/js/bg-patterns.js", "/js/public.js", "/widget/render.js",
  "/kit/fonts/big-shoulders-display-latin.woff2", "/kit/fonts/instrument-sans-latin.woff2", "/kit/fonts/instrument-serif-latin.woff2",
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

const READABLE_API = ["/api/today", "/api/today/bundle", "/api/stats", "/api/stats/bundle", "/api/habits", "/api/widget-data", "/api/categories", "/api/goals", "/api/calendar", "/api/settings"];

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
  if (new URL(req.url).pathname.startsWith("/u/") || new URL(req.url).pathname === "/start") return; // öffentliche Seiten: immer vom Server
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

// Web-Push: Erinnerung mit Knopf "Erledigt" direkt in der Benachrichtigung.
self.addEventListener("push", (e) => {
  let d = {};
  try { d = e.data.json(); } catch { /* ohne Inhalt */ }
  e.waitUntil(self.registration.showNotification(d.title || "Habits", {
    body: d.body || "",
    tag: d.tag,
    icon: "/icons/icon-192.png",
    badge: "/icons/icon-192.png",
    data: { habit_id: d.habit_id, date: d.date, url: d.url || "/" },
    actions: d.actions && d.actions.includes("done") ? [{ action: "done", title: "Erledigt" }] : [],
  }));
});

self.addEventListener("notificationclick", (e) => {
  const d = e.notification.data || {};
  e.notification.close();
  if (e.action === "done" && d.habit_id) {
    e.waitUntil(
      fetch(`/api/habits/${d.habit_id}/check`, {
        method: "PUT", headers: { "Content-Type": "application/json" }, credentials: "same-origin",
        body: JSON.stringify({ date: d.date, done: true }),
      }).then((r) => { if (!r.ok) throw new Error("fehlgeschlagen"); })
        .catch(() => self.registration.showNotification("Habits", { body: "Abhaken hat nicht geklappt. Bitte in der App öffnen.", tag: "fehler", icon: "/icons/icon-192.png" })),
    );
    return;
  }
  e.waitUntil(self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((list) => (list.length ? list[0].focus() : self.clients.openWindow(d.url || "/"))));
});
