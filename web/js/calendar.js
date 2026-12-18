import { api, guard } from "./api.js";
import { h, clear, icon, DAY_LABELS, todayStr, longDate, parseYmd, pad } from "./util.js";
import { openSheet, toast } from "./ui.js";
import { haptics } from "./haptics.js";

const MONTHS = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];

const monthOf = (str) => str.slice(0, 7);
function shift(month, n) {
  const [y, m] = month.split("-").map(Number);
  const d = new Date(y, m - 1 + n, 1, 12);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}`;
}

/** Monatsraster mit Erledigungen, Übersprungenem und Notizen. Ein Habit wählbar, sonst Summe aller. */
export function calendarSection(habits) {
  let month = monthOf(todayStr());
  let habit = "";
  const host = h("div", { class: "stack-sm" });
  const grid = h("div", { class: "cal", role: "grid" });
  const label = h("h3", { class: "panel-title cal-title" });
  const hint = h("p", { class: "hint" });

  const select = h("select", { class: "input", "aria-label": "Habit für den Kalender", onchange: (e) => { habit = e.target.value; load(); } },
    h("option", { value: "" }, "Alle Habits"),
    habits.filter((x) => !x.archived).map((x) => h("option", { value: String(x.id) }, x.title)));

  const nav = h("div", { class: "row row--between" },
    h("button", { type: "button", class: "icon-btn", "aria-label": "Vorheriger Monat", onclick: () => { month = shift(month, -1); load(); } }, icon("left")),
    label,
    h("button", { type: "button", class: "icon-btn", "aria-label": "Nächster Monat", onclick: () => { month = shift(month, 1); load(); } }, icon("right")));

  async function load() {
    const q = new URLSearchParams({ month });
    if (habit) q.set("habit", habit);
    let data;
    try { data = await api.get(`/api/calendar?${q}`); } catch (e) { hint.textContent = e.message; return; }
    const [y, m] = month.split("-").map(Number);
    label.textContent = `${MONTHS[m - 1]} ${y}`;
    clear(grid);
    DAY_LABELS.forEach((d) => grid.append(h("span", { class: "cal-head", role: "columnheader" }, d)));
    for (let i = 0; i < data.first_weekday; i++) grid.append(h("span", { class: "cal-empty" }));
    const today = todayStr();
    let doneDays = 0;
    for (let d = 1; d <= data.days_in_month; d++) {
      const key = `${month}-${pad(d)}`;
      const c = data.days[key];
      const ratio = c ? Math.min(1, c.done / Math.max(1, data.habits)) : 0;
      const level = !c || (!c.done && !c.part) ? 0 : ratio >= 1 ? 4 : ratio > 0.66 ? 3 : ratio > 0.33 ? 2 : 1;
      if (c?.done) doneDays++;
      const future = key > today;
      const cell = h("button", {
        type: "button", role: "gridcell", disabled: future,
        class: `cal-day l${level}${c?.skip && !c.done ? " is-skip" : ""}${key === today ? " is-today" : ""}`,
        "aria-label": `${longDate(key)}${c ? `, ${c.done} erledigt${c.skip ? `, ${c.skip} übersprungen` : ""}${c.note ? ", mit Notiz" : ""}` : ""}`,
        onclick: () => pick(key, c),
      }, String(d), c?.note ? h("i", { class: "cal-note", "aria-hidden": "true" }) : null);
      grid.append(cell);
    }
    hint.textContent = habit ? `${doneDays} Tage erledigt in diesem Monat` : `${doneDays} Tage mit Erledigungen. Tippen öffnet den Tag.`;
  }

  function pick(key, c) {
    if (!habit) { location.hash = key === todayStr() ? "#/" : `#/?d=${key}`; return; }
    const id = Number(habit);
    const hb = habits.find((x) => x.id === id);
    const note = h("textarea", { class: "input", rows: 3, maxLength: 500, "aria-label": "Notiz", placeholder: "Notiz" });
    const value = h("input", { class: "input", type: "number", step: "any", min: 0, "aria-label": "Wert", value: c?.value ?? "" });
    const save = async (body, msg) => {
      const ok = await guard(() => api.put(`/api/habits/${id}/check`, { date: key, ...body }));
      if (ok) { close(); haptics.tap(); if (msg) toast(msg); load(); }
    };
    const close = openSheet(`${hb.title}, ${longDate(key)}`, [
      hb.kind === "count" ? h("div", { class: "field" }, h("label", {}, `Wert${hb.unit ? ` (${hb.unit})` : ""}, Ziel ${hb.target}`), value) : null,
      h("div", { class: "field" }, h("label", {}, "Notiz"), note),
      h("div", { class: "sheet-actions" },
        h("button", { type: "button", class: "btn btn--primary", onclick: () => {
          const body = { note: note.value };
          if (hb.kind === "count") { const v = Number(String(value.value).replace(",", ".")); if (value.value !== "" && Number.isFinite(v)) body.value = v; }
          else body.done = !!c?.done;
          save(body, "Gespeichert");
        } }, "Notiz speichern"),
        hb.kind === "check" ? h("button", { type: "button", class: "btn", onclick: () => save({ done: !c?.done, note: note.value }) }, c?.done ? "Als offen markieren" : "Als erledigt markieren") : null,
        h("button", { type: "button", class: "btn", onclick: () => save(c?.skip ? { done: false, note: note.value } : { skip: true, note: note.value }) }, c?.skip ? "Überspringen aufheben" : "Überspringen")),
    ]);
    api.get(`/api/today?date=${key}`).then((t) => { const it = t.items.find((i) => i.habit.id === id); if (it) note.value = it.note || ""; }).catch(() => {});
  }

  host.append(nav, select, grid, hint);
  load();
  void parseYmd;
  return host;
}
