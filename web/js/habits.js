import { api, guard } from "./api.js";
import { h, errorBox, fmtDate, clear, pageHead, colorVar, rhythmLabel, pct, pctW, plural, ymd, DAY_LABELS } from "./util.js";
import { prefs } from "./prefs.js";
import { openEditor, colorPicker } from "./habit-editor.js";
import { openSheet, toast, confirmSheet } from "./ui.js";
import { goalRow, goalSheet, periodRow, periodSheet, removePeriod } from "./goals.js";

function syncBadge(hb) {
  if (!hb.reminder_time || hb.sync_status === "ok") return null;
  const map = { ok: ["Im Kalender", "badge--ok"], pending: ["Wird gesendet", ""], error: ["Kalenderfehler", "badge--err"], nocal: ["Kein Kalender", "badge--err"], off: ["Nicht gesendet", ""] };
  const [text, cls] = map[hb.sync_status] || map.off;
  const badge = h("span", { class: `badge ${cls}`, title: hb.sync_error || "" }, text);
  return badge;
}

function editNamed(kind, item, reload) {
  if (kind === "goal") { goalSheet(item, reload); return; }
  const state = { color: item?.color || "red" };
  const name = h("input", { class: "input", value: item?.name || "", maxLength: 60, "aria-label": "Name" });
  const url = "/api/categories";
  const close = openSheet(item ? "Kategorie bearbeiten" : "Neue Kategorie", [
    h("div", { class: "field" }, h("label", {}, "Name"), name),
    h("div", { class: "field" }, h("span", { class: "label" }, "Farbe"), colorPicker(state.color, (c) => { state.color = c; })),
    h("div", { class: "sheet-actions" },
      h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
        const body = { name: name.value, color: state.color };
        const ok = await guard(async () => { await (item ? api.put(`${url}/${item.id}`, body) : api.post(url, body)); return true; });
        if (ok) { close(); reload(); }
      } }, "Speichern"),
      item && h("button", { type: "button", class: "btn btn--danger", title: "Kategorie löschen", onclick: async () => {
        const all = await guard(() => api.get("/api/habits"));
        if (!all) return;
        const linked = all.filter((x) => x.category_id === item.id);
        if (!(await guard(async () => { await api.del(`${url}/${item.id}`); return true; }))) return;
        close(); reload();
        toast("Kategorie gelöscht.", { actionLabel: "Rückgängig", onAction: async () => {
          const made = await guard(() => api.post(url, { name: item.name, color: item.color }));
          if (made) for (const hb of linked) await guard(() => api.put(`/api/habits/${hb.id}`, { ...hb, category_id: made.id }));
          reload();
        } });
      } }, "Kategorie löschen"),
    ),
  ]);
}

export async function renderHabits(root, params) {
  const load = () => renderHabits(root, new URLSearchParams({ t: tab }));
  let habits, cats, goals, periods;
  try {
    [habits, cats, goals, periods] = await Promise.all([api.get("/api/habits"), api.get("/api/categories"), api.get("/api/goals"), api.get("/api/period-goals")]);
  } catch (e) {
    errorBox(root, e, () => renderHabits(root, new URLSearchParams()));
    return;
  }
  const active = habits.filter((x) => !x.archived);
  const archived = habits.filter((x) => x.archived);

  // Inhalts-Tabs: Habits, Ziele, Kategorien, Tagestypen.
  const TABS = [["habits", "Habits"], ["ziele", "Ziele"], ["kategorien", "Kategorien"], ["tagestypen", "Tagestypen"]];
  let tab = TABS.some(([id]) => id === params.get("t")) ? params.get("t") : "habits";
  // Tagestypen nur laden, wenn sie angezeigt werden.
  let types = [];
  let week = [];
  const loadTypes = async () => {
    if (!prefs.pinTypes && tab !== "tagestypen") return;
    const t = new Date();
    const lead = (t.getDay() + 6) % 7;
    const dates = Array.from({ length: 7 }, (_, i) => ymd(new Date(t.getFullYear(), t.getMonth(), t.getDate() - lead + i)));
    const months = [...new Set(dates.map((d) => d.slice(0, 7)))];
    const [dt, ...cals] = await Promise.all([api.get("/api/day-types"), ...months.map((m) => api.get(`/api/day-types/calendar?month=${m}`))]).catch(() => []);
    types = dt?.types || [];
    const all = (cals || []).flatMap((c) => c.days);
    week = dates.map((d) => all.find((x) => x.date === d)).filter(Boolean);
  };

  const typeChips = (hb) => {
    if (!prefs.pinTypes || !(hb.windows || []).length) return null;
    return h("span", { class: "hb-types" }, hb.windows.map((w) => {
      const t = types.find((x) => x.id === w.day_type_id);
      if (!t) return null;
      return h("span", { class: "dt-key", style: { "--dc": colorVar(t.color) } }, `${t.name} ${w.to ? `${w.from} bis ${w.to}` : `ab ${w.from}`}`);
    }));
  };

  let selecting = false;
  const selected = new Set();
  const row = (hb) => {
    if (!selecting) {
      return h("button", { type: "button", class: "line-row", style: { "--hc": colorVar(hb.color) }, onclick: () => openEditor(hb, { onSaved: load }) },
        h("span", { class: "dot", "aria-hidden": "true" }, hb.icon),
        h("span", {}, h("span", { class: "panel-title" }, hb.title), h("br"), h("span", { class: "meta-label" }, `${rhythmLabel(hb)}${hb.reminder_time ? `, ${hb.reminder_time} Uhr` : ""}`), typeChips(hb)),
        syncBadge(hb));
    }
    const cb = h("input", { type: "checkbox", checked: selected.has(hb.id), "aria-label": `${hb.title} auswählen`, onchange: () => {
      if (cb.checked) selected.add(hb.id); else selected.delete(hb.id);
      paint();
    } });
    return h("label", { class: "line-row", style: { "--hc": colorVar(hb.color) } },
      cb,
      h("span", {}, h("span", { class: "panel-title" }, hb.title), h("br"), h("span", { class: "meta-label" }, rhythmLabel(hb))),
      null);
  };

  const runBulk = async (action, target_id = null) => {
    if (!selected.size) return;
    const r = await guard(() => api.post("/api/habits/bulk", { ids: [...selected], action, target_id }));
    if (r) { toast(`${plural(r.updated, "Habit", "Habits")} aktualisiert.`, { kind: "ok" }); selected.clear(); selecting = false; load(); }
  };

  const openBulkTarget = (kind) => {
    const items = kind === "category" ? cats : goals.filter((g) => !g.archived);
    const sel = h("select", { class: "input", id: "bulk-target", "aria-label": kind === "category" ? "Kategorie" : "Ziel" },
      h("option", { value: "" }, "Keine"),
      ...items.map((x) => h("option", { value: String(x.id) }, kind === "category" ? x.name : x.title)));
    const close = openSheet(kind === "category" ? "Kategorie zuordnen" : "Ziel zuordnen", [
      h("div", { class: "field" }, h("label", { for: "bulk-target" }, kind === "category" ? "Kategorie" : "Ziel"), sel),
      h("div", { class: "sheet-actions" },
        h("button", { type: "button", class: "btn btn--primary", onclick: async () => { close(); await runBulk(kind, sel.value ? Number(sel.value) : null); } }, "Übernehmen")),
    ]);
  };

  const kat = params.get("kat");
  const paint = () => {
  const groups = [];
  for (const c of cats) {
    if (kat && kat !== String(c.id)) continue;
    const mine = active.filter((x) => x.category_id === c.id);
    groups.push(h("section", { class: "panel", style: { "--hc": colorVar(c.color) } },
      h("div", { class: "row row--between group-title" },
        h("h2", { class: "panel-title" }, c.name),
        h("button", { type: "button", class: "btn btn--sm", onclick: () => editNamed("category", c, load) }, "Ändern")),
      mine.length ? mine.map(row) : h("p", { class: "empty-state" }, "Noch leer.")));
  }
  const loose = active.filter((x) => !cats.some((c) => c.id === x.category_id));
  if ((loose.length || !cats.length) && (!kat || kat === "none")) {
    groups.push(h("section", { class: "panel" }, cats.length ? h("h2", { class: "panel-title group-title" }, "Ohne Kategorie") : null, loose.map(row)));
  }

  const goalList = goals.filter((g) => !g.archived).map((g) => goalRow(g, () => goalSheet(g, load)));
  const periodList = periods.map((p) => periodRow(p, { onDelete: () => removePeriod(p, load) }));

  const pinned = [];
  if (tab === "ziele") {
    pinned.push(h("div", { class: "page-grid page-grid--2", id: "pin-goals" },
      h("section", { class: "panel", id: "goals-panel" },
        h("div", { class: "row row--between group-title" }, h("h2", { class: "shelf-title" }, "Ziele"),
          h("button", { type: "button", class: "btn btn--sm", onclick: () => editNamed("goal", null, load) }, "Neues Ziel")),
        goalList.length ? goalList : h("p", { class: "hint" }, "Ziele bündeln Habits zu etwas Größerem, etwa einem Halbmarathon.")),
      h("section", { class: "panel", id: "period-panel" },
        h("div", { class: "row row--between group-title" }, h("h2", { class: "shelf-title" }, "Monats- und Jahresziele"),
          h("button", { type: "button", class: "btn btn--sm", onclick: () => periodSheet(habits, load) }, "Neues Ziel")),
        periodList.length ? periodList : h("p", { class: "hint" }, "Zum Beispiel 20 Mal Sport pro Monat oder 100 Bücherseiten-Tage pro Jahr."))));
  }
  if (tab === "kategorien") {
    pinned.push(h("section", { class: "panel", id: "pin-cats" },
      h("div", { class: "row row--between group-title" }, h("h2", { class: "shelf-title" }, "Kategorien"),
        h("button", { type: "button", class: "btn btn--sm", onclick: () => editNamed("category", null, load) }, "Neue Kategorie")),
      cats.length ? h("div", { class: "cat-chips" }, cats.map((c) => h("button", { type: "button", class: "chip", style: { "--hc": colorVar(c.color) }, title: "Kategorie bearbeiten", onclick: () => editNamed("category", c, load) }, c.name)))
        : h("p", { class: "hint" }, "Kategorien ordnen deine Habits, etwa Gesundheit oder Arbeit.")));
  }
  if (tab === "tagestypen" && week.length) {
    const seen = new Map();
    week.forEach((d) => seen.set(d.type.system || d.type.id, d.type));
    const today = ymd(new Date());
    pinned.push(h("section", { class: "panel", id: "pin-types" },
      h("div", { class: "row row--between group-title" }, h("h2", { class: "shelf-title" }, "Tagestypen diese Woche"),
        h("a", { class: "btn btn--sm", href: "#/mehr?s=benachrichtigungen&sec=Tagestypen" }, "Bearbeiten")),
      h("div", { class: "pin-week" }, week.map((d, i) => h("div", { class: `dt-day${d.date === today ? " is-today" : ""}${d.type.overridden ? " is-over" : ""}`, style: { "--dc": colorVar(d.type.color) } },
        h("b", {}, `${DAY_LABELS[i]} ${Number(d.date.slice(8))}`), h("span", { class: "dt-name" }, d.type.name)))),
      h("div", { class: "dt-legend" }, [...seen.values()].map((t) => h("span", { class: "dt-key", style: { "--dc": colorVar(t.color) } }, t.name))),
      h("p", { class: "hint" }, "Bei jedem Habit steht, in welchen Tagestypen es gilt.")));
  }

  const bulkBar = selecting && tab === "habits"
    ? h("div", { class: "panel row seg-row" },
      h("span", { class: "meta-label" }, `${selected.size} gewählt`),
      h("button", { type: "button", class: "btn btn--sm", disabled: !selected.size, onclick: () => openBulkTarget("category") }, "Kategorie"),
      h("button", { type: "button", class: "btn btn--sm", disabled: !selected.size, onclick: () => openBulkTarget("goal") }, "Ziel"),
      h("button", { type: "button", class: "btn btn--sm btn--danger", disabled: !selected.size, onclick: () => runBulk("archive") }, "Archivieren"))
    : null;

  clear(root).append(
    pageHead(`${active.length} aktiv`, "Habits", [
      tab === "habits" && active.length ? h("button", { type: "button", class: "btn btn--outline", onclick: () => { selecting = !selecting; if (!selecting) selected.clear(); paint(); } }, selecting ? "Fertig" : "Auswählen") : null,
      h("button", { type: "button", class: "btn btn--outline", title: "Mit Einladungscode beitreten", onclick: () => joinSheet(load) }, "Mit Code beitreten"),
      h("button", { type: "button", class: "btn btn--accent", title: "Neues Habit anlegen", onclick: () => openEditor(null, { onSaved: load }) }, "+ Habit")]),
    h("div", { class: "stack" },
      h("div", { class: "pin-bar", role: "tablist", "aria-label": "Inhalt" }, TABS.map(([id, label]) =>
        h("button", { type: "button", class: "chip", role: "tab", "aria-selected": String(tab === id), "aria-pressed": String(tab === id), onclick: async () => { tab = id; selecting = false; selected.clear(); await loadTypes(); paint(); } }, label))),
      bulkBar,
      pinned.length ? h("div", { class: "pin-area" }, pinned) : null,
      tab === "habits" ? h("div", { class: "habit-groups" }, groups) : null,
      tab === "habits" && archived.length ? h("details", { class: "archive" }, h("summary", { class: "panel-title" }, `Archiv (${archived.length})`), archived.map(row)) : null,
    ));
  };
  await loadTypes();
  paint();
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
