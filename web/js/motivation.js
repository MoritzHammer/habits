// Motivation: schlechte Tage aufschreiben, Gründe, Identität, Belohnungen und Hinweise auf der Übersicht.
import { api, guard } from "./api.js";
import { h, clear, icon, pageHead, errorBox, todayStr, parseYmd } from "./util.js";
import { toast, confirmSheet } from "./ui.js";
import { haptics } from "./haptics.js";

const MOOD = ["Mies", "Schlecht", "Okay", "Gut", "Super"];
const de = (n) => String(Math.round(n * 10) / 10).replace(".", ",");
const dayLabel = (d) => parseYmd(d).toLocaleDateString("de-DE", { weekday: "short", day: "numeric", month: "short" });

function moodPicker(onPick) {
  const box = h("div", { class: "scale", role: "group", "aria-label": "Stimmung" });
  let cur = 0;
  MOOD.forEach((w, i) => box.append(h("button", {
    type: "button", title: w, "aria-label": `Stimmung: ${w}`, "aria-pressed": "false",
    onclick: () => { cur = cur === i + 1 ? 0 : i + 1; [...box.children].forEach((b, j) => b.setAttribute("aria-pressed", String(cur === j + 1))); haptics.tap(); onPick(cur); },
  }, String(i + 1))));
  return box;
}

function moodBars(moods) {
  const by = new Map(moods.map((m) => [m.day, m.mood]));
  const bars = h("div", { class: "mot-bars", role: "img", "aria-label": "Stimmung der letzten 30 Tage" });
  for (let i = 29; i >= 0; i--) {
    const d = new Date(); d.setDate(d.getDate() - i);
    const key = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    const v = by.get(key);
    bars.append(h("span", { class: `mot-bar${v ? ` m${v}` : ""}`, title: v ? `${dayLabel(key)}: ${MOOD[v - 1]}` : dayLabel(key), style: { "--v": v ? String(v / 5) : "0.06" } }));
  }
  return bars;
}

function habitCard(x, reload) {
  const progress = x.reward ? Math.min(100, Math.round((x.reward_progress / x.reward_after) * 100)) : 0;
  return h("li", { class: "panel mot-habit", style: { "--hc": `var(--${x.color})` } },
    h("div", { class: "row row--between" },
      h("span", { class: "panel-title" }, `${x.icon ? `${x.icon} ` : ""}${x.title}`),
      h("button", { type: "button", class: "btn btn--sm btn--outline", onclick: async () => {
        const [list, { openEditor }] = await Promise.all([api.get("/api/habits"), import("./habit-editor.js")]);
        const habit = list.find((y) => y.id === x.id);
        if (habit) openEditor(habit, { onSaved: reload });
      } }, "Bearbeiten")),
    x.why ? h("p", { class: "mot-why" }, `„${x.why}“`) : h("p", { class: "hint" }, "Noch kein Grund. Mit „Bearbeiten“ einen Satz festhalten."),
    x.identity ? h("p", { class: "meta-label" }, `${x.identity}: ${x.total} ${x.total === 1 ? "Stimme" : "Stimmen"}`) : null,
    x.reward ? h("div", { class: "stack-sm" },
      h("div", { class: "row row--between" },
        h("span", { class: "meta-label" }, `Belohnung: ${x.reward}`),
        h("span", { class: "meta-label" }, x.reward_due ? "erreicht" : `${x.reward_progress} von ${x.reward_after} Tagen`)),
      h("div", { class: "bar-track" }, h("div", { class: "bar-fill", style: { width: `${x.reward_due ? 100 : progress}%` } })),
      x.reward_due ? h("button", { type: "button", class: "btn btn--sm", onclick: async () => {
        if (await guard(() => api.post(`/api/habits/${x.id}/reward/claim`))) { haptics.success(); toast(`Genieß es: ${x.reward}`, { gold: true }); reload(); }
      } }, "Abgeholt") : null) : null);
}

/** Eigene Zitate und Dinge, auf die man stolz ist. */
function itemsPanel(items, reload) {
  let kind = "proud";
  const text = h("textarea", { class: "input", id: "mot-item", maxLength: 600, rows: 2, placeholder: "Ein Satz, ein Zitat oder etwas, das du geschafft hast", "aria-label": "Text" });
  const source = h("input", { class: "input", maxLength: 80, placeholder: "Von wem? (optional)", "aria-label": "Quelle", autocomplete: "off" });
  const seg = h("div", { class: "mode-switch", role: "group", "aria-label": "Art" });
  const paint = () => [...seg.children].forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === kind)));
  for (const [v, label] of [["proud", "Stolz"], ["quote", "Zitat"]]) seg.append(h("button", { type: "button", dataset: { v }, onclick: () => { kind = v; paint(); } }, label));
  paint();
  const add = h("button", { type: "button", class: "btn btn--outline", onclick: async () => {
    if (!text.value.trim()) { toast("Schreib erst etwas auf."); return; }
    add.disabled = true;
    const r = await guard(() => api.post("/api/motivation/items", { kind, text: text.value, source: source.value }));
    add.disabled = false;
    if (r) { haptics.success(); reload(); }
  } }, "Hinzufügen");
  const list = items.length
    ? h("ul", { class: "mot-notes" }, items.map((x) => h("li", { class: `mot-note mot-item--${x.kind}` },
      h("div", { class: "row row--between" },
        h("span", { class: "meta-label" }, x.kind === "quote" ? "Zitat" : "Stolz"),
        h("button", { type: "button", class: "icon-btn", "aria-label": "Eintrag löschen", onclick: () => confirmSheet("Eintrag löschen?", "Der Eintrag geht verloren.", "Löschen", async () => {
          await guard(() => api.del(`/api/motivation/items/${x.id}`));
          reload();
        }) }, icon("close"))),
      h("p", { class: x.kind === "quote" ? "mot-why" : "mot-text" }, x.kind === "quote" ? `„${x.text}“` : x.text),
      x.source ? h("p", { class: "meta-label" }, x.source) : null)))
    : h("p", { class: "hint" }, "Noch leer. Sammle hier, was dich stolz macht und was dich trägt, in deinen eigenen Worten.");
  return h("div", { class: "panel mot-items" }, h("h3", { class: "shelf-title" }, "Worauf ich stolz bin"), seg, text, source, add, list);
}

export async function renderMotivation(root) {
  let data;
  try { data = await api.get("/api/motivation"); } catch (e) { errorBox(root, e, () => renderMotivation(root)); return; }
  const reload = () => renderMotivation(root);
  const pool = [
    ...data.habits.filter((x) => x.why).map((x) => ({ text: x.why, from: x.title })),
    ...data.items.map((x) => ({ text: x.text, from: x.source || (x.kind === "quote" ? "Zitat" : "Stolz") })),
  ];
  const pick = pool.length ? pool[Math.floor(Math.random() * pool.length)] : null;
  const low = data.avg_mood_week != null && data.avg_mood_week <= 2.5;

  let mood = 0;
  const text = h("textarea", { class: "input", id: "mot-text", maxLength: 2000, rows: 4, placeholder: "Wie geht es dir gerade? Was ist heute schwer? Schreib es auf, es bleibt nur bei dir.", "aria-label": "Eintrag" });
  const save = h("button", { type: "button", class: "btn btn--primary", onclick: async () => {
    if (!text.value.trim()) { toast("Schreib erst etwas auf."); return; }
    save.disabled = true;
    const r = await guard(() => api.post("/api/motivation/notes", { text: text.value, mood: mood || undefined, date: todayStr() }));
    save.disabled = false;
    if (r) { haptics.success(); toast("Aufgeschrieben"); window.dispatchEvent(new CustomEvent("habits:changed")); reload(); }
  } }, "Aufschreiben");

  const notes = data.notes.length
    ? h("ul", { class: "mot-notes" }, data.notes.map((n) => h("li", { class: "mot-note" },
      h("div", { class: "row row--between" },
        h("span", { class: "meta-label" }, `${dayLabel(n.day)}${n.mood ? `, ${MOOD[n.mood - 1]}` : ""}`),
        h("button", { type: "button", class: "icon-btn", "aria-label": "Eintrag löschen", onclick: () => confirmSheet("Eintrag löschen?", "Der Eintrag geht verloren.", "Löschen", async () => {
          await guard(() => api.del(`/api/motivation/notes/${n.id}`));
          reload();
        }) }, icon("close"))),
      h("p", { class: "mot-text" }, n.text))))
    : h("p", { class: "hint" }, "Noch nichts aufgeschrieben. An schlechten Tagen hilft es, es loszuwerden und später nachzulesen, wie du da wieder rausgekommen bist.");

  clear(root).append(
    pageHead("Motivation", "Dein Warum"),
    h("div", { class: "today-grid" },
      h("div", { class: "today-side" },
        pick || low ? h("div", { class: "panel mot-boost" },
          h("h3", { class: "shelf-title" }, low ? "Eine harte Woche. Das hier zählt trotzdem." : "Woran du dich erinnern wolltest"),
          pick ? h("p", { class: "mot-why" }, `„${pick.text}“`) : null,
          pick ? h("p", { class: "meta-label" }, pick.from) : null,
          h("p", { class: "hint" }, `In den letzten 30 Tagen hast du ${data.done_30} Haken gesetzt, insgesamt ${data.done_all}. Jeder war eine Entscheidung.`)) : null,
        itemsPanel(data.items, reload),
        h("div", { class: "panel" },
          h("h3", { class: "shelf-title" }, "Schlechter Tag? Schreib es auf"),
          text, moodPicker((v) => { mood = v; }), save),
        h("div", { class: "panel" },
          h("h3", { class: "shelf-title" }, "Stimmung, 30 Tage"),
          data.moods.length ? moodBars(data.moods) : h("p", { class: "hint" }, "Noch keine Stimmung eingetragen. Das geht hier oder auf der Übersicht."),
          data.avg_mood != null ? h("p", { class: "meta-label" }, `Ø ${de(data.avg_mood)} von 5${data.avg_mood_week != null ? `, letzte Woche Ø ${de(data.avg_mood_week)}` : ""}`) : null)),
      h("div", { class: "today-main stack" },
        h("h3", { class: "shelf-title" }, "Gründe, Identität, Belohnungen"),
        data.habits.length ? h("ul", { class: "mot-habits" }, data.habits.map((x) => habitCard(x, reload))) : h("p", { class: "hint" }, "Lege zuerst ein Habit an."),
        h("h3", { class: "shelf-title" }, "Einträge"),
        notes)));
}

/** Hinweise für die Übersicht (nur heute). Gibt Element und die IDs der gestern verpassten Habits zurück. */
export function hintsCard(hints, reload) {
  if (!hints) return { el: null, missed: new Set() };
  const parts = [];
  const rowItem = (cls, ...kids) => h("div", { class: `mot-hint ${cls}` }, ...kids);
  for (const x of hints.missed) {
    parts.push(rowItem("is-missed",
      h("span", { class: "panel-title" }, `${x.icon ? `${x.icon} ` : ""}${x.title}: nie zweimal verpassen`),
      h("span", { class: "hint" }, x.why ? `Gestern ausgelassen. Dein Grund: „${x.why}“` : "Gestern ausgelassen. Heute zählt, auch in klein.")));
  }
  for (const x of hints.rewards) {
    parts.push(rowItem("is-reward",
      h("span", { class: "panel-title" }, `${x.title}: ${x.after} Tage geschafft`),
      h("span", { class: "hint" }, `Du wolltest dir gönnen: ${x.reward}`),
      h("button", { type: "button", class: "btn btn--sm", onclick: async () => {
        if (await guard(() => api.post(`/api/habits/${x.id}/reward/claim`))) { haptics.success(); toast(`Genieß es: ${x.reward}`, { gold: true }); reload(); }
      } }, "Abgeholt")));
  }
  for (const x of hints.raise) {
    const unit = x.field === "target" ? ` ${x.unit || ""}`.trimEnd() : " pro Woche";
    parts.push(rowItem("is-raise",
      h("span", { class: "panel-title" }, `${x.title} fällt dir leicht`),
      h("span", { class: "hint" }, `Anstrengung im Schnitt ${de(x.avg)} von 5 (${x.n} Mal). Ziel von ${de(x.from)} auf ${de(x.to)}${unit} anheben?`),
      h("div", { class: "row" },
        h("button", { type: "button", class: "btn btn--sm", onclick: async () => {
          if (await guard(() => api.post(`/api/habits/${x.id}/raise`))) { haptics.success(); toast("Ziel angehoben"); window.dispatchEvent(new CustomEvent("habits:changed")); reload(); }
        } }, "Anheben"),
        h("button", { type: "button", class: "btn btn--sm btn--outline", onclick: async () => { await guard(() => api.post(`/api/habits/${x.id}/raise/dismiss`)); reload(); } }, "Später"))));
  }
  for (const x of hints.anniversaries) {
    const key = `habits.anniv.${x.id}.${x.days}`;
    if (localStorage.getItem(key)) continue;
    parts.push(rowItem("is-anniv",
      h("div", { class: "row row--between" },
        h("span", { class: "panel-title" }, `Vor ${x.days} Tagen hast du mit „${x.title}“ angefangen`),
        h("button", { type: "button", class: "icon-btn", "aria-label": "Ausblenden", onclick: (e) => { localStorage.setItem(key, "1"); e.currentTarget.closest(".mot-hint").remove(); } }, icon("close"))),
      h("span", { class: "hint" }, `${x.total} Mal erledigt${x.identity ? `. ${x.identity}.` : "."}`),
      x.note ? h("span", { class: "mot-why" }, `Deine erste Notiz: „${x.note}“`) : null));
  }
  if (!parts.length) return { el: null, missed: new Set() };
  return { el: h("div", { class: "panel mot-hints", "aria-label": "Motivation" }, ...parts), missed: new Set(hints.missed.map((x) => x.id)) };
}
