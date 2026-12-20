// Öffentliche Ansicht einer Person (/u/<name>). Läuft ohne Anmeldung, zeigt nur freigegebene Daten.
import { h, clear, colorVar, parseYmd, ymd, plural } from "./util.js";
import { heatGrid } from "/widget/render.js";

const main = document.getElementById("main");
const currentName = () => (location.pathname.startsWith("/u/") ? decodeURIComponent(location.pathname.split("/")[2] || "") : "");

// Das große Raster-Zeichen der Übersicht: neun Kacheln im Bauhaus-Stil, statisch und ohne Nutzerdaten.
const MARK_3X3 = `<svg class="pub-mark" viewBox="0 0 300 300" role="img" aria-label="Habits" xmlns="http://www.w3.org/2000/svg">
  <rect x="0" y="0" width="92" height="92" fill="#0A58EA"/>
  <circle cx="150" cy="46" r="34" fill="none" stroke="#FBBF00" stroke-width="24"/>
  <rect x="231" y="0" width="46" height="92" fill="#E6231C"/>
  <path d="M 18 152 L 44 178 L 82 124" fill="none" stroke="currentColor" stroke-width="18" stroke-linecap="square"/>
  <circle cx="150" cy="150" r="34" fill="none" stroke="#0A58EA" stroke-width="24"/>
  <path d="M 300 104 A 92 92 0 0 0 208 196 H 300 Z" fill="#E6231C"/>
  <rect x="0" y="254" width="92" height="46" fill="#FBBF00"/>
  <polygon points="104,208 196,208 150,300" fill="#E6231C"/>
  <path d="M 208 208 H 232 V 276 H 300 V 300 H 208 Z" fill="currentColor"/>
</svg>`;

function markNode() {
  const d = document.createElement("div");
  d.className = "pub-mark-wrap";
  d.innerHTML = MARK_3X3;
  return d;
}

let directory = null;
async function loadDirectory() {
  if (directory) return directory;
  const res = await fetch("/api/public/users", { credentials: "omit" });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(data.error || "Die Übersicht ist gerade nicht erreichbar.");
  directory = data.users || [];
  return directory;
}

function goTo(path) {
  history.pushState(null, "", path);
  route();
}

const accent = (str) => ["red", "blue", "yellow", "ink"][[...str].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 0) % 4];

function renderPicker(users) {
  const list = h("div", { class: "pub-users" });
  const search = h("input", { class: "input", type: "search", id: "pub-search", placeholder: "Person suchen", "aria-label": "Person suchen", autocomplete: "off" });
  const paint = () => {
    const q = search.value.trim().toLowerCase();
    const shown = users.filter((u) => !q || u.name.toLowerCase().includes(q) || u.username.toLowerCase().includes(q));
    list.replaceChildren(...(shown.length ? shown.map((u) => {
      const col = accent(u.username);
      return h("a", { class: "pub-user", href: `/u/${encodeURIComponent(u.username)}`, dataset: { color: col }, style: { "--c": colorVar(col) },
      onclick: (e) => { if (e.metaKey || e.ctrlKey || e.shiftKey) return; e.preventDefault(); goTo(`/u/${encodeURIComponent(u.username)}`); } },
      h("span", { class: "pub-user-initial", "aria-hidden": "true" }, (u.name.trim()[0] || "?").toUpperCase()),
      h("span", { class: "pub-user-text" }, h("strong", {}, u.name), h("span", { class: "meta-label" }, `@${u.username}`), u.bio ? h("span", { class: "hint" }, u.bio) : null),
      h("span", { class: "meta-label pub-count" }, plural(u.habits, "Habit", "Habits")));
    })
      : [h("p", { class: "hint" }, users.length ? "Niemand gefunden." : "Noch hat niemand sein Profil in der Übersicht freigegeben.")]));
  };
  search.addEventListener("input", paint);
  paint();
  document.title = "Habits";
  main.replaceChildren(
    h("section", { class: "pub-hero" }, markNode(),
      h("div", { class: "stack-sm" },
        h("h1", { class: "pub-title" }, "Habits"),
        h("p", { class: "pub-lead" }, "Wähle eine Person und sieh, welche Habits sie freigegeben hat."))),
    ...(users.length ? [h("div", { class: "field" }, h("label", { for: "pub-search", class: "meta-label" }, "Person"), search)] : []),
    list);
}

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
  return h("article", { class: "pub-habit", style: { "--c": colorVar(habit.color) } },
    h("div", { class: "pub-habit-head" },
      h("span", { class: "pub-icon", style: { "--c": colorVar(habit.color) } }, habit.icon || ""),
      h("h3", { class: "panel-title" }, habit.title),
      habit.streak != null ? h("span", { class: "badge" }, plural(habit.streak, "Tag", "Tage")) : null),
    habit.strip ? strip(habit) : null,
    habit.best != null || habit.strength != null
      ? h("p", { class: "hint" }, [habit.best != null ? `Bestwert ${habit.best}` : null, habit.strength != null ? `Stärke ${habit.strength} %` : null].filter(Boolean).join(", "))
      : null,
    habit.adopt ? h("a", { class: "btn btn--outline btn--sm", href: `/?uebernehmen=${encodeURIComponent(habit.uid)}` }, "Übernehmen") : null);
}

function render(p) {
  document.title = `${p.name} | Habits`;
  const switcher = h("div", { class: "pub-switch" },
    h("a", { class: "btn btn--sm btn--outline", href: "/start", onclick: (e) => { e.preventDefault(); goTo("/start"); } }, h("span", { "aria-hidden": "true" }, "←"), "Alle Personen"),
    directory && directory.length > 1 ? h("select", { class: "input", "aria-label": "Person wechseln", onchange: (e) => goTo(`/u/${encodeURIComponent(e.target.value)}`) },
      ...directory.map((u) => h("option", { value: u.username, selected: u.username === p.username }, u.name))) : null);
  const kpi = (n, label) => h("div", { class: "kpi" }, h("span", { class: "num" }, String(n)), h("span", { class: "meta-label" }, label));
  const from = mondayOnOrBefore(p.from);
  const weeks = Math.ceil(((parseYmd(p.today) - parseYmd(from)) / 86400000 + 1) / 7);
  main.replaceChildren(...[
    switcher,
    h("header", { class: "pub-head" },
      h("span", { class: "meta-label" }, `@${p.username}`),
      h("h1", { class: "section-title" }, p.name),
      p.bio ? h("p", { class: "body-copy" }, p.bio) : null),
    h("div", { class: "kpis" }, kpi(p.habits.length, "Habits"),
      p.total != null ? kpi(p.total, "Erledigt") : null, p.best_streak != null ? kpi(p.best_streak, "Beste Serie") : null,
      p.level ? kpi(`Level ${p.level.level}`, `${p.level.xp} XP`) : null,
      p.badges.length ? kpi(p.badges.length, "Abzeichen") : null),
    p.habits.length && p.days
      ? h("section", { class: "pub-section" }, h("h2", { class: "shelf-title" }, "Aktivität"),
        h("div", { class: "panel" }, h("div", { class: "heat-scroll" }, heatGrid({ days: p.days, from, weeks, max: p.max, first: p.from, last: p.today, today: p.today, cell: 13, gap: 3 }))))
      : null,
    p.habits.length
      ? h("section", { class: "pub-section" }, h("h2", { class: "shelf-title" }, "Habits"), h("div", { class: "pub-grid" }, p.habits.map(habitCard)))
      : h("p", { class: "empty-state hint" }, "Noch keine Habits freigegeben."),
    p.badges.length
      ? h("section", { class: "pub-section" }, h("h2", { class: "shelf-title" }, "Abzeichen"),
        h("div", { class: "badges" }, p.badges.map((b) => h("div", { class: "badge-card" }, h("strong", {}, `${b.icon} ${b.title}`), h("span", { class: "hint" }, b.desc)))))
      : null].filter(Boolean));
}

async function route() {
  const username = currentName();
  try {
    if (!username) {
      renderPicker(await loadDirectory());
      return;
    }
    // Die Liste für den Wechsel-Knopf ist nur eine Zugabe, ihr Fehlen stört die Seite nicht.
    await loadDirectory().catch(() => null);
    const res = await fetch(`/api/public/u/${encodeURIComponent(username)}`, { credentials: "omit" });
    const data = await res.json().catch(() => ({}));
    if (!res.ok) throw new Error(data.error || "Nicht gefunden.");
    render(data);
  } catch (e) {
    clear(main).append(h("div", { class: "panel stack-sm", role: "alert" }, h("p", { class: "panel-title" }, e.message), h("a", { class: "btn btn--primary", href: "/start" }, "Zur Übersicht")));
  }
}

window.addEventListener("popstate", route);
route();
