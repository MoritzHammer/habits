import { api, guard } from "./api.js";
import { h, errorBox, s, clear, pageHead, flame, icon, colorVar, longDate, addDays, todayStr, plural, rhythmLabel, parseYmd, DAY_LABELS } from "./util.js";
import { haptics } from "./haptics.js";
import { burst, confetti, pop } from "./fx.js";
import { pressable } from "./longpress.js";
import { openSheet, toast } from "./ui.js";
import { openEditor } from "./habit-editor.js";
import { ring, updateRing } from "/widget/render.js";
import { moodCard } from "./mood.js";
import { hintsCard } from "./motivation.js";
import { cheerRow } from "./cheer.js";
import { openReview, openYearReview } from "./review.js";
import { openDayTypeSheet } from "./daytypes.js";
import { periodRow, goalRow, goalSheet } from "./goals.js";
import { timerMode } from "./timer.js";
import { queue, saveQueue, failedQueue, flushQueue, openQueueSheet } from "./offline-queue.js";

const MILESTONES = [3, 7, 14, 21, 30, 50, 75, 100, 150, 200, 365, 500, 1000];
const EFFORT_LABEL = { 1: "mühelos", 2: "leicht", 3: "mittel", 4: "schwer", 5: "sehr schwer" };

export { flushQueue };

let achievementsAt = 0;
/** Zeigt neu freigeschaltete Erfolge genau einmal an. */
export async function checkAchievements() {
  if (Date.now() - achievementsAt < 2500) return;
  achievementsAt = Date.now();
  try {
    const res = await api.get("/api/achievements");
    const fresh = res.badges.filter((b) => b.new);
    if (!fresh.length) return;
    await api.post("/api/achievements/seen");
    haptics.streak();
    fresh.forEach((b, i) => setTimeout(() => toast(`Erfolg: ${b.title}`, { gold: true, ms: 4500 }), i * 900));
  } catch { /* nicht kritisch */ }
}

const CHEER_TEXT = { fire: "feuert dich an", clap: "klatscht für dich", muscle: "sagt: weiter so", nudge: "erinnert dich" };
const CHEER_SYM = { fire: "🔥", clap: "👏", muscle: "💪", nudge: "👋" };
let cheersAt = 0;
/** Zeigt neues Anfeuern aus der Gruppe genau einmal an. */
export async function checkCheers() {
  if (Date.now() - cheersAt < 2500) return;
  cheersAt = Date.now();
  try {
    const list = await api.get("/api/cheers");
    if (!list.length) return;
    await api.post("/api/cheers/seen");
    haptics.streak();
    list.slice(0, 4).forEach((c, i) => setTimeout(() => toast(`${CHEER_SYM[c.kind] || "🔥"} ${c.from} ${CHEER_TEXT[c.kind] || "feuert dich an"}${c.habit ? `: ${c.habit}` : ""}`, { ms: 4500 }), i * 900));
  } catch { /* nicht kritisch */ }
}

const REVIEW_KEY = "habits.review";

/** Zusammenhänge: Habits mit dem größten Unterschied bei Stimmung oder Energie (mindestens je drei Tage mit und ohne). */
function insightsCard(m) {
  const f = (v) => String(Math.round(v * 10) / 10).replace(".", ",");
  const top = (m?.habits || []).map((x) => ({ ...x, diff: x.with - x.without })).filter((x) => Math.abs(x.diff) >= 0.2)
    .sort((a, b) => Math.abs(b.diff) - Math.abs(a.diff)).slice(0, 3);
  if (!top.length) return null;
  return h("div", { class: "panel today-insights stack-sm" },
    h("h3", { class: "shelf-title" }, "Zusammenhänge"),
    ...top.map((x) => h("div", { class: "stat-row" },
      h("span", { class: "panel-title" }, `${x.icon ? `${x.icon} ` : ""}${x.title}`),
      h("span", { class: "meta-label" }, `${x.metric === "mood" ? "Stimmung" : "Energie"} Ø ${f(x.with)} mit, ${f(x.without)} ohne (${x.diff >= 0 ? "+" : ""}${f(x.diff)})`))),
    h("a", { class: "btn btn--outline btn--sm", href: "#/stats" }, "Mehr in der Statistik"));
}

export async function renderToday(root, params) {
  const date = /^\d{4}-\d{2}-\d{2}$/.test(params.get("d") || "") ? params.get("d") : todayStr();
  const isToday = date === todayStr();
  let view;
  let cats = [];
  let review = null;
  let periods = [];
  let bigGoals = [];
  let links = null;
  let hintData = null;
  try {
    const bundle = await api.get(`/api/today/bundle?date=${date}`);
    view = bundle.today;
    cats = bundle.categories || [];
    review = bundle.review || null;
    periods = bundle.periods || [];
    bigGoals = (bundle.goals || []).filter((g) => !g.archived && g.progress != null);
    links = bundle.mood || null;
    hintData = bundle.hints || null;
  } catch (e) {
    errorBox(root, e, () => renderToday(root, params));
    return;
  }
  await flushQueue();

  const list = h("ul", { class: "habit-list", "aria-label": "Habits" });
  const chips = h("div", { class: "chips", role: "group", "aria-label": "Kategorie filtern" });
  const weekHead = h("div", { class: "week-head", "aria-hidden": "true" });
  let catFilter = sessionStorage.getItem("habits.cat") || "";
  // Filter: alle, nur offene, offene nach Dringlichkeit sortiert.
  let filter = ["open", "urgent"].includes(localStorage.getItem("habits.filter")) ? localStorage.getItem("habits.filter") : "all";
  const isOpen = (i) => i.open && !i.done && !i.skipped;
  /** Kleiner Wert = dringender: Wochenziel nur noch knapp erreichbar, überfällig, mit Uhrzeit, Wochenziel, Rest. */
  function urgency(i) {
    const nowMin = new Date().getHours() * 60 + new Date().getMinutes();
    const mins = (t) => { const [a, b] = t.split(":"); return Number(a) * 60 + Number(b); };
    let daysLeft = 7;
    if (i.week) { const idx = i.week.findIndex((c) => c.d === date); if (idx >= 0) daysLeft = 7 - idx; }
    const remaining = i.week_target ? Math.max(0, i.week_target - (i.week_done || 0)) : 0;
    if (i.week_target && remaining >= daysLeft) return (daysLeft - remaining) / 100;
    if (i.slot) {
      const end = i.slot.to ? mins(i.slot.to) : mins(i.slot.from);
      if (isToday && nowMin > end) return 1 + (nowMin - end) / 10000;
      return 2 + mins(i.slot.from) / 10000;
    }
    if (i.week_target) return 3 + (daysLeft - remaining) / 100;
    return 4;
  }
  const PRIO_RANK = { must: 0, should: 1, nice: 2 };
  const prio = (i) => PRIO_RANK[i.habit.priority] ?? 0;
  const shown = () => {
    const base = view.items.filter((i) => !catFilter || String(i.habit.category_id) === catFilter);
    if (filter === "all") return chained(base);
    const open = base.filter(isOpen);
    if (filter === "open") return chained(open);
    return open.map((i, n) => ({ i, n, u: urgency(i) })).sort((a, b) => prio(a.i) - prio(b.i) || a.u - b.u || a.n - b.n).map((x) => x.i);
  };
  /** Habits, die auf ein anderes folgen, stehen direkt hinter diesem. */
  function chained(items) {
    const ids = new Set(items.map((i) => i.habit.id));
    const out = [];
    const place = (it, depth = 0) => {
      out.push(it);
      if (depth > 10) return;
      for (const f of items.filter((x) => x.habit.after_id === it.habit.id && !out.includes(x))) place(f, depth + 1);
    };
    for (const it of items) if (!it.habit.after_id || !ids.has(it.habit.after_id)) place(it);
    for (const it of items) if (!out.includes(it)) out.push(it);
    return out;
  }
  function paintChips() {
    clear(chips);
    const used = cats.filter((c) => view.items.some((i) => i.habit.category_id === c.id));
    if (used.length < 1) return;
    if (catFilter && !used.some((c) => String(c.id) === catFilter)) catFilter = "";
    for (const [v, label] of [["", "Alle"], ...used.map((c) => [String(c.id), c.name])]) {
      chips.append(h("button", { type: "button", class: "chip", "aria-pressed": String(catFilter === v), onclick: () => {
        catFilter = v;
        sessionStorage.setItem("habits.cat", v);
        paintChips();
        paintList();
      } }, label));
    }
  }
  function paintHead() {
    clear(weekHead);
    const first = view.items[0]?.week;
    if (!first) return;
    first.forEach((c, i) => weekHead.append(h("span", { class: `wh${c.d === date ? " is-sel" : ""}${c.d === todayStr() ? " is-today" : ""}` },
      DAY_LABELS[i], h("b", {}, String(parseYmd(c.d).getDate())))));
  }
  const ringHost = h("div");
  const bar = h("div");
  const rows = new Map();
  let mode = localStorage.getItem("habits.view") === "plan" ? "plan" : "list";
  const viewSeg = h("div", { class: "seg view-seg", role: "group", "aria-label": "Ansicht" },
    ...[["list", "Liste"], ["plan", "Tagesplan"]].map(([v, label]) => h("button", { type: "button", "aria-pressed": String(mode === v), dataset: { v }, onclick: () => {
      mode = v;
      localStorage.setItem("habits.view", v);
      window.dispatchEvent(new Event("habits:view"));
      viewSeg.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === v)));
      paintList();
    } }, label)));

  const filterSeg = h("div", { class: "seg view-seg filter-seg", role: "group", "aria-label": "Filter" },
    ...[["all", "Alle"], ["open", "Offen"], ["urgent", "Dringlich"]].map(([v, label]) => h("button", { type: "button", "aria-pressed": String(filter === v), dataset: { f: v }, title: v === "urgent" ? "Nur Offenes, das Dringendste zuerst" : undefined, onclick: () => {
      filter = v;
      localStorage.setItem("habits.filter", v);
      filterSeg.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.f === v)));
      paintList();
    } }, label)));

  const head = pageHead(view.day_type?.name ? h("span", { class: "dt-label" }, h("span", { class: "dt-dot", style: { background: colorVar(view.day_type.color) }, "aria-hidden": "true" }), view.day_type.name) : "", isToday ? "Übersicht" : "Tag",
    h("div", { class: "daynav" },
      h("button", { type: "button", class: "icon-btn", title: "Vorheriger Tag", "aria-label": "Vorheriger Tag", onclick: () => go(addDays(date, -1)) }, icon("left")),
      h("span", { class: "hint" }, longDate(date)),
      h("button", { type: "button", class: "icon-btn", title: "Nächster Tag", "aria-label": "Nächster Tag", disabled: date >= todayStr(), onclick: () => go(addDays(date, 1)) }, icon("right")),
      !isToday && h("button", { type: "button", class: "btn btn--sm", onclick: () => go(todayStr()) }, "Heute"),
      h("button", { type: "button", class: "btn btn--sm", title: "Tagestyp nur für diesen Tag ändern", onclick: () => openDayTypeSheet(date, view.day_type, () => renderToday(root, params)) }, view.day_type?.overridden ? "Typ geändert" : "Tagestyp")));
  const reviewCard = review?.has_data && localStorage.getItem(REVIEW_KEY) !== review.week_start
    ? h("div", { class: "review-card" },
      h("button", { type: "button", class: "review-open", onclick: () => { openReview(review); } },
        h("span", { class: "panel-title" }, "Dein Wochenrückblick ist da"),
        h("span", { class: "meta-label" }, review.rate != null ? `${Math.round(review.rate * 100)} % der Woche geschafft` : "Die letzte Woche")),
      h("button", { type: "button", class: "icon-btn", "aria-label": "Rückblick ausblenden", onclick: (e) => {
        localStorage.setItem(REVIEW_KEY, review.week_start);
        e.currentTarget.closest(".review-card").remove();
      } }, icon("close")))
    : null;
  if (reviewCard) reviewCard.querySelector(".review-open").addEventListener("click", () => localStorage.setItem(REVIEW_KEY, review.week_start));
  // Im Dezember: Karte zum Jahresrückblick, bis sie weggetippt wird (einmal pro Jahr).
  const nowD = new Date();
  const yearKey = `habits.yearreview.${nowD.getFullYear()}`;
  const yearCard = isToday && nowD.getMonth() === 11 && !localStorage.getItem(yearKey)
    ? h("div", { class: "review-card" },
      h("button", { type: "button", class: "review-open", onclick: () => openYearReview() },
        h("span", { class: "panel-title" }, `Dein Jahresrückblick ${nowD.getFullYear()}`),
        h("span", { class: "meta-label" }, "Stärkster Monat, zuverlässigste Habits")),
      h("button", { type: "button", class: "icon-btn", "aria-label": "Jahresrückblick ausblenden", onclick: (e) => {
        localStorage.setItem(yearKey, "1");
        e.currentTarget.closest(".review-card").remove();
      } }, icon("close")))
    : null;
  const hints = hintsCard(hintData, () => renderToday(root, params));
  clear(root).append(head, h("div", { class: "today-grid" },
    h("div", { class: "today-side" },
      view.items.length ? h("div", { class: "panel today-summary" }, ringHost, bar) : null,
      hints.el,
      reviewCard,
      yearCard,
      view.items.length ? h("div", { class: "panel today-mood" }, moodCard(date, view.mood)) : null,
      insightsCard(links),
      periods.length || bigGoals.length ? h("div", { class: "panel today-goals" },
        h("h3", { class: "shelf-title" }, "Ziele"),
        periods.map((p) => periodRow(p)),
        bigGoals.map((g) => goalRow(g, () => goalSheet(g, () => renderToday(root, params))))) : null),
    h("div", { class: "today-main stack" }, h("div", { class: "row seg-row" }, viewSeg, filterSeg), chips, weekHead, list)));

  function go(d) {
    location.hash = d === todayStr() ? "#/" : `#/?d=${d}`;
  }

  function paintSummary() {
    const node = ringHost.firstElementChild;
    if (node) updateRing(node, view.summary.complete, view.summary.total);
    else ringHost.append(ring(view.summary.complete, view.summary.total));
    clear(bar);
    const qTotal = queue().length + failedQueue().length;
    if (view.items.length) {
      if (view.summary.open === 0) {
        bar.append(h("div", { class: "all-done" }, icon("today"), "Alles erledigt"));
      } else {
        bar.append(h("button", { type: "button", class: "btn btn--primary btn--block", onclick: doAll }, `Alle erledigt (${view.summary.open})`));
      }
    }
    if (qTotal > 0) {
      bar.append(h("button", { type: "button", class: "btn btn--outline btn--sm", style: { "margin-top": ".5rem" }, onclick: () => openQueueSheet(() => renderToday(root, params)) }, `Warteschlange (${qTotal})`));
    }
  }

  const fmtNum = (n) => String(Math.round(n * 100) / 100).replace(".", ",");

  function meta(item) {
    const hb = item.habit;
    const parts = [];
    if (item.paused) parts.push("Pause");
    else if (item.skipped) parts.push("Übersprungen");
    else if (hb.kind === "count") parts.push(`${fmtNum(item.value ?? 0)} ${hb.mode === "quit" ? "bei höchstens" : "von"} ${fmtNum(hb.target)}${hb.unit ? ` ${hb.unit}` : ""}`);
    else parts.push(baseMeta(item));
    if (item.minimal_done) parts.push("Minimalversion");
    if (item.done && item.effort) parts.push(`Anstrengung ${item.effort}/5`);
    if (item.open && item.overdue > 1.001) parts.push(`${Math.round(item.overdue * 100)} % überfällig`);
    else if (item.strength >= 0.05) parts.push(`Stärke ${Math.round(item.strength * 100)} %`);
    if (item.note) parts.push("Notiz");
    if (item.members > 1) parts.push(`${item.members} Personen`);
    return parts.join(", ");
  }

  const PRIO_LABEL = { should: "Sollte", nice: "Wäre schön" };
  function baseMeta(item) {
    const tag = PRIO_LABEL[item.habit.priority];
    const text = baseMetaText(item);
    return tag ? `${tag}, ${text}` : text;
  }

  function baseMetaText(item) {
    if (item.week_target) return `${item.week_done} von ${item.week_target} diese Woche`;
    if (item.streak >= 2) return `${item.streak} ${item.streak === 1 ? "Tag" : "Tage"} ${item.habit.mode === "quit" ? "durchgehalten" : "in Folge"}`;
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
    const strip = h("div", { class: "week-strip", role: "group", "aria-label": `Woche: ${hb.title}` });
    const half = hb.kind === "count" && hb.mode !== "quit"
      ? h("button", { type: "button", class: "half-btn", title: "Halbes Ziel", "aria-label": `Halbes Ziel: ${hb.title}`, onclick: () => { const it = rows.get(hb.id).item; if (!it.done && !it.skipped) setHalf(it); } }, "½")
      : hb.kind !== "count" && hb.minimal
        ? h("button", { type: "button", class: "half-btn", title: `Minimalversion: ${hb.minimal}`, "aria-label": `Minimalversion: ${hb.title}, ${hb.minimal}`, onclick: async () => {
          const it = rows.get(hb.id).item;
          if (it.done || it.skipped) return;
          const fresh = await setEntry(hb.id, { done: true, minimal: true });
          if (fresh) { haptics.success(); toast(`Minimalversion zählt: ${hb.minimal}`); }
        } }, "Min")
        : null;
    const stepsEl = h("div", { class: "habit-steps", hidden: true });
    const li = h("li", { class: "habit", style: { "--hc": colorVar(hb.color) }, dataset: { ...(hints.missed.has(hb.id) ? { missed: "1" } : {}), color: hb.color } }, main, half, stepsEl, strip);
    pressable(main, { onTap: () => toggle(item.habit.id), onLong: () => openMenu(item.habit.id) });
    rows.set(hb.id, { li, main, item, strip, stepsEl });
    patchRow(item);
    return li;
  }

  function patchRow(item) {
    const r = rows.get(item.habit.id);
    r.item = item;
    r.li.classList.toggle("is-done", item.done);
    r.li.classList.toggle("is-complete", item.complete);
    r.li.classList.toggle("is-skipped", !!item.skipped);
    r.li.classList.toggle("is-chained", !!item.habit.after_id && view.items.some((i) => i.habit.id === item.habit.after_id));
    r.main.setAttribute("aria-pressed", String(item.done));
    const hf = r.li.querySelector(".half-btn");
    if (hf) hf.hidden = item.done || !!item.skipped;
    r.main.querySelector(".habit-meta").textContent = meta(item);
    paintSteps(r, item);
    paintStrip(r, item);
    const st = r.main.querySelector(".streak");
    clear(st);
    if (item.streak >= 2) {
      st.classList.toggle("is-hot", item.streak >= 7);
      st.append(flame(), String(item.streak));
    }
  }

  function paintSteps(r, item) {
    const steps = item.habit.steps || [];
    r.stepsEl.hidden = !steps.length;
    if (!steps.length) { clear(r.stepsEl); return; }
    const state = steps.map((_, idx) => !!(item.steps_done?.[idx] ?? item.done));
    r.stepsEl.replaceChildren(...steps.map((label, idx) => {
      const cb = h("input", { type: "checkbox", checked: state[idx], onchange: async () => {
        const next = [...state];
        next[idx] = cb.checked;
        const allDone = next.every(Boolean);
        await setEntry(item.habit.id, { done: allDone, steps_done: next });
      } });
      return h("label", { class: "habit-step" }, cb, h("span", {}, label));
    }));
  }

  const GLYPH = { done: "✓", part: "◐", skip: "»", miss: "×" };
  const CELL_LABEL = { done: "erledigt", part: "teilweise", skip: "übersprungen", miss: "verpasst", open: "offen", none: "offen", future: "noch nicht", off: "nicht geplant" };

  function paintStrip(r, item) {
    clear(r.strip);
    for (const c of item.week) {
      const label = `${longDate(c.d)}: ${CELL_LABEL[c.s]}`;
      r.strip.append(h("button", {
        type: "button", class: `wc wc--${c.s}${c.d === date ? " is-sel" : ""}`, disabled: c.s === "future",
        "aria-label": label, title: label, onclick: () => cycleDay(item.habit, c),
      }, GLYPH[c.s] || ""));
    }
  }

  /** Tippen auf einen Tag der Woche: offen, erledigt, übersprungen, wieder offen. */
  async function cycleDay(hb, cell) {
    if (cell.s === "future") return;
    if (cell.d === date && cell.s !== "skip" && cell.s !== "off") return toggle(hb.id);
    const body = cell.s === "done" || cell.s === "part" ? { skip: true } : cell.s === "skip" ? { done: false } : { done: true };
    haptics.tap();
    const res = await guard(() => api.put(`/api/habits/${hb.id}/check`, { date: cell.d, ...body }));
    if (!res) return;
    if (cell.d === date) absorb(res);
    else absorb(await api.get(`/api/today?date=${date}`).catch(() => view));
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
    if (done) {
      const next = view.items.find((i) => i.habit.after_id === id && i.open);
      if (next) toast(`Als Nächstes: ${next.habit.title}`, { action: "Abhaken", ms: 5000, onAction: () => toggle(next.habit.id) });
      checkAchievements();
      checkCheers();
    }
    if (done && isToday && before > 0 && fresh.summary.open === 0) celebrate();
  }

  function absorb(fresh) {
    view = fresh;
    for (const it of fresh.items) if (rows.has(it.habit.id)) patchRow(it);
    paintSummary();
  }

  function paintList() {
    clear(list);
    rows.clear();
    list.classList.toggle("plan-mode", mode === "plan");
    weekHead.hidden = mode === "plan";
    const items = shown();
    if (mode === "plan") { paintPlan(items); return; }
    for (const it of items) list.append(rowEl(it));
    if (!items.length && view.items.length) list.append(h("li", { class: "hint empty-li" }, filter === "all" ? "Keine Habits in dieser Kategorie." : "Nichts offen. Gut gemacht."));
  }

  /** Tagesplan: Habits nach Beginn ihres Zeitfensters, offene mit überschrittenem Ende in Rot. */
  function paintPlan(items) {
    const nowMin = isToday ? new Date().getHours() * 60 + new Date().getMinutes() : -1;
    const mins = (t) => { const [a, b] = t.split(":"); return Number(a) * 60 + Number(b); };
    const planned = items.filter((i) => i.slot).sort((a, b) => a.slot.from.localeCompare(b.slot.from) || a.habit.title.localeCompare(b.habit.title));
    const loose = items.filter((i) => !i.slot);
    let currentNow = false;
    for (const it of planned) {
      const end = it.slot.to ? mins(it.slot.to) : mins(it.slot.from);
      const late = isToday && it.open && nowMin > end;
      const now = isToday && !currentNow && nowMin <= end;
      if (now) currentNow = true;
      list.append(h("li", { class: `plan-time${late ? " is-late" : ""}${now ? " is-now" : ""}`, "aria-hidden": "true" },
        it.slot.from, it.slot.to ? h("small", {}, `bis ${it.slot.to}`) : null, late ? h("small", {}, "überfällig") : null, now ? h("small", {}, "als Nächstes") : null));
      list.append(rowEl(it));
    }
    if (loose.length) {
      list.append(h("li", { class: "plan-time", "aria-hidden": "true" }, "Ohne Zeit"));
      for (const it of loose) list.append(rowEl(it));
    }
    if (!planned.length) list.prepend(h("li", { class: "hint empty-li" }, "Noch keine Zeiten gesetzt. Im Habit unter Tagesroutine einen Zeitraum eintragen."));
  }

  function celebrate() {
    haptics.celebrate();
    confetti();
    toast("Alles erledigt. Stark.", { gold: true });
    const el = ringHost.querySelector(".ring");
    if (el) pop(el);
  }

  async function doAll() {
    const open = shown().filter((i) => i.open);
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
    let fresh;
    if (catFilter) {
      // Mit Kategorie-Filter nur die sichtbaren Habits abhaken.
      for (const id of ids) await guard(() => api.put(`/api/habits/${id}/check`, { date, done: true }));
      fresh = await guard(() => api.get(`/api/today?date=${date}`));
    } else {
      fresh = await guard(() => api.post("/api/check-all", { date }));
    }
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

  async function membersSheet(hb) {
    const [list, group] = await Promise.all([guard(() => api.get(`/api/habits/${hb.id}/members`)), api.get(`/api/habits/${hb.id}/group`).catch(() => null)]);
    if (!list) return;
    openSheet(`Gemeinsam: ${hb.title}`, [
      group && group.members > 1 ? h("div", { class: "group-streak" },
        h("span", { class: "num" }, String(group.streak)),
        h("span", { class: "meta-label" }, group.all_today ? "Tage in Folge, alle sind heute durch" : "Tage in Folge, alle zusammen")) : null,
      h("div", {}, list.map((m) => h("div", { class: "stack-sm member" },
        h("div", { class: "stat-row" },
          h("span", { class: "panel-title" }, m.me ? `${m.name} (du)` : m.name),
          h("span", { class: "meta-label" }, `${m.done_today ? "Heute erledigt" : "Heute offen"}, Serie ${m.streak}`),
          h("span", { class: "bar-track" }, h("span", { class: "bar-fill", style: { width: `${Math.round(m.strength * 100)}%` } }))),
        m.me ? null : cheerRow(hb, m)))),
      h("p", { class: "hint" }, "Geteilt werden nur Name, Serie, Stärke und ob das Habit heute erledigt ist. Anfeuern geht einmal pro Person und Tag. Die Gruppenserie zählt Tage, an denen alle erledigt haben."),
    ]);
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
      toast(e.message || "Das hat nicht geklappt.", { kind: "error" });
      return undefined;
    }
    absorb(fresh);
    return fresh;
  }

  function flash(id) {
    const el = rows.get(id)?.main;
    if (!el) return;
    el.classList.remove("is-flash");
    void el.offsetWidth;
    el.classList.add("is-flash");
    setTimeout(() => el.classList.remove("is-flash"), 1200);
  }

  /** Halbes Ziel: speichert die Hälfte des Zielwerts, der Tag zählt als teilweise. */
  async function setHalf(item) {
    const hb = item.habit;
    const v = Math.round((hb.target / 2) * 100) / 100;
    const done = hb.minimal_target != null && v >= hb.minimal_target;
    const fresh = await setEntry(hb.id, { value: v, done });
    if (fresh) {
      haptics.tap();
      toast(`Halbes Ziel: ${fmtNum(v)}${hb.unit ? ` ${hb.unit}` : ""} von ${fmtNum(hb.target)}`, { kind: "ok" });
      flash(hb.id);
    }
  }

  function valueSheet(item) {
    const hb = item.habit;
    const input = h("input", { class: "input", type: "number", inputMode: "decimal", step: "any", min: 0, value: item.value ?? "", "aria-label": `Wert${hb.unit ? ` in ${hb.unit}` : ""}` });
    const close = openSheet(hb.title, [
      h("div", { class: "field" }, h("label", {}, `Wert${hb.unit ? ` (${hb.unit})` : ""}, Ziel ${fmtNum(hb.target)}`), input),
      h("div", { class: "sheet-actions" },
        hb.mode !== "quit" && h("button", { type: "button", class: "btn", onclick: () => { close(); setHalf(item); } }, `Hälfte (${fmtNum(hb.target / 2)})`),
        h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
          const v = Number(String(input.value).replace(",", "."));
          if (input.value === "" || !Number.isFinite(v) || v < 0) {
            input.setAttribute("aria-invalid", "true");
            input.focus();
            toast("Bitte eine Zahl eingeben", { kind: "error" });
            return;
          }
          close();
          const done = hb.mode === "quit" ? v <= hb.target : v >= hb.target || (hb.minimal_target != null && v >= hb.minimal_target);
          const fresh = await setEntry(hb.id, { value: v, done });
          if (fresh && done) { haptics.success(); burst(rows.get(hb.id).main.querySelector(".check"), hb.color); }
          if (fresh) {
            toast(`${fmtNum(v)}${hb.unit ? ` ${hb.unit}` : ""} gespeichert${done ? ", Ziel erreicht" : `, Ziel ${fmtNum(hb.target)}`}.`, { kind: "ok" });
            flash(hb.id);
          }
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
        h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
          close();
          const fresh = await setEntry(hb.id, { done: item.done, skip: item.skipped, value: item.value ?? undefined, note: area.value });
          if (fresh) { toast(area.value.trim() ? "Notiz gespeichert." : "Notiz entfernt.", { kind: "ok" }); flash(hb.id); }
        } }, "Notiz speichern"),
      ),
    ]);
  }

  function openMenu(id) {
    const { item } = rows.get(id);
    const hb = item.habit;
    const close = openSheet(hb.title, [
      h("div", { class: "menu-status" },
        h("span", { class: `badge${item.done ? " badge--ok" : ""}` }, item.skipped ? "Übersprungen" : item.done ? "Erledigt" : "Offen"),
        h("span", { class: "hint" }, `${rhythmLabel(hb)}${item.streak ? `, Serie ${item.streak}, Rekord ${item.best}` : ""}`),
        item.note && h("span", { class: "hint menu-note" }, `Notiz: ${item.note}`),
      ),
      item.done && h("div", { class: "effort" },
        h("div", { class: "meta-label" }, "Wie schwer ist es gefallen? (optional)"),
        h("div", { class: "seg effort-seg", role: "group", "aria-label": "Anstrengung von 1 bis 5" },
          ...[1, 2, 3, 4, 5].map((n) => h("button", { type: "button", "aria-pressed": String(item.effort === n), title: EFFORT_LABEL[n], onclick: async () => {
            close();
            const fresh = await setEntry(id, { done: true, minimal: !!item.minimal_done, value: item.value ?? undefined, effort: item.effort === n ? 0 : n });
            if (fresh) { haptics.tap(); toast(item.effort === n ? "Anstrengung entfernt" : `Anstrengung ${n} von 5: ${EFFORT_LABEL[n]}`, { kind: "ok" }); flash(id); }
          } }, String(n)))),
        h("span", { class: "hint" }, "1 = mühelos, 5 = sehr schwer. Nochmal tippen entfernt die Angabe.")),
      h("div", { class: "meta-label" }, "Heute"),
      h("div", { class: "menu-list" },
        h("button", { type: "button", class: "btn", onclick: () => { close(); toggle(id); } }, item.done ? "Als offen markieren" : "Als erledigt markieren"),
        hb.kind === "count" && hb.mode !== "quit" && h("button", { type: "button", class: "btn", onclick: () => { close(); setHalf(item); } }, `Halbes Ziel (${fmtNum(hb.target / 2)}${hb.unit ? ` ${hb.unit}` : ""})`),
        hb.kind === "count" && h("button", { type: "button", class: "btn", onclick: () => { close(); valueSheet(item); } }, "Wert eintragen"),
        hb.kind !== "count" && hb.minimal && !item.minimal_done && h("button", { type: "button", class: "btn", title: hb.minimal, onclick: async () => {
          close();
          const fresh = await setEntry(id, { done: true, minimal: true });
          if (fresh) { haptics.success(); toast(`Minimalversion zählt: ${hb.minimal}`); }
        } }, `Nur Minimalversion: ${hb.minimal}`),
        h("button", { type: "button", class: "btn", disabled: !item.skipped && item.jokers_left === 0, title: item.jokers_left === 0 ? "Alle Joker dieses Monats sind verbraucht" : "Überspringen", onclick: async () => {
          close();
          await setEntry(id, item.skipped ? { done: false } : { skip: true });
          if (!item.skipped) toast("Übersprungen, die Serie bleibt erhalten");
        } }, item.skipped ? "Überspringen aufheben" : item.jokers_left != null ? `Joker einsetzen (${item.jokers_left} übrig)` : "Überspringen"),
        h("button", { type: "button", class: "btn", onclick: () => { close(); noteSheet(item); } }, item.note ? "Notiz bearbeiten" : "Notiz hinzufügen"),
        timerMode(hb) && h("button", { type: "button", class: "btn", onclick: () => { close(); location.hash = `#/timer?habit=${id}`; } }, "Timer starten"),
        isToday && h("button", { type: "button", class: "btn", onclick: async () => {
          close();
          const ok = await guard(async () => { await api.put(`/api/habits/${id}/check`, { date: addDays(date, -1), done: true }); return true; });
          if (!ok) return;
          toast(`Für gestern abgehakt: ${hb.title}`, { kind: "ok" });
          haptics.success();
          flash(id);
        } }, "Für gestern nachtragen"),
      ),
      h("div", { class: "meta-label" }, "Verwalten"),
      h("div", { class: "menu-list" },
        item.members > 0 && h("button", { type: "button", class: "btn", onclick: () => { close(); membersSheet(hb); } }, "Gemeinsam ansehen"),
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
    paintChips();
    paintHead();
    paintList();
    if (isToday) checkCheers();
  }
  paintSummary();

  if (params.get("alle") === "1" && view.summary.open > 0) {
    history.replaceState(null, "", "#/");
    doAll();
  }
}
