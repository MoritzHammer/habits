// Timer: Start und Stopp trägt die Zeit in ein Habit ein (Zahl-Habit mit Minuten oder Stunden,
// bei Ja/Nein-Habits wird beim Stoppen abgehakt). Der Lauf überlebt Neuladen und Tabwechsel.
import { api, guard } from "./api.js";
import { h, clear, pageHead, todayStr, errorBox, colorVar } from "./util.js";
import { toast } from "./ui.js";
import { haptics } from "./haptics.js";

const KEY = "habits.timer";
const MIN = /^(min|mins|minute|minuten)\.?$/i;
const HOUR = /^(h|std|stunde|stunden)\.?$/i;

export function runningTimer() {
  try {
    const t = JSON.parse(localStorage.getItem(KEY) || "null");
    return t && Number.isFinite(t.started) && t.habit ? t : null;
  } catch { return null; }
}
const save = (t) => { if (t) localStorage.setItem(KEY, JSON.stringify(t)); else localStorage.removeItem(KEY); };

/** Wie die Zeit eingetragen wird: "min", "h" oder "check". Andere Zahl-Habits passen nicht zum Timer. */
export function timerMode(habit) {
  if (habit.kind !== "count") return "check";
  const u = (habit.unit || "").trim();
  if (MIN.test(u)) return "min";
  if (HOUR.test(u)) return "h";
  return null;
}

export function clock(ms) {
  const s = Math.max(0, Math.floor(ms / 1000));
  const hh = Math.floor(s / 3600), mm = Math.floor((s % 3600) / 60), ss = s % 60;
  const p = (n) => String(n).padStart(2, "0");
  return hh ? `${hh}:${p(mm)}:${p(ss)}` : `${p(mm)}:${p(ss)}`;
}

const round1 = (n) => Math.round(n * 10) / 10;

export async function renderTimer(root, params) {
  let view;
  try { view = await api.get(`/api/today?date=${todayStr()}`); } catch (e) { errorBox(root, e, () => renderTimer(root, params)); return; }
  const items = view.items.filter((i) => timerMode(i.habit));
  const body = h("div", { class: "stack timer" });
  clear(root).append(pageHead("", "Timer"), body);
  let tick = null;

  const paintIdle = () => {
    clear(body);
    if (tick) { clearInterval(tick); tick = null; }
    if (!items.length) {
      body.append(h("div", { class: "panel stack-sm" },
        h("p", { class: "hint" }, "Der Timer braucht ein Habit mit Zahl in Minuten oder Stunden (zum Beispiel Lesen, 30 Min) oder ein Ja/Nein-Habit, das beim Stoppen abgehakt wird. Lege eins an, dann taucht es hier auf."),
        h("a", { class: "btn btn--accent", href: "#/habits?neu=1" }, "+ Habit")));
      return;
    }
    body.append(h("p", { class: "hint" }, "Wähle ein Habit und starte. Beim Stoppen wird die Zeit zum heutigen Wert addiert."),
      h("ul", { class: "habit-list timer-list", "aria-label": "Habits für den Timer" }, items.map((it) => {
        const mode = timerMode(it.habit);
        const meta = mode === "check" ? (it.done ? "Heute schon erledigt" : "Wird beim Stoppen abgehakt")
          : `Heute ${it.value ?? 0} von ${it.habit.target} ${it.habit.unit}`;
        return h("li", { class: "habit", style: { "--hc": colorVar(it.habit.color) } },
          h("div", { class: "habit-main timer-row" },
            h("span", { class: "check" }, h("span", { class: "glyph" }, it.habit.icon || it.habit.title.slice(0, 1).toUpperCase())),
            h("span", {}, h("span", { class: "habit-title" }, it.habit.title), h("br"), h("span", { class: "habit-meta" }, meta)),
            h("button", { type: "button", class: "btn btn--primary btn--sm", "aria-label": `Timer für ${it.habit.title} starten`, onclick: () => start(it.habit) }, "Starten")));
      })));
  };

  const start = (habit) => {
    save({ habit: habit.id, title: habit.title, started: Date.now() });
    haptics.tap();
    paintRunning();
  };

  const paintRunning = () => {
    const t = runningTimer();
    if (!t) { paintIdle(); return; }
    const out = h("p", { class: "timer-clock", role: "timer", "aria-live": "off" }, clock(Date.now() - t.started));
    clear(body);
    body.append(h("div", { class: "panel stack timer-run" },
      h("span", { class: "meta-label" }, "Läuft"),
      h("h2", { class: "shelf-title" }, t.title),
      out,
      h("button", { type: "button", class: "btn btn--primary btn--block", onclick: () => stop(t) }, "Stoppen und eintragen"),
      h("button", { type: "button", class: "btn btn--outline btn--block", onclick: () => { save(null); paintIdle(); toast("Timer verworfen"); } }, "Verwerfen")));
    if (tick) clearInterval(tick);
    tick = setInterval(() => {
      if (!out.isConnected) { clearInterval(tick); tick = null; return; }
      out.textContent = clock(Date.now() - t.started);
    }, 500);
  };

  async function stop(t) {
    const habit = items.find((i) => i.habit.id === t.habit)?.habit;
    if (!habit) { save(null); paintIdle(); toast("Das Habit gibt es nicht mehr"); return; }
    const minutes = (Date.now() - t.started) / 60000;
    const mode = timerMode(habit);
    const cur = items.find((i) => i.habit.id === habit.id);
    let res;
    if (mode === "check") res = await guard(() => api.put(`/api/habits/${habit.id}/check`, { date: todayStr(), done: true }));
    else {
      const add = mode === "h" ? minutes / 60 : minutes;
      const next = round1((cur.value || 0) + Math.max(add, mode === "h" ? 0.1 : 0.1));
      res = await guard(() => api.put(`/api/habits/${habit.id}/check`, { date: todayStr(), value: next }));
    }
    if (!res) return;
    save(null);
    haptics.success();
    const shown = minutes < 1 ? "unter einer Minute" : `${Math.round(minutes)} Min`;
    toast(mode === "check" ? `${habit.title} abgehakt (${shown})` : `${shown} bei ${habit.title} eingetragen`);
    await renderTimer(root);
  }

  const wanted = Number(params?.get("habit"));
  if (!runningTimer() && wanted) {
    const found = items.find((i) => i.habit.id === wanted)?.habit;
    history.replaceState(null, "", "#/timer");
    if (found) { start(found); return; }
  }
  if (runningTimer()) paintRunning(); else paintIdle();
}
