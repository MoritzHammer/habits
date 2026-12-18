import { api } from "./api.js";
import { h, clear, DAY_LABELS, pct, monthShort, addDays, todayStr, parseYmd, ymd } from "./util.js";
import { openSheet } from "./ui.js";

const short = (d) => d.split("-").reverse().slice(0, 2).join("/");
const MONTHS = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];
const PERIODS = [["week", "Woche"], ["month", "Monat"], ["year", "Jahr"]];

export function reviewTitle(r) {
  const [y, m] = r.week_start.split("-").map(Number);
  if (r.period === "year") return String(y);
  if (r.period === "month") return `${MONTHS[m - 1]} ${y}`;
  return `Woche ${short(r.week_start)} bis ${short(r.week_end)}`;
}

function barLabel(r, i) {
  if (r.period === "year") return monthShort(i);
  if (r.period === "month") return (i + 1) % 5 === 0 || i === 0 ? String(i + 1) : "";
  return DAY_LABELS[i] ?? "";
}

/** Inhalt eines Rückblicks (Woche, Monat oder Jahr). */
export function reviewBody(r) {
  const max = Math.max(1, ...r.per_day);
  const bars = h("div", { class: "bars bars--n", "aria-hidden": "true", style: { "--n": String(r.per_day.length) } }, r.per_day.map((n, i) =>
    h("div", { class: "col" }, h("i", { style: { height: `${Math.max(3, (n / max) * 100)}%` }, title: String(n) }), barLabel(r, i))));
  const delta = r.rate != null && r.prev_rate != null ? Math.round((r.rate - r.prev_rate) * 100) : null;
  return [
    h("div", { class: "review-top" },
      h("span", { class: "num" }, r.rate != null ? pct(r.rate) : "keine Daten"),
      delta != null ? h("span", { class: `badge ${delta >= 0 ? "badge--ok" : "badge--err"}` }, `${delta >= 0 ? "+" : ""}${delta} Punkte`) : null),
    bars,
    r.lines.length ? h("ul", { class: "review-lines" }, r.lines.map((l) => h("li", {}, l))) : h("p", { class: "hint" }, "In diesem Zeitraum gab es noch nichts zu bewerten."),
    r.habits.length ? h("div", {}, r.habits.filter((x) => x.expected > 0).map((x) =>
      h("div", { class: "stat-row", style: { "--hc": `var(--${x.color})` } },
        h("span", { class: "panel-title" }, x.icon ? `${x.icon} ${x.title}` : x.title),
        h("span", { class: "meta-label" }, `${x.done} von ${x.expected}`),
        h("span", { class: "bar-track" }, h("span", { class: "bar-fill", style: { width: `${Math.min(100, Math.round((x.done / x.expected) * 100))}%` } }))))) : null,
  ];
}

/** Wochenrückblick als Sheet (Hinweis auf Heute). */
export function openReview(r) {
  openSheet(reviewTitle(r), reviewBody(r).filter(Boolean));
}

function shift(period, start, dir) {
  if (period === "week") return addDays(start, 7 * dir);
  const d = parseYmd(start);
  if (period === "month") return ymd(new Date(d.getFullYear(), d.getMonth() + dir, 1, 12));
  return ymd(new Date(d.getFullYear() + dir, 0, 1, 12));
}

/** Rückblick-Bereich für die Statistik: Woche, Monat oder Jahr, mit Blättern. */
export function reviewPanel() {
  const state = { period: "month", at: todayStr() };
  const body = h("div", { class: "stack-sm" });
  const head = h("div", { class: "row row--between" });
  const load = async () => {
    const q = new URLSearchParams({ period: state.period });
    if (state.at) q.set("at", state.at);
    let r;
    try { r = await api.get(`/api/review?${q}`); } catch (e) { clear(body).append(h("p", { class: "hint" }, e.message)); return; }
    state.at = r.week_start;
    const nextStart = shift(state.period, r.week_start, 1);
    clear(head).append(
      h("button", { type: "button", class: "icon-btn", title: "Früher", "aria-label": "Früher", onclick: () => { state.at = shift(state.period, r.week_start, -1); load(); } }, "‹"),
      h("span", { class: "panel-title" }, reviewTitle(r)),
      h("button", { type: "button", class: "icon-btn", title: "Später", "aria-label": "Später", disabled: nextStart > todayStr(), onclick: () => { state.at = nextStart; load(); } }, "›"));
    clear(body).append(...reviewBody(r).filter(Boolean));
  };
  const seg = h("div", { class: "seg", role: "group", "aria-label": "Zeitraum" }, PERIODS.map(([v, label]) =>
    h("button", { type: "button", "aria-pressed": String(state.period === v), dataset: { v }, onclick: () => {
      state.period = v;
      state.at = todayStr();
      seg.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === v)));
      load();
    } }, label)));
  load();
  return h("section", { class: "panel stack-sm w12" }, h("h2", { class: "shelf-title" }, "Rückblick"), seg, head, body);
}
