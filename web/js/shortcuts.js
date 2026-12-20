// Tastenkürzel wie in der Bibliothek: eine Datenliste beschreibt Taste, Beschreibung und Aktion.
// `g` gefolgt von einem Buchstaben springt zu einer Seite. `/` und Strg+K gehören zur Suche (search.js).
import { h } from "./util.js";
import { openSheet } from "./ui.js";
import { prefs, applyTheme } from "./prefs.js";

const CHORD_MS = 1200;
let chordPending = false;
let chordTimer = 0;

const visible = (el) => Boolean(el) && el.getClientRects().length > 0;
const go = (hash) => { if (location.hash !== hash) location.hash = hash; };
function clickVisible(selectors) {
  for (const sel of selectors) {
    const el = [...document.querySelectorAll(sel)].find(visible);
    if (el && !el.disabled) { el.click(); return true; }
  }
  return false;
}

function toggleTheme() {
  const night = document.documentElement.dataset.theme === "night" || (prefs.theme === "auto" && matchMedia("(prefers-color-scheme: dark)").matches);
  prefs.theme = night ? "day" : "night";
  applyTheme();
}

export const SHORTCUTS = [
  { keys: "g t", desc: "Übersicht", sel: '.nav [data-tab="today"]', run: () => go("#/") },
  { keys: "g h", desc: "Habits", sel: '.nav [data-tab="habits"]', run: () => go("#/habits") },
  { keys: "g g", desc: "Gruppen", sel: '.nav [data-tab="groups"]', run: () => go("#/groups") },
  { keys: "g m", desc: "Motivation", sel: '.nav [data-tab="motivation"]', run: () => go("#/motivation") },
  { keys: "g z", desc: "Timer", sel: '#sidebar a[href="#/timer"]', run: () => go("#/timer") },
  { keys: "g s", desc: "Statistik", sel: '.nav [data-tab="stats"]', run: () => go("#/stats") },
  { keys: "g e", desc: "Einstellungen", sel: '#user-pill', run: () => go("#/mehr") },
  { keys: "/", desc: "Suche (auch Strg+K)", sel: "#gs-input", run: null },
  { keys: "n", desc: "Neues Habit", sel: ".add-btn", run: () => go("#/habits?neu=1") },
  { keys: "m", desc: "Seitenleiste ein- oder ausblenden", sel: "#sidebar-toggle", run: () => clickVisible(["#sidebar-toggle"]) },
  { keys: "d", desc: "Tag oder Nacht", sel: null, run: toggleTheme },
  { keys: "ArrowLeft", label: "←", desc: "Vorheriger Tag (Übersicht)", sel: null, run: () => clickVisible(['[aria-label="Vorheriger Tag"]']) },
  { keys: "ArrowRight", label: "→", desc: "Nächster Tag (Übersicht)", sel: null, run: () => clickVisible(['[aria-label="Nächster Tag"]']) },
  { keys: "?", desc: "Diese Übersicht", sel: null, run: () => openShortcutsDialog() },
];

const label = (s) => s.label || s.keys.split(" ").map((k) => k.toUpperCase()).join(", ");

function decorate(el, sc) {
  const suffix = ` (${label(sc)})`;
  el.setAttribute("aria-keyshortcuts", sc.keys.replace(/ /g, " "));
  const cur = el.getAttribute("title") || "";
  if (cur.endsWith(suffix)) return;
  el.setAttribute("title", cur ? `${cur}${suffix}` : label(sc));
}
function decorateFrom(e) {
  if (!(e.target instanceof Element)) return;
  for (const sc of SHORTCUTS) {
    if (!sc.sel) continue;
    const el = e.target.closest(sc.sel);
    if (el) decorate(el, sc);
  }
}

const typing = (t) => t instanceof Element && Boolean(t.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"])'));
const blocked = () => document.body.classList.contains("is-tour") || Boolean(document.querySelector('[role="dialog"]'));

function onKeydown(e) {
  if (e.isComposing || e.repeat || e.ctrlKey || e.metaKey || e.altKey) return;
  if (typing(e.target) || blocked()) return;
  const key = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  if (chordPending) {
    chordPending = false;
    clearTimeout(chordTimer);
    const hit = SHORTCUTS.find((s) => s.keys === `g ${key}`);
    if (hit?.run) { e.preventDefault(); hit.run(); }
    return;
  }
  if (key === "g") {
    chordPending = true;
    chordTimer = setTimeout(() => { chordPending = false; }, CHORD_MS);
    return;
  }
  const hit = SHORTCUTS.find((s) => s.keys === key);
  if (hit?.run) { e.preventDefault(); hit.run(); }
}

export function shortcutList() {
  return h("ul", { class: "shortcut-list" }, SHORTCUTS.map((s) => h("li", { class: "shortcut-row" }, h("kbd", { class: "shortcut-key" }, label(s)), h("span", {}, s.desc))));
}

export function openShortcutsDialog() {
  openSheet("Tastenkürzel", [shortcutList(), h("p", { class: "hint" }, "Die Kürzel wirken nicht in Eingabefeldern und bei offenem Fenster.")]);
}

/** Einmal beim Start. Auf Geräten ohne Maus gibt es keine Tooltips, die Kürzel gelten trotzdem. */
export function initShortcuts() {
  if (!matchMedia("(hover: none)").matches) {
    document.addEventListener("pointerover", decorateFrom, true);
    document.addEventListener("focusin", decorateFrom, true);
  }
  window.addEventListener("keydown", onKeydown, true);
}
