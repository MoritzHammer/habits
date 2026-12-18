const get = (k, d) => { try { return localStorage.getItem("habits." + k) ?? d; } catch { return d; } };
const set = (k, v) => { try { localStorage.setItem("habits." + k, v); } catch { /* ignorieren */ } };

export const prefs = {
  get theme() { return get("theme", "auto"); },
  set theme(v) { set("theme", v); applyTheme(); },
  get haptics() { return get("haptics", "on") === "on"; },
  set haptics(v) { set("haptics", v ? "on" : "off"); },
  get width() { return get("width", "full"); },
  set width(v) {
    set("width", v);
    if (v === "full") delete document.documentElement.dataset.width;
    else document.documentElement.dataset.width = v;
  },
  get sidebar() { return get("sidebar", "on") === "on"; },
  set sidebar(v) {
    set("sidebar", v ? "on" : "off");
    if (v) delete document.documentElement.dataset.sidebar;
    else document.documentElement.dataset.sidebar = "off";
  },
  // Habits-Ansicht: was oben angepinnt ist. Ziele und Kategorien standardmäßig an, Tagestypen aus.
  get pinGoals() { return get("pinGoals", "on") === "on"; },
  set pinGoals(v) { set("pinGoals", v ? "on" : "off"); },
  get pinCats() { return get("pinCats", "on") === "on"; },
  set pinCats(v) { set("pinCats", v ? "on" : "off"); },
  get pinTypes() { return get("pinTypes", "off") === "on"; },
  set pinTypes(v) { set("pinTypes", v ? "on" : "off"); },
  get motion() { return get("motion", "on") === "on"; },
  set motion(v) {
    set("motion", v ? "on" : "off");
    if (v) delete document.documentElement.dataset.motion;
    else document.documentElement.dataset.motion = "off";
  },
};

export function reducedMotion() {
  return !prefs.motion || window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function applyTheme() {
  const t = prefs.theme;
  const dark = t === "night" || (t === "auto" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "night" : "day";
  const fav = document.getElementById("favicon-svg");
  if (fav) fav.setAttribute("href", `/icons/favicon-${dark ? "dark" : "light"}.svg?v=8`);
}

window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", applyTheme);
