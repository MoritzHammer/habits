import { applyTheme } from "./prefs.js";
import { renderToday, flushQueue } from "./today.js";
import { renderHabits } from "./habits.js";
import { renderStats } from "./stats.js";
import { renderMotivation } from "./motivation.js";
import { renderTimer } from "./timer.js";
import { renderGroups } from "./groups.js";
import { renderCrew } from "./crew.js";
import { applyBackground } from "./background.js";
import { mountSidebar } from "./shell.js";
import { initMoreMenu } from "./more-menu.js";
import { renderSearchPage, initSearchKeys } from "./search.js";
import { initShortcuts } from "./shortcuts.js";
import { toast } from "./ui.js";
import { renderSettings } from "./settings.js";
import { renderDataCare } from "./datacare.js";
import { initLock } from "./lock.js";
import { api } from "./api.js";
import { todayStr } from "./util.js";
import { mountUserPill, mountDemoBanner, initSessionBanner, showAccessProblem } from "./session.js";

const ROUTES = {
  "/": ["today", renderToday],
  "/groups": ["groups", renderGroups],
  "/crew": ["crew", renderCrew],
  "/stats": ["stats", renderStats],
  "/habits": ["habits", renderHabits],
  "/mehr": ["mehr", renderSettings],
  "/daten": ["daten", renderDataCare],
  "/motivation": ["motivation", renderMotivation],
  "/timer": ["timer", renderTimer],
  "/suche": ["suche", renderSearchPage],
};

const main = document.getElementById("main");

// Daten des Ziel-Tabs schon beim Berühren oder Darüberfahren laden, damit der Wechsel nicht warten muss.
const WARM = {
  today: () => [`/api/today/bundle?date=${todayStr()}`],
  motivation: () => ["/api/motivation"],
  habits: () => ["/api/habits", "/api/categories", "/api/goals", "/api/period-goals"],
  groups: () => ["/api/habits"],
};
function warmTab(e) {
  const a = e.target instanceof Element ? e.target.closest(".nav a[data-tab]") : null;
  const fn = a && WARM[a.dataset.tab];
  if (fn) api.prefetch(fn());
}
document.addEventListener("pointerdown", warmTab, { passive: true });
document.addEventListener("pointerover", (e) => { if (e.pointerType === "mouse") warmTab(e); }, { passive: true });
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
  const moreNames = ["groups", "crew", "timer", "mehr", "suche", "daten"];
  document.querySelectorAll(".nav a, .nav button").forEach((a) => {
    const on = a.dataset.tab === name || (a.dataset.tab === "mehr" && moreNames.includes(name) && window.matchMedia("(max-width: 960px)").matches);
    if (on) a.setAttribute("aria-current", "page");
    else a.removeAttribute("aria-current");
  });
  const timer = setTimeout(() => {
    if (mine === token) {
      const p = document.createElement("p");
      p.className = "hint";
      p.setAttribute("role", "status");
      p.setAttribute("aria-live", "polite");
      p.textContent = "Lade …";
      main.replaceChildren(p);
    }
  }, 120);
  try {
    await render(main, params);
  } finally {
    clearTimeout(timer);
  }
  if (mine === token) window.scrollTo(0, 0);
  if (mine === token && path === "/") showResumeHint();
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
initSearchKeys();
initShortcuts();
initSessionBanner();
initMoreMenu();

// Einrichtung und Tour (dynamisch geladen, nur wenn nötig).
const guide = { me: null };
function startTourFromApp() {
  import("./tour.js").then((m) => m.startTour({ state: guide })).catch(() => toast("Die Tour konnte nicht geladen werden.", { kind: "error" }));
}
document.addEventListener("click", (e) => {
  const t = e.target instanceof Element ? e.target.closest("[data-onb-start],[data-tour-start]") : null;
  if (!t || !guide.me) return;
  e.preventDefault();
  if (t.hasAttribute("data-onb-start")) {
    import("./onboarding.js").then((m) => m.openOnboarding({ me: guide.me, manual: true, startTour: startTourFromApp })).catch(() => toast("Die Einrichtung konnte nicht geladen werden.", { kind: "error" }));
  } else startTourFromApp();
});
function showResumeHint() {
  if (guide.me?.onboarding_done !== false || parseHash().path !== "/") return;
  import("./onboarding.js").then((m) => m.mountResumeHint(main, { me: guide.me, startTour: startTourFromApp })).catch(() => {});
}

/** Zuerst prüfen, wer angemeldet ist. Offline geht es mit dem Cache weiter, 401 und 403 bekommen eine eigene Seite. */
async function boot() {
  try {
    const me = await api.get("/api/me");
    mountUserPill(me);
    mountDemoBanner(me);
    mountSidebar(me);
    guide.me = me;
    const tz = Intl.DateTimeFormat().resolvedOptions().timeZone || null;
    const off = -new Date().getTimezoneOffset();
    if (me.tz_offset_min !== off || (tz && me.timezone !== tz)) {
      api.put("/api/me/timezone", { timezone: tz, offset_min: off }).catch(() => {});
    }
  } catch (e) {
    if (e.status === 401 || e.status === 403) {
      showAccessProblem(main, e);
      return;
    }
    mountSidebar(null);
    // Offline oder Serverfehler: App trotzdem öffnen, die Ansichten zeigen ihre Fehler selbst.
  }
  await route();
  if (guide.me?.onboarding_done === false) {
    import("./onboarding.js").then((m) => m.startOnboardingIfDue({ me: guide.me, startTour: startTourFromApp })).catch(() => {});
  }
}
boot();

if ("serviceWorker" in navigator) {
  navigator.serviceWorker.register("/sw.js").catch(() => {});
}
