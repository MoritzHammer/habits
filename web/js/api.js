import { toast } from "./ui.js";

/**
 * @typedef {{ id: number, title: string, icon: string, color: string, category_id: number|null, goal_id: number|null, freq: string, per_week: number, weekdays: number, interval_days: number, end_date: string|null, steps: string[], archived: boolean, kind: string, target: number, unit: string, mode: string, priority: string }} Habit
 * @typedef {{ habit: Habit, done: boolean, open: boolean, complete: boolean, skipped: boolean, paused: boolean, streak: number, best: number, value: number|null, note: string, effort: number|null, steps_done: boolean[], week: Array<{ d: string, s: string }> }} TodayItem
 * @typedef {{ date: string, is_today: boolean, items: TodayItem[], summary: { total: number, complete: number, open: number } }} Today
 */

/** Leert den Daten-Cache des Service Workers (Tagesdaten, Einstellungen), z. B. beim Abmelden. */
export async function clearDataCache() {
  try {
    if (!("caches" in window)) return;
    const keys = await caches.keys();
    await Promise.all(keys.filter((k) => k.startsWith("habits-data-")).map((k) => caches.delete(k)));
  } catch { /* Cache nicht verfügbar */ }
}

import { api as kit, ApiError } from "/kit/js/api.js";

export { ApiError };

// Abgelaufene Authelia-Sitzung: Weiterleitung auf die Anmeldung erzwingen.
addEventListener("kit:unauthorized", async () => {
  // Sitzung ist weg: zwischengespeicherte Daten nicht länger lesbar lassen.
  await clearDataCache();
  if (!sessionStorage.getItem("habits.reauth")) {
    sessionStorage.setItem("habits.reauth", "1");
    location.reload();
  } else {
    window.dispatchEvent(new Event("habits:unauthorized"));
  }
});

/** Nach jeder erfolgreichen Antwort gilt die Sitzung wieder. */
async function live(p) {
  const res = await p;
  sessionStorage.removeItem("habits.reauth");
  return res;
}

export const api = {
  prefetch: kit.prefetch,
  get: (u) => live(kit.get(u)),
  post: (u, b = {}) => live(kit.post(u, b)),
  put: (u, b = {}) => live(kit.put(u, b)),
  del: (u, body) => live(kit.del(u, { body })),
};

/** Führt eine Aktion aus und zeigt Fehler als Toast. */
export async function guard(fn) {
  try {
    return await fn();
  } catch (e) {
    toast(e.message || "Das hat nicht geklappt.", { kind: "error" });
    return undefined;
  }
}
