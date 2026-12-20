import { api } from "./api.js";
import { h, longDate, plural } from "./util.js";
import { openSheet, toast } from "./ui.js";

const QUEUE_KEY = "habits.queue";
const FAILED_KEY = "habits.queue.failed";

function readList(key) {
  try { return JSON.parse(localStorage.getItem(key) || "[]"); } catch { return []; }
}
function writeList(key, q) {
  try { localStorage.setItem(key, JSON.stringify(q)); } catch { /* ignorieren */ }
}

export function queue() { return readList(QUEUE_KEY); }
export function saveQueue(q) { writeList(QUEUE_KEY, q); }
export function failedQueue() { return readList(FAILED_KEY); }
export function saveFailedQueue(q) { writeList(FAILED_KEY, q); }

let flushing = null;
/** Sendet zuvor offline abgehakte Habits nach. */
export function flushQueue() {
  if (flushing) return flushing;
  flushing = (async () => {
    const batch = queue();
    if (!batch.length) return;
    const stillOffline = [];
    const newlyFailed = [];
    let synced = 0;
    for (const job of batch) {
      try {
        await api.put(`/api/habits/${job.id}/check`, { date: job.date, done: job.done, ...(job.extra || {}) });
        synced += 1;
      } catch (e) {
        if (e.offline) stillOffline.push(job);
        else newlyFailed.push({ ...job, error: e.message || "Fehler" });
      }
    }
    const current = queue();
    const batchSet = new Set(batch.map((j) => `${j.id}:${j.date}`));
    const addedDuringFlush = current.filter((j) => !batchSet.has(`${j.id}:${j.date}`));
    saveQueue([...stillOffline, ...addedDuringFlush]);
    if (newlyFailed.length) {
      saveFailedQueue([...failedQueue(), ...newlyFailed]);
      toast(`${plural(newlyFailed.length, "Eintrag", "Einträge")} konnte nicht synchronisiert werden.`, { kind: "error" });
    } else if (synced > 0 && !stillOffline.length) {
      toast(`${plural(synced, "Eintrag", "Einträge")} synchronisiert`);
    }
  })().finally(() => { flushing = null; });
  return flushing;
}

export function openQueueSheet(onDone) {
  const pending = queue();
  const failed = failedQueue();
  const close = openSheet("Offline-Warteschlange", [
    pending.length ? h("p", { class: "hint" }, `${plural(pending.length, "Eintrag", "Einträge")} warten auf Verbindung.`) : null,
    failed.length ? h("div", { class: "stack-sm" },
      h("p", { class: "meta-label" }, "Konflikte / Fehler"),
      ...failed.map((j) => h("div", { class: "stat-row" },
        h("span", { class: "panel-title" }, `Habit #${j.id} (${longDate(j.date)})`),
        h("span", { class: "meta-label" }, j.error || "Fehler")))) : null,
    !pending.length && !failed.length ? h("p", { class: "hint" }, "Keine offenen Einträge.") : null,
    h("div", { class: "sheet-actions" },
      (pending.length || failed.length) ? h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
        if (failed.length) {
          saveQueue([...failed.map(({ error: _e, ...rest }) => rest), ...queue()]);
          saveFailedQueue([]);
        }
        close();
        await flushQueue();
        onDone?.();
      } }, "Jetzt senden") : null,
      (pending.length || failed.length) ? h("button", { type: "button", class: "btn btn--danger", onclick: () => {
        saveQueue([]);
        saveFailedQueue([]);
        close();
        toast("Warteschlange geleert.");
        onDone?.();
      } }, "Verwerfen") : null),
  ]);
}
