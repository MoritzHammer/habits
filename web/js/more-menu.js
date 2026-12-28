// „Mehr“ in der Navigationskapsel (Handy): öffnet ein Blatt mit den selteneren Zielen.
import { h } from "./util.js";
import { openSheet } from "./ui.js";

const TARGETS = [
  ["#/groups", "Gruppen", "Serien teilen"],
  ["#/crew", "Freundesgruppe", "Fotos und Wertung"],
  ["#/timer", "Timer", "Fokuszeit"],
  ["#/suche", "Suche", "Finden"],
  ["#/daten", "Datenpflege", "Aufräumen"],
  ["#/mehr", "Einstellungen", "Alles andere"],
];

export function initMoreMenu() {
  const btn = document.getElementById("nav-more");
  if (!btn) return;
  btn.addEventListener("click", () => {
    let close = () => {};
    const rows = TARGETS.map(([href, title, hint]) => h("a", { class: "settings-row", href, title, onclick: () => close() },
      h("span", { class: "panel-title" }, title), h("span", { class: "meta-label" }, hint), h("span", { class: "chev", "aria-hidden": "true" })));
    close = openSheet("Mehr", [h("nav", { class: "settings-list", "aria-label": "Weitere Ziele" }, rows)]);
  });
}
