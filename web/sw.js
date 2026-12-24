// Version und Dateiliste setzt der Server aus dem Inhalt aller Web-Dateien ein. Hier steht, welche Daten
// offline lesbar sein sollen, und die Push-Behandlung der App.
importScripts('/kit/js/sw-core.js');
kitServiceWorker({
  version: '__KIT_VERSION__',
  shell: '__KIT_SHELL__',
  apiCache: ["/api/today", "/api/today/bundle", "/api/stats", "/api/stats/bundle", "/api/habits", "/api/widget-data", "/api/categories", "/api/goals", "/api/calendar", "/api/settings"],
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
      fetch(`/api/habits/${d.habit_id}/check`, { // kit-ok: Service Worker lädt die api-Hülle nicht
        method: "PUT", headers: { "Content-Type": "application/json" }, credentials: "same-origin",
        body: JSON.stringify({ date: d.date, done: true }),
      }).then((r) => { if (!r.ok) throw new Error("fehlgeschlagen"); })
        .catch(() => self.registration.showNotification("Habits", { body: "Abhaken hat nicht geklappt. Bitte in der App öffnen.", tag: "fehler", icon: "/icons/icon-192.png" })),
    );
    return;
  }
  e.waitUntil(self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((list) => (list.length ? list[0].focus() : self.clients.openWindow(d.url || "/"))));
});
