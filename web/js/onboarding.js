// Einrichtung für neue Nutzer (Aufbau wie in der Bibliothek). Drei Wege: "Einrichtung starten",
// "Später" (nur im Browser gemerkt, frühestens am nächsten Tag) und "Nicht mehr anzeigen" (auf dem
// Server, gilt auf allen Geräten). Mitten drin verlassen: auf Heute erscheint ein ruhiger Hinweis.
// Wird per dynamischem import() geladen, nur wenn der Server die Einrichtung noch als offen meldet.
import { api } from "./api.js";
import { h, todayStr } from "./util.js";
import { toast } from "./ui.js";
import { prefs, applyTheme } from "./prefs.js";
import { backgroundPanel, sidebarSide, setSidebarSide } from "./background.js";

const keysFor = (me) => {
  const u = me?.username || "local";
  return { step: `habits.onb-step:${u}`, later: `habits.onb-later:${u}`, pending: `habits.onb-pending:${u}` };
};
const store = {
  get(k) { try { return localStorage.getItem(k); } catch { return null; } },
  set(k, v) { try { localStorage.setItem(k, String(v)); } catch { /* gesperrter Speicher */ } },
  del(k) { try { localStorage.removeItem(k); } catch { /* gesperrter Speicher */ } },
};

const SUGGESTIONS = [
  ["Wasser trinken", "blue"], ["Lesen", "red"], ["Sport", "ink"], ["Meditieren", "yellow"],
  ["Tagebuch", "green"], ["Spazieren", "green"], ["Früh aufstehen", "yellow"], ["Zähne mit Zahnseide", "blue"],
];

let active = null;

/** Beim Start: offene Entscheidung nachreichen, dann Assistent anbieten. */
export async function startOnboardingIfDue(opts) {
  const { me } = opts;
  const k = keysFor(me);
  const pending = store.get(k.pending);
  if (pending) {
    if (!(await flushDecision(me, pending))) return;
  }
  if (me.onboarding_done !== false) return;
  if (Number(store.get(k.step) || 0) >= 1) return; // mitten drin: Hinweis auf Heute
  if (store.get(k.later) === todayStr()) return;
  openOnboarding({ ...opts, manual: false });
}

/** Öffnet den Assistenten. `manual` startet von vorn, `resume` setzt beim gemerkten Schritt fort. */
export function openOnboarding({ me, manual = false, startTour = null, resume = false } = {}) {
  if (active) return;
  const steps = buildSteps();
  const stored = Number(store.get(keysFor(me).step) || 0);
  const index = resume && !manual ? Math.min(Math.max(stored, 0), steps.length - 1) : 0;
  const root = h("div", { class: "onb", role: "dialog", "aria-modal": "true", "aria-labelledby": "onb-title" });
  document.body.append(root);
  const inerted = [...document.body.children].filter((el) => el !== root && !el.inert && el.id !== "toasts" && el.tagName !== "SCRIPT");
  inerted.forEach((el) => { el.inert = true; });
  active = { root, me, steps, index, busy: false, lastFocus: document.activeElement, startTour, inerted, created: [] };
  root.addEventListener("keydown", onKeydown);
  renderStep();
  root.querySelector(".onb-panel")?.focus();
}

/** Kleiner Hinweis auf Heute, wenn der Assistent mitten drin verlassen wurde. */
export function mountResumeHint(viewRoot, { me, startTour = null } = {}) {
  if (!viewRoot || me?.onboarding_done !== false) return;
  const step = Number(store.get(keysFor(me).step) || 0);
  if (step < 1) return;
  const total = buildSteps().length;
  viewRoot.querySelector("#onb-resume")?.remove();
  const el = h("section", { class: "panel onb-resume", id: "onb-resume" },
    h("h2", { class: "panel-title" }, `Einrichtung fortsetzen (Schritt ${step + 1} von ${total})`),
    h("div", { class: "row" },
      h("button", { type: "button", class: "btn btn--primary btn--sm", onclick: () => { el.remove(); openOnboarding({ me, startTour, resume: true }); } }, "Fortsetzen"),
      h("button", { type: "button", class: "btn btn--outline btn--sm", onclick: async () => { await decideNever(me); el.remove(); } }, "Nicht mehr anzeigen")));
  viewRoot.prepend(el);
}

/** Speichert "Nicht mehr anzeigen". Scheitert der Aufruf, gilt es lokal und wird später nachgereicht. */
async function decideNever(me) {
  const k = keysFor(me);
  me.onboarding_done = true;
  me.onboarding_state = "uebersprungen";
  store.del(k.step);
  try {
    const res = await api.put("/api/me/onboarding", { skipped: true });
    Object.assign(me, { onboarding_done: res.onboarding_done, onboarding_state: res.onboarding_state, onboarding_at: res.onboarding_at });
    store.del(k.pending);
    return true;
  } catch {
    store.set(k.pending, "skipped");
    toast("Gespeichert. Wir merken es uns, sobald du wieder online bist.");
    return false;
  }
}

async function flushDecision(me, pending) {
  const k = keysFor(me);
  try {
    await api.put("/api/me/onboarding", pending === "done" ? { onboarding_done: true } : { skipped: true });
    me.onboarding_done = true;
    store.del(k.pending);
    store.del(k.step);
    return true;
  } catch {
    me.onboarding_done = true;
    return false;
  }
}

function buildSteps() {
  return [
    { id: "welcome", title: "Willkommen", render: renderWelcome },
    { id: "look", title: "Darstellung", render: renderLook },
    { id: "habits", title: "Erste Habits", render: renderHabits, save: saveHabits },
    { id: "time", title: "Erinnerungen", render: renderTime, save: saveTime },
    { id: "public", title: "Öffentliche Seite", render: renderPublic, save: savePublic },
    { id: "goal", title: "Monatsziel", render: renderGoal, save: saveGoal },
  ];
}

function renderStep() {
  const { root, steps, index } = active;
  const step = steps[index];
  const total = steps.length;
  const isFirst = index === 0;
  const isLast = index === total - 1;
  store.set(keysFor(active.me).step, index);
  const body = h("div", { class: "onb-body", id: "onb-body" });
  const btn = (id, text, title, cls = "btn btn--outline", onclick) => h("button", { type: "button", class: cls, id, title, onclick }, text);
  const exitRow = isFirst ? null : h("div", { class: "onb-exit", id: "onb-exit", hidden: true },
    h("p", { class: "hint" }, "Wie soll es weitergehen?"),
    h("div", { class: "onb-exit-actions" },
      btn("onb-later", "Später", "Später erinnern, frühestens morgen", undefined, later),
      btn("onb-never", "Nicht mehr anzeigen", "Einrichtung nicht mehr anbieten", undefined, never)));
  root.replaceChildren(h("div", { class: "onb-panel", tabindex: "-1" },
    h("header", { class: "onb-head" },
      h("span", { class: "onb-eyebrow" }, `Schritt ${index + 1} von ${total}`),
      isFirst ? null : h("button", { type: "button", class: "btn btn--outline btn--sm", id: "onb-exit-toggle", "aria-expanded": "false", title: "Einrichtung verlassen", onclick: toggleExit }, "Beenden")),
    h("div", { class: "onb-progress", role: "progressbar", "aria-label": "Fortschritt der Einrichtung", "aria-valuemin": "1", "aria-valuemax": String(total), "aria-valuenow": String(index + 1), "aria-valuetext": `Schritt ${index + 1} von ${total}` },
      h("span", { style: { width: `${Math.round(((index + 1) / total) * 100)}%` } })),
    h("h2", { class: "onb-title", id: "onb-title" }, step.title),
    body,
    h("p", { class: "onb-error", id: "onb-error", role: "alert", hidden: true }),
    exitRow,
    h("footer", { class: "onb-foot" },
      btn("onb-back", "Zurück", "Zum vorherigen Schritt", undefined, () => go(-1)),
      h("span", { class: "onb-foot-end" },
        isFirst ? [btn("onb-later0", "Später", "Später erinnern, frühestens morgen", undefined, later), btn("onb-never0", "Nicht mehr anzeigen", "Einrichtung nicht mehr anbieten", undefined, never)] : null,
        !isFirst && !isLast ? btn("onb-skip", "Schritt überspringen", "Diesen Schritt überspringen", undefined, () => go(1)) : null,
        isLast ? btn("onb-tour", "Funktionen zeigen", "Funktionen in einer kurzen Tour zeigen", undefined, () => go(1, { save: true, tour: true })) : null,
        btn("onb-next", isFirst ? "Einrichtung starten" : isLast ? "Loslegen" : "Weiter", isFirst ? "Einrichtung starten" : isLast ? "Einrichtung abschließen" : "Weiter", `btn ${isLast ? "btn--accent" : "btn--primary"}`, () => go(1, { save: true }))))));
  root.querySelector("#onb-back").hidden = isFirst;
  step.render(root.querySelector("#onb-body"), active);
}

function toggleExit() {
  const row = active?.root.querySelector("#onb-exit");
  const btn = active?.root.querySelector("#onb-exit-toggle");
  if (!row || !btn) return;
  row.hidden = !row.hidden;
  btn.setAttribute("aria-expanded", String(!row.hidden));
  if (!row.hidden) row.querySelector("#onb-later")?.focus();
}

/** Wechselt den Schritt. Mit `save` wird zuerst der Formularinhalt gespeichert, im letzten Schritt schließt das ab. */
async function go(delta, { save = false, tour = false } = {}) {
  if (active.busy) return;
  const step = active.steps[active.index];
  if (save && step.save) {
    setError("");
    setBusy(true);
    try {
      await step.save(active);
    } catch (err) {
      setBusy(false);
      setError(`Speichern hat nicht geklappt (${err?.message || "Fehler"}). Versuch es noch einmal oder überspringe den Schritt.`);
      return;
    }
    setBusy(false);
  }
  const next = active.index + delta;
  if (next >= active.steps.length) {
    if (save) finish({ tour });
    return;
  }
  if (next < 0) return;
  active.index = next;
  renderStep();
  active.root.querySelector(".onb-panel")?.focus();
}

function setBusy(on) {
  active.busy = on;
  active.root.querySelectorAll(".onb-foot button, .onb-exit button").forEach((b) => { b.disabled = on; });
}

function setError(msg) {
  const el = active?.root.querySelector("#onb-error");
  if (!el) return;
  el.textContent = msg;
  el.hidden = !msg;
}

/** "Später": nur lokal, frühestens am nächsten Tag. Der Schritt bleibt gemerkt. */
function later() {
  if (!active) return;
  store.set(keysFor(active.me).later, todayStr());
  close();
}

async function never() {
  if (!active || active.busy) return;
  setBusy(true);
  await decideNever(active.me);
  close();
}

async function finish({ tour = false } = {}) {
  if (!active || active.busy) return;
  setBusy(true);
  const { me, startTour } = active;
  const k = keysFor(me);
  me.onboarding_done = true;
  me.onboarding_state = "erledigt";
  try {
    const res = await api.put("/api/me/onboarding", { onboarding_done: true });
    Object.assign(me, { onboarding_at: res.onboarding_at });
    store.del(k.pending);
  } catch {
    store.set(k.pending, "done");
    toast("Gespeichert. Wir merken es uns, sobald du wieder online bist.");
  }
  store.del(k.step);
  close();
  location.hash = "#/";
  if (tour && startTour) startTour();
}

function close() {
  if (!active) return;
  const { root, lastFocus, inerted } = active;
  active = null;
  root.remove();
  inerted.forEach((el) => { el.inert = false; });
  if (lastFocus && lastFocus.isConnected) lastFocus.focus?.();
}

function onKeydown(e) {
  if (!active) return;
  if (e.key === "Escape") { e.preventDefault(); later(); return; }
  if (e.key !== "Tab") return;
  const focusable = [...active.root.querySelectorAll("button:not([disabled]), input:not([disabled]), select:not([disabled]), a[href]")].filter((el) => el.offsetParent !== null);
  if (!focusable.length) return;
  const first = focusable[0];
  const last = focusable[focusable.length - 1];
  if (e.shiftKey && (document.activeElement === first || !active.root.contains(document.activeElement))) { e.preventDefault(); last.focus(); }
  else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
}

// ─── Hilfen ───

function seg(options, value, onChange) {
  const box = h("div", { class: "mode-switch", role: "group" });
  const paint = (cur) => box.querySelectorAll("button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.v === cur)));
  for (const [v, text] of options) box.append(h("button", { type: "button", dataset: { v }, onclick: () => { onChange(v); paint(v); } }, text));
  paint(value);
  return box;
}

function check(id, label, on, hint) {
  return h("label", { class: "check-row onb-check", for: id },
    h("input", { type: "checkbox", id, checked: on }),
    h("span", {}, label, hint ? h("span", { class: "meta-label onb-hint" }, hint) : null));
}

// ─── Schritte ───

function renderWelcome(host, ctx) {
  const dark = document.documentElement.dataset.theme === "night";
  host.append(
    h("img", { class: "onb-brand", src: `/icons/icon-${dark ? "dark" : "light"}.svg`, width: 72, height: 72, alt: "" }),
    h("p", { class: "onb-lead" }, `Schön, dass du da bist${ctx.me?.display_name ? `, ${ctx.me.display_name}` : ""}. In zwei Minuten richtest du Habits ein: Aussehen, erste Gewohnheiten, Erinnerungen, öffentliche Seite und ein Monatsziel. Jeder Schritt ist überspringbar, und alles lässt sich später unter Mehr ändern.`));
}

function renderLook(host) {
  host.append(
    h("p", { class: "onb-lead" }, "Tag oder Nacht, Breite und Hintergrund. Die Auswahl gilt sofort und nur auf diesem Gerät."),
    seg([["auto", "Auto"], ["day", "Tag"], ["night", "Nacht"]], prefs.theme, (v) => { prefs.theme = v; applyTheme(); }),
    h("p", { class: "meta-label onb-sub" }, "Breite am Desktop"),
    seg([["960", "Schmal"], ["1360", "Mittel"], ["1600", "Breit"], ["full", "Voll"]], prefs.width, (v) => { prefs.width = v; }),
    h("p", { class: "meta-label onb-sub" }, "Menüleiste (Seitenleiste am Desktop)"),
    seg([["left", "Links"], ["right", "Rechts"]], sidebarSide(), (v) => setSidebarSide(v)),
    h("p", { class: "meta-label onb-sub" }, "Hintergrund"),
    backgroundPanel());
}

function renderHabits(host, ctx) {
  ctx.pick = SUGGESTIONS.map(([t], i) => check(`onb-h${i}`, t, i < 3));
  ctx.custom = h("input", { class: "input", maxLength: 60, placeholder: "Eigenes Habit, z. B. Gitarre üben", "aria-label": "Eigenes Habit" });
  host.append(
    h("p", { class: "onb-lead" }, "Such dir ein paar Habits aus. Sie sind täglich und lassen sich später in Rhythmus, Farbe und Ziel ändern. Ohne Auswahl legst du nichts an."),
    h("div", { class: "onb-checks" }, ctx.pick),
    h("div", { class: "field" }, h("label", {}, "Eigenes Habit (optional)"), ctx.custom));
}

async function saveHabits(ctx) {
  const titles = SUGGESTIONS.filter((_, i) => ctx.pick[i].querySelector("input").checked).map(([t, c]) => [t, c]);
  const own = ctx.custom.value.trim();
  if (own) titles.push([own, "blue"]);
  if (!titles.length) return;
  const existing = new Set((await api.get("/api/habits")).map((x) => x.title.toLowerCase()));
  for (const [title, color] of titles) {
    if (existing.has(title.toLowerCase()) || ctx.created.some((c) => c.title.toLowerCase() === title.toLowerCase())) continue;
    const made = await api.post("/api/habits", { title, color });
    ctx.created.push({ id: made.id, title });
  }
}

async function renderTime(host, ctx) {
  const st = await api.get("/api/settings").catch(() => null);
  ctx.settings = st;
  ctx.time = h("input", { class: "input", type: "time", value: st?.default_reminder_time || "", "aria-label": "Standard-Erinnerungszeit" });
  ctx.apply = check("onb-apply", "Auch für die eben angelegten Habits setzen", ctx.created.length > 0, ctx.created.length ? null : "Du hast in diesem Durchgang noch keine Habits angelegt.");
  ctx.apply.querySelector("input").disabled = ctx.created.length === 0;
  host.append(
    h("p", { class: "onb-lead" }, "Zu welcher Uhrzeit sollen neue Habits erinnern? Ohne Zeit gibt es keine Erinnerung. Zustellung, Radicale-Kalender, Web-Push und ntfy richtest du später unter Mehr, Benachrichtigungen und Kalender ein."),
    h("div", { class: "field" }, h("label", {}, "Standardzeit (optional)"), ctx.time),
    ctx.apply);
}

async function saveTime(ctx) {
  const st = ctx.settings;
  if (!st) return;
  const time = ctx.time.value || null;
  if (time !== (st.default_reminder_time || null)) {
    await api.put("/api/settings", { caldav_url: st.caldav_url, caldav_user: st.caldav_user, default_reminder_time: time, default_reminder_lead: st.default_reminder_lead || 0 });
  }
  if (time && ctx.apply.querySelector("input").checked && ctx.created.length) {
    const all = await api.get("/api/habits");
    for (const c of ctx.created) {
      const hb = all.find((x) => x.id === c.id);
      if (hb) await api.put(`/api/habits/${hb.id}`, { ...hb, reminder_time: time });
    }
  }
}

async function renderPublic(host, ctx) {
  ctx.ps = await api.get("/api/public-settings").catch(() => null);
  ctx.pub = check("onb-pub", "Öffentliche Seite aktivieren", Boolean(ctx.ps?.enabled), "Standardmäßig aus. Sichtbar ohne Anmeldung unter /u/<dein Name>.");
  host.append(
    h("p", { class: "onb-lead" }, "Jede Person kann eine öffentliche Seite haben. Sie zeigt nur, was du freigibst. Notizen, Werte, Stimmung und Erinnerungen bleiben privat. Welche Habits und Angaben sichtbar sind, stellst du danach im Habit und unter Mehr, Öffentlich ein."),
    h("div", { class: "onb-checks" }, ctx.pub));
}

async function savePublic(ctx) {
  const ps = ctx.ps;
  const on = ctx.pub.querySelector("input").checked;
  if (!ps || on === Boolean(ps.enabled)) return;
  await api.put("/api/public-settings", { enabled: on, bio: ps.bio || "", badges: ps.badges ?? true });
}

function renderGoal(host, ctx) {
  ctx.goal = h("input", { class: "input", type: "number", min: "1", max: "10000", inputMode: "numeric", placeholder: "z. B. 60", "aria-label": "Erledigungen pro Monat" });
  host.append(
    h("p", { class: "onb-lead" }, "Wie viele Haken willst du pro Monat insgesamt setzen? Heute zeigt dir, ob du im Plan bist. Ohne Eingabe gibt es kein Ziel. Jahresziele und messbare Ziele wie Abnehmen legst du später unter Habits an."),
    h("div", { class: "field onb-goal" }, h("label", {}, "Erledigungen pro Monat"), ctx.goal));
}

async function saveGoal(ctx) {
  const raw = ctx.goal.value.trim();
  if (!raw) return;
  const n = Number(raw);
  if (!Number.isInteger(n) || n < 1 || n > 10000) throw new Error("Bitte eine ganze Zahl zwischen 1 und 10000 eingeben");
  await api.post("/api/period-goals", { period: "month", target: n, habit_id: null, period_key: null, title: "Alle Habits" });
}
