// Tagestypen verwalten (Arbeitstag, Homeoffice, Wochenende, ...) und der Monatskalender dazu.
import { api, guard } from "./api.js";
import { h, DAY_LABELS, COLORS, colorVar, todayStr } from "./util.js";
import { toast, confirmSheet } from "./ui.js";
import { haptics } from "./haptics.js";

const MONTHS = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];

function swatches(value, onChange) {
  const box = h("div", { class: "swatches", role: "group", "aria-label": "Farbe" });
  const paint = (v) => [...box.children].forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === v)));
  COLORS.forEach((c) => box.append(h("button", { type: "button", class: "swatch", dataset: { v: c }, "aria-label": c, style: { "--sw": colorVar(c) }, onclick: () => { paint(c); onChange(c); } })));
  paint(value);
  return box;
}

export function dayTypesPanel() {
  const box = h("div", { class: "stack-sm" });
  const calBox = h("div", { class: "stack-sm" });
  let month = todayStr().slice(0, 7);

  const paintCalendar = async () => {
    const c = await api.get(`/api/day-types/calendar?month=${month}`).catch(() => null);
    if (!c) { calBox.replaceChildren(h("p", { class: "hint" }, "Nicht verfügbar.")); return; }
    const [y, m] = c.month.split("-").map(Number);
    const shift = (n) => { const d = new Date(y, m - 1 + n, 1); month = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`; paintCalendar(); };
    const seen = new Map();
    c.days.forEach((d) => { const k = d.type.system || d.type.id; if (!seen.has(k)) seen.set(k, d.type); });
    const cells = [
      ...DAY_LABELS.map((l) => h("span", { class: "cal-head" }, l)),
      ...Array.from({ length: c.first_weekday }, () => h("span", { class: "dt-day is-empty", "aria-hidden": "true" })),
      ...c.days.map((d) => h("div", { class: `dt-day${d.date === c.today ? " is-today" : ""}`, style: { "--dc": colorVar(d.type.color) }, title: `${d.date.slice(8)}. ${MONTHS[m - 1]}: ${d.type.name}`, role: "img", "aria-label": `${Number(d.date.slice(8))}. ${d.type.name}` },
        h("b", {}, String(Number(d.date.slice(8)))), h("span", { class: "dt-name" }, d.type.name))),
    ];
    calBox.replaceChildren(
      h("div", { class: "row dt-nav" },
        h("button", { type: "button", class: "btn btn--sm", "aria-label": "Vorheriger Monat", onclick: () => shift(-1) }, "←"),
        h("span", { class: "panel-title dt-month" }, `${MONTHS[m - 1]} ${y}`),
        h("button", { type: "button", class: "btn btn--sm", "aria-label": "Nächster Monat", onclick: () => shift(1) }, "→")),
      h("div", { class: "dt-grid" }, cells),
      h("div", { class: "dt-legend" }, [...seen.values()].map((t) => h("span", { class: "dt-key", style: { "--dc": colorVar(t.color) } }, t.name))),
      h("p", { class: "hint" }, "So sieht jeder Tag nach deinen aktuellen Einstellungen aus: Urlaub und Pausen zuerst, dann Feiertage und Termine aus Kalender-Abos mit passendem Suchwort, sonst der Wochentag."));
  };

  const paint = async (data) => {
    const d = data || await api.get("/api/day-types").catch(() => null);
    if (!d) { box.replaceChildren(h("p", { class: "hint" }, "Nicht verfügbar.")); return; }
    const apply = (r) => { if (r) { paint(r); paintCalendar(); } };
    const card = (t) => {
      const st = { name: t.name, color: t.color, weekdays: t.weekdays, cal_words: t.cal_words || "" };
      const save = async () => { const r = await guard(() => api.put(`/api/day-types/${t.id}`, st)); if (r) { toast("Gespeichert.", { kind: "ok" }); apply(r); } };
      const name = h("input", { class: "input", maxLength: 30, value: st.name, "aria-label": "Name des Tagestyps", onchange: () => { st.name = name.value; save(); } });
      const days = h("div", { class: "chips chips--wrap", role: "group", "aria-label": `Wochentage für ${t.name}` }, DAY_LABELS.map((l, i) => h("button", { type: "button", class: "chip", "aria-pressed": String(!!((st.weekdays >> i) & 1)), onclick: () => {
        st.weekdays ^= 1 << i;
        save();
      } }, l)));
      const words = h("input", { class: "input", maxLength: 300, value: st.cal_words, placeholder: "z. B. homeoffice, mobiles arbeiten", "aria-label": `Suchwörter für ${t.name}`, onchange: () => { st.cal_words = words.value; save(); } });
      return h("div", { class: "dt-card", style: { "--dc": colorVar(t.color) } },
        h("div", { class: "row" }, name,
          d.types.length > 1 ? h("button", { type: "button", class: "btn btn--sm btn--danger", onclick: () => confirmSheet(`${t.name} löschen?`,
            "Die Wochentage gehen an den ersten anderen Typ. Zeitfenster dieses Typs in Habits fallen weg.", "Löschen",
            async () => { apply(await guard(() => api.del(`/api/day-types/${t.id}`))); }) }, "Löschen") : null),
        swatches(t.color, (c) => { st.color = c; save(); }),
        h("div", { class: "field" }, h("span", { class: "label" }, "Wochentage"), days),
        h("div", { class: "field" }, h("span", { class: "label" }, "Erkennen im Kalender-Abo (optional)"), words));
    };
    const adder = h("input", { class: "input", maxLength: 30, placeholder: "Neuer Tagestyp, z. B. Homeoffice", "aria-label": "Name des neuen Tagestyps" });
    const holiday = h("select", { class: "input", "aria-label": "Feiertage zählen als", onchange: async () => { apply(await guard(() => api.put("/api/day-types/holiday", { type_id: Number(holiday.value) }))); } },
      ...d.types.map((t) => h("option", { value: String(t.id), selected: t.id === d.holiday_type_id }, t.name)));
    box.replaceChildren(
      h("p", { class: "hint" }, "Lege fest, welche Arten von Tagen es bei dir gibt. Jeder Wochentag gehört zu genau einem Typ. Im Habit stellst du dann Zeitfenster pro Tagestyp ein."),
      ...d.types.map(card),
      h("div", { class: "row" }, adder, h("button", { type: "button", class: "btn", onclick: async () => {
        if (!adder.value.trim()) return;
        const r = await guard(() => api.post("/api/day-types", { name: adder.value, color: COLORS[d.types.length % COLORS.length], weekdays: 0, cal_words: "" }));
        if (r) { haptics.success(); toast("Tagestyp angelegt. Ordne ihm Wochentage zu.", { kind: "ok" }); apply(r); }
      } }, "Hinzufügen")),
      h("div", { class: "field" }, h("label", {}, "Feiertage zählen als"), holiday));
  };
  paint();
  paintCalendar();
  return h("div", { class: "stack-sm" }, box, h("h3", { class: "panel-title" }, "Kalender"), calBox);
}
