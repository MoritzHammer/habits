import { applyTheme } from "./prefs.js";
import { renderToday, flushQueue } from "./today.js";
import { renderHabits } from "./habits.js";
import { renderStats } from "./stats.js";
import { renderGroups } from "./groups.js";
import { applyBackground } from "./background.js";
import { mountSidebar } from "./shell.js";
import { renderSettings } from "./settings.js";
import { initLock } from "./lock.js";
import { api } from "./api.js";
import { mountUserPill, initSessionBanner, showAccessProblem } from "./session.js";

const ROUTES = {
  "/": ["today", renderToday],
  "/groups": ["groups", renderGroups],
  "/stats": ["stats", renderStats],
  "/habits": ["habits", renderHabits],
  "/mehr": ["mehr", renderSettings],
};

const main = document.getElementById("main");
let token = 0;

function parseHash() {
  const raw = location.hash.replace(/^#/, "") || "/";
  const [path, query = ""] = raw.split("?");
  return { path: ROUTES[path] ? path : "/", params: new URLSearchParams(query) };
}

async function route() {
  const { path, params } = parseHash();
  const [name, render] = ROUTES[path];
  const mine = ++token;
  document.querySelectorAll(".nav a").forEach((a) => {
    if (a.dataset.tab === name) a.setAttribute("aria-current", "page");
    else a.removeAttribute("aria-current");
  });
  await render(main, params);
  if (mine === token) window.scrollTo(0, 0);
}

// Link aus einer öffentlichen Profilseite: /?uebernehmen=<id> (Anmeldung behält die Query, nicht den Hash).
{
  const take = new URLSearchParams(location.search).get("uebernehmen");
  if (take) history.replaceState(null, "", `/#/habits?uebernehmen=${encodeURIComponent(take)}`);
}
window.addEventListener("hashchange", route);
const offlineBanner = document.getElementById("offline-banner");
const syncOnline = () => { if (offlineBanner) offlineBanner.hidden = navigator.onLine; };
window.addEventListener("online", () => { syncOnline(); flushQueue(); });
window.addEventListener("offline", syncOnline);
syncOnline();
applyTheme();
applyBackground();
initLock();
initSessionBanner();

/** Zuerst prüfen, wer angemeldet ist. Offline geht es mit dem Cache weiter, 401 und 403 bekommen eine eigene Seite. */
async function boot() {
  try {
    const me = await api.get("/api/me");
    mountUserPill(me);
    mountSidebar(me);
  } catch (e) {
    if (e.status === 401 || e.status === 403) {
      showAccessProblem(main, e);
      return;
    }
    mountSidebar(null);
    // Offline oder Serverfehler: App trotzdem öffnen, die Ansichten zeigen ihre Fehler selbst.
  }
  route();
}
boot();

if ("serviceWorker" in navigator) {
  navigator.serviceWorker.register("/sw.js").catch(() => {});
}
