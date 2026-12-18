import { api, guard } from "./api.js";
import { h, errorBox, fmtDate, clear, pageHead, colorVar, rhythmLabel, pct, pctW, plural } from "./util.js";
import { openEditor, colorPicker } from "./habit-editor.js";
import { openSheet, toast, confirmSheet } from "./ui.js";
import { goalRow, goalSheet, periodRow, periodSheet, removePeriod } from "./goals.js";

function syncBadge(hb) {
  if (!hb.reminder_time) return null;
  const map = { ok: ["Im Kalender", "badge--ok"], pending: ["Wird gesendet", ""], error: ["Kalenderfehler", "badge--err"], nocal: ["Kein Kalender", "badge--err"], off: ["Nicht gesendet", ""] };
  const [text, cls] = map[hb.sync_status] || map.off;
  const badge = h("span", { class: `badge ${cls}`, title: hb.sync_error || "" }, text);
  return badge;
}

function editNamed(kind, item, reload) {
  if (kind === "goal") { goalSheet(item, reload); return; }
  const isGoal = false;
  const state = { color: item?.color || "red" };
  const name = h("input", { class: "input", value: (isGoal ? item?.title : item?.name) || "", maxLength: 60, "aria-label": "Name" });
  const target = isGoal ? h("input", { class: "input", type: "date", value: item?.target_date || "", "aria-label": "Zieldatum" }) : null;
  const url = `/api/${isGoal ? "goals" : "categories"}`;
  const close = openSheet(isGoal ? (item ? "Ziel bearbeiten" : "Neues Ziel") : item ? "Kategorie bearbeiten" : "Neue Kategorie", [
    h("div", { class: "field" }, h("label", {}, "Name"), name),
    h("div", { class: "field" }, h("span", { class: "label" }, "Farbe"), colorPicker(state.color, (c) => { state.color = c; })),
    isGoal && h("div", { class: "field" }, h("label", {}, "Bis wann (optional)"), target),
    h("div", { class: "sheet-actions" },
      h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
        const body = isGoal ? { title: name.value, color: state.color, target_date: target.value || null, archived: item?.archived || false } : { name: name.value, color: state.color };
        const ok = await guard(async () => { await (item ? api.put(`${url}/${item.id}`, body) : api.post(url, body)); return true; });
        if (ok) { close(); reload(); }
      } }, "Speichern"),
      item && h("button", { type: "button", class: "btn btn--danger", title: isGoal ? "Ziel löschen" : "Kategorie löschen", onclick: async () => {
        const all = await guard(() => api.get("/api/habits"));
        if (!all) return;
        const linked = all.filter((x) => (isGoal ? x.goal_id : x.category_id) === item.id);
        if (!(await guard(async () => { await api.del(`${url}/${item.id}`); return true; }))) return;
        close(); reload();
        toast(isGoal ? "Ziel gelöscht." : "Kategorie gelöscht.", { action: "Rückgängig", onAction: async () => {
          const made = await guard(() => api.post(url, isGoal ? { title: item.title, color: item.color, target_date: item.target_date || null, archived: !!item.archived } : { name: item.name, color: item.color }));
          if (made) for (const hb of linked) await guard(() => api.put(`/api/habits/${hb.id}`, { ...hb, [isGoal ? "goal_id" : "category_id"]: made.id }));
          reload();
        } });
      } }, isGoal ? "Ziel löschen" : "Kategorie löschen"),
    ),
  ]);
}

export async function renderHabits(root, params) {
  const load = () => renderHabits(root, new URLSearchParams());
  let habits, cats, goals, periods;
  try {
    [habits, cats, goals, periods] = await Promise.all([api.get("/api/habits"), api.get("/api/categories"), api.get("/api/goals"), api.get("/api/period-goals")]);
  } catch (e) {
    errorBox(root, e, () => renderHabits(root, new URLSearchParams()));
    return;
  }
  const active = habits.filter((x) => !x.archived);
  const archived = habits.filter((x) => x.archived);

  const row = (hb) => h("button", { type: "button", class: "line-row", style: { "--hc": colorVar(hb.color) }, onclick: () => openEditor(hb, { onSaved: load }) },
    h("span", { class: "dot", "aria-hidden": "true" }, hb.icon),
    h("span", {}, h("span", { class: "panel-title" }, hb.title), h("br"), h("span", { class: "meta-label" }, `${rhythmLabel(hb)}${hb.reminder_time ? `, ${hb.reminder_time} Uhr` : ""}`)),
    syncBadge(hb));

  const groups = [];
  for (const c of cats) {
    const mine = active.filter((x) => x.category_id === c.id);
    groups.push(h("section", { class: "panel", style: { "--hc": colorVar(c.color) } },
      h("div", { class: "row row--between group-title" },
        h("h3", { class: "shelf-title" }, c.name),
        h("button", { type: "button", class: "btn btn--sm", onclick: () => editNamed("category", c, load) }, "Ändern")),
      mine.length ? mine.map(row) : h("p", { class: "hint" }, "Noch leer.")));
  }
  const loose = active.filter((x) => !cats.some((c) => c.id === x.category_id));
  if (loose.length || !cats.length) {
    groups.push(h("section", { class: "panel" }, cats.length ? h("h3", { class: "shelf-title group-title" }, "Ohne Kategorie") : null, loose.map(row)));
  }

  const goalList = goals.filter((g) => !g.archived).map((g) => goalRow(g, () => goalSheet(g, load)));
  const periodList = periods.map((p) => periodRow(p, { onDelete: () => removePeriod(p, load) }));

  clear(root).append(
    pageHead(`${active.length} aktiv`, "Habits", [
      h("button", { type: "button", class: "btn btn--outline", title: "Mit Einladungscode beitreten", onclick: () => joinSheet(load) }, "Mit Code beitreten"),
      h("button", { type: "button", class: "btn btn--accent", title: "Neues Habit anlegen", onclick: () => openEditor(null, { onSaved: load }) }, "+ Habit")]),
    h("div", { class: "stack" },
      h("div", { class: "page-grid page-grid--2" }, groups),
      h("div", { class: "page-grid page-grid--2" },
        h("section", { class: "panel", id: "goals-panel" },
          h("div", { class: "row row--between group-title" }, h("h2", { class: "shelf-title" }, "Ziele"),
            h("button", { type: "button", class: "btn btn--sm", onclick: () => editNamed("goal", null, load) }, "Neues Ziel")),
          goalList.length ? goalList : h("p", { class: "hint" }, "Ziele bündeln Habits zu etwas Größerem, etwa einem Halbmarathon. Mit Start- und Zielwert wird daraus ein messbarer Fortschritt, etwa Abnehmen von 90 auf 85 kg bis Sommer.")),
        h("section", { class: "panel", id: "period-panel" },
          h("div", { class: "row row--between group-title" }, h("h2", { class: "shelf-title" }, "Monats- und Jahresziele"),
            h("button", { type: "button", class: "btn btn--sm", onclick: () => periodSheet(habits, load) }, "Neues Ziel")),
          periodList.length ? periodList : h("p", { class: "hint" }, "Zum Beispiel 20 Mal Sport pro Monat oder 100 Bücherseiten-Tage pro Jahr.")),
        h("section", { class: "panel" }, h("div", { class: "row row--between group-title" }, h("h2", { class: "shelf-title" }, "Kategorien"),
          h("button", { type: "button", class: "btn btn--sm", onclick: () => editNamed("category", null, load) }, "Neue Kategorie")),
          cats.length ? h("p", { class: "hint" }, "Tippe oben bei einer Kategorie auf Ändern.") : h("p", { class: "hint" }, "Kategorien ordnen deine Habits, etwa Gesundheit oder Arbeit."))),
      archived.length ? h("details", {}, h("summary", { class: "panel-title" }, `Archiv (${archived.length})`), archived.map(row)) : null,
    ));
  if (params.get("uebernehmen")) {
    const uid = params.get("uebernehmen");
    history.replaceState(null, "", "#/habits");
    adoptSheet(uid, load);
  }
  if (params.get("bearbeiten")) {
    const id = Number(params.get("bearbeiten"));
    history.replaceState(null, "", "#/habits");
    const habit = (await api.get("/api/habits").catch(() => [])).find((x) => x.id === id);
    if (habit && !document.querySelector('[role="dialog"]')) openEditor(habit, { onSaved: load });
  }
  if (params.get("neu") === "1") {
    history.replaceState(null, "", "#/habits");
    // Wird die Ansicht beim Start doppelt aufgebaut, soll trotzdem nur ein Editor aufgehen.
    if (!document.querySelector('[role="dialog"]')) openEditor(null, { onSaved: load });
  }
}

export function joinSheet(done) {
  const code = h("input", { class: "input", id: "join-code", maxLength: 16, autocomplete: "off", placeholder: "16 Zeichen", "aria-label": "Einladungscode" });
  const close = openSheet("Gemeinsamem Habit beitreten", [
    h("div", { class: "field" }, h("label", { for: "join-code" }, "Einladungscode"), code),
    h("p", { class: "hint" }, "Du bekommst eine eigene Kopie des Habits. Die anderen sehen nur deinen Namen, deine Serie und ob du heute fertig bist."),
    h("div", { class: "sheet-actions" }, h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
      const r = await guard(() => api.post("/api/share/join", { code: code.value }));
      if (r) { close(); toast(`Dabei: ${r.title}`); done(); }
    } }, "Beitreten")),
  ]);
}

async function adoptSheet(uid, done) {
  const t = await guard(() => api.get(`/api/templates/${encodeURIComponent(uid)}`));
  if (!t) return;
  const close = openSheet("Habit übernehmen", [
    h("div", { class: "stack-sm" },
      h("p", { class: "panel-title" }, `${t.icon ? `${t.icon} ` : ""}${t.title}`),
      h("p", { class: "hint" }, `${rhythmLabel(t)}${t.kind === "count" ? `, Ziel ${t.target} ${t.unit}` : ""}. Von ${t.owner}.`),
      h("p", { class: "hint" }, "Du bekommst eine eigene Kopie. Erinnerungen, Kategorie und Ziele legst du selbst fest.")),
    h("div", { class: "sheet-actions" }, h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
      const r = await guard(() => api.post(`/api/templates/${encodeURIComponent(uid)}`));
      if (r) { close(); toast(`Übernommen: ${r.title}`); done(); }
    } }, "Übernehmen")),
  ]);
}
