import { h, DAY_LABELS, pct, longDate } from "./util.js";
import { openSheet } from "./ui.js";

const short = (d) => d.split("-").reverse().slice(0, 2).join(".");

/** Wochenrückblick als Sheet. */
export function openReview(r) {
  const max = Math.max(1, ...r.per_day);
  const bars = h("div", { class: "bars", "aria-hidden": "true" }, r.per_day.map((n, i) =>
    h("div", { class: "col" }, h("i", { style: { height: `${Math.max(3, (n / max) * 100)}%` }, title: String(n) }), DAY_LABELS[i])));
  const delta = r.rate != null && r.prev_rate != null ? Math.round((r.rate - r.prev_rate) * 100) : null;
  openSheet(`Woche ${short(r.week_start)} bis ${short(r.week_end)}`, [
    h("div", { class: "review-top" },
      h("span", { class: "num" }, r.rate != null ? pct(r.rate) : "keine Daten"),
      delta != null ? h("span", { class: `badge ${delta >= 0 ? "badge--ok" : "badge--err"}` }, `${delta >= 0 ? "+" : ""}${delta} Punkte`) : null),
    bars,
    r.lines.length ? h("ul", { class: "review-lines" }, r.lines.map((l) => h("li", {}, l))) : h("p", { class: "hint" }, "In dieser Woche gab es noch nichts zu bewerten."),
    r.habits.length ? h("div", {}, r.habits.filter((x) => x.expected > 0).map((x) =>
      h("div", { class: "stat-row", style: { "--hc": `var(--${x.color})` } },
        h("span", { class: "panel-title" }, x.icon ? `${x.icon} ${x.title}` : x.title),
        h("span", { class: "meta-label" }, `${x.done} von ${x.expected}`),
        h("span", { class: "bar-track" }, h("span", { class: "bar-fill", style: { width: `${Math.min(100, Math.round((x.done / x.expected) * 100))}%` } }))))) : null,
  ]);
  void longDate;
}
