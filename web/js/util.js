// DOM-Helfer ohne Framework. Nutzerdaten gelangen nur über textContent in die Seite.
const SVG_NS = "http://www.w3.org/2000/svg";

export function h(tag, props, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue;
    if (k === "class") el.className = v;
    else if (k === "style") for (const [a, b] of Object.entries(v)) el.style.setProperty(a, b);
    else if (k.startsWith("on")) el.addEventListener(k.slice(2).toLowerCase(), v);
    else if (k === "for") el.htmlFor = v;
    else if (k === "dataset") Object.assign(el.dataset, v);
    else if (k in el && !k.startsWith("aria") && k !== "list") el[k] = v;
    else el.setAttribute(k, v === true ? "" : v);
  }
  if ((tag === "button" || tag === "a") && !el.title && el.getAttribute("aria-label")) el.title = el.getAttribute("aria-label");
  append(el, kids);
  return el;
}

export function s(tag, attrs, ...kids) {
  const el = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs || {})) if (v != null) el.setAttribute(k, v);
  append(el, kids);
  return el;
}

function append(el, kids) {
  for (const k of kids.flat(Infinity)) {
    if (k == null || k === false) continue;
    el.append(k instanceof Node ? k : document.createTextNode(String(k)));
  }
}

export function clear(el) {
  el.replaceChildren();
  return el;
}

const ICONS = {
  today: "M5 12.5l4.5 4.5L19 7.5",
  stats: "M5 20V10M12 20V4M19 20v-7",
  habits: "M5 7h14M5 12h14M5 17h9",
  more: "M5 12h.01M12 12h.01M19 12h.01",
  plus: "M12 5v14M5 12h14",
  left: "M15 5l-7 7 7 7",
  right: "M9 5l7 7-7 7",
  close: "M6 6l12 12M18 6L6 18",
  bell: "M6 17V11a6 6 0 0 1 12 0v6l1.5 2h-15zM10 21h4",
  users: "M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8M23 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75",
  login: "M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4M10 17l5-5-5-5M15 12H3",
  calendar: "M3 4h18v18H3zM16 2v4M8 2v4M3 10h18",
  sliders: "M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6",
  timer: "M12 20a7 7 0 1 0 0-14 7 7 0 0 0 0 14M12 10v4l2 1M9.5 3h5",
  heart: "M12 20s-7-4.5-7-10a4 4 0 0 1 7-2.5A4 4 0 0 1 19 10c0 5.5-7 10-7 10z",
  target: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20M12 18a6 6 0 1 0 0-12 6 6 0 0 0 0 12M12 14a2 2 0 1 0 0-4 2 2 0 0 0 0 4",
};

export function icon(name) {
  return s("svg", { viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", "stroke-width": "2.2", "stroke-linecap": "square", "aria-hidden": "true", focusable: "false" }, s("path", { d: ICONS[name] }));
}

export function flame() {
  return s("svg", { viewBox: "0 0 24 24", "aria-hidden": "true", focusable: "false" }, s("path", { d: "M12 2c1 4 5 6 5 11a5 5 0 0 1-10 0c0-2 1-3 2-4 0 2 1 3 2 3 0-4-1-6 1-10z" }));
}

export const COLORS = ["red", "blue", "yellow", "green", "ink"];
/** Zusätzliche Farben, nur für Tagestypen. */
export const DT_COLORS = [...COLORS, "orange", "purple", "teal", "pink", "brown", "gray"];
export const colorVar = (c) => `var(--${DT_COLORS.includes(c) ? c : "blue"})`;
export const DAY_LABELS = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"];
const DAY_LONG = ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"];
const MONTHS = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];
export const monthShort = (i) => MONTHS[i].slice(0, 3);

export const pad = (n) => String(n).padStart(2, "0");
export function ymd(d) {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}
export function parseYmd(str) {
  const [y, m, d] = str.split("-").map(Number);
  return new Date(y, m - 1, d, 12);
}
export function addDays(str, n) {
  const d = parseYmd(str);
  d.setDate(d.getDate() + n);
  return ymd(d);
}
export const todayStr = () => ymd(new Date());
/** Datum als TT/MM/JJJJ (DESIGN.md). */
export function fmtDate(str) {
  const [y, m, d] = str.split("-");
  return `${d}/${m}/${y}`;
}
export function longDate(str) {
  const d = parseYmd(str);
  return `${DAY_LONG[d.getDay()]}, ${fmtDate(str)}`;
}
export function plural(n, one, many) {
  return `${n} ${n === 1 ? one : many}`;
}
export function rhythmLabel(hb) {
  if (hb.interval_days >= 2) return `Alle ${hb.interval_days} Tage`;
  if (hb.freq === "weekly") return `${hb.per_week}× pro Woche`;
  if (hb.freq === "weekdays") return DAY_LABELS.filter((_, i) => hb.weekdays & (1 << i)).join(" ");
  return "Täglich";
}
export const pct = (x) => `${Math.round(x * 100)} %`;
export const pctW = (x) => `${Math.round(x * 100)}%`;

/** Seitenkopf wie in der Bibliothek: Meta-Zeile, Titel (h1) und Aktionen, darunter eine feine Linie. */
export function pageHead(label, title, actions) {
  return h("div", { class: "page-head" },
    h("div", {}, label ? h("span", { class: "meta-label" }, label) : null, h("h1", { class: "section-title" }, title)),
    actions ? h("div", { class: "page-actions" }, actions) : null);
}

/** Fehler einer ganzen Ansicht: roter Rahmen, Ursache, Knopf zum erneuten Laden. */
export function errorBox(root, err, retry) {
  clear(root).append(h("div", { class: "alert-box", role: "alert" },
    h("p", { class: "panel-title" }, "Das hat nicht geklappt."),
    h("p", { class: "hint" }, `Ursache: ${err?.message || err}`),
    h("button", { type: "button", class: "btn btn--outline", onclick: retry || (() => location.reload()) }, "Erneut versuchen")));
}
