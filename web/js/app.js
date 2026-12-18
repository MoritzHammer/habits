import { applyTheme } from "./prefs.js";
import { renderToday, flushQueue } from "./today.js";
import { renderHabits } from "./habits.js";
import { renderStats } from "./stats.js";
import { renderSettings } from "./settings.js";
import { initLock } from "./lock.js";

const ROUTES = {
  "/": ["today", renderToday],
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
  main.classList.toggle("wrap--wide", name === "stats");
  await render(main, params);
  if (mine === token) window.scrollTo(0, 0);
}

// Link aus einer öffentlichen Profilseite: /?uebernehmen=<id> (Anmeldung behält die Query, nicht den Hash).
{
  const take = new URLSearchParams(location.search).get("uebernehmen");
  if (take) history.replaceState(null, "", `/#/habits?uebernehmen=${encodeURIComponent(take)}`);
}
window.addEventListener("hashchange", route);
window.addEventListener("online", flushQueue);
applyTheme();
initLock();
route();

if ("serviceWorker" in navigator) {
  navigator.serviceWorker.register("/sw.js").catch(() => {});
}
