// Öffentliche Ansicht einer Person (/u/<name>). Läuft ohne Anmeldung, zeigt nur freigegebene Daten.
import { h, clear, colorVar, parseYmd, ymd, plural } from "./util.js";
import { heatGrid } from "/widget/render.js";

const main = document.getElementById("main");
const username = decodeURIComponent(location.pathname.split("/")[2] || "");

function mondayOnOrBefore(str) {
  const d = parseYmd(str);
  d.setDate(d.getDate() - ((d.getDay() + 6) % 7));
  return ymd(d);
}

function strip(habit) {
  return h("div", { class: "pub-strip", role: "img", "aria-label": `Letzte 12 Wochen: ${[...habit.strip].filter((c) => c === "1").length} erledigt` },
    [...habit.strip].map((c) => h("i", { class: c === "1" ? "on" : c === "2" ? "skip" : "", style: { "--c": colorVar(habit.color) } })));
}

function habitCard(habit) {
  return h("article", { class: "pub-habit" },
    h("div", { class: "pub-habit-head" },
      h("span", { class: "pub-icon", style: { "--c": colorVar(habit.color) } }, habit.icon || ""),
      h("h3", {}, habit.title),
      habit.streak != null ? h("span", { class: "pill" }, plural(habit.streak, "Tag", "Tage")) : null),
    habit.strip ? strip(habit) : null,
    habit.best != null || habit.strength != null
      ? h("p", { class: "hint" }, [habit.best != null ? `Bestwert ${habit.best}` : null, habit.strength != null ? `Stärke ${habit.strength} %` : null].filter(Boolean).join(", "))
      : null,
    habit.adopt ? h("a", { class: "btn", href: `/?uebernehmen=${encodeURIComponent(habit.uid)}` }, "Übernehmen") : null);
}

function render(p) {
  document.title = `${p.name} | Habits`;
  const kpi = (n, label) => h("div", { class: "kpi" }, h("span", { class: "num" }, String(n)), h("span", { class: "meta-label" }, label));
  const from = mondayOnOrBefore(p.from);
  const weeks = Math.ceil(((parseYmd(p.today) - parseYmd(from)) / 86400000 + 1) / 7);
  main.replaceChildren(...[
    h("section", { class: "pub-head" },
      h("a", { class: "pub-logo", href: "/", title: "Zur Habit-App" },
        h("img", { src: `/icons/icon-${document.documentElement.dataset.theme === "night" ? "dark" : "light"}.svg`, width: 112, height: 112, alt: "Habits" })),
      h("div", { class: "stack-sm" },
        h("h1", { class: "shelf-title" }, p.name),
        p.bio ? h("p", {}, p.bio) : null,
        h("p", { class: "hint" }, `@${p.username}`))),
    h("div", { class: "kpis" }, kpi(p.habits.length, "Habits"),
      p.total != null ? kpi(p.total, "Erledigt") : null, p.best_streak != null ? kpi(p.best_streak, "Beste Serie") : null,
      p.level ? kpi(`Level ${p.level.level}`, `${p.level.xp} XP`) : null,
      p.badges.length ? kpi(p.badges.length, "Abzeichen") : null),
    p.habits.length && p.days ? h("div", { class: "heat-scroll" }, heatGrid({ days: p.days, from, weeks, max: p.max, first: p.from, last: p.today, today: p.today, cell: 13, gap: 3 })) : null,
    p.habits.length
      ? h("section", { class: "stack-sm" }, h("h2", { class: "shelf-title" }, "Habits"), h("div", { class: "pub-grid" }, p.habits.map(habitCard)))
      : h("p", { class: "hint" }, "Noch keine Habits freigegeben."),
    p.badges.length
      ? h("section", { class: "stack-sm" }, h("h2", { class: "shelf-title" }, "Abzeichen"),
        h("div", { class: "badges" }, p.badges.map((b) => h("div", { class: "badge-card" }, h("strong", {}, `${b.icon} ${b.title}`), h("span", { class: "hint" }, b.desc)))))
      : null].filter(Boolean));
}

(async () => {
  try {
    const res = await fetch(`/api/public/u/${encodeURIComponent(username)}`, { credentials: "omit" });
    const data = await res.json().catch(() => ({}));
    if (!res.ok) throw new Error(data.error || "Nicht gefunden.");
    render(data);
  } catch (e) {
    clear(main).append(h("p", { class: "hint" }, e.message));
  }
})();
