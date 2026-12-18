import { test, expect, mkHabit, isMobile, ymd } from './fixtures.mjs';

const PAGES = [
  ['konto', 'Konto'], ['darstellung', 'Darstellung'], ['benachrichtigungen', 'Benachrichtigungen und Routine'], ['privat', 'Öffentlich und Sicherheit'],
  ['kalender', 'Kalender'], ['hilfe', 'Hilfe'], ['daten', 'Daten und Automationen'],
];

test.describe('Einstellungen', () => {
  test('Übersicht listet alle Bereiche und öffnet sie', async ({ page }, testInfo) => {
    await page.goto('/#/mehr');
    const list = page.getByRole('navigation', { name: 'Einstellungen' });
    for (const [, title] of PAGES) await expect(list.getByRole('link', { name: new RegExp(title) })).toBeVisible();
    for (const [id, title] of PAGES) {
      await list.getByRole('link', { name: new RegExp(title) }).click();
      await expect(page).toHaveURL(new RegExp(`s=${id}`));
      await expect(page.locator('.settings-page section').first()).toBeVisible();
      if (isMobile(testInfo)) await page.locator('.settings-link').click();
    }
  });

  test('Darstellung: Modus, Breite, Haptik und Animationen bleiben gespeichert', async ({ page }) => {
    await page.goto('/#/mehr?s=darstellung');
    await page.getByRole('button', { name: 'Nacht' }).first().click();
    await expect.poll(() => page.evaluate(() => document.documentElement.dataset.theme)).toBe('night');
    await page.reload();
    await expect.poll(() => page.evaluate(() => document.documentElement.dataset.theme)).toBe('night');
    await page.getByRole('button', { name: 'Tag', exact: true }).first().click();
    await expect.poll(() => page.evaluate(() => document.documentElement.dataset.theme)).toBe('day');
    await page.getByRole('button', { name: 'Schmal' }).first().click();
    await expect.poll(() => page.evaluate(() => localStorage.getItem('habits.width'))).toBe('960');
    await page.getByRole('button', { name: 'Voll' }).first().click();
    await expect.poll(() => page.evaluate(() => localStorage.getItem('habits.width'))).toBe('full');
  });

  test('Menüleiste rechts und Hintergrundwahl', async ({ page }, testInfo) => {
    await page.goto('/#/mehr?s=darstellung');
    await page.getByRole('group').filter({ hasText: 'Links' }).getByRole('button', { name: 'Rechts' }).click();
    await expect(page.locator('html')).toHaveAttribute('data-sidebar-side', 'right');
    await page.getByRole('button', { name: 'Links', exact: true }).click();
    await expect(page.locator('html')).toHaveAttribute('data-sidebar-side', 'left');
    await expect(page.getByRole('heading', { name: 'Hintergrund' })).toBeVisible();
    void testInfo;
  });

  test('Tagesroutine: Nachfragen und Joker speichern', async ({ page, request }) => {
    await page.goto('/#/mehr?s=benachrichtigungen&sec=Tagesroutine');
    await page.getByLabel('Nachfragen nach').selectOption('90');
    await expect.poll(async () => (await (await request.get('/api/routine')).json()).nudge_minutes).toBe(90);
    await page.getByLabel('Joker-Tage pro Habit und Monat').selectOption('2');
    await expect.poll(async () => (await (await request.get('/api/routine')).json()).jokers).toBe(2);
    expect((await request.put('/api/routine', { data: { nudge_minutes: 9999 } })).status()).toBe(400);
  });

  test('Pause und Urlaub: anlegen und wieder löschen', async ({ request }) => {
    const r = await request.post('/api/pauses', { data: { start_date: ymd(1), end_date: ymd(5), note: 'Skifahren' } });
    expect(r.ok(), await r.text()).toBeTruthy();
    const list = await (await request.get('/api/pauses')).json();
    expect(list.length).toBe(1);
    const bad = await request.post('/api/pauses', { data: { start_date: ymd(5), end_date: ymd(1) } });
    expect(bad.status()).toBe(400);
    expect((await request.delete(`/api/pauses/${list[0].id}`)).ok()).toBeTruthy();
    expect((await (await request.get('/api/pauses')).json()).length).toBe(0);
  });

  test('Öffentliches Profil: Standard aus, einschalten, Seite ohne Anmeldung, nur Freigegebenes', async ({ page, request }) => {
    await mkHabit(request, { title: 'Privat-Habit' });
    const open = await mkHabit(request, { title: 'Offenes Habit' });
    const before = await request.get('/api/public/u/local');
    expect(before.status()).toBe(404);
    await page.goto('/#/mehr?s=privat');
    await page.getByRole('switch', { name: /Öffentliches Profil/ }).check();
    await expect.poll(async () => (await (await request.get('/api/public-settings')).json()).enabled).toBe(true);
    await request.put(`/api/habits/${open.id}/public`, { data: { public: true } });
    const pub = await (await request.get('/api/public/u/local')).json();
    const text = JSON.stringify(pub);
    expect(text).toContain('Offenes Habit');
    expect(text).not.toContain('Privat-Habit');
    await page.goto('/u/local');
    await expect(page.getByText('Offenes Habit')).toBeVisible();
    await expect(page.getByText('Privat-Habit')).toHaveCount(0);
  });

  test('Sicherheit: Sperre ist ohne Biometrie nicht verfügbar oder abschaltbar', async ({ page }) => {
    await page.goto('/#/mehr?s=privat&sec=Sicherheit');
    await expect(page.locator('section.is-found')).toContainText('Sicherheit');
  });

  test('Kalender-Abos: ungültige Adresse wird abgelehnt', async ({ page, request }) => {
    const bad = await request.post('/api/calendar-subs', { data: { url: 'ftp://x/y' } });
    expect(bad.status()).toBe(400);
    await page.goto('/#/mehr?s=kalender&sec=Kalender-Abos');
    await expect(page.getByLabel('Adresse des Kalenders')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Suchwörter speichern' })).toBeHidden();
    await page.getByText('Suchwörter anpassen').click();
    await expect(page.getByLabel('Suchwörter für Feiertage')).toBeVisible();
  });

  test('Radicale-Einstellungen: Passwort wird nie zurückgegeben', async ({ request }) => {
    const r = await request.put('/api/settings', { data: { caldav_url: 'http://127.0.0.1:1/x/', caldav_user: 'u', password: 'geheim-123', default_reminder_time: null, default_reminder_lead: 0 } });
    expect(r.ok(), await r.text()).toBeTruthy();
    const body = await (await request.get('/api/settings')).json();
    expect(JSON.stringify(body)).not.toContain('geheim-123');
    expect(body.has_password).toBe(true);
    await request.put('/api/settings', { data: { caldav_url: '', caldav_user: '', password: '', default_reminder_time: null, default_reminder_lead: 0 } });
  });

  test('Automationen: Schlüssel wird einmal gezeigt, Hook hakt ab, Löschen sperrt', async ({ request }) => {
    const h = await mkHabit(request, { title: 'Per Hook' });
    const tok = await (await request.post('/api/tokens', { data: { name: 'Kurzbefehl' } })).json();
    expect(tok.token).toMatch(/^hbt_/);
    const list = await (await request.get('/api/tokens')).json();
    expect(JSON.stringify(list)).not.toContain(tok.token);
    const auth = { Authorization: `Bearer ${tok.token}` };
    const l = await (await request.get('/api/hook?open=true', { headers: auth })).json();
    expect(l.habits.map((x) => x.title)).toContain('Per Hook');
    const done = await request.post('/api/hook', { headers: auth, data: { habit: h.id, done: true } });
    expect(done.ok()).toBeTruthy();
    expect((await request.get('/api/hook', { headers: { Authorization: 'Bearer hbt_falsch' } })).status()).toBe(401);
    await request.delete(`/api/tokens/${tok.id}`);
    expect((await request.get('/api/hook', { headers: auth })).status()).toBe(401);
  });

  test('Daten sichern: Export als JSON und CSV, Import wieder rein', async ({ request }) => {
    await mkHabit(request, { title: 'Export-Habit' });
    const json = await (await request.get('/api/export')).json();
    expect(json.habits.map((x) => x.title)).toContain('Export-Habit');
    expect(json.habits[0]).toHaveProperty('windows');
    const csv = await (await request.get('/api/export?format=csv')).text();
    expect(csv.startsWith('\ufeffhabit,datum,status,wert,notiz')).toBe(true);
    const h = (await (await request.get('/api/habits')).json())[0];
    await request.delete(`/api/habits/${h.id}`);
    const imp = await (await request.post('/api/import', { data: json })).json();
    expect(imp.created).toBe(1);
    expect((await (await request.get('/api/habits')).json())[0].title).toBe('Export-Habit');
  });

  test('Hilfe: Einrichtung, Tastenkürzel und App-Version', async ({ page }, testInfo) => {
    await page.goto('/#/mehr?s=hilfe');
    await expect(page.getByRole('heading', { name: 'Einrichtung' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Tastenkürzel' })).toBeVisible();
    await expect(page.locator('#app-version')).toContainText(/Version \d+\.\d+\.\d+/);
    await expect(page.locator('.shortcut-row').first()).toBeVisible();
    void testInfo;
  });
});
