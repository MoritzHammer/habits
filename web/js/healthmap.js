// Apple Health: Trainingsart (zum Beispiel "Traditional Strength Training") einem Habit zuordnen.
// Der Kurzbefehl lädt Trainings hoch, der Server ordnet sie danach zu (SETUP.md, Abschnitt 19).
import { api, guard } from "./api.js";
import { h, clear } from "./util.js";
import { toast } from "./ui.js";
import { haptics } from "./haptics.js";

export function healthMapPanel() {
  const box = h("div", { class: "stack-sm" });
  const paint = async () => {
    const [d, habits] = await Promise.all([api.get("/api/workout-maps").catch(() => null), api.get("/api/habits").catch(() => [])]);
    clear(box);
    if (!d) { box.append(h("p", { class: "hint" }, "Die Zuordnung konnte nicht geladen werden.")); return; }
    const active = habits.filter((x) => !x.archived);
    const type = h("input", { class: "input", id: "wm-type", list: "wm-suggest", maxLength: 60, placeholder: "Trainingsart, z. B. Traditional Strength Training", "aria-label": "Trainingsart", autocomplete: "off" });
    const list = h("datalist", { id: "wm-suggest" }, d.suggestions.map((t) => h("option", { value: t })));
    const which = h("select", { class: "input", id: "wm-habit", "aria-label": "Habit" },
      ...active.map((x) => h("option", { value: String(x.id) }, x.title)));
    box.append(
      h("p", { class: "hint" }, "Der Kurzbefehl für Apple Health schickt Trainings mit ihrer Art. Hier legst du fest, zu welchem Habit welche Art zählt, zum Beispiel Krafttraining zu Gym. Beim Hochladen werden Tage gesetzt, auch rückwirkend."),
      d.maps.length ? h("div", {}, d.maps.map((m) => h("div", { class: "stat-row" },
        h("span", { class: "panel-title" }, m.type),
        h("span", { class: "meta-label" }, `zählt für ${m.habit}`),
        h("button", { type: "button", class: "btn btn--outline btn--sm", "aria-label": `Zuordnung ${m.type} entfernen`, onclick: async () => {
          if (await guard(() => api.del(`/api/workout-maps/${m.id}`)) !== undefined) { toast("Zuordnung entfernt"); paint(); }
        } }, "Entfernen")))) : h("p", { class: "hint" }, "Noch keine Zuordnung."),
      active.length ? h("div", { class: "stack-sm" }, type, list, which,
        h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
          if (!type.value.trim()) { toast("Trainingsart eintragen"); return; }
          const r = await guard(() => api.put("/api/workout-maps", { type: type.value, habit_id: Number(which.value) }));
          if (r) { haptics.success(); toast("Zuordnung gespeichert"); paint(); }
        } }, "Zuordnen")) : h("p", { class: "hint" }, "Lege zuerst ein Habit an."));
  };
  paint();
  return box;
}
