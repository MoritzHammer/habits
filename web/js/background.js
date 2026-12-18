// Hintergrund und Menüleiste (Seitenleiste): Auswahl aus der Bibliothek, nur auf diesem Gerät gespeichert.
// ui-boot.js setzt die Werte vor dem ersten Paint, hier werden sie angewendet und eingestellt.
import { h } from "./util.js";
import { SVG_STYLES, updateBgPattern, previewUrl, wireBgPattern } from "./bg-patterns.js";

const KEY = "habits.bg";
export const BG_GROUPS = [
  ["Verläufe", [["schlicht", "Schlicht"], ["sanft", "Sanft"], ["warm", "Warm"], ["kuehl", "Kühl"], ["bauhaus", "Bauhaus"], ["aurora", "Aurora"], ["sonnenuntergang", "Sonnenuntergang"]]],
  ["Muster", [["raster", "Raster"], ["punkte", "Punkte"], ["wellen", "Wellen"], ["konfetti", "Konfetti"], ["papier", "Papier"], ["terrazzo", "Terrazzo"], ["memphis", "Memphis"], ["blasen", "Blasen"], ["buchstaben", "Buchstaben"]]],
  ["Szenen", [["buecherregal", "Bücherregal"], ["weltraum", "Weltraum"], ["dschungel", "Dschungel"], ["lesezeichen", "Lesezeichen"], ["papierflieger", "Papierflieger"], ["regen", "Regen"], ["berge", "Berge"], ["katzen", "Katzen"]]],
];
const BG_STYLES = BG_GROUPS.flatMap(([, items]) => items);
const FIRST = ["sanft", "schlicht", "bauhaus", "warm", "raster", "buecherregal"];
const DEFAULTS = { bg: "sanft", int: 40, scale: 100, seed: 1 };

const clamp = (v, min, max, d) => { const n = Number(v); return Number.isFinite(n) ? Math.round(Math.min(max, Math.max(min, n))) : d; };

export function readBg() {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) || "{}");
    return { ...DEFAULTS, ...(raw && typeof raw === "object" ? raw : {}) };
  } catch { return { ...DEFAULTS }; }
}

function writeBg(patch) {
  const next = { ...readBg(), ...patch };
  const out = {};
  for (const k of Object.keys(DEFAULTS)) if (next[k] !== DEFAULTS[k]) out[k] = next[k];
  try { localStorage.setItem(KEY, JSON.stringify(out)); } catch { /* ignorieren */ }
}

export function applyBackground(p = readBg()) {
  const root = document.documentElement;
  const bg = BG_STYLES.some(([v]) => v === p.bg) ? p.bg : DEFAULTS.bg;
  const intensity = clamp(p.int, 0, 100, 40);
  root.dataset.bg = bg;
  root.dataset.bgKind = SVG_STYLES[bg] ? "svg" : "";
  root.style.setProperty("--bg-int", String(intensity));
  wireBgPattern(() => applyBackground(readBg()));
  updateBgPattern({ style: bg, intensity, scale: clamp(p.scale, 50, 300, 100), seed: clamp(p.seed, 1, 99999, 1) });
}

export function sidebarSide() { try { return localStorage.getItem("habits.sidebarSide") === "right" ? "right" : "left"; } catch { return "left"; } }
export function setSidebarSide(v) {
  try { localStorage.setItem("habits.sidebarSide", v); } catch { /* ignorieren */ }
  document.documentElement.dataset.sidebarSide = v;
}

function tile(val, label, current) {
  const t = h("span", { class: "bg-tile", dataset: { bgPreview: val }, "aria-hidden": "true" });
  if (SVG_STYLES[val]) t.style.backgroundImage = previewUrl(val);
  return h("button", { type: "button", class: "bg-choice", dataset: { bgChoice: val }, "aria-pressed": String(val === current), title: `Hintergrund: ${label}` }, t, h("span", { class: "bg-choice-lbl" }, label));
}

/** Auswahl als Vorschau-Kacheln mit Stärke und (bei Mustern) Größe. */
export function backgroundPanel() {
  const p = readBg();
  const current = BG_STYLES.some(([v]) => v === p.bg) ? p.bg : DEFAULTS.bg;
  let showAll = !FIRST.includes(current);
  const choices = h("div", { class: "settings-bg-group", role: "group", "aria-label": "Hintergrund" });
  const toggleAll = h("button", { type: "button", class: "btn btn--outline btn--sm settings-bg-all" });
  const scaleBox = h("div", { class: "field settings-bg-scale", hidden: !SVG_STYLES[current] });
  const paint = () => {
    const sel = readBg().bg;
    const row = (items) => h("div", { class: "bg-choices-row" }, items.map(([v, l]) => tile(v, l, sel)));
    choices.replaceChildren(...(showAll
      ? BG_GROUPS.flatMap(([label, items]) => [h("h3", { class: "meta-label bg-group-label" }, label), row(items)])
      : [row(FIRST.map((v) => BG_STYLES.find(([k]) => k === v)))]));
    toggleAll.textContent = showAll ? "Weniger anzeigen" : `Alle anzeigen (${BG_STYLES.length})`;
    toggleAll.setAttribute("aria-expanded", String(showAll));
    scaleBox.hidden = !SVG_STYLES[sel];
  };
  toggleAll.addEventListener("click", () => { showAll = !showAll; paint(); });
  choices.addEventListener("click", (e) => {
    const b = e.target instanceof Element ? e.target.closest("[data-bg-choice]") : null;
    if (!b) return;
    writeBg({ bg: b.dataset.bgChoice });
    applyBackground();
    paint();
  });
  const slider = (id, label, min, max, step, value, fmt, key) => {
    const out = h("output", { for: id }, fmt(value));
    const input = h("input", { type: "range", id, min, max, step, value, "aria-describedby": `${id}-out` });
    out.id = `${id}-out`;
    input.addEventListener("input", () => {
      const v = clamp(input.value, min, max, value);
      out.textContent = fmt(v);
      applyBackground({ ...readBg(), [key]: v });
    });
    input.addEventListener("change", () => writeBg({ [key]: clamp(input.value, min, max, value) }));
    return [h("label", { for: id }, label, " ", out), input];
  };
  scaleBox.append(...slider("bg-scale", "Mustergröße", 50, 300, 10, clamp(p.scale, 50, 300, 100), (v) => `${v} %`, "scale"),
    h("button", { type: "button", class: "btn btn--sm", onclick: () => { writeBg({ seed: 1 + Math.floor(Math.random() * 99998) }); applyBackground(); } }, "Neu mischen"));
  paint();
  return h("div", { class: "stack-sm" }, choices, toggleAll,
    h("div", { class: "field settings-bg-intensity" }, ...slider("bg-int", "Stärke", 0, 100, 5, clamp(p.int, 0, 100, 40), (v) => String(v), "int")),
    scaleBox);
}
