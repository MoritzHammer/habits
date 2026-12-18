// Gemeinsame Darstellung der Widgets: App (Statistik) und eingebettete Seite /widget/<art>.
// Bewusst ohne Importe, damit die Widget-Seite ohne Anmeldung nur /widget/* und /css/* braucht.
const NS = "http://www.w3.org/2000/svg";
const COLORS = ["red", "blue", "yellow", "green", "ink"];
const cv = (c) => `var(--${COLORS.includes(c) ? c : "blue"})`;
const pad = (n) => String(n).padStart(2, "0");
const ymd = (d) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const parse = (s) => { const [y, m, d] = s.split("-").map(Number); return new Date(y, m - 1, d, 12); };
const MONTHS = ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"];

function el(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (v == null) continue;
    if (k === "class") e.className = v;
    else if (k === "style") for (const [a, b] of Object.entries(v)) e.style.setProperty(a, b);
    else e.setAttribute(k, v);
  }
  e.append(...kids.flat().filter((x) => x != null).map((x) => (x instanceof Node ? x : document.createTextNode(String(x)))));
  return e;
}
function sv(tag, attrs = {}, ...kids) {
  const e = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) if (v != null) e.setAttribute(k, v);
  e.append(...kids.filter(Boolean));
  return e;
}

export function level(n, max) {
  if (!n) return 0;
  return Math.max(1, Math.min(4, Math.ceil((4 * n) / Math.max(1, max))));
}

/** Fortschrittsring mit Zahl in der Mitte. `updateRing` animiert ihn auf neue Werte. */
export function ring(complete, total) {
  const r = 40;
  const c = 2 * Math.PI * r;
  const bar = sv("circle", { class: "bar", cx: 50, cy: 50, r, "stroke-dasharray": c, "stroke-dashoffset": c });
  const label = el("div", { class: "label" });
  const node = el("div", { class: "ring", role: "img" }, sv("svg", { viewBox: "0 0 100 100" }, sv("circle", { class: "track", cx: 50, cy: 50, r }), bar), label);
  node._bar = bar;
  node._c = c;
  node._label = label;
  requestAnimationFrame(() => updateRing(node, complete, total));
  updateRing(node, 0, total, true);
  return node;
}

export function updateRing(node, complete, total, silent = false) {
  const frac = total ? complete / total : 0;
  node._bar.setAttribute("stroke-dashoffset", String(node._c * (1 - frac)));
  node._label.textContent = `${complete}/${total}`;
  node.classList.toggle("is-full", total > 0 && complete >= total);
  node.setAttribute("aria-label", `${complete} von ${total} erledigt`);
  void silent;
}

/**
 * Heatmap als SVG. `from` ist ein Montag, `weeks` die Anzahl Spalten.
 * Tage ausserhalb von [first, last] werden nicht gezeichnet.
 */
export function heatGrid({ days, from, weeks, max, first, last, today, cell = 12, gap = 3, months = true }) {
  const step = cell + gap;
  const top = months ? 14 : 0;
  const svg = sv("svg", { width: weeks * step, height: top + 7 * step - gap, viewBox: `0 0 ${weeks * step} ${top + 7 * step - gap}`, role: "img", "aria-label": "Heatmap der erledigten Habits" });
  const start = parse(from);
  let lastMonth = -1;
  for (let w = 0; w < weeks; w++) {
    for (let d = 0; d < 7; d++) {
      const date = new Date(start);
      date.setDate(start.getDate() + w * 7 + d);
      const key = ymd(date);
      if ((first && key < first) || (last && key > last)) continue;
      const n = days[key] || 0;
      if (months && d === 0 && date.getMonth() !== lastMonth && date.getDate() <= 7) {
        lastMonth = date.getMonth();
        const t = sv("text", { x: w * step, y: 9 });
        t.textContent = MONTHS[lastMonth];
        svg.append(t);
      }
      const rect = sv("rect", { x: w * step, y: top + d * step, width: cell, height: cell, class: `h${level(n, max)}${key === today ? " today-cell" : ""}` });
      const title = sv("title");
      title.textContent = `${pad(date.getDate())}.${pad(date.getMonth() + 1)}.${date.getFullYear()}: ${n}`;
      rect.append(title);
      svg.append(rect);
    }
  }
  return el("div", { class: "heat" }, svg);
}

function legend() {
  return el("div", { class: "legend" }, "Weniger", ...[0, 1, 2, 3, 4].map((i) => el("i", { style: { background: `var(--heat-${i})` } })), "Mehr");
}

function box(title, ...kids) {
  return el("section", { class: "widget" }, el("h3", { class: "widget-title" }, title), ...kids);
}

export function renderWidget(art, d) {
  if (art === "heute") {
    const open = d.total - d.complete;
    return box("Heute", el("div", { class: "row" }, ring(d.complete, d.total),
      el("div", {}, el("div", { class: "widget-big num" }, open === 0 && d.total ? "Fertig" : String(open)), el("p", { class: "hint" }, open === 0 && d.total ? "Alles erledigt" : open === 1 ? "Habit offen" : "Habits offen"))));
  }
  if (art === "streak") {
    const list = d.streaks.length
      ? el("ul", { class: "streak-list" }, ...d.streaks.map((s) =>
        el("li", {}, el("span", { class: "row" }, el("span", { class: "dot", style: { "--hc": cv(s.color) } }), s.icon ? `${s.icon} ${s.title}` : s.title), el("span", { class: "num" }, String(s.streak)))))
      : el("p", { class: "hint" }, "Noch keine Serie. Heute ist ein guter Start.");
    return box("Serien", list);
  }
  if (art === "woche") {
    const today = parse(d.date);
    const cols = [];
    for (let i = 6; i >= 0; i--) {
      const day = new Date(today);
      day.setDate(today.getDate() - i);
      const n = d.heat[ymd(day)] || 0;
      const max = Math.max(1, ...Array.from({ length: 7 }, (_, j) => { const x = new Date(today); x.setDate(today.getDate() - j); return d.heat[ymd(x)] || 0; }));
      cols.push(el("div", { class: `col${i === 0 ? " is-today" : ""}` }, el("i", { style: { height: `${Math.max(4, (n / max) * 100)}%` }, title: String(n) }), ["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"][day.getDay()]));
    }
    return box("Letzte 7 Tage", el("div", { class: "bars" }, ...cols));
  }
  const weeks = 18;
  return box("Aktivität", el("div", { class: "heat-scroll" }, heatGrid({ days: d.heat, from: d.week_start, weeks, max: d.max, last: d.date, today: d.date, months: true })), legend());
}

export { legend };
