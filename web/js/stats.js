import { api } from "./api.js";
import { h, errorBox, clear, pageHead, colorVar, DAY_LABELS, monthShort, pct, pctW, todayStr, parseYmd, ymd, addDays } from "./util.js";
import { calendarSection } from "./calendar.js";
import { openReview } from "./review.js";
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
    errorBox(root, e, () => renderStats(root, params));
    return;
  }
  const [ach, moodStats, review] = await Promise.all([
    api.get("/api/achievements").catch(() => null), api.get("/api/mood/stats").catch(() => null), api.get("/api/review").catch(() => null),
  ]);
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

  const panel = (title, ...kids) => h("section", { class: "panel stack-sm" }, h("h2", { class: "shelf-title" }, title), ...kids);
  clear(root).append(
    pageHead(`${year}`, "Statistik", h("div", { class: "stats-filter" }, select)),
    h("div", { class: "stack" },
      h("div", { class: "kpis" },
        kpi(stats.total, "Erledigt gesamt"), kpi(stats.active_days, "Aktive Tage"),
        kpi(stats.best_streak, "Beste Serie"), kpi(pct(stats.rate30), "Quote, 30 Tage")),
      h("div", { class: "widgets" }, renderWidget("heute", widget), renderWidget("streak", widget), renderWidget("woche", widget)),
      review?.has_data ? h("button", { type: "button", class: "btn btn--outline", onclick: () => openReview(review) }, "Wochenrückblick ansehen") : null,
      h("div", { class: "page-grid page-grid--2" },
        panel("Kalender", calendarSection(habits)),
        h("div", { class: "stack" },
          panel("Wochentage", wdBars),
          moodSection(moodStats)),
        h("section", { class: "panel stack-sm span-all" },
          h("div", { class: "row row--between" },
            h("h2", { class: "shelf-title" }, `Heatmap ${year}`),
            h("div", { class: "row" },
              h("button", { type: "button", class: "icon-btn", title: "Vorheriges Jahr", "aria-label": "Vorheriges Jahr", disabled: year <= stats.first_year, onclick: () => go({ y: year - 1 }) }, "‹"),
              h("button", { type: "button", class: "icon-btn", title: "Nächstes Jahr", "aria-label": "Nächstes Jahr", disabled: year >= new Date().getFullYear(), onclick: () => go({ y: year + 1 }) }, "›"))),
          scroll, legend(),
          h("p", { class: "hint" }, `${stats.year_total} erledigt in ${year}`)),
        ach ? levelSection(ach) : null,
        h("section", { class: "panel stack-sm" }, h("h2", { class: "shelf-title" }, "Pro Habit"),
          stats.habits.length ? stats.habits.map((x) => h("div", { class: "stat-row", style: { "--hc": colorVar(x.color) } },
            h("span", { class: "panel-title" }, x.icon ? `${x.icon} ${x.title}` : x.title),
            h("span", { class: "meta-label" }, `Serie ${x.streak}, Rekord ${x.best}, ${pct(x.rate30)}`),
            h("span", { class: "bar-track" }, h("span", { class: "bar-fill", style: { width: pctW(x.rate30) } })))) : h("p", { class: "hint" }, "Noch keine Daten."))),
    ));
  void monthShort; void addDays;
}

function levelSection(a) {
  const span = Math.max(1, a.xp_next - a.xp_start);
  const done = a.badges.filter((b) => b.unlocked).length;
  return h("section", { class: "panel stack-sm" }, h("h2", { class: "shelf-title" }, "Level und Erfolge"),
    h("div", { class: "level-card" },
      h("div", { class: "row row--between" }, h("span", { class: "num" }, `Level ${a.level}`), h("span", { class: "meta-label" }, `${a.xp} XP`)),
      h("span", { class: "bar-track" }, h("span", { class: "bar-fill", style: { width: `${Math.round(((a.xp - a.xp_start) / span) * 100)}%` } })),
      h("span", { class: "meta-label" }, `Noch ${a.xp_next - a.xp} XP bis Level ${a.level + 1}. Je Eintrag 10 XP, dazu Serien und Erfolge.`)),
    h("div", { class: "badges" }, a.badges.map((b) =>
      h("div", { class: `badge-card${b.unlocked ? "" : " is-locked"}${b.new ? " is-new" : ""}` },
        h("span", { class: "glyph", "aria-hidden": "true" }, b.icon),
        h("span", { class: "panel-title" }, b.title),
        h("span", { class: "meta-label" }, b.unlocked ? b.desc : `${b.desc} (${b.progress} von ${b.goal})`)))),
    h("p", { class: "hint" }, `${done} von ${a.badges.length} Erfolgen freigeschaltet.`));
}

function moodSection(m) {
  if (!m) return null;
  if (!m.tracked) return h("section", { class: "panel stack-sm" }, h("h2", { class: "shelf-title" }, "Stimmung"), h("p", { class: "hint" }, "Trag unter Heute Stimmung und Energie ein. Hier siehst du dann, welche Habits zu besseren Tagen passen."));
  const f = (v) => (v == null ? "" : String(Math.round(v * 10) / 10).replace(".", ","));
  const bars = h("div", { class: "bars", "aria-hidden": "true" }, m.series.slice(-30).map((d) =>
    h("div", { class: "col" }, h("i", { style: { height: `${Math.max(3, ((d.mood || 0) / 5) * 100)}%` }, title: `${d.day}: ${d.mood ?? "-"}` }))));
  return h("section", { class: "panel stack-sm" }, h("h2", { class: "shelf-title" }, "Stimmung"),
    h("div", { class: "kpis" },
      h("div", { class: "kpi" }, h("span", { class: "num" }, f(m.avg_mood) || "-"), h("span", { class: "meta-label" }, "Ø Stimmung")),
      h("div", { class: "kpi" }, h("span", { class: "num" }, f(m.avg_energy) || "-"), h("span", { class: "meta-label" }, "Ø Energie"))),
    bars,
    m.habits.length ? h("div", {}, m.habits.map((x) => {
      const diff = x.with - x.without;
      return h("div", { class: "stat-row" },
        h("span", { class: "panel-title" }, `${x.icon ? `${x.icon} ` : ""}${x.title}`),
        h("span", { class: "meta-label" }, `${x.metric === "mood" ? "Stimmung" : "Energie"} Ø ${f(x.with)} an Tagen mit, ${f(x.without)} ohne (${diff >= 0 ? "+" : ""}${f(diff)})`));
    })) : h("p", { class: "hint" }, "Sobald an mindestens je drei Tagen mit und ohne ein Habit eine Stimmung eingetragen ist, erscheint hier der Vergleich. Das zeigt einen Zusammenhang, nicht unbedingt eine Ursache."));
}
