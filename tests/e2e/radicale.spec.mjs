// Radicale-Darstellung gegen einen kleinen Nachbau des Servers: Termine, Erinnerungen, eigene Sammlung.
import http from 'node:http';
import { test, expect, mkHabit } from './fixtures.mjs';

function mockRadicale() {
  const store = new Map();
  const log = [];
  const server = http.createServer((req, res) => {
    let body = '';
    req.on('data', (c) => { body += c; });
    req.on('end', () => {
      log.push({ method: req.method, url: req.url, body });
      if (req.method === 'PUT') { store.set(req.url, body); res.writeHead(201).end(); return; }
      if (req.method === 'DELETE') { store.delete(req.url); res.writeHead(204).end(); return; }
      if (req.method === 'MKCALENDAR') { res.writeHead(201).end(); return; }
      if (req.method === 'GET') { const b = store.get(req.url); if (b) res.writeHead(200, { 'content-type': 'text/calendar' }).end(b); else res.writeHead(404).end(); return; }
      res.writeHead(207).end('<multistatus xmlns="DAV:"/>');
    });
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve({ store, log, server, base: `http://127.0.0.1:${server.address().port}` })));
}

test.describe('Radicale', () => {
  let rad;
  test.beforeEach(async () => { rad = await mockRadicale(); });
  test.afterEach(async () => { await new Promise((r) => rad.server.close(r)); });

  const settings = (request, extra = {}) => request.put('/api/settings', { data: { caldav_url: `${rad.base}/u/alt`, caldav_user: 'u', password: 'p', ...extra } });
  // Das Habit-JSON enthält die uid nicht; die Ressource wird am Pfad erkannt.
  const key = (coll) => [...rad.store.keys()].find((k) => k.startsWith(`/u/${coll}/habit-`));
  const wait = (fn) => expect.poll(fn, { timeout: 8000 });

  test('Termin-Modus: kurzer Eintrag, frei, Emoji im Titel, weitere Zeiten als Alarme', async ({ request }) => {
    expect((await settings(request)).ok()).toBeTruthy();
    await mkHabit(request, { title: 'Gym', icon: '🏋', reminder_time: '07:30', reminder_extra: '12:00,18:00' });
    await wait(() => key('alt')).toBeTruthy();
    const ics = rad.store.get(key('alt'));
    expect(ics).toContain('BEGIN:VEVENT');
    expect(ics).toContain('SUMMARY:🏋 Gym');
    expect(ics).toMatch(/DTSTART:\d{8}T073000/);
    expect(ics).toMatch(/DTEND:\d{8}T073500/);
    expect(ics).toContain('TRANSP:TRANSPARENT');
    expect(ics.match(/BEGIN:VALARM/g)).toHaveLength(3);
    expect(ics.match(/BEGIN:VEVENT/g)).toHaveLength(1);
  });

  test('Erinnerungen-Modus: VTODO mit Fälligkeit', async ({ request }) => {
    expect((await settings(request, { caldav_mode: 'todo' })).ok()).toBeTruthy();
    await mkHabit(request, { title: 'Gym', icon: '🏋', reminder_time: '07:30' });
    await wait(() => key('alt')).toBeTruthy();
    const ics = rad.store.get(key('alt'));
    expect(ics).toContain('BEGIN:VTODO');
    expect(ics).not.toContain('VEVENT');
    expect(ics).toMatch(/DUE:\d{8}T073000/);
    expect(ics).toContain('STATUS:NEEDS-ACTION');
    expect((await (await request.get('/api/settings')).json()).caldav_mode).toBe('todo');
  });

  test('Eigene Sammlung anlegen: MKCALENDAR mit Farbe, Umzug, alte Einträge weg', async ({ request }) => {
    expect((await settings(request)).ok()).toBeTruthy();
    await mkHabit(request, { title: 'Gym', reminder_time: '07:30' });
    await wait(() => key('alt')).toBeTruthy();

    expect((await request.post('/api/settings/caldav-collection', { data: { mode: 'todo', color: 'rot' } })).status()).toBe(400);
    expect((await request.post('/api/settings/caldav-collection', { data: { mode: 'x', color: '#C42222' } })).status()).toBe(400);
    const r = await request.post('/api/settings/caldav-collection', { data: { mode: 'todo', color: '#C42222' } });
    expect(r.ok()).toBeTruthy();
    const s = await r.json();
    expect(s.caldav_url).toBe(`${rad.base}/u/habits-erinnerungen`);
    expect(s.caldav_mode).toBe('todo');
    expect(s.caldav_color).toBe('#C42222');

    const mk = rad.log.find((l) => l.method === 'MKCALENDAR');
    expect(mk.url).toBe('/u/habits-erinnerungen');
    expect(mk.body).toContain('<D:displayname>Habits</D:displayname>');
    expect(mk.body).toContain('#C42222');
    expect(mk.body).toContain('name="VTODO"');
    expect(key('alt')).toBeUndefined();
    await wait(() => key('habits-erinnerungen')).toBeTruthy();
    expect(rad.store.get(key('habits-erinnerungen'))).toContain('BEGIN:VTODO');
  });

  test('Einstellungen zeigen Darstellung und Sammlung', async ({ page }) => {
    await page.goto('/#/mehr?s=kalender');
    await expect(page.getByText('Darstellung in Radicale')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Termine' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Erinnerungen', exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Eigene Sammlung anlegen' })).toBeVisible();
    await expect(page.getByRole('group', { name: 'Farbe der Sammlung' }).locator('.swatch')).toHaveCount(10);
  });
});
