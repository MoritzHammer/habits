import { api, guard } from "./api.js";
import { h, fmtDate, colorVar, pct, pctW, plural, todayStr } from "./util.js";
import { colorPicker } from "./habit-editor.js";
import { openSheet, toast } from "./ui.js";

const num = (v) => (v === "" || v == null ? null : Number(String(v).replace(",", ".")));
const fmtNum = (v) => (v == null ? "" : String(Math.round(v * 100) / 100).replace(".", ","));

/** Zeile eines Ziels mit Fortschritt (Messwert oder Gewohnheitsquote). */
export function goalRow(g, onclick) {
  const measured = g.progress != null;
  const frac = measured ? g.progress : g.rate30;
  let meta;
  if (measured) {
    const bits = [`${fmtNum(g.start_value)} bis ${fmtNum(g.target_value)} ${g.unit}`.trim()];
    if (g.target_date) bits.push(g.days_left >= 0 ? `noch ${plural(g.days_left, "Tag", "Tage")} bis ${fmtDate(g.target_date)}` : `Frist ${fmtDate(g.target_date)} vorbei`);
    meta = bits.join(", ");
  } else {
    meta = `${plural(g.habit_ids.length, "Habit", "Habits")}, letzte 30 Tage${g.target_date ? `, Ziel bis ${fmtDate(g.target_date)}` : ""}`;
  }
  const status = measured && g.on_track != null
    ? h("span", { class: `badge ${g.on_track ? "badge--ok" : "badge--err"}` }, g.on_track ? "Im Plan" : "Hinter dem Plan")
    : null;
  return h("button", { type: "button", class: "goal goal-btn", style: { "--hc": colorVar(g.color) }, onclick },
    h("span", { class: "row row--between" }, h("span", { class: "panel-title" }, g.title), h("span", { class: "num" }, measured ? `${fmtNum(g.current)} ${g.unit}`.trim() : pct(frac))),
    h("span", { class: "bar-track goal-track" },
      h("span", { class: "bar-fill", style: { width: pctW(frac) } }),
      measured && g.expected != null ? h("span", { class: "goal-pace", style: { left: pctW(g.expected) }, title: "Soll nach Zeitplan" }) : null),
    h("span", { class: "meta-label" }, meta, status ? " " : "", status));
}

/** Ziel anlegen, ändern, Messwerte eintragen. */
export function goalSheet(item, reload) {
  const state = { color: item?.color || "red" };
  const name = h("input", { class: "input", value: item?.title || "", maxLength: 60, "aria-label": "Name" });
  const date = h("input", { class: "input", type: "date", value: item?.target_date || "", "aria-label": "Zieldatum" });
  const unit = h("input", { class: "input", value: item?.unit || "", maxLength: 20, placeholder: "kg, km, Seiten", "aria-label": "Einheit" });
  const start = h("input", { class: "input", inputMode: "decimal", value: fmtNum(item?.start_value), placeholder: "z. B. 90", "aria-label": "Startwert" });
  const goal = h("input", { class: "input", inputMode: "decimal", value: fmtNum(item?.target_value), placeholder: "z. B. 85", "aria-label": "Zielwert" });
  const measure = h("div", { class: "field-grid" },
    h("div", { class: "field" }, h("label", {}, "Einheit"), unit),
    h("div", { class: "field" }, h("label", {}, "Startwert"), start),
    h("div", { class: "field" }, h("label", {}, "Zielwert"), goal));
  const valueBox = item && item.target_value != null ? valueLog(item, reload) : null;
  const close = openSheet(item ? "Ziel bearbeiten" : "Neues Ziel", [
    h("div", { class: "field" }, h("label", {}, "Name"), name),
    h("div", { class: "field" }, h("span", { class: "label" }, "Farbe"), colorPicker(state.color, (c) => { state.color = c; })),
    h("div", { class: "field" }, h("label", {}, "Bis wann (optional)"), date),
    h("p", { class: "hint" }, "Messbar machen (optional): Start- und Zielwert eintragen, zum Beispiel Gewicht von 90 auf 85 kg. Danach trägst du Messwerte ein und siehst den Fortschritt gegen den Zeitplan."),
    measure,
    valueBox,
    h("div", { class: "sheet-actions" },
      h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
        const body = { title: name.value, color: state.color, target_date: date.value || null, archived: item?.archived || false,
          unit: unit.value, start_value: num(start.value), target_value: num(goal.value), start_date: item?.start_date || null };
        if ((body.start_value == null) !== (body.target_value == null)) { toast("Bitte Start- und Zielwert angeben.", { kind: "error" }); return; }
        const ok = await guard(async () => { await (item ? api.put(`/api/goals/${item.id}`, body) : api.post("/api/goals", body)); return true; });
        if (ok) { close(); reload(); }
      } }, "Speichern"),
      item && h("button", { type: "button", class: "btn btn--danger", title: "Ziel löschen", onclick: async () => {
        const all = await guard(() => api.get("/api/habits"));
        if (!all) return;
        const linked = all.filter((x) => x.goal_id === item.id);
        if (!(await guard(async () => { await api.del(`/api/goals/${item.id}`); return true; }))) return;
        close(); reload();
        toast("Ziel gelöscht.", { actionLabel: "Rückgängig", onAction: async () => {
          const made = await guard(() => api.post("/api/goals", { title: item.title, color: item.color, target_date: item.target_date || null, archived: !!item.archived, unit: item.unit, start_value: item.start_value, target_value: item.target_value, start_date: item.start_date }));
          if (made) {
            for (const v of item.values || []) await guard(() => api.post(`/api/goals/${made.id}/values`, { day: v[0], value: v[1] }));
            for (const hb of linked) await guard(() => api.put(`/api/habits/${hb.id}`, { ...hb, goal_id: made.id }));
          }
          reload();
        } });
      } }, "Löschen")),
  ]);
}

function valueLog(item, reload) {
  const input = h("input", { class: "input", inputMode: "decimal", placeholder: `Messwert ${item.unit}`.trim(), "aria-label": "Neuer Messwert" });
  const day = h("input", { class: "input", type: "date", value: todayStr(), max: todayStr(), "aria-label": "Datum des Messwerts" });
  const list = h("div", { class: "value-list" });
  const paint = (values) => {
    list.replaceChildren(...values.slice().reverse().slice(0, 8).map(([d, v]) => h("div", { class: "row row--between value-row" },
      h("span", {}, fmtDate(d)), h("span", { class: "num" }, `${fmtNum(v)} ${item.unit}`.trim()),
      h("button", { type: "button", class: "icon-btn", title: "Messwert löschen", "aria-label": `Messwert vom ${fmtDate(d)} löschen`, onclick: async () => {
        if (await guard(async () => { await api.del(`/api/goals/${item.id}/values/${d}`); return true; })) {
          item.values = item.values.filter((x) => x[0] !== d); paint(item.values); reload();
        }
      } }, "×"))));
  };
  paint(item.values || []);
  return h("div", { class: "field value-log" }, h("span", { class: "label" }, "Messwerte"),
    h("div", { class: "row" }, day, input,
      h("button", { type: "button", class: "btn btn--sm", onclick: async () => {
        const v = num(input.value);
        if (v == null || Number.isNaN(v)) { toast("Bitte eine Zahl eingeben.", { kind: "error" }); return; }
        if (await guard(async () => { await api.post(`/api/goals/${item.id}/values`, { day: day.value, value: v }); return true; })) {
          item.values = [...(item.values || []).filter((x) => x[0] !== day.value), [day.value, v]].sort((a, b) => (a[0] < b[0] ? -1 : 1));
          input.value = ""; paint(item.values); reload();
        }
      } }, "Eintragen")),
    list);
}

// ----------------------------------------------------------- Monats- und Jahresziele

const PERIOD = { month: "Monat", year: "Jahr" };

export function periodRow(p, { onDelete } = {}) {
  const label = p.title || (p.habit_title ? p.habit_title : "Alle Habits");
  const frac = Math.min(1, p.count / p.target);
  const pace = p.remaining === 0 ? "Geschafft" : p.days_left === 0 ? `Noch ${p.remaining} offen, letzter Tag` : `Noch ${p.remaining} in ${plural(p.days_left, "Tag", "Tagen")}`;
  return h("div", { class: "goal period-goal" },
    h("div", { class: "row row--between" },
      h("span", { class: "panel-title" }, label),
      h("span", { class: "num" }, `${p.count} von ${p.target}`),
      onDelete ? h("button", { type: "button", class: "icon-btn", title: "Ziel löschen", "aria-label": `Ziel ${label} löschen`, onclick: onDelete }, "×") : null),
    h("span", { class: "bar-track goal-track" },
      h("span", { class: "bar-fill", style: { width: pctW(frac) } }),
      h("span", { class: "goal-pace", style: { left: pctW(Math.min(1, p.expected / p.target)) }, title: "Soll nach Zeitplan" })),
    h("span", { class: "meta-label" }, `Pro ${PERIOD[p.period]}${p.period_key ? ` (${p.period_key})` : ""}. ${pace}. `,
      p.remaining > 0 ? h("span", { class: `badge ${p.on_track ? "badge--ok" : "badge--err"}` }, p.on_track ? "Im Plan" : "Hinter dem Plan") : null));
}

export function periodSheet(habits, reload) {
  const kind = h("select", { class: "input", "aria-label": "Zeitraum" }, h("option", { value: "month" }, "Pro Monat"), h("option", { value: "year" }, "Pro Jahr"));
  const habit = h("select", { class: "input", "aria-label": "Habit" }, h("option", { value: "" }, "Alle Habits zusammen"),
    ...habits.filter((x) => !x.archived).map((x) => h("option", { value: x.id }, x.title)));
  const target = h("input", { class: "input", type: "number", inputMode: "numeric", min: "1", max: "10000", placeholder: "z. B. 20", "aria-label": "Anzahl Erledigungen" });
  const title = h("input", { class: "input", maxLength: 60, placeholder: "z. B. Sport", "aria-label": "Name (optional)" });
  const once = h("input", { type: "checkbox", id: "pg-once" });
  const close = openSheet("Monats- oder Jahresziel", [
    h("div", { class: "field" }, h("label", {}, "Zeitraum"), kind),
    h("div", { class: "field" }, h("label", {}, "Was zählt"), habit),
    h("div", { class: "field" }, h("label", {}, "Wie oft erledigt"), target),
    h("div", { class: "field" }, h("label", {}, "Name (optional)"), title),
    h("label", { class: "check-row", for: "pg-once" }, once, " Nur für diesen Zeitraum (sonst jeden Monat bzw. jedes Jahr)"),
    h("div", { class: "sheet-actions" }, h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
      const now = new Date();
      const key = once.checked ? (kind.value === "year" ? String(now.getFullYear()) : `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`) : null;
      const ok = await guard(async () => { await api.post("/api/period-goals", { period: kind.value, target: Number(target.value), habit_id: habit.value ? Number(habit.value) : null, period_key: key, title: title.value }); return true; });
      if (ok) { close(); reload(); }
    } }, "Speichern")),
  ]);
}

export async function removePeriod(p, reload) {
  if (!(await guard(async () => { await api.del(`/api/period-goals/${p.id}`); return true; }))) return;
  reload();
  toast("Ziel gelöscht.", { actionLabel: "Rückgängig", onAction: async () => {
    await guard(() => api.post("/api/period-goals", { period: p.period, target: p.target, habit_id: p.habit_id, period_key: p.period_key, title: p.title }));
    reload();
  } });
}
