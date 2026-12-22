// Datenpflege: Überblick, Einträge suchen und gesammelt ändern, Dubletten, Aufräumen, Status der Abgleiche.
import { api, guard } from "./api.js";
import { h, errorBox, clear, pageHead, fmtDate } from "./util.js";
import { haptics } from "./haptics.js";
import { toast, confirmSheet, openSheet } from "./ui.js";
import { seg } from "./settings-ui.js";

const word = (n, one, many) => (n === 1 ? one : many);
const TABS = [["ueberblick", "Überblick"], ["eintraege", "Einträge"], ["dubletten", "Dubletten"], ["aufraeumen", "Aufräumen"], ["status", "Status"]];
const STATUS = { done: "Erledigt", part: "Teilweise", skip: "Übersprungen", none: "Nichts" };

function stat(label, value) {
  return h("div", { class: "data-stat" }, h("span", { class: "meta-label" }, label), h("span", { class: "data-num" }, String(value)));
}

function bytes(n) {
  if (n < 1024 * 1024) return `${Math.max(1, Math.round(n / 1024))} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

export async function renderDataCare(root, params = new URLSearchParams()) {
  const tab = TABS.some(([id]) => id === params.get("t")) ? params.get("t") : "ueberblick";
  const body = h("div", { class: "stack" });
  const tabs = seg(TABS, tab, (v) => { location.hash = `#/daten?t=${v}`; });
  clear(root).append(pageHead("Einstellungen", "Datenpflege"), tabs, body);
  const view = { ueberblick: overviewTab, eintraege: entriesTab, dubletten: duplicatesTab, aufraeumen: cleanupTab, status: statusTab }[tab];
  try {
    await view(body, params, () => renderDataCare(root, params));
  } catch (e) {
    errorBox(body, e, () => renderDataCare(root, params));
  }
}

async function overviewTab(body) {
  const o = await api.get("/api/data/overview");
  const rows = [stat("Habits", o.habits), stat("Archiviert", o.archived), stat("Einträge", o.checks), stat("Notizen", o.notes)];
  if (o.admin) rows.push(stat("Datenbank", bytes(o.db_bytes)));
  body.append(
    ...(o.warnings.length ? [h("div", { class: "alert-box", role: "status" }, o.warnings.map((w) => h("p", { class: "panel-title" }, w)))] : []),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Deine Daten"),
      h("div", { class: "data-stats" }, rows),
      h("p", { class: "hint" }, o.first_day ? `Einträge von ${fmtDate(o.first_day)} bis ${fmtDate(o.last_day)}.` : "Noch keine Einträge.")),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Sicherung"),
      h("p", { class: "hint" }, `Letzter Export: ${o.last_export || "noch nie"}.${o.admin ? ` Letzte Datenbank-Sicherung: ${o.last_backup || "unbekannt"}${o.backup_file ? ` (${o.backup_file})` : ""}.` : ""}`),
      o.admin && !o.backup_dir_set ? h("p", { class: "hint" }, "Tipp: Mit BACKUP_DIR (Ordner der Backup-Skripte, nur lesend eingebunden) erkennt die App auch Sicherungen vom Cron-Skript.") : null,
      h("div", { class: "settings-actions" },
        h("a", { class: "btn", href: "/api/export", download: "" }, "Export als JSON"),
        h("a", { class: "btn", href: "/api/export?format=csv", download: "" }, "Export als CSV"),
        o.admin ? h("a", { class: "btn", href: "/api/backup", download: "" }, "SQLite-Sicherung") : null)));
}

// ---------------------------------------------------------------- Einträge

async function entriesTab(body, params) {
  const habitsList = await api.get("/api/habits");
  const f = { habit: params.get("habit") || "", from: "", to: "", status: "", q: "", note: false };
  const sel = new Set();
  let items = [];
  const key = (i) => `${i.habit_id}|${i.day}`;
  const habitSel = h("select", { class: "input", "aria-label": "Habit", onchange: () => { f.habit = habitSel.value; load(); } },
    h("option", { value: "" }, "Alle Habits"), ...habitsList.map((x) => h("option", { value: String(x.id), selected: String(x.id) === f.habit }, x.title + (x.archived ? " (archiviert)" : ""))));
  const from = h("input", { class: "input", type: "date", "aria-label": "Von", onchange: () => { f.from = from.value; load(); } });
  const to = h("input", { class: "input", type: "date", "aria-label": "Bis", onchange: () => { f.to = to.value; load(); } });
  const statusSel = h("select", { class: "input", "aria-label": "Status", onchange: () => { f.status = statusSel.value; load(); } },
    h("option", { value: "" }, "Jeder Status"), ...Object.entries(STATUS).map(([v, l]) => h("option", { value: v }, l)));
  let timer;
  const q = h("input", { class: "input", type: "search", placeholder: "In Notizen suchen", "aria-label": "Suche in Notizen und Namen", oninput: () => { clearTimeout(timer); timer = setTimeout(() => { f.q = q.value; load(); }, 300); } });
  const noteOnly = h("input", { type: "checkbox", onchange: () => { f.note = noteOnly.checked; load(); } });
  const info = h("p", { class: "hint", role: "status" });
  const list = h("div", { class: "data-list" });
  const bar = h("div", { class: "settings-actions" });

  const run = async (payload, text) => {
    const r = await guard(() => api.post("/api/data/entries/bulk", { items: [...sel].map((k) => { const [habit_id, day] = k.split("|"); return { habit_id: Number(habit_id), day }; }), ...payload }));
    if (r) { haptics.success(); toast(`${r.changed} ${text}${r.skipped ? `, ${r.skipped} übersprungen` : ""}`); sel.clear(); load(); }
  };
  const paintBar = () => {
    clear(bar);
    if (!sel.size) return;
    bar.append(
      h("span", { class: "meta-label" }, `${sel.size} gewählt`),
      h("button", { type: "button", class: "btn btn--danger", onclick: () => confirmSheet(`${sel.size} ${word(sel.size, "Eintrag", "Einträge")} löschen?`, "Das lässt sich nicht rückgängig machen. Exportiere vorher, wenn du unsicher bist.", "Löschen", () => run({ action: "delete" }, "gelöscht")) }, "Löschen"),
      h("button", { type: "button", class: "btn", onclick: () => statusSheet() }, "Status setzen"),
      h("button", { type: "button", class: "btn", onclick: () => shiftSheet() }, "Tage verschieben"),
      h("button", { type: "button", class: "btn", onclick: () => confirmSheet("Notizen leeren?", "Die Notizen der gewählten Einträge werden entfernt.", "Leeren", () => run({ action: "clear_note" }, "geleert")) }, "Notizen leeren"));
  };
  const statusSheet = () => {
    const close = openSheet("Status setzen", [h("div", { class: "stack-sm" }, Object.entries(STATUS).map(([v, l]) =>
      h("button", { type: "button", class: "btn", onclick: () => { close(); run({ action: "status", status: v }, "geändert"); } }, l)))]);
  };
  const shiftSheet = () => {
    const n = h("input", { class: "input", type: "number", min: "-31", max: "31", value: "1", "aria-label": "Tage (negativ = zurück)" });
    const close = openSheet("Tage verschieben", [
      h("p", { class: "hint" }, "Verschiebt die gewählten Einträge um so viele Tage (negativ = zurück). Liegt dort schon ein Eintrag, bleibt der alte unberührt und der Eintrag wird übersprungen."),
      n, h("div", { class: "sheet-actions" }, h("button", { type: "button", class: "btn btn--primary", onclick: () => { close(); run({ action: "shift", days: Number(n.value) }, "verschoben"); } }, "Verschieben"))]);
  };
  const paintList = () => {
    clear(list);
    for (const i of items) {
      const cb = h("input", { type: "checkbox", checked: sel.has(key(i)), "aria-label": `${i.title} ${fmtDate(i.day)} wählen`, onchange: () => { cb.checked ? sel.add(key(i)) : sel.delete(key(i)); paintBar(); } });
      list.append(h("label", { class: "data-row" }, cb,
        h("span", {}, h("span", { class: "panel-title" }, i.title), h("br"), h("span", { class: "meta-label" }, `${fmtDate(i.day)}, ${STATUS[i.status] || i.status}${i.value != null ? `, Wert ${i.value}` : ""}`),
          i.note ? h("span", { class: "hint data-note" }, i.note) : null)));
    }
    paintBar();
  };
  async function load() {
    const qs = new URLSearchParams();
    if (f.habit) qs.set("habit", f.habit);
    if (f.from) qs.set("from", f.from);
    if (f.to) qs.set("to", f.to);
    if (f.status) qs.set("status", f.status);
    if (f.q) qs.set("q", f.q);
    if (f.note) qs.set("note", "1");
    qs.set("limit", "200");
    const r = await guard(() => api.get(`/api/data/entries?${qs}`));
    if (!r) return;
    items = r.items;
    for (const k of [...sel]) if (!items.some((i) => key(i) === k)) sel.delete(k);
    info.textContent = r.total === 0 ? "Keine Einträge gefunden." : `${r.total} ${word(r.total, "Eintrag", "Einträge")}${r.total > items.length ? `, die neuesten ${items.length} werden gezeigt` : ""}.`;
    paintList();
  }
  const all = h("button", { type: "button", class: "btn btn--sm", onclick: () => { items.forEach((i) => sel.add(key(i))); paintList(); } }, "Alle gezeigten wählen");
  const none = h("button", { type: "button", class: "btn btn--sm", onclick: () => { sel.clear(); paintList(); } }, "Auswahl aufheben");
  body.append(h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Einträge suchen"),
    habitSel, h("div", { class: "seg-row" }, from, to), statusSel, q,
    h("label", { class: "switch" }, h("span", { class: "panel-title" }, "Nur mit Notiz"), noteOnly)),
    h("div", { class: "seg-row" }, all, none), info, bar, list);
  await load();
}

// ---------------------------------------------------------------- Dubletten

async function duplicatesTab(body, _params, reload) {
  const d = await api.get("/api/data/duplicates");
  const mergeSheet = (a, b) => {
    // a bleibt, b wird hineingeführt.
    confirmSheet(`„${b.title}“ in „${a.title}“ zusammenführen?`, `Einträge, Pausen und Nachträge von „${b.title}“ (${b.checks}) wandern nach „${a.title}“ (${a.checks}). Am selben Tag gewinnt der bessere Status, Notizen werden verbunden. „${b.title}“ wird danach gelöscht. Exportiere vorher, wenn du unsicher bist.`, "Zusammenführen", async () => {
      const r = await guard(() => api.post("/api/data/merge", { from_id: b.id, into_id: a.id }));
      if (r) { haptics.success(); toast(`${r.moved} verschoben, ${r.merged} am selben Tag verbunden`); reload(); }
    });
  };
  const habitRow = (x) => `${x.title}${x.archived ? " (archiviert)" : ""}: ${x.checks} ${word(x.checks, "Eintrag", "Einträge")}${x.last_day ? `, zuletzt ${fmtDate(x.last_day)}` : ""}`;
  body.append(h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Mögliche Dubletten"),
    h("p", { class: "hint" }, "Habits mit gleichem Namen (Groß-/Kleinschreibung und Zeichen ignoriert). Gemeinsame Habits aus Gruppen lassen sich nicht zusammenführen."),
    d.groups.length ? d.groups.map((g) => h("div", { class: "data-group stack-sm" },
      g.map((x) => h("p", { class: "hint" }, habitRow(x))),
      g.length === 2 && !g.some((x) => x.shared)
        ? h("div", { class: "settings-actions" },
            h("button", { type: "button", class: "btn", onclick: () => mergeSheet(g[0], g[1]) }, `In „${g[0].title}“ zusammenführen`),
            h("button", { type: "button", class: "btn", onclick: () => mergeSheet(g[1], g[0]) }, `In „${g[1].title}“ zusammenführen`))
        : h("p", { class: "meta-label" }, g.some((x) => x.shared) ? "Enthält ein gemeinsames Habit." : "Mehr als zwei: führe sie nacheinander zusammen (unten).")))
      : h("p", { class: "hint" }, "Keine gleichnamigen Habits gefunden.")),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Zwei beliebige Habits zusammenführen"),
      manualMerge(d.habits, mergeSheet)));
}

function manualMerge(list, mergeSheet) {
  const opt = (x) => h("option", { value: String(x.id) }, `${x.title}${x.archived ? " (archiviert)" : ""}, ${x.checks}`);
  const keep = h("select", { class: "input", "aria-label": "Habit, das bleibt" }, list.filter((x) => !x.shared).map(opt));
  const gone = h("select", { class: "input", "aria-label": "Habit, das hineingeführt wird" }, list.filter((x) => !x.shared).map(opt));
  if (gone.options.length > 1) gone.selectedIndex = 1;
  return h("div", { class: "stack-sm" }, h("label", { class: "meta-label" }, "Bleibt"), keep, h("label", { class: "meta-label" }, "Wird hineingeführt und gelöscht"), gone,
    h("button", { type: "button", class: "btn", onclick: () => {
      const a = list.find((x) => String(x.id) === keep.value), b = list.find((x) => String(x.id) === gone.value);
      if (!a || !b || a.id === b.id) { toast("Wähle zwei verschiedene Habits"); return; }
      mergeSheet(a, b);
    } }, "Zusammenführen"));
}

// ---------------------------------------------------------------- Aufräumen

const CLEAN = [
  ["idle_archived", "Lange archivierte Habits", "Archiviert, seit über einem Jahr ohne Eintrag. Löschen entfernt auch die Einträge.", "Löschen", true],
  ["never_used", "Nie benutzte Habits", "Seit über 30 Tagen angelegt, nie ein Eintrag. Archivieren statt löschen.", "Archivieren", false],
  ["empty_categories", "Leere Kategorien", "Ohne Habits.", "Löschen", true],
  ["empty_goals", "Leere Ziele", "Ohne Habits und ohne Messwerte.", "Löschen", true],
  ["stale_tokens", "Ungenutzte Schlüssel", "Nie benutzt (über 30 Tage alt) oder seit einem halben Jahr nicht benutzt.", "Löschen", true],
];

async function cleanupTab(body, _params, reload) {
  const c = await api.get("/api/data/cleanup");
  const refresh = reload;
  let empty = true;
  for (const [kind, title, hint, label, danger] of CLEAN) {
    const rows = c[kind];
    if (!rows.length) continue;
    empty = false;
    const picks = new Map(rows.map((r) => [r.id, true]));
    body.append(h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, title), h("p", { class: "hint" }, hint),
      rows.map((r) => {
        const cb = h("input", { type: "checkbox", checked: true, "aria-label": `${r.title} wählen`, onchange: () => picks.set(r.id, cb.checked) });
        return h("label", { class: "data-row" }, cb, h("span", {}, h("span", { class: "panel-title" }, r.title), h("br"), h("span", { class: "meta-label" }, r.hint)));
      }),
      h("button", { type: "button", class: danger ? "btn btn--danger" : "btn", onclick: () => {
        const ids = [...picks].filter(([, v]) => v).map(([k]) => k);
        if (!ids.length) { toast("Nichts gewählt"); return; }
        const go = async () => { const r = await guard(() => api.post("/api/data/cleanup", { kind, ids })); if (r) { haptics.success(); toast(`${r.affected} ${word(r.affected, "Eintrag", "Einträge")} bearbeitet`); refresh(); } };
        if (danger) confirmSheet(`${ids.length} ${label === "Löschen" ? "löschen" : label.toLowerCase()}?`, "Das lässt sich nicht rückgängig machen. Exportiere vorher, wenn du unsicher bist.", label, go); else go();
      } }, `${label} (${rows.length})`)));
  }
  if (c.push_log > 0) {
    empty = false;
    body.append(h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Alte Push-Protokolle"),
      h("p", { class: "hint" }, `${c.push_log} gesendete Erinnerungen, älter als 60 Tage. Sie werden nur gegen Doppelversand gebraucht.`),
      h("button", { type: "button", class: "btn", onclick: async () => { const r = await guard(() => api.post("/api/data/cleanup", { kind: "push_log" })); if (r) { toast(`${r.affected} entfernt`); refresh(); } } }, "Entfernen")));
  }
  if (empty) body.append(h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Alles aufgeräumt"), h("p", { class: "hint" }, "Es gibt nichts, was sich lohnt zu entfernen.")));
}

// ---------------------------------------------------------------- Status

async function statusTab(body, _params, reload) {
  const s = await api.get("/api/data/status");
  const n = (k) => s.radicale.counts[k] || 0;
  body.append(
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Radicale (Erinnerungen im Kalender)"),
      !s.radicale.configured ? h("p", { class: "hint" }, "Nicht eingerichtet.")
        : h("p", { class: "hint" }, `${n("ok")} aktuell, ${n("error") + n("nocal")} mit Fehler, ${n("off") + n("pending")} ohne Erinnerung oder noch offen.`),
      s.radicale.errors.map((e) => h("p", { class: "hint" }, `${e.title}: ${e.error || e.status}`)),
      s.radicale.configured ? h("button", { type: "button", class: "btn", onclick: async () => { const r = await guard(() => api.post("/api/sync")); if (r) { toast("Erinnerungen aktualisiert"); reload(); } } }, "Jetzt abgleichen") : null),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Kalender-Abos"),
      s.subs.length ? s.subs.map((x) => h("p", { class: "hint" }, `${x.label || "Abo"}: ${x.error ? `Fehler, ${x.error}` : x.synced_at ? `zuletzt ${x.synced_at}` : "noch nicht abgerufen"}`)) : h("p", { class: "hint" }, "Keine Abos.")),
    h("section", { class: "panel stack-sm" }, h("h2", { class: "panel-title" }, "Weitere Verbindungen"),
      h("p", { class: "hint" }, `Bibliothek: ${s.library ? (s.library.error ? `Fehler, ${s.library.error}` : s.library.synced_at ? `zuletzt ${s.library.synced_at}` : "verknüpft, noch nicht abgerufen") : "nicht verknüpft"}.`),
      h("p", { class: "hint" }, `ntfy: ${s.ntfy.server ? "Server eingerichtet" : "nicht eingerichtet"}. Web-Push: ${s.push_devices} ${word(s.push_devices, "Gerät", "Geräte")}.`)));
}

/** Vorschau eines Imports: Zahlen je Habit, Import erst nach Bestätigung. */
export function importPreviewSheet(preview, onConfirm) {
  const close = openSheet("Import prüfen", [
    h("p", { class: "hint" }, `${preview.created} neue ${word(preview.created, "Habit", "Habits")}, ${preview.matched} schon vorhanden. Einträge: ${preview.new_checks} neu, ${preview.changed} werden überschrieben, ${preview.same} unverändert.`),
    preview.changed ? h("p", { class: "alert-box" }, "Bei „überschrieben“ gewinnt die Datei: Status, Wert und Notiz des Tages werden ersetzt.") : null,
    h("div", { class: "data-list" }, preview.habits.map((x) => h("p", { class: "hint" }, `${x.new ? "Neu: " : ""}${x.title}: ${x.new_checks} neu, ${x.changed} überschrieben, ${x.same} gleich`))),
    h("div", { class: "sheet-actions" },
      h("button", { type: "button", class: "btn btn--primary", onclick: () => { close(); onConfirm(); } }, "Importieren"),
      h("button", { type: "button", class: "btn", onclick: () => close() }, "Abbrechen")),
  ]);
}
