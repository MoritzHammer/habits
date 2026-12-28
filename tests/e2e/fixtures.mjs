// Gemeinsame Hilfen: aufgeräumte Daten vor jedem Test, keine Browserfehler, kurze API-Helfer.
import { test as base, expect } from 'playwright/test';

export { expect };

/** Setzt die Person auf einen sauberen Stand zurück (Habits, Kategorien, Ziele, Tagestypen, Bibliothek ...). */
export async function resetData(request) {
  const ok = async (p) => { const r = await p; if (!r.ok() && r.status() !== 404) throw new Error(`${r.url()} ${r.status()}`); return r; };
  for (const h of await (await request.get('/api/habits')).json()) await ok(request.delete(`/api/habits/${h.id}`));
  for (const n of (await (await request.get('/api/motivation')).json()).notes) await ok(request.delete(`/api/motivation/notes/${n.id}`));
  for (const n of (await (await request.get('/api/motivation')).json()).items) await ok(request.delete(`/api/motivation/items/${n.id}`));
  for (const c of await (await request.get('/api/categories')).json()) await ok(request.delete(`/api/categories/${c.id}`));
  for (const g of await (await request.get('/api/goals')).json()) await ok(request.delete(`/api/goals/${g.id}`));
  for (const p of await (await request.get('/api/pauses')).json()) await ok(request.delete(`/api/pauses/${p.id}`));
  for (const s of (await (await request.get('/api/calendar-subs')).json()).subs) await ok(request.delete(`/api/calendar-subs/${s.id}`));
  for (const c of await (await request.get('/api/crews')).json()) await ok(request.delete(`/api/crews/${c.id}`));
  await ok(request.delete('/api/library'));
  await ok(request.put('/api/public-settings', { data: { enabled: false, bio: '', badges: false, show: { list: false } } }));
  await ok(request.put('/api/settings', { data: { caldav_url: '', caldav_user: '', password: '', caldav_mode: 'event', caldav_color: '#144DB3' } }));
  // Tagestypen auf Arbeitstag, Frei und Krank zurückbauen (auch wenn ein Test umbenannt oder gelöscht hat).
  const list = async () => (await (await request.get('/api/day-types')).json()).types;
  const body = (t, b) => ({ data: { name: t.name, color: t.color, cal_words: '', pauses: false, weekdays: 0, ...b } });
  let types = await list();
  const work = types.find((t) => t.name === 'Arbeitstag' && !t.pauses) || types.find((t) => !t.pauses);
  const sick = types.find((t) => t.pauses);
  let free = types.find((t) => t.name === 'Frei' && !t.pauses && t.id !== work.id) || types.find((t) => !t.pauses && t.id !== work.id);
  for (const t of types.filter((t) => ![work.id, sick?.id, free?.id].includes(t.id))) await ok(request.delete(`/api/day-types/${t.id}`));
  if (!free) free = (await (await request.post('/api/day-types', { data: { name: 'Frei', color: 'yellow', weekdays: 0 } })).json()).types.find((t) => t.name === 'Frei');
  if (!sick) await ok(request.post('/api/day-types', { data: { name: 'Krank', color: 'red', pauses: true } }));
  await ok(request.put(`/api/day-types/${work.id}`, body(work, { name: 'Arbeitstag', color: 'blue', weekdays: 31 })));
  await ok(request.put(`/api/day-types/${free.id}`, body(free, { name: 'Frei', color: 'yellow', weekdays: 96 })));
  types = await list();
  // Reihenfolge Arbeitstag, Frei, Krank sicherstellen (neu angelegte Typen landen hinten).
  if (types.length === 3 && types[1].pauses) {
    await ok(request.delete(`/api/day-types/${types[1].id}`));
    await ok(request.post('/api/day-types', { data: { name: 'Krank', color: 'red', pauses: true } }));
    types = await list();
  }
  const krank = types.find((t) => t.pauses);
  await ok(request.put(`/api/day-types/${krank.id}`, body(krank, { name: 'Krank', color: 'red', pauses: true })));
  await ok(request.put('/api/day-types/order', { data: { ids: [work.id, free.id, krank.id] } }));
  await ok(request.put('/api/day-types/holiday', { data: { type_id: free.id } }));
  await ok(request.put('/api/routine', { data: { nudge_minutes: 60, jokers: 0 } }));
  await ok(request.put('/api/public-settings', { data: { enabled: false, bio: '', badges: false } }));
  await ok(request.put('/api/me/onboarding', { data: { onboarding_done: true, tour_done: true } }));
}

export const test = base.extend({
  // Vor jedem Test aufräumen. Tests, die etwas anderes brauchen, setzen es selbst.
  clean: [async ({ request }, use) => { await resetData(request); await use(); }, { auto: true }],
  page: async ({ page }, use, testInfo) => {
    const problems = [];
    // Tests, die absichtlich eine Ablehnung (4xx) auslösen, melden das mit der Anmerkung 'expect-http-errors'.
    const allowHttp = () => testInfo.annotations.some((a) => a.type === 'expect-http-errors');
    page.on('pageerror', (e) => problems.push(`JS-Fehler: ${e.message}`));
    page.on('console', (m) => { if (m.type() !== 'error') return;
      if (allowHttp() && /Failed to load resource: the server responded with a status of 4\d\d/.test(m.text())) return;
      problems.push(`Konsole: ${m.text()}`); });
    await use(page);
    expect(problems, 'keine Fehler im Browser (auch keine CSP-Verstöße)').toEqual([]);
  },
});

export const isMobile = (testInfo) => testInfo.project.name.startsWith('mobile');

/** Habit über die API anlegen. */
export async function mkHabit(request, body) {
  const r = await request.post('/api/habits', { data: { title: 'Test', ...body } });
  expect(r.ok(), `Habit anlegen: ${r.status()}`).toBeTruthy();
  return r.json();
}

export async function dayTypes(request) {
  const d = await (await request.get('/api/day-types')).json();
  return { ...d, by: Object.fromEntries(d.types.map((t) => [t.name, t])) };
}

/** YYYY-MM-DD in der Zeitzone der Tests. */
export function ymd(offset = 0) {
  const d = new Date(Date.now() + offset * 86400000);
  return new Intl.DateTimeFormat('sv-SE', { timeZone: 'Europe/Berlin' }).format(d);
}

/** Klappt einen Abschnitt des Habit-Editors auf (Checkliste & Zeitrahmen, Ordnung & Ziele, Erinnerungen & Routine, Motivation & Teilen). */
export async function openSection(page, label) {
  const d = page.locator('details.archive', { has: page.locator('summary', { hasText: label }) });
  if ((await d.getAttribute('open')) === null) await d.locator('summary').click();
}
