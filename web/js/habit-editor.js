import { api, guard } from "./api.js";
import { h, icon as svgIcon, COLORS, colorVar, DAY_LABELS, addDays, todayStr } from "./util.js";
import { openSheet, toast, confirmSheet } from "./ui.js";
import { backfillBox } from "./backfill.js";
import { haptics } from "./haptics.js";
import { motivationFields } from "./motivation-fields.js";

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

const COLOR_LABELS = { red: "Rot", blue: "Blau", yellow: "Gelb", green: "Grün", ink: "Schwarz" };

export function colorPicker(value, onChange) {
  const box = h("div", { class: "swatches", role: "group", "aria-label": "Farbe" });
  const paint = (v) => [...box.children].forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === v)));
  COLORS.forEach((c) => box.append(h("button", { type: "button", class: "swatch", dataset: { v: c }, "aria-label": COLOR_LABELS[c] || c, style: { "--sw": colorVar(c) }, onclick: () => { paint(c); onChange(c); } })));
  paint(value);
  return box;
}

/** Neues Habit (habit = null) oder bestehendes bearbeiten. */
export async function openEditor(habit, { onSaved } = {}) {
  let cats, goals, st, all, dt;
  try {
    [cats, goals, st, all, dt] = await Promise.all([api.get("/api/categories"), api.get("/api/goals"), api.get("/api/settings"), api.get("/api/habits"), api.get("/api/day-types")]);
  } catch (e) {
    toast(e.message || "Editor konnte nicht geladen werden.", { kind: "error" });
    return;
  }
  const f = habit
    ? { ...habit, windows: (habit.windows || []).map((w) => ({ ...w })), steps: [...(habit.steps || [])] }
    : { title: "", icon: "", color: "blue", category_id: null, goal_id: null, freq: "daily", per_week: 2, weekdays: 31, reminder_time: st.default_reminder_time || null, reminder_days: 127, archived: false, kind: "check", target: 1, unit: "", reminder_extra: "", reminder_lead: st.default_reminder_lead || 0, remind_via: "all", after_id: null, windows: [], nudge: true, mode: "build", minimal: "", minimal_target: null, priority: "must", interval_days: 0, end_date: null, steps: [] };
  if (f.interval_days >= 2 && f.freq === "daily") f.freq = "interval";
  const mot = await motivationFields(habit);
  const draft = { newCategory: "", newGoal: "" };

  const title = h("input", { class: "input", id: "f-title", maxLength: 80, value: f.title, placeholder: "z. B. 10 Seiten lesen", autocomplete: "off" });
  const icon = h("input", { class: "input", id: "f-icon", maxLength: 4, value: f.icon, placeholder: "Emoji (optional)", autocomplete: "off" });

  const detail = h("div", { class: "stack-sm" });
  const paintDetail = () => {
    detail.replaceChildren();
    if (f.freq === "interval") {
      const iv = h("input", { class: "input", id: "f-interval", type: "number", min: 2, max: 365, value: f.interval_days >= 2 ? f.interval_days : 2, "aria-label": "Alle wie viele Tage", oninput: () => { f.interval_days = Math.max(2, Number(iv.value) || 2); } });
      detail.append(h("div", { class: "field" }, h("label", { for: "f-interval" }, "Alle wie viele Tage?"), iv));
    } else if (f.freq === "weekly") {
      const n = h("input", { class: "input", id: "f-per-week", type: "number", min: 1, max: 7, value: f.per_week, "aria-label": "Wie oft pro Woche", oninput: () => { f.per_week = Number(n.value) || 1; } });
      detail.append(h("div", { class: "field" }, h("label", { for: "f-per-week" }, "Wie oft pro Woche?"), n));
    } else if (f.freq === "weekdays") {
      detail.append(h("div", { class: "field" }, h("span", { class: "label" }, "An welchen Tagen?"), dayPicker(f.weekdays, (m) => { f.weekdays = m; })));
    }
  };

  const targetIn = h("input", { class: "input", type: "number", step: "any", min: 0, value: f.target, "aria-label": "Tagesziel", oninput: () => { f.target = Number(String(targetIn.value).replace(",", ".")) || 0; } });
  const unitIn = h("input", { class: "input", maxLength: 12, value: f.unit, placeholder: "Einheit, z. B. Seiten", "aria-label": "Einheit", oninput: () => { f.unit = unitIn.value; } });
  const targetLabel = h("span", { class: "label" }, "Tagesziel");
  const countBox = h("div", { class: "field", hidden: f.kind !== "count" }, targetLabel, h("div", { class: "row" }, targetIn, unitIn));
  // Minimalversion: Text bei Ja/Nein, Mindestwert bei Zahl. Beim Abbauen entfällt sie.
  const minText = h("input", { class: "input", id: "f-min", maxLength: 60, value: f.minimal || "", placeholder: "z. B. Nur 5 Minuten", "aria-label": "Minimalversion", oninput: () => { f.minimal = minText.value; } });
  const minNum = h("input", { class: "input", id: "f-minnum", type: "number", step: "any", min: 0, value: f.minimal_target ?? "", placeholder: "z. B. 3", "aria-label": "Mindestwert", oninput: () => { const v = Number(String(minNum.value).replace(",", ".")); f.minimal_target = v > 0 ? v : null; } });
  const minLabel = h("label", { for: "f-min" }, "Minimalversion (optional)");
  const minHint = h("p", { class: "hint" });
  const minBox = h("div", { class: "field" }, minLabel, minText, minNum, minHint);
  const paintMode = () => {
    const quit = f.mode === "quit";
    const count = f.kind === "count";
    targetLabel.textContent = quit ? "Höchstens pro Tag" : "Tagesziel";
    minBox.hidden = quit;
    minText.hidden = count;
    minNum.hidden = !count;
    minLabel.textContent = count ? "Mindestwert (optional)" : "Minimalversion (optional)";
    minLabel.htmlFor = count ? "f-minnum" : "f-min";
    minHint.textContent = count
      ? "Ab diesem Wert zählt der Tag als geschafft, auch wenn das Ziel nicht erreicht ist. Er wird als Minimalversion markiert."
      : "Eine kleinere Variante für schlechte Tage. Sie zählt als erledigt und hält die Serie, wird aber markiert.";
  };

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

  const chainSel = h("select", { class: "input", "aria-label": "Kommt nach", onchange: () => { f.after_id = chainSel.value ? Number(chainSel.value) : null; } },
    h("option", { value: "" }, "Nichts, steht für sich"),
    ...all.filter((x) => !x.archived && (!habit || x.id !== habit.id)).map((x) => h("option", { value: String(x.id), selected: x.id === f.after_id }, x.title)));

  const shareBox = h("div", { class: "stack-sm" });
  const paintShare = async () => {
    shareBox.replaceChildren();
    if (!habit) { shareBox.append(h("p", { class: "hint" }, "Gemeinsame Habits lassen sich nach dem Speichern teilen.")); return; }
    if (!habit.share_code) {
      shareBox.append(h("p", { class: "hint" }, "Andere Personen mit Zugang zur App können beitreten. Jede Person führt ihre eigene Kopie, sichtbar sind nur Name, Serie und ob heute erledigt ist."),
        h("button", { type: "button", class: "btn", onclick: async () => {
          const r = await guard(() => api.post(`/api/habits/${habit.id}/share`));
          if (r) { habit.share_code = r.code; paintShare(); }
        } }, "Teilen"));
      return;
    }
    const members = await api.get(`/api/habits/${habit.id}/members`).catch(() => []);
    shareBox.append(
      h("div", { class: "token-box", "aria-label": "Einladungscode" }, habit.share_code),
      h("p", { class: "hint" }, `${members.length} ${members.length === 1 ? "Person" : "Personen"} dabei. Den Code unter Habits, "Mit Code beitreten" eingeben.`),
      h("div", { class: "sheet-actions", style: { "margin-top": "0" } },
        h("button", { type: "button", class: "btn", onclick: async () => { try { await navigator.clipboard.writeText(habit.share_code); toast("Code kopiert"); } catch { toast("Kopieren nicht möglich"); } } }, "Code kopieren"),
        h("button", { type: "button", class: "btn btn--danger", onclick: async () => {
          if (await guard(async () => { await api.del(`/api/habits/${habit.id}/share`); return true; })) { habit.share_code = null; paintShare(); }
        } }, "Teilen beenden")));
  };
  paintShare();

  const pubBox = h("div", { class: "stack-sm" });
  if (!habit) pubBox.append(h("p", { class: "hint" }, "Nach dem Speichern lässt sich das Habit im öffentlichen Profil zeigen."));
  else {
    const fieldsBox = h("div", { class: "stack-sm" });
    const FIELDS = [["streak", "Serie", "Aktuelle und beste Serie"], ["strength", "Stärke", "Wie stabil die Gewohnheit ist"], ["activity", "Aktivität", "Erledigte Tage der letzten 12 Wochen"], ["adopt", "Übernehmen erlauben", "Andere können eine Kopie anlegen"]];
    const paintFields = async () => {
      fieldsBox.replaceChildren();
      if (!habit.is_public) return;
      const cur = await api.get(`/api/habits/${habit.id}/public`).catch(() => null);
      if (!cur) return;
      fieldsBox.append(h("span", { class: "label" }, "Was andere sehen"), FIELDS.map(([k, label, hint]) => {
        const box = h("input", { type: "checkbox", role: "switch", checked: !!cur.fields[k], onchange: async () => {
          const r = await guard(() => api.put(`/api/habits/${habit.id}/public`, { fields: { [k]: box.checked } }));
          if (r) cur.fields = r.fields; else box.checked = !!cur.fields[k];
        } });
        return h("label", { class: "switch" }, h("span", {}, h("span", { class: "panel-title" }, label), h("br"), h("span", { class: "meta-label" }, hint)), box);
      }), h("p", { class: "hint" }, "Der Titel ist immer sichtbar, solange das Habit freigegeben ist."));
    };
    const sw = h("input", { type: "checkbox", role: "switch", checked: !!habit.is_public, onchange: async () => {
      const r = await guard(() => api.put(`/api/habits/${habit.id}/public`, { public: sw.checked }));
      if (r) habit.is_public = r.public; else sw.checked = !!habit.is_public;
      paintFields();
    } });
    pubBox.append(h("label", { class: "switch" }, h("span", {}, h("span", { class: "panel-title" }, "Im öffentlichen Profil zeigen"), h("br"), h("span", { class: "meta-label" }, "Du bestimmst unten, welche Angaben sichtbar sind")), sw), fieldsBox);
    paintFields();
  }

  const time = h("input", { class: "input", type: "time", value: f.reminder_time || "", "aria-label": "Uhrzeit der Erinnerung" });
  let extras = (f.reminder_extra || "").split(",").filter(Boolean);
  const extraBox = h("div", { class: "stack-sm" });
  const paintExtras = () => {
    extraBox.replaceChildren();
    extras.forEach((t, i) => extraBox.append(h("div", { class: "row" },
      h("input", { class: "input", type: "time", value: t, "aria-label": `Zusätzliche Zeit ${i + 1}`, oninput: (e) => { extras[i] = e.target.value; } }),
      h("button", { type: "button", class: "icon-btn", "aria-label": "Zeit entfernen", onclick: () => { extras.splice(i, 1); paintExtras(); } }, svgIcon("close")))));
    if (extras.length < 3) extraBox.append(h("button", { type: "button", class: "btn btn--sm", onclick: () => { extras.push("12:00"); paintExtras(); } }, "Weitere Zeit hinzufügen"));
  };
  paintExtras();
  const lead = h("select", { class: "input", "aria-label": "Vorlaufzeit", onchange: () => { f.reminder_lead = Number(lead.value); } },
    ...[[0, "Zur Uhrzeit"], [5, "5 Minuten vorher"], [10, "10 Minuten vorher"], [15, "15 Minuten vorher"], [30, "30 Minuten vorher"], [60, "1 Stunde vorher"]]
      .map(([v, l]) => h("option", { value: String(v), selected: v === f.reminder_lead }, l)));
  if (!f.remind_via) f.remind_via = "all";
  const via = h("select", { class: "input", "aria-label": "Zustellweg", onchange: () => { f.remind_via = via.value; } },
    ...[["all", "Alle eingerichteten Wege"], ["calendar", "Nur Erinnerungen (Radicale)"], ["app", "Nur Push und ntfy"]]
      .map(([v, l]) => h("option", { value: v, selected: v === f.remind_via }, l)));
  const remMore = h("div", { class: "stack-sm", hidden: !f.reminder_time },
    h("div", { class: "field" }, h("label", {}, "Wann genau erinnern?"), lead),
    h("div", { class: "field" }, h("label", {}, "Wie erinnern?"), via,
      h("p", { class: "hint" }, "Mit „Alle“ klingelt ein Habit auf jedem Weg, den du eingerichtet hast. Wähle einen Weg, damit nichts doppelt kommt.")),
    h("div", { class: "field" }, h("span", { class: "label" }, "Weitere Zeiten am Tag"), extraBox));
  const remDays = h("div", { class: "field", hidden: !f.reminder_time }, h("span", { class: "label" }, "Erinnern an"), dayPicker(f.reminder_days, (m) => { f.reminder_days = m; }));
  time.addEventListener("input", () => { remDays.hidden = !time.value; remMore.hidden = !time.value; });

  // Tagestypen und optionales Zeitfenster. Leer = gilt an jedem Tag.
  const win = (t) => f.windows.find((w) => w.day_type_id === t.id);
  const allEqual = f.windows.length <= 1 || f.windows.every((w) => w.from === f.windows[0].from && (w.to || "") === (f.windows[0].to || ""));
  let customTimes = !allEqual;
  const shared = { from: f.windows[0]?.from || "", to: f.windows[0]?.to || "" };
  const syncShared = () => {
    const fromVal = shared.from || time.value || "08:00";
    f.windows = f.windows.map((w) => ({ day_type_id: w.day_type_id, from: fromVal, to: shared.to || null }));
  };
  const routineChips = h("div", { class: "chips chips--wrap", role: "group", "aria-label": "Tagestypen" });
  const fromIn = h("input", { class: "input", type: "time", id: "f-win-from", value: shared.from, "aria-label": "Zeitfenster von", oninput: () => {
    shared.from = fromIn.value;
    if (!f.windows.length && shared.from) f.windows = dt.types.map((t) => ({ day_type_id: t.id, from: shared.from, to: shared.to || null }));
    else syncShared();
  } });
  const toIn = h("input", { class: "input", type: "time", id: "f-win-to", value: shared.to, "aria-label": "Zeitfenster bis", oninput: () => {
    shared.to = toIn.value;
    if (!f.windows.length && (shared.from || shared.to)) f.windows = dt.types.map((t) => ({ day_type_id: t.id, from: shared.from || time.value || "08:00", to: shared.to || null }));
    else syncShared();
  } });
  const customBox = h("div", { class: "stack-sm", hidden: !customTimes });
  const paintCustom = () => {
    customBox.replaceChildren(
      ...dt.types.map((t) => {
        const cur = win(t);
        const fEl = h("input", { class: "input", type: "time", value: cur?.from || "", "aria-label": `${t.name}, von`, oninput: () => {
          if (!fEl.value) f.windows = f.windows.filter((w) => w.day_type_id !== t.id);
          else if (win(t)) win(t).from = fEl.value;
          else f.windows.push({ day_type_id: t.id, from: fEl.value, to: tEl.value || null });
        } });
        const tEl = h("input", { class: "input", type: "time", value: cur?.to || "", "aria-label": `${t.name}, bis`, oninput: () => {
          if (win(t)) win(t).to = tEl.value || null;
        } });
        return h("div", { class: "row" }, h("span", { class: "panel-title routine-label" }, t.name), fEl, h("span", { class: "meta-label" }, "bis"), tEl);
      }),
    );
  };
  const simpleBox = h("div", { class: "stack-sm", hidden: customTimes },
    routineChips,
    h("div", { class: "field" }, h("label", { for: "f-win-from" }, "Zeitfenster (optional)"),
      h("div", { class: "row" }, fromIn, h("span", { class: "meta-label" }, "bis"), toIn)));
  const paintChips = () => {
    const isAll = f.windows.length === 0;
    routineChips.replaceChildren(
      h("button", { type: "button", class: "chip", "aria-pressed": String(isAll), onclick: () => {
        f.windows = [];
        shared.from = "";
        shared.to = "";
        fromIn.value = "";
        toIn.value = "";
        paintChips();
      } }, "Alle Tage"),
      ...dt.types.map((t) => h("button", { type: "button", class: "chip", "aria-pressed": String(!!win(t)), onclick: () => {
        if (win(t)) {
          f.windows = f.windows.filter((w) => w.day_type_id !== t.id);
        } else {
          f.windows.push({ day_type_id: t.id, from: shared.from || time.value || "08:00", to: shared.to || null });
        }
        paintChips();
      } }, t.name)),
    );
  };
  paintChips();
  if (customTimes) paintCustom();
  const modeToggle = dt.types.length > 1 ? h("button", { type: "button", class: "btn btn--sm btn--outline", onclick: () => {
    customTimes = !customTimes;
    simpleBox.hidden = customTimes;
    customBox.hidden = !customTimes;
    modeToggle.textContent = customTimes ? "Einfach (eine Zeit für alle)" : "Zeiten je Tagestyp anpassen";
    if (customTimes) paintCustom();
    else {
      shared.from = f.windows[0]?.from || "";
      shared.to = f.windows[0]?.to || "";
      fromIn.value = shared.from;
      toIn.value = shared.to;
      syncShared();
      paintChips();
    }
  } }, customTimes ? "Einfach (eine Zeit für alle)" : "Zeiten je Tagestyp anpassen") : null;
  const nudgeSw = h("input", { type: "checkbox", role: "switch", checked: !!f.nudge, onchange: () => { f.nudge = nudgeSw.checked; } });
  const routineBox = h("div", { class: "stack-sm" },
    simpleBox,
    customBox,
    modeToggle,
    h("p", { class: "hint" }, "Leer heißt: gilt jeden Tag. Wählst du einzelne Tagestypen oder eine Uhrzeit, erscheint das Habit nur dann (im Tagesplan nach Uhrzeit sortiert)."),
    h("label", { class: "switch" }, h("span", {}, h("span", { class: "panel-title" }, "Nachfragen, wenn offen"), h("br"), h("span", { class: "meta-label" }, "Zeit einstellbar unter Mehr")), nudgeSw));

  const endIn = h("input", { class: "input", id: "f-end", type: "date", value: f.end_date || "", "aria-label": "Enddatum" });
  const stepsIn = h("textarea", { class: "input", id: "f-steps", rows: 3, value: (f.steps || []).join("\n"), placeholder: "Ein Schritt pro Zeile (optional)", "aria-label": "Checkliste" });
  stepsIn.value = (f.steps || []).join("\n");

  paintMode();
  const section = (label, ...kids) => h("details", { class: "archive" },
    h("summary", { class: "panel-title" }, label),
    h("div", { class: "stack-sm", style: { "padding-bottom": ".75rem" } }, ...kids));
  const body = [
    h("div", { class: "field" }, h("label", { for: "f-title" }, "Name"), title),
    h("div", { class: "field" }, h("span", { class: "label" }, "Farbe"), colorPicker(f.color, (c) => { f.color = c; })),
    h("div", { class: "field" }, h("label", { for: "f-icon" }, "Symbol"), icon),
    h("div", { class: "field" }, h("span", { class: "label" }, "Art"),
      seg([["check", "Ja / Nein"], ["count", "Zahl"]], f.kind, (v) => { f.kind = v; countBox.hidden = v !== "count"; if (v === "count" && !(f.target > 0)) { f.target = 1; targetIn.value = 1; } paintMode(); }), countBox),
    h("div", { class: "field" }, h("span", { class: "label" }, "Rhythmus"),
      seg([["daily", "Täglich"], ["interval", "Alle X Tage"], ["weekly", "X pro Woche"], ["weekdays", "Wochentage"]], f.freq, (v) => {
        f.freq = v;
        if (v === "interval" && !(f.interval_days >= 2)) f.interval_days = 2;
        else if (v !== "interval") f.interval_days = 0;
        paintDetail();
      }), detail),
    section("Checkliste & Zeitrahmen",
      h("div", { class: "field" }, h("label", { for: "f-steps" }, "Checkliste (optional)"), stepsIn),
      h("div", { class: "field" }, h("label", { for: "f-end" }, "Enddatum (optional)"),
        h("div", { class: "row" }, endIn, h("button", { type: "button", class: "btn btn--sm btn--outline", onclick: () => { endIn.value = addDays(todayStr(), 29); } }, "30 Tage"))),
      h("div", { class: "field" }, h("span", { class: "label" }, "Richtung"),
        seg([["build", "Aufbauen"], ["quit", "Abbauen"]], f.mode || "build", (v) => { f.mode = v; paintMode(); }),
        h("p", { class: "hint" }, "Abbauen heißt: du willst etwas weniger oder gar nicht tun. Du hakst ab, wenn du es heute geschafft hast. Bei Zahlen ist das Ziel eine Obergrenze."), minBox)),
    section("Ordnung & Ziele",
      h("div", { class: "field" }, h("span", { class: "label" }, "Priorität"),
        seg([["must", "Auf jeden Fall"], ["should", "Sollte"], ["nice", "Wäre schön"]], f.priority || "must", (v) => { f.priority = v; }),
        h("p", { class: "hint" }, "Bestimmt die Reihenfolge. Nur „Auf jeden Fall“ und „Sollte“ zählen in Serien, „Wäre schön“ nicht.")),
      h("div", { class: "field" }, h("label", {}, "Kategorie"), catSel, catNew),
      h("div", { class: "field" }, h("label", {}, "Kommt nach (Kette)"), chainSel,
        h("p", { class: "hint" }, "In der Übersicht steht das Habit direkt unter dem davor, nach dem Abhaken kommt ein Hinweis auf den nächsten Schritt.")),
      h("div", { class: "field" }, h("label", {}, "Größeres Ziel"), goalSel, goalNew)),
    section("Erinnerungen & Routine",
      h("div", { class: "field" }, h("label", {}, "Erinnerung im Radicale-Kalender"), time,
        h("p", { class: "hint" }, "Leer lassen für keine Erinnerung. Der Termin wird automatisch angelegt und aktuell gehalten.")),
      remMore,
      remDays,
      h("div", { class: "field" }, h("span", { class: "label" }, "Tagesroutine"), routineBox)),
    section("Motivation & Teilen",
      h("div", { class: "field" }, h("span", { class: "label" }, "Motivation"), mot.el),
      h("div", { class: "field" }, h("span", { class: "label" }, "Gemeinsam"), shareBox),
      h("div", { class: "field" }, h("span", { class: "label" }, "Öffentlich"), pubBox),
      ...(habit ? [h("div", { class: "field" }, h("span", { class: "label" }, "Summe nachtragen"), backfillBox(habit))] : [])),
  ];
  paintDetail();

  const save = h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
    save.disabled = true;
    const ok = await guard(async () => {
      let category_id = catSel.value === NEW ? null : catSel.value ? Number(catSel.value) : null;
      let goal_id = goalSel.value === NEW ? null : goalSel.value ? Number(goalSel.value) : null;
      if (catSel.value === NEW && catNew.value.trim()) category_id = (await api.post("/api/categories", { name: catNew.value, color: f.color })).id;
      if (goalSel.value === NEW && goalNew.value.trim()) goal_id = (await api.post("/api/goals", { title: goalNew.value, color: f.color })).id;
      const steps = stepsIn.value.split("\n").map((s) => s.trim()).filter(Boolean).slice(0, 20);
      const payload = { ...f, title: title.value, icon: icon.value, category_id, goal_id, end_date: endIn.value || null, steps, reminder_time: time.value || null, reminder_extra: extras.filter(Boolean).join(",") };
      let saved = habit;
      if (habit) await api.put(`/api/habits/${habit.id}`, payload);
      else saved = await api.post("/api/habits", payload);
      if (saved?.id) await mot.save(saved.id);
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
