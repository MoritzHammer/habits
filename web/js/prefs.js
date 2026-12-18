const get = (k, d) => { try { return localStorage.getItem("habits." + k) ?? d; } catch { return d; } };
const set = (k, v) => { try { localStorage.setItem("habits." + k, v); } catch { /* ignorieren */ } };

export const prefs = {
  get theme() { return get("theme", "auto"); },
  set theme(v) { set("theme", v); applyTheme(); },
  get haptics() { return get("haptics", "on") === "on"; },
  set haptics(v) { set("haptics", v ? "on" : "off"); },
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
  if (fav) fav.setAttribute("href", `/icons/favicon-${dark ? "dark" : "light"}.svg?v=7`);
}

window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", applyTheme);
