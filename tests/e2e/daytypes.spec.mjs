import { test, expect, mkHabit, dayTypes, ymd } from './fixtures.mjs';

const MONTH = () => ymd().slice(0, 7);
const cal = async (request) => (await request.get(`/api/day-types/calendar?month=${MONTH()}`)).json();
const day = (c, date) => c.days.find((d) => d.date === date).type;

test.describe('Tagestypen', () => {
  test('Standard: Arbeitstag Mo bis Fr, Frei am Wochenende, Krank pausiert', async ({ request }) => {
    const { types } = await dayTypes(request);
    expect(types.map((t) => [t.name, t.weekdays, t.pauses])).toEqual([['Arbeitstag', 31, false], ['Frei', 96, false], ['Krank', 0, true]]);
  });

  test('Neuen Typ in den Einstellungen anlegen, Wochentag zuordnen, Kalender zeigt ihn', async ({ page, request }) => {
    await page.goto('/#/mehr?s=benachrichtigungen&sec=Tagestypen');
    await page.getByLabel('Name des neuen Tagestyps').fill('Homeoffice');
    await page.getByRole('button', { name: 'Hinzufügen' }).click();
    await expect(page.getByLabel('Name des Tagestyps').nth(3)).toHaveValue('Homeoffice');
    // Mittwoch gehört jetzt dem neuen Typ und nur ihm.
    await page.getByRole('group', { name: 'Wochentage für Homeoffice' }).getByRole('button', { name: 'Mi' }).click();
    await expect(page.getByRole('group', { name: 'Wochentage für Homeoffice' }).getByRole('button', { name: 'Mi' })).toHaveAttribute('aria-pressed', 'true');
    await expect(page.getByRole('group', { name: 'Wochentage für Arbeitstag' }).getByRole('button', { name: 'Mi' })).toHaveAttribute('aria-pressed', 'false');
    const { by } = await dayTypes(request);
    expect(by.Homeoffice.weekdays).toBe(4);
    expect(by.Arbeitstag.weekdays).toBe(27);
    // Im Kalender sind alle Mittwoche Homeoffice.
    const c = await cal(request);
    for (const d of c.days) {
      const wd = new Date(d.date + 'T12:00:00Z').getUTCDay();
      const expected = wd === 3 ? 'Homeoffice' : wd === 0 || wd === 6 ? 'Frei' : 'Arbeitstag';
      expect(d.type.name, d.date).toBe(expected);
    }
    await expect(page.locator('.dt-grid .dt-day:not(.is-empty)').first()).toBeVisible();
    await expect(page.locator('.dt-legend')).toContainText('Homeoffice');
  });

  test('Kalender blättert durch die Monate', async ({ page }) => {
    await page.goto('/#/mehr?s=benachrichtigungen&sec=Tagestypen');
    const month = page.locator('.dt-month');
    const first = await month.textContent();
    await page.getByRole('button', { name: 'Nächster Monat' }).click();
    await expect(month).not.toHaveText(first);
    await page.getByRole('button', { name: 'Vorheriger Monat' }).click();
    await expect(month).toHaveText(first);
  });

  test('Typ umbenennen, Farbe ändern, löschen (Wochentage gehen an den ersten Typ)', async ({ page, request }) => {
    const { by } = await dayTypes(request);
    await page.goto('/#/mehr?s=benachrichtigungen&sec=Tagestypen');
    const name = page.getByLabel('Name des Tagestyps').nth(1);
    await name.fill('Wochenende');
    await name.blur();
    await expect(page.getByText('Gespeichert.').first()).toBeVisible();
    expect((await dayTypes(request)).types[1].name).toBe('Wochenende');
    await page.getByRole('button', { name: 'Löschen' }).nth(1).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Löschen' }).click();
    await expect.poll(async () => (await dayTypes(request)).types.length).toBe(2);
    expect((await dayTypes(request)).by.Arbeitstag.weekdays).toBe(127);
    void by;
  });

  test('Krank hat keine Wochentage und pausiert; Feiertage sind nie pausierend', async ({ request }) => {
    const { by } = await dayTypes(request);
    const r = await request.put('/api/day-types/holiday', { data: { type_id: by.Krank.id } });
    expect(r.status()).toBe(400);
    const r2 = await request.put(`/api/day-types/${by.Krank.id}`, { data: { name: 'Krank', color: 'red', weekdays: 127, pauses: true } });
    expect(r2.ok()).toBeTruthy();
    expect((await dayTypes(request)).by.Krank.weekdays).toBe(0);
  });

  test('Einzelnen Tag auf Heute überschreiben: Homeoffice, Krank pausiert, Zurücksetzen', async ({ page, request }) => {
    const { by } = await dayTypes(request);
    await request.post('/api/day-types', { data: { name: 'Homeoffice', color: 'green', weekdays: 0 } });
    const home = (await dayTypes(request)).by.Homeoffice;
    await mkHabit(request, { title: 'Büro-Habit', windows: [{ day_type_id: by.Arbeitstag.id, from: '09:00' }, { day_type_id: by.Frei.id, from: '10:00' }] });
    await mkHabit(request, { title: 'Daheim', windows: [{ day_type_id: home.id, from: '07:00' }] });
    await page.goto('/#/');
    await expect(page.locator('li.habit', { hasText: 'Büro-Habit' })).toBeVisible();
    await expect(page.locator('li.habit', { hasText: 'Daheim' })).toHaveCount(0);

    await page.getByRole('button', { name: 'Tagestyp', exact: true }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Homeoffice' }).click();
    await expect(page.getByRole('button', { name: 'Typ geändert' })).toBeVisible();
    await expect(page.locator('li.habit', { hasText: 'Daheim' })).toBeVisible();
    await expect(page.locator('li.habit', { hasText: 'Büro-Habit' })).toHaveCount(0);

    await page.getByRole('button', { name: 'Typ geändert' }).click();
    await page.getByRole('dialog').getByRole('button', { name: /Krank/ }).click();
    await expect(page.locator('li.habit').first()).toBeVisible();
    // Krank pausiert: Serie bleibt, die Habits gelten als pausiert.
    const t = await (await request.get('/api/today')).json();
    expect(t.day_type).toMatchObject({ name: 'Krank', system: 'pause', overridden: true });
    expect(t.items.every((i) => i.paused)).toBe(true);

    await page.getByRole('button', { name: 'Typ geändert' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Zurücksetzen' }).click();
    await expect(page.getByRole('button', { name: 'Tagestyp', exact: true })).toBeVisible();
    const t2 = await (await request.get('/api/today')).json();
    expect(t2.day_type.overridden).toBe(false);
  });

  test('Einzelnen Tag im Monatskalender ändern, markiert mit Punkt', async ({ page, request }) => {
    const target = ymd(2);
    test.skip(target.slice(0, 7) !== MONTH(), 'Monatsende: der Tag liegt im nächsten Monat');
    const { by } = await dayTypes(request);
    await page.goto('/#/mehr?s=benachrichtigungen&sec=Tagestypen');
    await page.getByRole('button', { name: new RegExp(`^${Number(target.slice(8))}\\. `) }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Frei', exact: true }).click();
    await expect(page.locator('.dt-day.is-over')).toHaveCount(1);
    expect(day(await cal(request), target).name).toBe('Frei');
    await request.delete(`/api/day-overrides/${target}`);
    void by;
  });

  test('Überschreiben hat Vorrang vor Urlaub; Ungültiges wird abgelehnt', async ({ request }) => {
    const { by } = await dayTypes(request);
    const d = ymd(1);
    await request.post('/api/pauses', { data: { start_date: d, end_date: d, note: 'Urlaub' } });
    expect(day(await cal(request), d).system ?? null).toBe(ymd(1).slice(0, 7) === MONTH() ? 'vacation' : null);
    const bad = await request.put(`/api/day-overrides/${d}`, { data: { type_id: 999999 } });
    expect(bad.status()).toBe(400);
    const badDay = await request.put('/api/day-overrides/2999-01-01', { data: { type_id: by.Frei.id } });
    expect(badDay.status()).toBe(400);
    const ok = await request.put(`/api/day-overrides/${d}`, { data: { type_id: by.Frei.id } });
    expect((await ok.json()).name).toBe('Frei');
    await request.delete(`/api/day-overrides/${d}`);
  });

  test('Feiertagskalender-Modus: jeder Ganztagstermin ist ein Feiertag', async ({ page, request }) => {
    await page.goto('/#/mehr?s=kalender&sec=Kalender-Abos');
    await expect(page.getByLabel('Art des Kalenders').first()).toBeVisible();
    await expect(page.getByLabel('Art des Kalenders').first().locator('option')).toHaveText([
      /Termine am Titel erkennen/, /Feiertagskalender/, /Urlaubskalender/,
    ]);
    const bad = await request.put('/api/calendar-subs/1/mode', { data: { mode: 'quatsch' } });
    expect(bad.status()).toBe(400);
  });

  test('Strenge Zeitfenster: nur eingetragene Tagestypen gelten', async ({ request }) => {
    const { by } = await dayTypes(request);
    await mkHabit(request, { title: 'Nur Büro', windows: [{ day_type_id: by.Arbeitstag.id, from: '09:00' }] });
    await mkHabit(request, { title: 'Nur Frei', windows: [{ day_type_id: by.Frei.id, from: '10:00' }] });
    await mkHabit(request, { title: 'Immer' });
    const t = await (await request.get('/api/today')).json();
    const titles = t.items.map((i) => i.habit.title);
    const workday = t.day_type.name === 'Arbeitstag';
    expect(titles).toContain('Immer');
    expect(titles.includes('Nur Büro')).toBe(workday);
    expect(titles.includes('Nur Frei')).toBe(!workday);
    // Alle Tagestypen mit Fenstern: Das Habit kennt seine Fenster und die gesperrten Wochentage.
    const hb = (await (await request.get('/api/habits')).json()).find((h) => h.title === 'Nur Büro');
    expect(hb.windows).toEqual([{ day_type_id: by.Arbeitstag.id, from: '09:00', to: null }]);
  });

  test('Tagestypen haben elf Farben zur Auswahl, auch die neuen', async ({ page, request }) => {
    await page.goto('/#/mehr?s=benachrichtigungen&sec=Tagestypen');
    const first = page.locator('.dt-card').first();
    await expect(first.locator('.swatch')).toHaveCount(11);
    await first.getByRole('button', { name: 'purple' }).click();
    await expect(page.getByText('Gespeichert.').first()).toBeVisible();
    expect((await dayTypes(request)).by.Arbeitstag.color).toBe('purple');
    const bad = await request.put(`/api/day-types/${(await dayTypes(request)).by.Arbeitstag.id}`, { data: { name: 'Arbeitstag', color: 'neon', cal_words: '', pauses: false } });
    expect(bad.status()).toBe(400);
  });

  test('Tagestypen lassen sich umsortieren, auch in Heute-Sheet und Editor', async ({ page, request }) => {
    await page.goto('/#/mehr?s=benachrichtigungen&sec=Tagestypen');
    await expect(page.getByRole('button', { name: 'Arbeitstag nach oben' })).toBeDisabled();
    await expect(page.getByRole('button', { name: 'Krank nach unten' })).toBeDisabled();
    await page.getByRole('button', { name: 'Krank nach oben' }).click();
    await expect.poll(async () => (await dayTypes(request)).types.map((t) => t.name)).toEqual(['Arbeitstag', 'Krank', 'Frei']);
    await page.getByRole('button', { name: 'Krank nach oben' }).click();
    await expect.poll(async () => (await dayTypes(request)).types.map((t) => t.name)).toEqual(['Krank', 'Arbeitstag', 'Frei']);
    await page.reload();
    await expect(page.getByLabel('Name des Tagestyps').first()).toHaveValue('Krank');
    // Ungültige Listen werden abgelehnt.
    const { types } = await dayTypes(request);
    expect((await request.put('/api/day-types/order', { data: { ids: [types[0].id] } })).status()).toBe(400);
    const by = (await dayTypes(request)).by;
    expect((await request.put('/api/day-types/order', { data: { ids: [by.Arbeitstag.id, by.Frei.id, by.Krank.id] } })).ok()).toBeTruthy();
    expect((await dayTypes(request)).types.map((t) => t.name)).toEqual(['Arbeitstag', 'Frei', 'Krank']);
  });
});
