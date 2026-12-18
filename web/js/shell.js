// Seitenleiste und Kopfzeile am Desktop (ab 961 px), Aufbau wie in der Bibliothek.
import { h, clear } from "./util.js";
import { api } from "./api.js";
import { prefs, applyTheme } from "./prefs.js";
import { performLogout } from "./session.js";
import { searchBox } from "./search.js";

const WIDTHS = [["960", "Schmal"], ["1360", "Mittel"], ["1600", "Breit"], ["full", "Voll"]];
const THEMES = [["auto", "Auto"], ["day", "Tag"], ["night", "Nacht"]];

function modeSwitch(label, options, current, onPick) {
  const box = h("div", { class: "mode-switch", role: "group", "aria-label": label });
  const paint = (cur) => box.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === cur)));
  for (const [v, text] of options) {
    box.append(h("button", { type: "button", dataset: { v }, title: `${label}: ${text}`, onclick: () => { onPick(v); paint(v); } }, text));
  }
  paint(current);
  return box;
}

export function mountSidebar(me) {
  const side = document.getElementById("sidebar");
  const toggle = document.getElementById("sidebar-toggle");
  if (toggle) {
    const sync = () => toggle.setAttribute("aria-expanded", String(prefs.sidebar));
    sync();
    toggle.addEventListener("click", () => { prefs.sidebar = !prefs.sidebar; sync(); });
  }
  if (!side) return;
  const name = me?.display_name || me?.username || "";
  clear(side).append(
    h("div", { class: "sidebar-block" }, h("span", { class: "meta-label" }, "Suche"), searchBox().wrap),
    h("div", { class: "sidebar-block" }, h("span", { class: "meta-label" }, "Aktionen"),
      h("a", { class: "side-link", href: "#/habits?neu=1", title: "Neues Habit anlegen" }, "Neues Habit"),
      h("a", { class: "side-link", href: "#/groups?neu=1", title: "Gruppe starten" }, "Gruppe starten"),
      h("a", { class: "side-link", href: "#/groups?beitreten=1", title: "Mit Einladungscode beitreten" }, "Mit Code beitreten"),
      profileLink()),
    h("div", { class: "sidebar-block" }, h("span", { class: "meta-label" }, "Darstellung"),
      modeSwitch("Modus", THEMES, prefs.theme, (v) => { prefs.theme = v; applyTheme(); }),
      h("span", { class: "meta-label" }, "Breite"),
      modeSwitch("Breite", WIDTHS, prefs.width, (v) => { prefs.width = v; })),
    h("div", { class: "sidebar-block" }, h("span", { class: "meta-label" }, "Konto"),
      name ? h("div", { class: "account-row" },
        h("span", { class: "user-initial", "aria-hidden": "true" }, (name.trim()[0] || "?").toUpperCase()),
        h("span", { class: "user-name" }, name)) : null,
      h("a", { class: "side-link", href: "#/mehr", title: "Einstellungen öffnen" }, "Einstellungen"),
      h("button", { type: "button", class: "side-link", title: "Abmelden", onclick: () => performLogout(me) }, "Abmelden")));
}

/** Link zur eigenen öffentlichen Seite. Ist sie aus, führt er zur Einrichtung. */
export function profileLink() {
  const a = h("a", { class: "side-link", href: "#/mehr?s=privat", title: "Öffentliches Profil einrichten" }, "Öffentliches Profil einrichten");
  api.get("/api/public-settings").then((ps) => {
    if (!ps?.enabled) return;
    a.href = `/u/${encodeURIComponent(ps.username)}`;
    a.target = "_blank";
    a.rel = "noopener";
    a.title = "Meine öffentliche Seite ansehen";
    a.textContent = "Mein Profil";
  }).catch(() => {});
  return a;
}
