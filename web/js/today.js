import { api, guard } from "./api.js";
import { h, s, clear, flame, icon, colorVar, longDate, addDays, todayStr, plural, rhythmLabel } from "./util.js";
import { haptics } from "./haptics.js";
import { burst, confetti, pop } from "./fx.js";
import { pressable } from "./longpress.js";
import { openSheet, toast } from "./ui.js";
import { openEditor } from "./habit-editor.js";
import { ring, updateRing } from "/widget/render.js";

const MILESTONES = [3, 7, 14, 21, 30, 50, 75, 100, 150, 200, 365, 500, 1000];
const QUEUE_KEY = "habits.queue";

function queue() {
  try { return JSON.parse(localStorage.getItem(QUEUE_KEY) || "[]"); } catch { return []; }
}
function saveQueue(q) {
  try { localStorage.setItem(QUEUE_KEY, JSON.stringify(q)); } catch { /* ignorieren */ }
}

/** Sendet zuvor offline abgehakte Habits nach. */
export async function flushQueue() {
  const q = queue();
  if (!q.length) return;
  saveQueue([]);
  const failed = [];
  for (const job of q) {
    try { await api.put(`/api/habits/${job.id}/check`, { date: job.date, done: job.done, ...(job.extra || {}) }); } catch (e) { if (e.offline) failed.push(job); }
  }
  if (failed.length) saveQueue(failed);
  else toast(`${plural(q.length, "Eintrag", "Einträge")} synchronisiert`);
}

export async function renderToday(root, params) {
  const date = /^\d{4}-\d{2}-\d{2}$/.test(params.get("d") || "") ? params.get("d") : todayStr();
  const isToday = date === todayStr();
  let view;
  try {
    view = await api.get(`/api/today?date=${date}`);
  } catch (e) {
    clear(root).append(h("p", { class: "hint" }, e.message));
    return;
  }
  await flushQueue();

  const list = h("ul", { class: "habit-list", "aria-label": "Habits" });
  const ringHost = h("div");
  const bar = h("div");
  const rows = new Map();

  const title = h("div", {},
    h("h1", { class: "section-title" }, isToday ? "Heute" : "Tag"),
    h("div", { class: "daynav" },
      h("button", { type: "button", class: "icon-btn", "aria-label": "Vorheriger Tag", onclick: () => go(addDays(date, -1)) }, icon("left")),
      h("span", { class: "hint" }, longDate(date)),
      h("button", { type: "button", class: "icon-btn", "aria-label": "Nächster Tag", disabled: date >= todayStr(), onclick: () => go(addDays(date, 1)) }, icon("right")),
      !isToday && h("button", { type: "button", class: "btn btn--sm", onclick: () => go(todayStr()) }, "Heute"),
    ));
  clear(root).append(h("div", { class: "stack" }, h("div", { class: "today-head" }, title, ringHost), bar, list));

  function go(d) {
    location.hash = d === todayStr() ? "#/" : `#/?d=${d}`;
  }

  function paintSummary() {
    const node = ringHost.firstElementChild;
    if (node) updateRing(node, view.summary.complete, view.summary.total);
    else ringHost.append(ring(view.summary.complete, view.summary.total));
    clear(bar);
    if (!view.items.length) return;
    if (view.summary.open === 0) {
      bar.append(h("div", { class: "all-done" }, icon("today"), "Alles erledigt"));
    } else {
      bar.append(h("button", { type: "button", class: "btn btn--primary btn--block", onclick: doAll }, `Alle erledigt (${view.summary.open})`));
    }
  }

  const fmtNum = (n) => String(Math.round(n * 100) / 100).replace(".", ",");

  function meta(item) {
    const hb = item.habit;
    const parts = [];
    if (item.skipped) parts.push("Übersprungen");
    else if (hb.kind === "count") parts.push(`${fmtNum(item.value ?? 0)} von ${fmtNum(hb.target)}${hb.unit ? ` ${hb.unit}` : ""}`);
    else parts.push(baseMeta(item));
    if (item.open && item.overdue > 1.001) parts.push(`${Math.round(item.overdue * 100)} % überfällig`);
    else if (item.strength >= 0.05) parts.push(`Stärke ${Math.round(item.strength * 100)} %`);
    if (item.note) parts.push("Notiz");
    return parts.join(" · ");
  }

  function baseMeta(item) {
    if (item.week_target) return `${item.week_done} von ${item.week_target} diese Woche`;
    if (item.streak >= 2) return `${item.streak} ${item.streak === 1 ? "Tag" : "Tage"} in Folge`;
    return rhythmLabel(item.habit);
  }

  function rowEl(item) {
    const hb = item.habit;
    const main = h("button", { type: "button", class: "habit-main", "aria-pressed": String(item.done) },
      h("span", { class: "check" }, hb.icon ? h("span", { class: "glyph" }, hb.icon) : h("span", { class: "glyph" }, hb.title.slice(0, 1).toUpperCase()),
        s("svg", { viewBox: "0 0 24 24", "aria-hidden": "true" }, s("path", { d: "M5 12.5l4.5 4.5L19 7.5" }))),
      h("span", {}, h("span", { class: "habit-title" }, hb.title), h("br"), h("span", { class: "habit-meta" }, meta(item))),
      h("span", { class: "streak" }),
    );
    const li = h("li", { class: "habit", style: { "--hc": colorVar(hb.color) } }, main);
    pressable(main, { onTap: () => toggle(item.habit.id), onLong: () => openMenu(item.habit.id) });
    rows.set(hb.id, { li, main, item });
    patchRow(item);
    return li;
  }

  function patchRow(item) {
    const r = rows.get(item.habit.id);
    r.item = item;
    r.li.classList.toggle("is-done", item.done);
    r.li.classList.toggle("is-complete", item.complete);
    r.li.classList.toggle("is-skipped", !!item.skipped);
    r.main.setAttribute("aria-pressed", String(item.done));
    r.main.querySelector(".habit-meta").textContent = meta(item);
    const st = r.main.querySelector(".streak");
    clear(st);
    if (item.streak >= 2) {
      st.classList.toggle("is-hot", item.streak >= 7);
      st.append(flame(), String(item.streak));
    }
  }

  function summarize() {
    const items = view.items;
    view.summary = {
      total: items.length,
      complete: items.filter((i) => i.complete).length,
      open: items.filter((i) => i.open).length,
    };
  }

  // Lokale Vorhersage, bis der Server antwortet.
  function applyLocal(item, done) {
    item.done = done;
    item.skipped = false;
    if (item.habit.kind === "count") item.value = done ? item.habit.target : null;
    if (item.week_target) item.week_done = Math.max(0, item.week_done + (done ? 1 : -1));
    const metWeekly = item.week_target && item.week_done >= item.week_target;
    item.open = !done && !metWeekly;
    item.complete = done || !!metWeekly;
    if (!item.week_target) item.streak = Math.max(0, item.streak + (done ? 1 : -1));
  }

  async function toggle(id, opts = {}) {
    const r = rows.get(id);
    const item = r.item;
    const done = opts.done ?? !item.done;
    if (done === item.done) return;
    const before = view.summary.open;
    const prevStreak = item.streak;
    applyLocal(item, done);
    summarize();
    patchRow(item);
    paintSummary();
    if (done) {
      haptics.success();
      pop(r.main.querySelector(".check"));
      burst(r.main.querySelector(".check"), item.habit.color);
      r.li.classList.add("flash");
      setTimeout(() => r.li.classList.remove("flash"), 650);
    } else {
      haptics.undo();
    }
    let fresh;
    try {
      fresh = await api.put(`/api/habits/${id}/check`, { date, done });
    } catch (e) {
      if (e.offline) {
        saveQueue([...queue(), { id, date, done }]);
        toast("Offline gespeichert, wird später gesendet");
        return;
      }
      toast(e.message);
      return reload();
    }
    absorb(fresh);
    const now = rows.get(id).item;
    if (done && now.streak > prevStreak && MILESTONES.includes(now.streak)) {
      haptics.streak();
      pop(r.main.querySelector(".streak"), "bump");
      toast(`${now.streak} in Folge: ${now.habit.title}`, { gold: true });
    }
    if (done && isToday && before > 0 && fresh.summary.open === 0) celebrate();
  }

  function absorb(fresh) {
    view = fresh;
    for (const it of fresh.items) if (rows.has(it.habit.id)) patchRow(it);
    paintSummary();
  }

  function celebrate() {
    haptics.celebrate();
    confetti();
    toast("Alles erledigt. Stark.", { gold: true });
    const el = ringHost.querySelector(".ring");
    if (el) pop(el);
  }

  async function doAll() {
    const open = view.items.filter((i) => i.open);
    if (!open.length) return;
    const ids = open.map((i) => i.habit.id);
    open.forEach((item, i) => setTimeout(() => {
      const r = rows.get(item.habit.id);
      applyLocal(item, true);
      patchRow(item);
      pop(r.main.querySelector(".check"));
      burst(r.main.querySelector(".check"), item.habit.color);
      haptics.tap();
    }, i * 90));
    const fresh = await guard(() => api.post("/api/check-all", { date }));
    if (!fresh) return reload();
    setTimeout(() => {
      absorb(fresh);
      if (isToday) celebrate();
      toast(`${plural(ids.length, "Habit", "Habits")} erledigt`, {
        action: "Rückgängig",
        ms: 6000,
        onAction: async () => {
          for (const id of ids) await guard(() => api.put(`/api/habits/${id}/check`, { date, done: false }));
          haptics.undo();
          reload();
        },
      });
    }, open.length * 90 + 150);
  }

  /** Speichert Wert, Überspringen oder Notiz und übernimmt die Antwort des Servers. */
  async function setEntry(id, body) {
    let fresh;
    try {
      fresh = await api.put(`/api/habits/${id}/check`, { date, ...body });
    } catch (e) {
      if (e.offline) {
        saveQueue([...queue(), { id, date, done: !!body.done, extra: body }]);
        toast("Offline gespeichert, wird später gesendet");
        return undefined;
      }
      toast(e.message || "Das hat nicht geklappt.");
      return undefined;
    }
    absorb(fresh);
    return fresh;
  }

  function valueSheet(item) {
    const hb = item.habit;
    const input = h("input", { class: "input", type: "number", inputMode: "decimal", step: "any", min: 0, value: item.value ?? "", "aria-label": `Wert${hb.unit ? ` in ${hb.unit}` : ""}` });
    const close = openSheet(hb.title, [
      h("div", { class: "field" }, h("label", {}, `Wert${hb.unit ? ` (${hb.unit})` : ""}, Ziel ${fmtNum(hb.target)}`), input),
      h("div", { class: "sheet-actions" },
        h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
          const v = Number(String(input.value).replace(",", "."));
          if (input.value === "" || !Number.isFinite(v) || v < 0) { toast("Bitte eine Zahl eingeben"); return; }
          close();
          const done = v >= hb.target;
          const fresh = await setEntry(hb.id, { value: v, done });
          if (fresh && done) { haptics.success(); burst(rows.get(hb.id).main.querySelector(".check"), hb.color); }
        } }, "Speichern"),
      ),
    ]);
  }

  function noteSheet(item) {
    const hb = item.habit;
    const area = h("textarea", { class: "input", rows: 4, maxLength: 500, "aria-label": "Notiz", placeholder: "Wie war es heute?" });
    area.value = item.note || "";
    const close = openSheet(`Notiz: ${hb.title}`, [
      h("div", { class: "field" }, h("label", {}, longDate(date)), area),
      h("div", { class: "sheet-actions" },
        h("button", { type: "button", class: "btn btn--primary", onclick: async () => { close(); await setEntry(hb.id, { done: item.done, skip: item.skipped, value: item.value ?? undefined, note: area.value }); } }, "Speichern"),
      ),
    ]);
  }

  function openMenu(id) {
    const { item } = rows.get(id);
    const hb = item.habit;
    const close = openSheet(hb.title, [
      h("p", { class: "hint" }, `${rhythmLabel(hb)}${item.streak ? `, Serie ${item.streak}, Rekord ${item.best}` : ""}`),
      h("div", { class: "sheet-actions" },
        h("button", { type: "button", class: "btn", onclick: () => { close(); toggle(id); } }, item.done ? "Als offen markieren" : "Als erledigt markieren"),
        hb.kind === "count" && h("button", { type: "button", class: "btn", onclick: () => { close(); valueSheet(item); } }, "Wert eintragen"),
        h("button", { type: "button", class: "btn", onclick: async () => {
          close();
          await setEntry(id, item.skipped ? { done: false } : { skip: true });
          if (!item.skipped) toast("Übersprungen, die Serie bleibt erhalten");
        } }, item.skipped ? "Überspringen aufheben" : "Überspringen"),
        h("button", { type: "button", class: "btn", onclick: () => { close(); noteSheet(item); } }, item.note ? "Notiz bearbeiten" : "Notiz hinzufügen"),
        isToday && h("button", { type: "button", class: "btn", onclick: async () => {
          close();
          await guard(() => api.put(`/api/habits/${id}/check`, { date: addDays(date, -1), done: true }));
          toast(`Für gestern abgehakt: ${hb.title}`);
          haptics.success();
        } }, "Für gestern nachtragen"),
        h("button", { type: "button", class: "btn", onclick: () => { close(); openEditor(hb, { onSaved: reload }); } }, "Bearbeiten"),
        h("button", { type: "button", class: "btn", onclick: async () => {
          close();
          await guard(() => api.put(`/api/habits/${id}`, { ...hb, archived: true }));
          toast("Archiviert", { action: "Rückgängig", onAction: async () => { await guard(() => api.put(`/api/habits/${id}`, { ...hb, archived: false })); reload(); } });
          reload();
        } }, "Archivieren"),
      ),
    ]);
  }

  function reload() {
    return renderToday(root, params);
  }

  if (!view.items.length) {
    list.replaceWith(h("div", { class: "empty" },
      h("p", { class: "hint" }, "Noch keine Habits für diesen Tag."),
      h("a", { class: "btn btn--primary", href: "#/habits?neu=1" }, "Erstes Habit anlegen")));
  } else {
    for (const it of view.items) list.append(rowEl(it));
  }
  paintSummary();

  if (params.get("alle") === "1" && view.summary.open > 0) {
    history.replaceState(null, "", "#/");
    doAll();
  }
}
