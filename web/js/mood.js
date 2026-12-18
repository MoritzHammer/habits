import { api, guard } from "./api.js";
import { h } from "./util.js";
import { haptics } from "./haptics.js";

const MOOD = ["Mies", "Schlecht", "Okay", "Gut", "Super"];
const ENERGY = ["Leer", "Müde", "Normal", "Wach", "Voller Energie"];

function scale(label, words, value, onPick) {
  const box = h("div", { class: "scale", role: "group", "aria-label": label });
  const paint = (v) => [...box.children].forEach((b) => b.setAttribute("aria-pressed", String(Number(b.dataset.v) === v)));
  words.forEach((w, i) => box.append(h("button", {
    type: "button", dataset: { v: String(i + 1) }, title: w, "aria-label": `${label}: ${w}`,
    onclick: () => { const v = Number(box.querySelector('[aria-pressed="true"]')?.dataset.v) === i + 1 ? 0 : i + 1; paint(v); haptics.tap(); onPick(v); },
  }, String(i + 1))));
  paint(value || 0);
  return h("div", { class: "scale-row" }, h("span", { class: "meta-label" }, label), box);
}

/** Zwei Skalen (Stimmung, Energie) für einen Tag. */
export function moodCard(date, mood) {
  const save = (body) => guard(() => api.put("/api/mood", { date, ...body }));
  return h("section", { class: "mood", "aria-label": "Stimmung und Energie" },
    scale("Stimmung", MOOD, mood?.mood, (v) => save({ mood: v })),
    scale("Energie", ENERGY, mood?.energy, (v) => save({ energy: v })));
}
