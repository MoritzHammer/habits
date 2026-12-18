import { api } from "./api.js";
import { h, clear, colorVar, DAY_LABELS, monthShort, pct, pctW, todayStr, parseYmd, ymd, addDays } from "./util.js";
import { calendarSection } from "./calendar.js";
import { renderWidget, heatGrid, legend } from "/widget/render.js";

function mondayOnOrBefore(str) {
  const d = parseYmd(str);
  d.setDate(d.getDate() - ((d.getDay() + 6) % 7));
  return ymd(d);
}

export async function renderStats(root, params) {
  const year = Number(params.get("y")) || new Date().getFullYear();
  const filter = params.get("f") || "";
  const query = new URLSearchParams({ year });
  if (filter) {
    const [kind, id] = filter.split(":");
    query.set({ h: "habit", c: "category", g: "goal" }[kind], id);
  }
  let stats, widget, cats, goals, habits;
  try {
    [stats, widget, cats, goals, habits] = await Promise.all([
      api.get(`/api/stats?${query}`), api.get("/api/widget-data"), api.get("/api/categories"), api.get("/api/goals"), api.get("/api/habits"),
    ]);
  } catch (e) {
    clear(root).append(h("p", { class: "hint" }, e.message));
    return;
  }
  const go = (patch) => {
    const p = new URLSearchParams({ y: year, f: filter, ...patch });
    if (!p.get("f")) p.delete("f");
    location.hash = `#/stats?${p}`;
  };

  const select = h("select", { class: "input", "aria-label": "Filter", onchange: (e) => go({ f: e.target.value }) },
    h("option", { value: "" }, "Alle Habits"),
    cats.length ? h("optgroup", { label: "Kategorien" }, cats.map((c) => h("option", { value: `c:${c.id}`, selected: filter === `c:${c.id}` }, c.name))) : null,
    goals.length ? h("optgroup", { label: "Ziele" }, goals.map((g) => h("option", { value: `g:${g.id}`, selected: filter === `g:${g.id}` }, g.title))) : null,
    habits.length ? h("optgroup", { label: "Habits" }, habits.map((x) => h("option", { value: `h:${x.id}`, selected: filter === `h:${x.id}` }, x.title))) : null);

  const first = `${year}-01-01`;
  const last = `${year}-12-31`;
  const from = mondayOnOrBefore(first);
  const weeks = Math.ceil(((parseYmd(last) - parseYmd(from)) / 86400000 + 1) / 7);
  const heat = heatGrid({ days: stats.days, from, weeks, max: stats.max, first, last, today: todayStr(), cell: 13, gap: 3 });
  const scroll = h("div", { class: "heat-scroll" }, heat);
  requestAnimationFrame(() => {
    // Aktuelles Jahr: zum heutigen Tag scrollen, damit das Neueste sichtbar ist.
    if (year === new Date().getFullYear()) scroll.scrollLeft = scroll.scrollWidth;
  });

  const maxWd = Math.max(1, ...stats.weekdays);
  const wdBars = h("div", { class: "bars" }, stats.weekdays.map((n, i) =>
    h("div", { class: "col" }, h("i", { style: { height: `${Math.max(3, (n / maxWd) * 100)}%` }, title: String(n) }), DAY_LABELS[i])));

  const kpi = (n, label) => h("div", { class: "kpi" }, h("span", { class: "num" }, String(n)), h("span", { class: "meta-label" }, label));

  clear(root).append(h("div", { class: "stack" },
    h("div", { class: "row row--between" }, h("h1", { class: "section-title" }, "Statistik"), h("div", { style: { "min-width": "10rem", flex: "0 1 14rem" } }, select)),
    h("div", { class: "widgets" }, renderWidget("heute", widget), renderWidget("streak", widget), renderWidget("woche", widget)),
    h("div", { class: "kpis" },
      kpi(stats.total, "Erledigt gesamt"), kpi(stats.active_days, "Aktive Tage"),
      kpi(stats.best_streak, "Beste Serie"), kpi(pct(stats.rate30), "Quote, 30 Tage")),
    h("section", { class: "stack-sm" }, h("h2", { class: "shelf-title" }, "Kalender"), calendarSection(habits)),
    h("section", { class: "stack-sm" },
      h("div", { class: "row row--between" },
        h("h2", { class: "shelf-title" }, `Heatmap ${year}`),
        h("div", { class: "row" },
          h("button", { type: "button", class: "icon-btn", "aria-label": "Vorheriges Jahr", disabled: year <= stats.first_year, onclick: () => go({ y: year - 1 }) }, "‹"),
          h("button", { type: "button", class: "icon-btn", "aria-label": "Nächstes Jahr", disabled: year >= new Date().getFullYear(), onclick: () => go({ y: year + 1 }) }, "›"))),
      scroll, legend(),
      h("p", { class: "hint" }, `${stats.year_total} erledigt in ${year}`)),
    h("section", { class: "stack-sm" }, h("h2", { class: "shelf-title" }, "Wochentage"), wdBars),
    h("section", {}, h("h2", { class: "shelf-title" }, "Pro Habit"),
      stats.habits.length ? stats.habits.map((x) => h("div", { class: "stat-row", style: { "--hc": colorVar(x.color) } },
        h("span", { class: "panel-title" }, x.icon ? `${x.icon} ${x.title}` : x.title),
        h("span", { class: "meta-label" }, `Serie ${x.streak}, Rekord ${x.best}, ${pct(x.rate30)}`),
        h("span", { class: "bar-track" }, h("span", { class: "bar-fill", style: { width: pctW(x.rate30) } })))) : h("p", { class: "hint" }, "Noch keine Daten.")),
  ));
  void monthShort; void addDays;
}
