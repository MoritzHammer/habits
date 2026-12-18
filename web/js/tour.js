// Funktions-Tour (Aufbau wie in der Bibliothek). Dynamisch geladen. Schritte sind Daten: Route, Selektor,
// Titel und Text. Hervorhebung am echten Element, fehlende oder verborgene Elemente werden
// übersprungen. Mobil ist die Sprechblase ein Bottom-Sheet. Auf dem Handy gibt es keine Seitenleiste:
// Schritte mit `desktopOnly` entfallen dort, Schritte mit `mobileOnly` zeigen die Ziele der unteren Leiste und „Mehr“.
import { api } from "./api.js";

const MOBILE_MQ = window.matchMedia('(max-width: 960px)');
const REDUCED_MQ = window.matchMedia('(prefers-reduced-motion: reduce)');
const WAIT_MS = 4000; // nach einem Seitenwechsel (Inhalte laden nach)
const WAIT_SAME_MS = 600; // Ziel auf der schon geöffneten Seite
const GAP = 14;

// Datenliste der Tour. `sel` darf mehrere Selektoren mit Komma enthalten (erster sichtbarer gewinnt).
export const TOUR_STEPS = [
  { route: "#/", sel: "#sidebar", title: "Seitenleiste", text: "Hier liegen Aktionen, Darstellung (Modus und Breite) und dein Konto. In Mehr, Darstellung wählst du auch Hintergrund und ob sie links oder rechts steht.", desktopOnly: true },
  { route: "#/", sel: ".nav", title: "Untere Leiste", text: "Vier Ziele plus Mehr: Heute, Habits, Gruppen und Statistik. Unter Mehr liegen Einstellungen, Kalender, Daten und dein öffentliches Profil.", mobileOnly: true },
  { route: "#/", sel: ".today-summary", title: "Tagesring", text: "Der Ring zeigt, wie viele Habits heute erledigt sind. Mit \"Alle erledigt\" hakst du den Rest auf einmal ab." },
  { route: "#/", sel: ".habit-list > *", title: "Abhaken", text: "Ein Tipp auf das Feld hakt ein Habit ab. Mit der rechten Maustaste öffnest du das Menü für Notiz, Wert, Überspringen und Minimalversion.", mobileText: "Ein Tipp auf das Feld hakt ein Habit ab. Lang drücken öffnet das Menü für Notiz, Wert, Überspringen und Minimalversion." },
  { route: "#/", sel: ".today-mood", title: "Stimmung und Energie", text: "Trage ein, wie der Tag war. In der Statistik siehst du, welche Habits mit guten Tagen zusammenhängen." },
  { route: "#/", sel: ".today-goals", title: "Ziele im Blick", text: "Monats- und Jahresziele sowie messbare Ziele zeigen hier, ob du im Plan bist. Der Strich im Balken ist der Sollwert nach Zeitplan." },
  { route: "#/habits", sel: "#goals-panel", title: "Ziele", text: "Ein Ziel bündelt Habits, zum Beispiel Abnehmen von 90 auf 85 kg bis Sommer. Du trägst Messwerte ein und siehst den Fortschritt gegen den Zeitplan." },
  { route: "#/habits", sel: "#period-panel", title: "Monats- und Jahresziele", text: "Zum Beispiel 20 Mal Sport pro Monat oder 200 Haken im Jahr, für ein Habit oder alle zusammen." },
  { route: "#/groups", sel: ".page-head", title: "Gruppen", text: "Starte ein Habit gemeinsam mit anderen. Die Gruppe hat eine gemeinsame Serie, und ihr könnt euch anfeuern." },
  { route: "#/stats", sel: ".dash", title: "Statistik", text: "Aktivitätsraster, Serien, Stärke und Rückblicke pro Woche, Monat und Jahr. Die Filter oben begrenzen auf ein Habit, eine Kategorie oder ein Ziel." },
  { route: "#/mehr?s=darstellung", sel: "#bg-int", title: "Hintergrund", text: "Verläufe, Muster und Szenen aus der Bibliothek, mit Stärke und Mustergröße. Gilt nur auf diesem Gerät." },
  { route: "#/mehr?s=privat", sel: ".settings-page", title: "Öffentlich und Sicherheit", text: "Die öffentliche Seite ist aus, bis du sie aktivierst, und zeigt nur, was du freigibst. Hier stellst du auch die Sperre per Fingerabdruck oder Face ID ein." },
  { route: "#/mehr?s=hilfe", sel: "#sec-einrichtung", title: "Einrichtung und Tour", text: "Die Einrichtung und diese Tour startest du jederzeit wieder." },
];

let run = null;

// Startet die Tour. Am Handy entfallen Schritte mit `desktopOnly`, am Desktop die mit `mobileOnly`.
export async function startTour({ state } = {}) {
  if (run) return;
  const mobile = MOBILE_MQ.matches;
  const steps = TOUR_STEPS.filter((s) => (!s.desktopOnly || !mobile) && (!s.mobileOnly || mobile));
  const root = document.createElement('div');
  root.className = 'tour';
  root.innerHTML = `
    <div class="tour-spot" aria-hidden="true"></div>
    <section class="tour-bubble" role="dialog" aria-modal="true" aria-labelledby="tour-title" aria-describedby="tour-text">
      <header class="tour-head">
        <span class="tour-count meta-label" id="tour-count"></span>
        <button type="button" class="btn btn--outline btn--sm" id="tour-end" title="Tour beenden">Beenden</button>
      </header>
      <h2 class="tour-title" id="tour-title" tabindex="-1"></h2>
      <p class="tour-text" id="tour-text"></p>
      <footer class="tour-foot">
        <button type="button" class="btn btn--outline" id="tour-prev" title="Vorheriger Schritt">Zurück</button>
        <button type="button" class="btn btn--primary" id="tour-next" title="Nächster Schritt"></button>
      </footer>
    </section>`;
  document.body.append(root);
  document.body.classList.add('is-tour');
  run = {
    root,
    steps,
    state,
    index: 0,
    current: null,
    startHash: location.hash || '#/',
    lastFocus: document.activeElement,
    token: 0,
    busy: false,
  };
  root.querySelector('#tour-end').addEventListener('click', () => endTour());
  root.querySelector('#tour-prev').addEventListener('click', () => move(-1));
  root.querySelector('#tour-next').addEventListener('click', () => move(1));
  window.addEventListener('keydown', onKey, true);
  window.addEventListener('resize', reposition);
  window.addEventListener('scroll', reposition, { capture: true, passive: true });
  await show(0, 1);
}

async function move(delta) {
  if (!run || run.busy) return;
  const target = run.index + delta;
  if (delta > 0 && target >= run.steps.length) {
    endTour();
    return;
  }
  await show(target, delta);
}

// Zeigt den ersten erreichbaren Schritt ab `from` in Richtung `dir`.
async function show(from, dir) {
  const token = ++run.token;
  run.busy = true;
  try {
    await findStep(from, dir, token);
  } finally {
    if (run) run.busy = false;
  }
}

async function findStep(from, dir, token) {
  let i = from;
  while (run && i >= 0 && i < run.steps.length) {
    const step = run.steps[i];
    const before = location.hash || '#/';
    setHash(step.route);
    const el = await waitFor(step.sel, (location.hash || '#/') === before ? WAIT_SAME_MS : WAIT_MS);
    if (token !== run.token) return;
    if (!el) { i += dir; continue; }
    renderStep(i, el);
    return;
  }
  if (run && token === run.token && dir > 0) endTour();
}

function setHash(hash) {
  if (location.hash !== hash) location.hash = hash;
}

function findVisible(sel) {
  for (const part of sel.split(',')) {
    const el = document.querySelector(part.trim());
    if (el && el.getClientRects().length > 0) return el;
  }
  return null;
}

// Wartet kurz auf asynchron gerendertes Ziel.
async function waitFor(sel, limit) {
  const started = Date.now();
  while (Date.now() - started < limit) {
    const el = findVisible(sel);
    if (el) return el;
    await new Promise((r) => setTimeout(r, 60));
  }
  return null;
}

function renderStep(index, el) {
  run.index = index;
  run.current = el;
  const step = run.steps[index];
  const mobile = MOBILE_MQ.matches;
  const total = run.steps.length;
  const last = index === total - 1;
  const { root } = run;
  root.querySelector('#tour-count').textContent = `Schritt ${index + 1} von ${total}`;
  root.querySelector('#tour-title').textContent = step.title;
  root.querySelector('#tour-text').textContent = mobile && step.mobileText ? step.mobileText : step.text;
  const prev = root.querySelector('#tour-prev');
  prev.hidden = index === 0;
  const next = root.querySelector('#tour-next');
  next.textContent = last ? 'Fertig' : 'Weiter';
  // Mobil verdeckt das Bottom-Sheet die untere Hälfte, hohe Ziele beginnen immer oben.
  const top = mobile || el.offsetHeight > window.innerHeight * 0.6;
  el.style.setProperty('scroll-margin-top', '88px');
  el.scrollIntoView({ block: top ? 'start' : 'center', behavior: REDUCED_MQ.matches ? 'auto' : 'smooth' });
  el.style.removeProperty('scroll-margin-top');
  next.focus({ preventScroll: true });
  // Scrollen, Drawer-Animation und nachladende Inhalte verschieben das Ziel: kurz nachführen.
  const until = performance.now() + 900;
  const follow = () => {
    if (!run || run.current !== el) return;
    reposition();
    if (performance.now() < until) requestAnimationFrame(follow);
  };
  follow();
}

// Hervorhebung und Sprechblase am Ziel. Die Blase bleibt im Fenster; mobil ist sie unten fixiert.
function reposition() {
  if (!run || !run.current) return;
  const el = run.current;
  const spot = run.root.querySelector('.tour-spot');
  const bubble = run.root.querySelector('.tour-bubble');
  if (!el.isConnected || el.getClientRects().length === 0) return;
  const r = el.getBoundingClientRect();
  const pad = 6;
  spot.style.setProperty('left', `${Math.max(0, r.left - pad)}px`);
  spot.style.setProperty('top', `${Math.max(0, r.top - pad)}px`);
  spot.style.setProperty('width', `${Math.min(window.innerWidth, r.width + pad * 2)}px`);
  spot.style.setProperty('height', `${Math.min(window.innerHeight, r.height + pad * 2)}px`);
  if (MOBILE_MQ.matches) {
    bubble.style.removeProperty('left');
    bubble.style.removeProperty('top');
    return;
  }
  const bw = bubble.offsetWidth;
  const bh = bubble.offsetHeight;
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  let left = r.left + r.width / 2 - bw / 2;
  left = Math.min(Math.max(12, left), Math.max(12, vw - bw - 12));
  let top = r.bottom + GAP;
  if (top + bh > vh - 12) top = r.top - GAP - bh;
  top = Math.min(Math.max(12, top), Math.max(12, vh - bh - 12));
  bubble.style.setProperty('left', `${Math.round(left)}px`);
  bubble.style.setProperty('top', `${Math.round(top)}px`);
}

function onKey(e) {
  if (!run) return;
  if (e.key === 'Escape') {
    e.preventDefault();
    e.stopPropagation();
    endTour();
    return;
  }
  const typing = e.target instanceof Element && e.target.closest('input, textarea, select, [contenteditable="true"]');
  if (!typing && e.key === 'ArrowRight') { e.preventDefault(); move(1); return; }
  if (!typing && e.key === 'ArrowLeft') { e.preventDefault(); if (run.index > 0) move(-1); return; }
  if (e.key === 'Tab') {
    const focusable = [...run.root.querySelectorAll('.tour-bubble button:not([hidden]):not([disabled])')];
    if (!focusable.length) return;
    const first = focusable[0];
    const last = focusable[focusable.length - 1];
    if (e.shiftKey && (document.activeElement === first || !run.root.contains(document.activeElement))) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && (document.activeElement === last || !run.root.contains(document.activeElement))) {
      e.preventDefault();
      first.focus();
    }
  }
}

// Räumt alles auf, stellt die Ausgangsroute wieder her und speichert den Abschluss.
export function endTour() {
  if (!run) return;
  const { root, startHash, lastFocus, state } = run;
  run = null;
  window.removeEventListener('keydown', onKey, true);
  window.removeEventListener('resize', reposition);
  window.removeEventListener('scroll', reposition, { capture: true });
  root.remove();
  document.body.classList.remove('is-tour');
  setHash(startHash);
  if (state?.me) state.me.tour_done = true;
  api.put('/api/me/onboarding', { tour_done: true }).catch(() => {});
  if (lastFocus && lastFocus.isConnected) lastFocus.focus?.({ preventScroll: true });
}

// Für Tests und Hilfsaufrufe.
export function isTourRunning() {
  return Boolean(run);
}

