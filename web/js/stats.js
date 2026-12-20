import { api } from "./api.js";
import { h, errorBox, clear, pageHead, colorVar, DAY_LABELS, pct, pctW, todayStr, parseYmd, ymd } from "./util.js";
import { calendarSection } from "./calendar.js";
import { reviewPanel, openYearReview } from "./review.js";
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
  let stats, widget, cats, goals, habits, ach, moodStats, effortStats, corrStats;
  try {
    const bundle = await api.get(`/api/stats/bundle?${query}`);
    stats = bundle.stats;
    widget = bundle.widget;
    cats = bundle.categories || [];
    goals = bundle.goals || [];
    habits = bundle.habits || [];
    ach = bundle.achievements || null;
    moodStats = bundle.mood || null;
    effortStats = bundle.effort || null;
    corrStats = bundle.correlations || null;
  } catch (e) {
    errorBox(root, e, () => renderStats(root, params));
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

  const panel = (title, cls, ...kids) => h("section", { class: `panel stack-sm ${cls}` }, h("h2", { class: "shelf-title" }, title), ...kids);
  const kpi = (n, label) => h("div", { class: "kpi w3" }, h("span", { class: "num" }, String(n)), h("span", { class: "meta-label" }, label));
  const wdPanel = panel("Wochentage", "w6", wdBars);
  const mood = moodSection(moodStats);
  mood?.classList.add("w6");
  const corr = corrSection(corrStats);
  clear(root).append(
    pageHead(`${year}`, "Statistik", [
      h("button", { type: "button", class: "btn btn--outline btn--sm", onclick: () => window.print() }, "Drucken / PDF"),
      h("button", { type: "button", class: "btn btn--outline btn--sm", onclick: openYearReview }, "Jahresrückblick"),
      h("div", { class: "stats-filter" }, select)]),
    h("div", { class: "dash" },
      kpi(stats.total, "Erledigt gesamt"), kpi(stats.active_days, "Aktive Tage"),
      kpi(stats.best_streak, "Beste Serie"), kpi(pct(stats.rate30), "Quote, 30 Tage"),
      ...["heute", "streak", "woche"].map((k) => { const w = renderWidget(k, widget); w.classList.add("w4"); return w; }),
      reviewPanel(),
      panel("Kalender", "w6", calendarSection(habits)),
      wdPanel, mood, effortSection(effortStats), corr,
      h("section", { class: "panel stack-sm w12" },
        h("div", { class: "row row--between" },
          h("h2", { class: "shelf-title" }, `Heatmap ${year}`),
          h("div", { class: "row" },
            h("button", { type: "button", class: "icon-btn", title: "Vorheriges Jahr", "aria-label": "Vorheriges Jahr", disabled: year <= stats.first_year, onclick: () => go({ y: year - 1 }) }, "‹"),
            h("button", { type: "button", class: "icon-btn", title: "Nächstes Jahr", "aria-label": "Nächstes Jahr", disabled: year >= new Date().getFullYear(), onclick: () => go({ y: year + 1 }) }, "›"))),
        scroll, legend(),
        h("p", { class: "hint" }, `${stats.year_total} erledigt in ${year}`)),
      ach ? levelSection(ach) : null,
      h("section", { class: "panel stack-sm w6" }, h("h2", { class: "shelf-title" }, "Pro Habit"),
        stats.habits.length ? stats.habits.map((x) => h("div", { class: "stat-row", style: { "--hc": colorVar(x.color) } },
          h("span", { class: "panel-title" }, x.icon ? `${x.icon} ${x.title}` : x.title),
          h("span", { class: "meta-label" }, `Gesamt ${x.total}, Serie ${x.streak}, Rekord ${x.best}, ${pct(x.rate30)}`),
          h("span", { class: "bar-track" }, h("span", { class: "bar-fill", style: { width: pctW(x.rate30) } })))) : h("p", { class: "hint" }, "Noch keine Daten."))),
  );
}

function levelSection(a) {
  const span = Math.max(1, a.xp_next - a.xp_start);
  const done = a.badges.filter((b) => b.unlocked).length;
  return h("section", { class: "panel stack-sm w6" }, h("h2", { class: "shelf-title" }, "Level und Erfolge"),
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
  if (!m.tracked) return h("section", { class: "panel stack-sm" }, h("h2", { class: "shelf-title" }, "Stimmung"), h("p", { class: "hint" }, "Trag in der Übersicht Stimmung und Energie ein. Hier siehst du dann, welche Habits zu besseren Tagen passen."));
  const f = (v) => (v == null ? "" : String(Math.round(v * 10) / 10).replace(".", ","));
  const slice = m.series.slice(-30);
  const bars = h("div", { class: "bars bars--n", style: { "--n": String(slice.length || 1) }, "aria-hidden": "true" }, slice.map((d) =>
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

function sparkline(series, color) {
  const w = 96, hgt = 28, n = series.length;
  const pts = series.map((v, i) => (v == null ? null : [(i / (n - 1)) * w, hgt - 2 - ((v - 1) / 4) * (hgt - 4)]));
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", `0 0 ${w} ${hgt}`);
  svg.setAttribute("class", "spark");
  svg.setAttribute("aria-hidden", "true");
  let d = "", pen = false;
  for (const p of pts) {
    if (!p) { pen = false; continue; }
    d += `${pen ? "L" : "M"}${p[0].toFixed(1)} ${p[1].toFixed(1)} `;
    pen = true;
  }
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", d.trim());
  path.setAttribute("fill", "none");
  path.setAttribute("stroke", color);
  path.setAttribute("stroke-width", "2");
  svg.append(path);
  for (const p of pts) {
    if (!p) continue;
    const c = document.createElementNS(ns, "circle");
    c.setAttribute("cx", p[0].toFixed(1)); c.setAttribute("cy", p[1].toFixed(1)); c.setAttribute("r", "2"); c.setAttribute("fill", color);
    svg.append(c);
  }
  return svg;
}

function effortSection(e) {
  if (!e) return null;
  const head = h("h2", { class: "shelf-title" }, "Anstrengung");
  if (!e.tracked) return h("section", { class: "panel stack-sm w6" }, head, h("p", { class: "hint" }, "Halte beim Abhaken ein Habit gedrückt und gib an, wie anstrengend es war (1 bis 5). Hier siehst du dann den Verlauf pro Habit."));
  const f = (v) => String(Math.round(v * 10) / 10).replace(".", ",");
  const maxD = Math.max(1, ...e.distribution);
  const bars = h("div", { class: "bars bars--5", role: "img", "aria-label": "Verteilung der Anstrengung" }, e.distribution.map((n, i) =>
    h("div", { class: "col" }, h("i", { style: { height: `${Math.max(3, (n / maxD) * 100)}%` }, title: `${n}x Stufe ${i + 1}` }), String(i + 1))));
  const trendText = (t) => (t == null ? "" : Math.abs(t) < 0.25 ? "gleichbleibend" : t > 0 ? `schwerer (+${f(t)})` : `leichter (${f(t)})`);
  return h("section", { class: "panel stack-sm w6" }, head,
    h("div", { class: "kpis kpis--2" },
      h("div", { class: "kpi" }, h("span", { class: "num" }, f(e.avg)), h("span", { class: "meta-label" }, "Ø Anstrengung")),
      h("div", { class: "kpi" }, h("span", { class: "num" }, String(e.tracked)), h("span", { class: "meta-label" }, `Bewertungen, ${e.days} Tage`))),
    bars,
    h("div", {}, e.habits.map((x) => h("div", { class: "stat-row effort-row", style: { "--hc": colorVar(x.color) } },
      h("span", { class: "panel-title" }, x.icon ? `${x.icon} ${x.title}` : x.title),
      sparkline(x.series, "currentColor"),
      h("span", { class: "meta-label" }, `Ø ${f(x.avg)} bei ${x.n} Mal${x.trend == null ? "" : `, ${trendText(x.trend)}`}`)))),
    h("p", { class: "hint" }, "Verlauf: Wochenschnitt der letzten 12 Wochen. Die Veränderung vergleicht die letzten 30 Tage mit den 30 davor."));
}

function corrSection(c) {
  const pairs = c?.pairs || [];
  if (!pairs.length) return null;
  return h("section", { class: "panel stack-sm w6" },
    h("h2", { class: "shelf-title" }, "Gewohnheits-Muster"),
    h("div", {}, pairs.map((p) => {
      const sign = p.diff >= 0 ? "+" : "";
      return h("div", { class: "stat-row" },
        h("span", { class: "panel-title" }, `Wenn ${p.a_title} → ${p.b_title}`),
        h("span", { class: "meta-label" }, `${pct(p.rate_with)} mit, ${pct(p.rate_without)} ohne (${sign}${pct(p.diff)})`));
    })),
    h("p", { class: "hint" }, "Vergleich der letzten 90 Tage (mindestens je 5 Tage mit und ohne)."));
}
