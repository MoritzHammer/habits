// Suche über Habits, Ziele, Kategorien, Seiten und Einstellungen. Rein clientseitig: die Listen kommen
// einmal von der API und werden kurz zwischengespeichert. Am Desktop sitzt das Feld in der Seitenleiste,
// am Handy gibt es die Seite #/suche.
import { api } from "./api.js";
import { h, clear, pageHead } from "./util.js";

const LIMIT = 8;
const norm = (s) => String(s || "").toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "");

const PAGES = [
  { label: "Übersicht", hash: "#/", kw: "heute tag erledigt abhaken plan" },
  { label: "Motivation", hash: "#/motivation", kw: "warum grund belohnung schlechter tag stimmung tagebuch identität" },
  { label: "Timer", hash: "#/timer", kw: "stoppuhr zeit messen minuten start stopp" },
  { label: "Habits", hash: "#/habits", kw: "gewohnheiten liste rhythmus ziele kategorien" },
  { label: "Gruppen", hash: "#/groups", kw: "gemeinsam freunde anfeuern" },
  { label: "Statistik", hash: "#/stats", kw: "auswertung heatmap serie rückblick" },
  { label: "Einstellungen", hash: "#/mehr", kw: "mehr konto darstellung optionen" },
];

// Einstellungen: Seite (s), Abschnitt (sec = Überschrift) und Suchwörter.
const SETTINGS = [
  { label: "Konto", s: "konto", sec: "Konto", kw: "profil name abmelden" },
  { label: "Darstellung, Breite, Haptik", s: "darstellung", sec: "Darstellung", kw: "tag nacht modus theme breite haptik vibration animationen" },
  { label: "Menüleiste", s: "darstellung", sec: "Menüleiste", kw: "seitenleiste links rechts sidebar" },
  { label: "Hintergrund", s: "darstellung", sec: "Hintergrund", kw: "muster farbe bauhaus" },
  { label: "Benachrichtigungen (Push, ntfy)", s: "benachrichtigungen", sec: "Benachrichtigungen", kw: "push ntfy erinnerung nachricht" },
  { label: "Tagestypen und Kalender", s: "benachrichtigungen", sec: "Tagestypen", kw: "arbeitstag homeoffice wochenende frei feiertag urlaub tage" },
  { label: "Tagesroutine, Nachfragen, Joker", s: "benachrichtigungen", sec: "Tagesroutine", kw: "nachfragen joker zeitfenster routine" },
  { label: "Pause und Urlaub", s: "benachrichtigungen", sec: "Pause und Urlaub", kw: "pause urlaub serie" },
  { label: "Öffentliches Profil", s: "privat", sec: "Öffentliches Profil", kw: "öffentlich profil teilen seite abzeichen" },
  { label: "Sperre (Face ID, Fingerabdruck)", s: "privat", sec: "Sicherheit", kw: "sicherheit sperre biometrie fingerabdruck face id passwort" },
  { label: "Kalender-Abos (Feiertage, Urlaub)", s: "kalender", sec: "Kalender-Abos", kw: "ics feiertagskalender abo urlaubskalender" },
  { label: "Kalender (Radicale)", s: "kalender", sec: "Kalender (Radicale)", kw: "radicale caldav erinnerungen" },
  { label: "Hilfe: Einrichtung und Tour", s: "hilfe", sec: "Einrichtung", kw: "einrichtung assistent tour willkommen hilfe" },
  { label: "Hilfe: App-Version", s: "hilfe", sec: "Version", kw: "version update release hilfe über" },
  { label: "Tastenkürzel", s: "hilfe", sec: "Tastenkürzel", kw: "tastatur tasten shortcuts kurzbefehle" },
  { label: "Daten sichern (Export, Import)", s: "daten", sec: "Daten sichern", kw: "export import csv json backup" },
  { label: "Automationen (Schlüssel, Kurzbefehle)", s: "daten", sec: "Automationen", kw: "token api webhook home assistant kurzbefehle" },
  { label: "Apple Health (Krafttraining, Workouts zuordnen)", s: "daten", sec: "Apple Health", kw: "health gesundheit workout krafttraining training kurzbefehl gym zuordnung" },
  { label: "Bibliothek verknüpfen (Lesen-Habit)", s: "daten", sec: "Bibliothek verknüpfen", kw: "library bibliothek lesen seiten bücher verbinden" },
  { label: "Widgets einbetten", s: "daten", sec: "Widgets einbetten", kw: "widget iframe schlüssel" },
];

let cache = { at: 0, data: null };
async function loadData() {
  if (cache.data && Date.now() - cache.at < 30000) return cache.data;
  const [habits, goals, cats] = await Promise.all([
    api.get("/api/habits").catch(() => []),
    api.get("/api/goals").catch(() => []),
    api.get("/api/categories").catch(() => []),
  ]);
  const items = {
    Habits: habits.map((x) => ({ label: `${x.icon ? x.icon + " " : ""}${x.title}`, sub: x.archived ? "Archiviert" : "", hay: norm(x.title), hash: `#/habits?bearbeiten=${x.id}` })),
    Ziele: goals.map((x) => ({ label: x.title, sub: "Ziel", hay: norm(x.title), hash: "#/habits?t=ziele" })),
    Kategorien: cats.map((x) => ({ label: x.name, sub: "Kategorie", hay: norm(x.name), hash: "#/habits?t=kategorien" })),
    Seiten: PAGES.map((x) => ({ label: x.label, sub: "Seite", hay: norm(`${x.label} ${x.kw}`), hash: x.hash })),
    Einstellungen: SETTINGS.map((x) => ({ label: x.label, sub: "Einstellungen", hay: norm(`${x.label} ${x.kw}`), hash: `#/mehr?s=${x.s}&sec=${encodeURIComponent(x.sec)}` })),
  };
  cache = { at: Date.now(), data: items };
  return items;
}

export async function searchGroups(query) {
  const q = norm(query).trim();
  if (!q) return [];
  const data = await loadData();
  return Object.entries(data)
    .map(([title, list]) => ({ title, items: list.filter((it) => it.hay.includes(q)).slice(0, LIMIT) }))
    .filter((g) => g.items.length);
}

/** Baut Eingabefeld und Trefferliste. `onGo` läuft nach dem Auswählen eines Treffers. */
export function searchBox({ id = "gs-input", onGo, autofocus = false } = {}) {
  const input = h("input", { type: "search", id, class: "input gs-input", role: "combobox", "aria-expanded": "false", "aria-controls": `${id}-list`, "aria-autocomplete": "list", autocomplete: "off", placeholder: "Suchen (/ oder Strg+K)", "aria-label": "Suche in Habits, Zielen und Einstellungen" });
  const panel = h("div", { class: "gs-panel", id: `${id}-list`, role: "listbox", "aria-label": "Suchergebnisse", hidden: true });
  const wrap = h("div", { class: "gs-wrap" }, input, panel);
  let items = [];
  let active = -1;
  let timer = 0;
  const close = () => { panel.hidden = true; input.setAttribute("aria-expanded", "false"); input.removeAttribute("aria-activedescendant"); active = -1; };
  const setActive = (i) => {
    active = i;
    panel.querySelectorAll('[role="option"]').forEach((el, n) => { el.setAttribute("aria-selected", String(n === i)); el.classList.toggle("is-active", n === i); });
    const el = panel.querySelector(`[data-i="${i}"]`);
    if (el) { input.setAttribute("aria-activedescendant", el.id); el.scrollIntoView({ block: "nearest" }); } else input.removeAttribute("aria-activedescendant");
  };
  const pick = (i) => {
    const it = items[i];
    if (!it) return;
    input.value = "";
    close();
    input.blur();
    location.hash = it.hash;
    onGo?.();
  };
  const render = async () => {
    const q = input.value;
    if (!q.trim()) { close(); return; }
    const groups = await searchGroups(q);
    if (input.value !== q) return;
    items = groups.flatMap((g) => g.items);
    let n = 0;
    clear(panel).append(...(groups.length
      ? groups.map((g) => h("div", { class: "gs-group", role: "presentation" }, h("span", { class: "gs-group-title meta-label" }, g.title),
        ...g.items.map((it) => { const i = n++; return h("div", { role: "option", id: `${id}-o${i}`, class: "gs-item", dataset: { i: String(i) }, "aria-selected": "false", onclick: () => pick(i) }, h("span", { class: "gs-item-label" }, it.label), it.sub ? h("span", { class: "gs-item-sub meta-label" }, it.sub) : null); })))
      : [h("p", { class: "gs-empty meta-label", role: "presentation" }, "Keine Treffer")]));
    panel.hidden = false;
    input.setAttribute("aria-expanded", "true");
    setActive(items.length ? 0 : -1);
  };
  input.addEventListener("input", () => { clearTimeout(timer); timer = setTimeout(render, 100); });
  input.addEventListener("keydown", (e) => {
    const open = !panel.hidden && items.length;
    if (e.key === "ArrowDown" && open) { e.preventDefault(); setActive((active + 1) % items.length); }
    else if (e.key === "ArrowUp" && open) { e.preventDefault(); setActive((active - 1 + items.length) % items.length); }
    else if (e.key === "Enter" && !panel.hidden && active >= 0) { e.preventDefault(); pick(active); }
    else if (e.key === "Escape") { if (!panel.hidden) { e.preventDefault(); close(); } else if (input.value) input.value = ""; else input.blur(); }
  });
  panel.addEventListener("mousedown", (e) => e.preventDefault());
  input.addEventListener("blur", () => setTimeout(close, 120));
  if (autofocus) queueMicrotask(() => input.focus());
  return { wrap, input };
}

/** Handy: eigene Suchseite. */
export async function renderSearchPage(root) {
  const { wrap, input } = searchBox({ id: "gs-page", autofocus: true });
  wrap.classList.add("gs-wrap--page");
  clear(root).append(pageHead("", "Suche"), wrap, h("p", { class: "hint" }, "Suche nach Habits, Zielen, Kategorien, Seiten und Einstellungen."));
  input.focus();
}

/** `/` und Strg+K fokussieren die Suche (Desktop: Seitenleiste, Handy: Suchseite). */
export function initSearchKeys() {
  document.addEventListener("keydown", (e) => {
    if (document.body.classList.contains("is-tour") || document.querySelector('[role="dialog"]')) return;
    const t = e.target;
    const typing = t instanceof Element && t.closest('input, textarea, select, [contenteditable="true"]');
    const cmdK = (e.ctrlKey || e.metaKey) && (e.key === "k" || e.key === "K");
    if (!(cmdK || (e.key === "/" && !typing && !e.ctrlKey && !e.metaKey && !e.altKey))) return;
    e.preventDefault();
    const side = document.getElementById("gs-input");
    if (side && side.getClientRects().length) { side.focus(); side.select(); return; }
    location.hash = "#/suche";
  });
}
