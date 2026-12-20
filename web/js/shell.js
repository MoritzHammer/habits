// Seitenleiste und Kopfzeile am Desktop (ab 961 px), Aufbau wie in der Bibliothek.
import { h, clear, icon } from "./util.js";
import { api } from "./api.js";
import { prefs, applyTheme } from "./prefs.js";
import { performLogout } from "./session.js";
import { searchBox } from "./search.js";

const WIDTHS = [["960", "Schmal"], ["1360", "Mittel"], ["1600", "Breit"], ["full", "Voll"]];
const THEMES = [["auto", "Auto"], ["day", "Tag"], ["night", "Nacht"]];

const VIEWS = [["list", "Liste"], ["plan", "Tagesplan"]];

function segment(cls, label, options, current, onPick) {
  const box = h("div", { class: `mode-switch ${cls}`, role: "group", "aria-label": label });
  const paint = (cur) => box.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === cur)));
  for (const [v, text] of options) box.append(h("button", { type: "button", dataset: { v }, title: `${label}: ${text}`, onclick: () => { onPick(v); paint(v); } }, text));
  paint(current);
  return box;
}

const action = (ico, text, attrs = {}) => h("a", { class: "sb-action", ...attrs }, icon(ico), h("span", { class: "sb-lbl" }, text));

export function mountSidebar(me) {
  const side = document.getElementById("sidebar");
  const toggle = document.getElementById("sidebar-toggle");
  if (toggle) {
    const sync = () => toggle.setAttribute("aria-expanded", String(prefs.sidebar));
    sync();
    toggle.addEventListener("click", () => { prefs.sidebar = !prefs.sidebar; sync(); });
  }
  if (!side) return;
  const list = h("nav", { class: "sb-list", id: "sb-cats", "aria-label": "Kategorie auswählen" });
  const typesBtn = h("button", { type: "button", class: "btn btn--outline btn--sm sb-wide", "aria-pressed": String(prefs.pinTypes), title: "Tagestypen in der Habit-Übersicht ein- oder ausblenden",
    onclick: () => { prefs.pinTypes = !prefs.pinTypes; typesBtn.setAttribute("aria-pressed", String(prefs.pinTypes)); if (/^#\/habits/.test(location.hash)) window.dispatchEvent(new HashChangeEvent("hashchange")); } }, "Tagestypen einblenden");
  const showLogout = me?.auth_mode !== "none";
  clear(side).append(
    h("section", { class: "sb-section", "aria-label": "Darstellung" }, h("span", { class: "meta-label" }, "Darstellung"),
      segment("", "Modus", THEMES, prefs.theme, (v) => { prefs.theme = v; applyTheme(); }),
      segment("", "Breite", WIDTHS, prefs.width, (v) => { prefs.width = v; })),
    h("section", { class: "sb-section sb-search", "aria-label": "Suche" }, searchBox().wrap),
    h("section", { class: "sb-section", "aria-label": "Ansicht" }, h("span", { class: "meta-label" }, "Ansicht"),
      segment("mode-switch--ink", "Übersicht als", VIEWS, localStorage.getItem("habits.view") === "plan" ? "plan" : "list", (v) => {
        localStorage.setItem("habits.view", v);
        if (location.hash === "#/" || location.hash === "") window.dispatchEvent(new HashChangeEvent("hashchange")); else location.hash = "#/";
      }),
      list, typesBtn),
    h("section", { class: "sb-section", "aria-label": "Aktionen" }, h("span", { class: "meta-label" }, "Aktionen"),
      h("div", { class: "sb-actions" },
        action("plus", "Neues Habit", { href: "#/habits?neu=1", title: "Neues Habit anlegen" }),
        action("users", "Gruppe starten", { href: "#/groups?neu=1", title: "Gruppe starten" }),
        action("login", "Mit Code beitreten", { href: "#/groups?beitreten=1", title: "Mit Einladungscode beitreten" }),
        action("timer", "Timer", { href: "#/timer", title: "Fokuszeit messen" }),
        action("target", "Ziele", { href: "#/habits?t=ziele", title: "Ziele ansehen" }),
        action("calendar", "Tagestypen", { href: "#/mehr?s=benachrichtigungen&sec=Tagestypen", title: "Tagestypen und Kalender" }),
        action("sliders", "Einstellungen", { href: "#/mehr", title: "Einstellungen öffnen" }))),
    h("nav", { class: "sb-links", "aria-label": "Schnellzugriff" }, profileLink(), h("a", { class: "sb-link", href: "#/", title: "Zur Startseite" }, "Startseite")),
    ...(showLogout ? [h("div", { class: "sb-logout" }, h("button", { type: "button", class: "btn btn--outline btn--danger", title: "Abmelden", onclick: () => performLogout(me) }, "Abmelden"))] : []));

  // Zähler und Kategorien: nach Änderungen und beim Seitenwechsel neu laden.
  let timer = 0;
  const refresh = async () => {
    const [habits, cats] = await Promise.all([api.get("/api/habits"), api.get("/api/categories")]).catch(() => [null, null]);
    if (!habits) return;
    const active = habits.filter((x) => !x.archived);
    const cur = new URLSearchParams((location.hash.split("?")[1] || "")).get("kat");
    const onHabits = /^#\/habits/.test(location.hash);
    const item = (id, label, n) => h("a", { class: "sb-item", href: id === "all" ? "#/habits" : `#/habits?kat=${id}`, "aria-current": onHabits && (cur || "all") === String(id) ? "true" : null },
      h("span", { class: "sb-item-name" }, label), h("span", { class: "sb-item-count" }, String(n)));
    const loose = active.filter((x) => !cats.some((c) => c.id === x.category_id)).length;
    list.replaceChildren(item("all", "Alle Habits", active.length), ...cats.map((c) => item(c.id, c.name, active.filter((x) => x.category_id === c.id).length)), ...(cats.length && loose ? [item("none", "Ohne Kategorie", loose)] : []));
  };
  const later = () => { clearTimeout(timer); timer = setTimeout(refresh, 250); };
  const paintView = () => { const cur = localStorage.getItem("habits.view") === "plan" ? "plan" : "list"; side.querySelectorAll(".mode-switch--ink button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === cur))); };
  window.addEventListener("habits:view", paintView);
  window.addEventListener("habits:changed", later);
  window.addEventListener("hashchange", later);
  refresh();
}

/** Link zur eigenen öffentlichen Seite. Ist sie aus, führt er zur Einrichtung. */
export function profileLink() {
  const a = h("a", { class: "sb-link", href: "#/mehr?s=privat", title: "Öffentliches Profil einrichten" }, "Öffentliches Profil einrichten");
  api.get("/api/public-settings").then((ps) => {
    if (!ps?.enabled) return;
    a.href = `/u/${encodeURIComponent(ps.username)}`;
    a.target = "_blank";
    a.rel = "noopener";
    a.title = "Meine öffentliche Seite ansehen";
    a.textContent = "Öffentliche Seite ↗";
  }).catch(() => {});
  return a;
}
