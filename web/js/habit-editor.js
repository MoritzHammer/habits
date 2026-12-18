import { api, guard } from "./api.js";
import { h, COLORS, colorVar, DAY_LABELS } from "./util.js";
import { openSheet, toast, confirmSheet } from "./ui.js";
import { haptics } from "./haptics.js";

const NEW = "__new";

function seg(options, value, onChange) {
  const box = h("div", { class: "seg", role: "group" });
  const paint = (v) => [...box.children].forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === v)));
  options.forEach(([v, label]) => box.append(h("button", { type: "button", dataset: { v }, onclick: () => { paint(v); onChange(v); } }, label)));
  paint(value);
  return box;
}

function dayPicker(mask, onChange) {
  const box = h("div", { class: "days", role: "group" });
  let cur = mask;
  DAY_LABELS.forEach((label, i) => {
    const b = h("button", { type: "button", "aria-pressed": String(!!(cur & (1 << i))), onclick: () => {
      cur ^= 1 << i;
      b.setAttribute("aria-pressed", String(!!(cur & (1 << i))));
      onChange(cur);
    } }, label);
    box.append(b);
  });
  return box;
}

export function colorPicker(value, onChange) {
  const box = h("div", { class: "swatches", role: "group", "aria-label": "Farbe" });
  const paint = (v) => [...box.children].forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === v)));
  COLORS.forEach((c) => box.append(h("button", { type: "button", class: "swatch", dataset: { v: c }, "aria-label": c, style: { "--sw": colorVar(c) }, onclick: () => { paint(c); onChange(c); } })));
  paint(value);
  return box;
}

/** Neues Habit (habit = null) oder bestehendes bearbeiten. */
export async function openEditor(habit, { onSaved } = {}) {
  const [cats, goals] = await Promise.all([api.get("/api/categories"), api.get("/api/goals")]);
  const f = habit
    ? { ...habit }
    : { title: "", icon: "", color: "blue", category_id: null, goal_id: null, freq: "daily", per_week: 2, weekdays: 31, reminder_time: null, reminder_days: 127, archived: false, kind: "check", target: 1, unit: "" };
  const draft = { newCategory: "", newGoal: "" };

  const title = h("input", { class: "input", id: "f-title", maxLength: 80, value: f.title, placeholder: "z. B. 10 Seiten lesen", autocomplete: "off" });
  const icon = h("input", { class: "input", id: "f-icon", maxLength: 4, value: f.icon, placeholder: "Emoji (optional)", autocomplete: "off" });

  const detail = h("div", { class: "stack-sm" });
  const paintDetail = () => {
    detail.replaceChildren();
    if (f.freq === "weekly") {
      const n = h("input", { class: "input", type: "number", min: 1, max: 7, value: f.per_week, "aria-label": "Wie oft pro Woche", oninput: () => { f.per_week = Number(n.value) || 1; } });
      detail.append(h("div", { class: "field" }, h("label", {}, "Wie oft pro Woche?"), n));
    } else if (f.freq === "weekdays") {
      detail.append(h("div", { class: "field" }, h("span", { class: "label" }, "An welchen Tagen?"), dayPicker(f.weekdays, (m) => { f.weekdays = m; })));
    }
  };

  const targetIn = h("input", { class: "input", type: "number", step: "any", min: 0, value: f.target, "aria-label": "Tagesziel", oninput: () => { f.target = Number(String(targetIn.value).replace(",", ".")) || 0; } });
  const unitIn = h("input", { class: "input", maxLength: 12, value: f.unit, placeholder: "Einheit, z. B. Seiten", "aria-label": "Einheit", oninput: () => { f.unit = unitIn.value; } });
  const countBox = h("div", { class: "field", hidden: f.kind !== "count" }, h("span", { class: "label" }, "Tagesziel"), h("div", { class: "row" }, targetIn, unitIn));

  const select = (items, value, labelKey, newLabel) => {
    const sel = h("select", { class: "input" },
      h("option", { value: "" }, "Keine"),
      ...items.map((i) => h("option", { value: String(i.id), selected: i.id === value }, i[labelKey])),
      h("option", { value: NEW }, newLabel));
    return sel;
  };
  const catSel = select(cats, f.category_id, "name", "Neue Kategorie anlegen");
  const goalSel = select(goals.filter((g) => !g.archived || g.id === f.goal_id), f.goal_id, "title", "Neues Ziel anlegen");
  const catNew = h("input", { class: "input", placeholder: "Name der Kategorie", hidden: true, maxLength: 60 });
  const goalNew = h("input", { class: "input", placeholder: "Name des Ziels", hidden: true, maxLength: 60 });
  catSel.addEventListener("change", () => { catNew.hidden = catSel.value !== NEW; if (!catNew.hidden) catNew.focus(); });
  goalSel.addEventListener("change", () => { goalNew.hidden = goalSel.value !== NEW; if (!goalNew.hidden) goalNew.focus(); });

  const time = h("input", { class: "input", type: "time", value: f.reminder_time || "", "aria-label": "Uhrzeit der Erinnerung" });
  const remDays = h("div", { class: "field", hidden: !f.reminder_time }, h("span", { class: "label" }, "Erinnern an"), dayPicker(f.reminder_days, (m) => { f.reminder_days = m; }));
  time.addEventListener("input", () => { remDays.hidden = !time.value; });

  const body = [
    h("div", { class: "field" }, h("label", { for: "f-title" }, "Name"), title),
    h("div", { class: "field" }, h("span", { class: "label" }, "Farbe"), colorPicker(f.color, (c) => { f.color = c; })),
    h("div", { class: "field" }, h("label", { for: "f-icon" }, "Symbol"), icon),
    h("div", { class: "field" }, h("span", { class: "label" }, "Art"),
      seg([["check", "Ja / Nein"], ["count", "Zahl"]], f.kind, (v) => { f.kind = v; countBox.hidden = v !== "count"; if (v === "count" && !(f.target > 0)) { f.target = 1; targetIn.value = 1; } }), countBox),
    h("div", { class: "field" }, h("span", { class: "label" }, "Rhythmus"),
      seg([["daily", "Täglich"], ["weekly", "X pro Woche"], ["weekdays", "Wochentage"]], f.freq, (v) => { f.freq = v; paintDetail(); }), detail),
    h("div", { class: "field" }, h("label", {}, "Kategorie"), catSel, catNew),
    h("div", { class: "field" }, h("label", {}, "Größeres Ziel"), goalSel, goalNew),
    h("div", { class: "field" }, h("label", {}, "Erinnerung im Radicale-Kalender"), time,
      h("p", { class: "hint" }, "Leer lassen für keine Erinnerung. Der Termin wird automatisch angelegt und aktuell gehalten.")),
    remDays,
  ];
  paintDetail();

  const save = h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
    save.disabled = true;
    const ok = await guard(async () => {
      let category_id = catSel.value === NEW ? null : catSel.value ? Number(catSel.value) : null;
      let goal_id = goalSel.value === NEW ? null : goalSel.value ? Number(goalSel.value) : null;
      if (catSel.value === NEW && catNew.value.trim()) category_id = (await api.post("/api/categories", { name: catNew.value, color: f.color })).id;
      if (goalSel.value === NEW && goalNew.value.trim()) goal_id = (await api.post("/api/goals", { title: goalNew.value, color: f.color })).id;
      const payload = { ...f, title: title.value, icon: icon.value, category_id, goal_id, reminder_time: time.value || null };
      if (habit) await api.put(`/api/habits/${habit.id}`, payload);
      else await api.post("/api/habits", payload);
      return true;
    });
    save.disabled = false;
    if (ok) {
      haptics.success();
      close();
      toast(habit ? "Gespeichert" : "Habit angelegt");
      onSaved?.();
    }
  } }, "Speichern");

  const actions = [save];
  if (habit) {
    actions.push(h("button", { type: "button", class: "btn", onclick: async () => {
      await guard(() => api.put(`/api/habits/${habit.id}`, { ...habit, archived: !habit.archived }));
      close();
      onSaved?.();
    } }, habit.archived ? "Wieder aktivieren" : "Archivieren"));
    actions.push(h("button", { type: "button", class: "btn btn--danger", onclick: () => {
      confirmSheet("Habit löschen?", "Alle Einträge und die Statistik dazu gehen verloren. Archivieren behält sie.", "Endgültig löschen", async () => {
        await guard(() => api.del(`/api/habits/${habit.id}`));
        close();
        toast("Gelöscht");
        onSaved?.();
      });
    } }, "Löschen"));
  }
  body.push(h("div", { class: "sheet-actions" }, ...actions));
  const close = openSheet(habit ? "Habit bearbeiten" : "Neues Habit", body);
}
