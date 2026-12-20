// Motivations-Felder im Habit-Editor: Grund, Identität, Belohnung. Wird nach dem Speichern des Habits abgelegt.
import { api } from "./api.js";
import { h } from "./util.js";

/** Liefert { el, save(habitId) }. Bei einem neuen Habit gibt es noch nichts zu laden. */
export async function motivationFields(habit) {
  const cur = habit ? await api.get(`/api/habits/${habit.id}/motivation`).catch(() => null) : null;
  const m = cur || { why: "", identity: "", reward: "", reward_after: 30 };
  const why = h("input", { class: "input", id: "f-why", maxLength: 300, value: m.why, placeholder: "z. B. Damit ich abends ruhiger bin", autocomplete: "off" });
  const identity = h("input", { class: "input", id: "f-identity", maxLength: 120, value: m.identity, placeholder: "z. B. Ich bin jemand, der schreibt", autocomplete: "off" });
  const reward = h("input", { class: "input", id: "f-reward", maxLength: 120, value: m.reward, placeholder: "z. B. Ein neues Buch", autocomplete: "off" });
  const after = h("input", { class: "input", id: "f-reward-after", type: "number", min: 1, max: 1000, value: m.reward_after, "aria-label": "Belohnung nach so vielen erledigten Tagen" });
  const el = h("div", { class: "stack-sm" },
    h("div", { class: "field" }, h("label", { for: "f-why" }, "Mein Grund"), why,
      h("p", { class: "hint" }, "Ein Satz, der dich an schwachen Tagen und nach einem verpassten Tag erinnert.")),
    h("div", { class: "field" }, h("label", { for: "f-identity" }, "Wer ich damit werde"), identity,
      h("p", { class: "hint" }, "Jede Erledigung ist eine Stimme dafür. Die Anzahl siehst du unter Motivation.")),
    h("div", { class: "field" }, h("label", { for: "f-reward" }, "Belohnung"), reward,
      h("label", { for: "f-reward-after", class: "meta-label" }, "nach so vielen erledigten Tagen (danach wieder von vorn)"), after));
  return {
    el,
    save: (id) => api.put(`/api/habits/${id}/motivation`, { why: why.value, identity: identity.value, reward: reward.value, reward_after: Number(after.value) || 30 }),
  };
}
