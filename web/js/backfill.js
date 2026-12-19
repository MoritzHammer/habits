// Summen nachtragen: "so oft habe ich das im Zeitraum gemacht". Zählt in Statistik und Zielen, nicht in Serien.
import { api, guard } from "./api.js";
import { h, todayStr, fmtDate } from "./util.js";
import { toast, confirmSheet } from "./ui.js";

export function backfillBox(habit) {
  const box = h("div", { class: "stack-sm" });
  const list = h("div", { class: "stack-sm" });
  const year = todayStr().slice(0, 4);
  const count = h("input", { class: "input", id: "bf-count", type: "number", min: "1", inputmode: "numeric", placeholder: "z. B. 35", "aria-label": "Wie oft" });
  const from = h("input", { class: "input", id: "bf-from", type: "date", value: `${year}-01-01`, max: todayStr(), "aria-label": "Von" });
  const to = h("input", { class: "input", id: "bf-to", type: "date", value: todayStr(), max: todayStr(), "aria-label": "Bis" });
  const note = h("input", { class: "input", id: "bf-note", maxLength: 200, placeholder: "Notiz (optional)", "aria-label": "Notiz zum Nachtrag" });

  const paint = (d) => {
    list.replaceChildren(...(d.items.length
      ? [h("p", { class: "meta-label" }, `Nachgetragen insgesamt: ${d.total}`), ...d.items.map((b) => h("div", { class: "row row--between" },
        h("span", {}, h("span", { class: "panel-title" }, `${b.count} mal`), h("br"), h("span", { class: "meta-label" }, `${fmtDate(b.from_day)} bis ${fmtDate(b.to_day)}${b.note ? `, ${b.note}` : ""}`)),
        h("button", { type: "button", class: "btn btn--sm btn--danger", "aria-label": `Nachtrag ${b.count} mal löschen`, onclick: () => confirmSheet("Nachtrag löschen?", "Die Zahl zählt dann nicht mehr in Statistik und Zielen.", "Löschen", async () => {
          await guard(() => api.del(`/api/backfills/${b.id}`));
          load();
        }) }, "Löschen")))]
      : []));
  };
  const load = async () => { const d = await api.get(`/api/habits/${habit.id}/backfills`).catch(() => null); if (d) paint(d); };

  box.append(
    h("p", { class: "hint" }, "Du weißt, wie oft du etwas in einem Zeitraum gemacht hast, aber nicht mehr an welchen Tagen? Trage die Summe ein. Sie zählt in der Statistik (Gesamt, Jahr, Monat nach Enddatum) und in Monats- und Jahreszielen, jeweils nach dem Enddatum des Zeitraums. Serien und Heatmap bleiben unverändert."),
    h("div", { class: "field-grid" },
      h("div", { class: "field" }, h("label", { for: "bf-count" }, "Wie oft"), count),
      h("div", { class: "field" }, h("label", { for: "bf-from" }, "Von"), from),
      h("div", { class: "field" }, h("label", { for: "bf-to" }, "Bis"), to)),
    h("div", { class: "field" }, h("label", { for: "bf-note" }, "Notiz"), note),
    h("div", { class: "row" },
      h("button", { type: "button", class: "btn", onclick: () => { from.value = `${year}-01-01`; to.value = todayStr(); } }, "Dieses Jahr"),
      h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
        const d = await guard(() => api.post(`/api/habits/${habit.id}/backfills`, { from: from.value, to: to.value, count: Number(count.value), note: note.value }));
        if (d) { count.value = ""; note.value = ""; toast("Nachgetragen.", { kind: "ok" }); paint(d); }
      } }, "Nachtragen")),
    list);
  load();
  return box;
}
