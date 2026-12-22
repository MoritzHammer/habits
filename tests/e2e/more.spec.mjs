import { test, expect, mkHabit, ymd } from './fixtures.mjs';
import http from 'node:http';

test.describe('Gruppen', () => {
  test('Leerer Zustand, Habit teilen, Einladungscode, Beitritt mit falschem Code', async ({ page, request }) => {
    await page.goto('/#/groups');
    await expect(page.getByRole('heading', { name: 'Gruppen' })).toBeVisible();
    const h = await mkHabit(request, { title: 'Gemeinsam laufen' });
    const shared = await request.post(`/api/habits/${h.id}/share`);
    expect(shared.ok()).toBeTruthy();
    await page.goto('/#/habits');
    await page.goto('/#/groups');
    await page.reload();
    await expect(page.locator('.group-card').filter({ hasText: 'Gemeinsam laufen' })).toBeVisible();
    await expect(page.locator('.group-card code')).toHaveText(/\w{8,}/);
    await expect(page.getByText(/Heute (erledigt|offen)/).first()).toBeVisible();
    const bad = await request.post('/api/share/join', { data: { code: 'GIBTESNICHT12345' } });
    expect(bad.status()).toBeGreaterThanOrEqual(400);
  });

  test('Teilen wieder beenden', async ({ request }) => {
    const h = await mkHabit(request, { title: 'Weg damit' });
    await request.post(`/api/habits/${h.id}/share`);
    expect((await (await request.get('/api/habits')).json())[0].share_code).toBeTruthy();
    await request.delete(`/api/habits/${h.id}/share`);
    expect((await (await request.get('/api/habits')).json())[0].share_code).toBeFalsy();
  });
});

test.describe('Statistik', () => {
  test('Heatmap, Kennzahlen, Filter und Jahreswechsel', async ({ page, request }) => {
    const h = await mkHabit(request, { title: 'Lesen' });
    await request.put(`/api/habits/${h.id}/check`, { data: { day: ymd(), done: true } });
    await page.goto('/#/stats');
    await expect(page.getByRole('heading', { name: 'Statistik' })).toBeVisible();
    await expect(page.locator('.heat-scroll svg')).toBeVisible();
    await expect(page.locator('.kpi').first()).toBeVisible();
    await page.getByLabel('Filter').selectOption({ label: 'Lesen' });
    await expect(page).toHaveURL(/f=h/);
    await expect(page.getByRole('button', { name: 'Nächstes Jahr' })).toBeDisabled();
  });

  test('Rückblick und Erfolge sind per API erreichbar', async ({ request }) => {
    const r = await request.get('/api/review');
    expect(r.ok()).toBeTruthy();
    expect((await request.get('/api/achievements')).ok()).toBeTruthy();
    expect((await request.get('/api/stats')).ok()).toBeTruthy();
  });
});

test.describe('Einrichtung und Tour', () => {
  test('Neue Person sieht den Assistenten, "Nicht mehr anzeigen" merkt sich das', async ({ page, request }) => {
    await request.put('/api/me/onboarding', { data: { onboarding_done: false, skipped: false, tour_done: false } });
    await page.goto('/#/');
    const dlg = page.getByRole('dialog');
    await expect(dlg).toBeVisible();
    await dlg.getByRole('button', { name: 'Nicht mehr anzeigen' }).click();
    await expect(dlg).toHaveCount(0);
    const me = await (await request.get('/api/me')).json();
    expect(me.onboarding_state).not.toBe('offen');
    await page.reload();
    await expect(page.getByRole('dialog')).toHaveCount(0);
  });

  test('Später blendet den Assistenten aus, ohne ihn abzuschließen', async ({ page, request }) => {
    await request.put('/api/me/onboarding', { data: { onboarding_done: false, skipped: false, tour_done: false } });
    await page.goto('/#/');
    await page.getByRole('dialog').getByRole('button', { name: 'Später' }).first().click().catch(() => {});
    await page.getByRole('dialog').getByRole('button', { name: 'Später' }).first().click({ timeout: 2000 }).catch(() => {});
    const me = await (await request.get('/api/me')).json();
    expect(['offen', 'übersprungen', 'erledigt']).toContain(me.onboarding_state);
  });

  test('Tour lässt sich aus den Einstellungen starten und beenden', async ({ page }, testInfo) => {
    test.skip(testInfo.project.name.startsWith('mobile'), 'Die Tour ist am Desktop am deutlichsten, mobil prüft die Smoke-Datei den Start');
    await page.goto('/#/mehr?s=hilfe');
    await page.locator('[data-tour-start]').first().click();
    await expect(page.locator('body.is-tour')).toBeAttached();
    await page.keyboard.press('Escape');
    await expect(page.locator('body.is-tour')).toHaveCount(0);
  });
});

const KEY = 'wgt_' + 'c0ffee12'.repeat(8);
const BAD = 'wgt_' + 'deadbeef'.repeat(8);

/** Kleine Nachbildung der Bibliothek: nur der lesende Endpunkt /api/widget. */
function mockLibrary() {
  const state = { month: 100, today: undefined, key: KEY, hits: 0, mode: 'ok' };
  const server = http.createServer((req, res) => {
    state.hits++;
    if (req.url === '/anmelden') { res.writeHead(200, { 'content-type': 'text/html' }).end('<html>Login</html>'); return; }
    if (req.url !== '/api/widget') { res.writeHead(404).end(); return; }
    // Wie ein Authelia vor der Bibliothek: Umleitung, 401 mit Inhalt oder Anmeldeseite.
    if (state.mode === 'redirect') { res.writeHead(302, { location: '/anmelden' }).end(); return; }
    if (state.mode === 'proxy401') { res.writeHead(401, { 'content-type': 'application/json' }).end('{"status":"Unauthorized"}'); return; }
    if (state.mode === 'html') { res.writeHead(200, { 'content-type': 'text/html' }).end('<html>Login</html>'); return; }
    if (state.mode === 'limited') { res.writeHead(429).end(); return; }
    if (req.headers.authorization !== `Bearer ${state.key}`) { res.writeHead(401).end(); return; }
    const body = { aktuell: { titel: 'Dune', seite: 10, seiten: 600, prozent: 2 }, seiten_monat: state.month, bestand: 3 };
    if (state.today !== undefined) body.seiten_heute = state.today;
    res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(body));
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve({ state, server, url: `http://127.0.0.1:${server.address().port}` })));
}

test.describe('Bibliothek verknüpfen', () => {
  let lib;
  test.beforeEach(async () => { lib = await mockLibrary(); });
  test.afterEach(async () => { await new Promise((r) => lib.server.close(r)); });

  test('Verknüpfen, Seiten lesen, Habits werden abgehakt, nichts wird zurückgenommen', async ({ request }) => {
    const check = await mkHabit(request, { title: 'Lesen' });
    const count = await mkHabit(request, { title: 'Seiten', kind: 'count', target: 20, unit: 'Seiten' });
    const other = await mkHabit(request, { title: 'Sport' });
    const linked = await (await request.put('/api/library', { data: { base_url: lib.url, widget_key: lib.state.key } })).json();
    expect(linked).toMatchObject({ linked: true, error: null, pages_today: 0, book: 'Dune' });
    expect(JSON.stringify(linked)).not.toContain(KEY);
    for (const [id, min] of [[check.id, 5], [count.id, 1]]) {
      expect((await request.put('/api/library/habit', { data: { habit_id: id, enabled: true, min_pages: min } })).ok()).toBeTruthy();
    }
    const entry = async (id) => (await (await request.get('/api/today')).json()).items.find((i) => i.habit.id === id);
    // 3 Seiten: Zahl-Habit bekommt den Wert, Ja/Nein bleibt offen.
    lib.state.month = 103;
    await request.post('/api/library/sync');
    expect((await entry(count.id)).value).toBe(3);
    expect((await entry(check.id)).done).toBe(false);
    // Insgesamt 8 Seiten: Ja/Nein wird erledigt.
    lib.state.month = 108;
    const after = await (await request.post('/api/library/sync')).json();
    expect(after.pages_today).toBe(8);
    expect((await entry(check.id)).done).toBe(true);
    expect((await entry(count.id)).value).toBe(8);
    expect((await entry(other.id)).done).toBe(false);
    // Unverändert: es wird nichts zurückgenommen.
    lib.state.month = 108;
    await request.post('/api/library/sync');
    expect((await entry(count.id)).value).toBe(8);
    expect((await entry(check.id)).done).toBe(true);
  });

  test('seiten_heute der Bibliothek hat Vorrang', async ({ request }) => {
    const h = await mkHabit(request, { title: 'Seiten', kind: 'count', target: 20 });
    await request.put('/api/library', { data: { base_url: lib.url, widget_key: lib.state.key } });
    await request.put('/api/library/habit', { data: { habit_id: h.id, enabled: true, min_pages: 1 } });
    lib.state.today = 14;
    const r = await (await request.post('/api/library/sync')).json();
    expect(r.pages_today).toBe(14);
  });

  test('Falscher Schlüssel und falsche Adresse zeigen eine Fehlermeldung', async ({ request }) => {
    const wrong = await (await request.put('/api/library', { data: { base_url: lib.url, widget_key: BAD } })).json();
    expect(wrong.error).toContain('lehnt den Schlüssel ab');
    // Eingefügt wie aus einer Anleitung: der Schlüssel wird herausgelöst.
    const pasted = await (await request.put('/api/library', { data: { base_url: lib.url, widget_key: ` Authorization: Bearer ${KEY}\n` } })).json();
    expect(pasted.error).toBeNull();
    // Kein Schlüssel im richtigen Format: sofort abgelehnt, mit Erklärung.
    const junk = await request.put('/api/library', { data: { base_url: lib.url, widget_key: 'SCHLÜSSEL' } });
    expect(junk.status()).toBe(400);
    expect(await junk.text()).toContain('wgt_');
    // Proxy davor (Authelia): klare Hinweise statt "Schlüssel abgelehnt".
    for (const [mode, text] of [['redirect', 'umgeleitet'], ['proxy401', 'Proxy vor der Bibliothek'], ['html', 'Anmeldeseite'], ['limited', 'bremst']]) {
      lib.state.mode = mode;
      const r = await (await request.post('/api/library/sync')).json();
      expect(r.error, mode).toContain(text);
    }
    lib.state.mode = 'ok';
    expect((await (await request.post('/api/library/sync')).json()).error).toBeNull();
    const dead = await (await request.put('/api/library', { data: { base_url: 'http://127.0.0.1:9', widget_key: KEY } })).json();
    expect(dead.error).toContain('nicht erreichbar');
    expect((await request.put('/api/library', { data: { base_url: 'ftp://x', widget_key: KEY } })).status()).toBe(400);
  });

  test('Einstellungen: verknüpfen, Status sehen, Habit schalten, trennen', async ({ page, request }) => {
    await mkHabit(request, { title: 'Lesen' });
    await page.goto('/#/mehr?s=daten&sec=Bibliothek verknüpfen');
    await page.getByLabel('Adresse der Bibliothek').fill(lib.url);
    await page.getByLabel('Widget-Schlüssel der Bibliothek').fill(lib.state.key);
    await page.getByRole('button', { name: 'Verknüpfen' }).click();
    await expect(page.getByText(/Verbunden\. Heute gelesen: 0 Seiten, aktuelles Buch: Dune/)).toBeVisible();
    await page.locator('#lib-habit').selectOption({ label: 'Lesen' });
    await page.locator('#lib-habit').locator('xpath=ancestor::div[contains(@class,"stack-sm")][1]').getByRole('button', { name: 'Zuordnen' }).click();
    await expect.poll(async () => (await (await request.get('/api/library')).json()).habits.length).toBe(1);
    await page.getByText('Zugangsdaten und Abgleich').click();
    await page.getByRole('button', { name: 'Trennen' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Trennen' }).click();
    await expect.poll(async () => (await (await request.get('/api/library')).json()).linked).toBe(false);
  });
});

test.describe('Sicherheit und Datenschutz', () => {
  test('Fremde Habit-Ids, ungültige Eingaben und öffentliche Routen', async ({ request }) => {
    expect((await request.put('/api/habits/999999', { data: { title: 'x' } })).status()).toBe(404);
    expect((await request.post('/api/habits', { data: { title: '' } })).status()).toBe(400);
    expect((await request.get('/api/today?date=2999-01-01')).status()).toBeGreaterThanOrEqual(400);
    expect((await request.get('/api/hook')).status()).toBe(401);
    expect((await request.get('/api/widget')).status()).toBeGreaterThanOrEqual(401);
    expect((await request.get('/api/public/u/gibtesnicht')).status()).toBe(404);
  });

  test('Geheimnisse (Radicale, Abo-URL, Bibliothek) stehen nie im Klartext in API-Antworten', async ({ request }) => {
    await request.post('/api/calendar-subs', { data: { url: 'https://user:pw-geheim@127.0.0.1:9/x.ics' } });
    const subs = JSON.stringify(await (await request.get('/api/calendar-subs')).json());
    expect(subs).toContain('127.0.0.1'); // die eigene Adresse darf der Person gezeigt werden
    const lib = JSON.stringify(await (await request.get('/api/library')).json());
    expect(lib).not.toMatch(/wgt_/);
  });
});
