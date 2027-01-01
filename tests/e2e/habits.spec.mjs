import { test, expect, ymd, mkHabit, dayTypes, openSection } from './fixtures.mjs';

test.describe('Habits verwalten', () => {
  test('Anlegen mit Rhythmus, Erinnerung, Kategorie und Ziel im Editor', async ({ page, request }) => {
    await page.goto('/#/habits?neu=1');
    await page.locator('#f-title').fill('Laufen');
    await page.locator('#f-icon').fill('🏃');
    await page.getByRole('button', { name: 'X pro Woche' }).click();
    await expect(page.getByLabel('Wie oft pro Woche')).toBeVisible();
    await page.getByLabel('Wie oft pro Woche').fill('3');
    await openSection(page, 'Erinnerungen & Routine');
    await page.getByLabel('Uhrzeit der Erinnerung').fill('07:30');
    await expect(page.getByLabel('Vorlaufzeit')).toBeVisible();
    await page.getByRole('button', { name: 'Speichern' }).click();
    await expect(page.getByText('Habit angelegt')).toBeVisible();
    const [h] = await (await request.get('/api/habits')).json();
    expect(h.title).toBe('Laufen');
    expect(h.reminder_time).toBe('07:30');
    expect([h.freq, h.per_week]).toEqual(['weekly', 3]);
    await page.goto('/#/habits');
    await expect(page.locator('#main').getByText('Laufen')).toBeVisible();
  });

  test('Leerer Name wird abgelehnt', async ({ page, request }) => {
    test.info().annotations.push({ type: 'expect-http-errors' });
    await page.goto('/#/habits?neu=1');
    await page.locator('#f-title').fill('');
    await page.getByRole('button', { name: 'Speichern' }).click();
    await expect(page.locator('.toast--error').first()).toBeVisible();
    expect((await (await request.get('/api/habits')).json()).length).toBe(0);
  });

  test('Bearbeiten über die Liste und Archivieren', async ({ page, request }) => {
    const h = await mkHabit(request, { title: 'Meditieren' });
    await page.goto('/#/habits');
    await page.getByText('Meditieren').first().click();
    await page.locator('#f-title').fill('Meditation');
    await page.getByRole('button', { name: 'Speichern' }).click();
    await expect(page.getByText('Gespeichert')).toBeVisible();
    expect((await (await request.get('/api/habits')).json())[0].title).toBe('Meditation');
    // Archivieren per API-Zustand prüfen: archiviert verschwindet aus Heute.
    const cur = (await (await request.get('/api/habits')).json())[0];
    const put = await request.put(`/api/habits/${h.id}`, { data: { ...cur, archived: true } });
    expect(put.ok(), await put.text()).toBeTruthy();
    expect((await (await request.get('/api/habits')).json())[0].archived).toBe(true);
    await page.goto('/#/');
    await expect(page.locator('li.habit')).toHaveCount(0);
    await page.goto('/#/habits');
    await page.reload();
    await expect(page.locator('#main summary')).toContainText('Archiv (1)');
  });

  test('Kategorie und Ziel anlegen und zuordnen', async ({ page, request }) => {
    await page.goto('/#/habits');
    await page.getByRole('tab', { name: 'Kategorien' }).click();
    await page.getByRole('button', { name: 'Neue Kategorie' }).click();
    await page.getByRole('dialog').getByRole('textbox').first().fill('Gesundheit');
    await page.getByRole('dialog').getByRole('button', { name: /Speichern|Anlegen/ }).click();
    await expect(page.getByText('Gesundheit').first()).toBeVisible();
    await page.getByRole('tab', { name: 'Ziele' }).click();
    await page.getByRole('button', { name: 'Neues Ziel' }).first().click();
    await page.getByRole('dialog').getByRole('textbox').first().fill('Halbmarathon');
    await page.getByRole('dialog').getByRole('button', { name: /Speichern|Anlegen/ }).click();
    await expect(page.getByText('Halbmarathon').first()).toBeVisible();
    expect((await (await request.get('/api/categories')).json()).map((c) => c.name)).toContain('Gesundheit');
    expect((await (await request.get('/api/goals')).json()).map((g) => g.title)).toContain('Halbmarathon');
  });

  test('Messbares Ziel mit Start- und Zielwert zeigt Fortschritt', async ({ request }) => {
    const r = await request.post('/api/goals', { data: { title: 'Abnehmen', color: 'red', unit: 'kg', start_value: 90, target_value: 85 } });
    expect(r.ok()).toBeTruthy();
    const g = await r.json();
    const v = await request.post(`/api/goals/${g.id}/values`, { data: { day: new Date().toISOString().slice(0, 10), value: 88 } });
    expect(v.ok()).toBeTruthy();
    const list = await (await request.get('/api/goals')).json();
    expect(list[0].progress).toBeCloseTo(0.4, 1);
  });

  test('Zeitfenster pro Tagestyp im Editor speichern', async ({ page, request }) => {
    const { by } = await dayTypes(request);
    await page.goto('/#/habits?neu=1');
    await page.locator('#f-title').fill('Büro-Habit');
    await openSection(page, 'Erinnerungen & Routine');
        await page.getByRole('button', { name: 'Zeiten je Tagestyp anpassen' }).click();
    await page.getByLabel('Arbeitstag, von').fill('18:00');
    await page.getByLabel('Arbeitstag, bis').fill('19:00');
    await page.getByRole('button', { name: 'Speichern' }).click();
    await expect(page.getByText('Habit angelegt')).toBeVisible();
    const [h] = await (await request.get('/api/habits')).json();
    expect(h.windows).toEqual([{ day_type_id: by.Arbeitstag.id, from: '18:00', to: '19:00' }]);
  });

  test('Eine Zeit gilt für alle Tagestypen', async ({ page, request }) => {
    const { types } = await dayTypes(request);
    await page.goto('/#/habits?neu=1');
    await page.locator('#f-title').fill('Überall');
    await openSection(page, 'Erinnerungen & Routine');
    await page.getByLabel('Zeitfenster von').fill('07:30');
    await page.getByLabel('Zeitfenster bis').fill('08:00');
    await page.getByRole('button', { name: 'Zeiten je Tagestyp anpassen' }).click();
    await expect(page.getByLabel('Frei, von')).toHaveValue('07:30');
    await expect(page.getByLabel('Krank, bis')).toHaveValue('08:00');
    await page.getByRole('button', { name: 'Speichern' }).click();
    await expect(page.getByText('Habit angelegt')).toBeVisible();
    const [h] = await (await request.get('/api/habits')).json();
    expect(h.windows.map((w) => w.day_type_id).sort()).toEqual(types.map((t) => t.id).sort());
    expect(h.windows.every((w) => w.from === '07:30' && w.to === '08:00')).toBeTruthy();
  });

  test('Ketten, Nachfrage und Minimalversion sind im Editor erreichbar', async ({ page, request }) => {
    await mkHabit(request, { title: 'Erst' });
    await page.goto('/#/habits?neu=1');
    await openSection(page, 'Ordnung & Ziele');
    await expect(page.getByLabel('Kommt nach')).toBeVisible();
    await openSection(page, 'Erinnerungen & Routine');
    await expect(page.getByText('Nachfragen, wenn offen')).toBeVisible();
    await page.getByRole('button', { name: 'Zahl' }).click();
    await expect(page.getByLabel('Tagesziel')).toBeVisible();
    await openSection(page, 'Checkliste & Zeitrahmen');
    await expect(page.getByLabel('Mindestwert')).toBeVisible();
  });

  test('Inhalts-Tabs: Habits, Ziele, Kategorien und Tagestypen zeigen je ihren Teil', async ({ page }) => {
    await page.goto('/#/habits');
    const tabs = page.getByRole('tablist', { name: 'Inhalt' });
    await expect(tabs.getByRole('tab', { name: 'Habits' })).toHaveAttribute('aria-selected', 'true');
    await expect(page.locator('#pin-goals')).toHaveCount(0);
    await expect(page.locator('#pin-cats')).toHaveCount(0);
    await tabs.getByRole('tab', { name: 'Ziele' }).click();
    await expect(page.locator('#pin-goals')).toBeVisible();
    await expect(page.locator('#pin-cats')).toHaveCount(0);
    await tabs.getByRole('tab', { name: 'Kategorien' }).click();
    await expect(page.locator('#pin-cats')).toBeVisible();
    await expect(page.locator('#pin-goals')).toHaveCount(0);
    await page.goto('/#/habits?t=ziele');
    await expect(page.locator('#pin-goals')).toBeVisible();
  });

  test('Tagestypen-Tab zeigt die Woche, am Habit erscheinen Zeitfenster nach dem Einblenden', async ({ page, request }) => {
    const { by } = await dayTypes(request);
    await mkHabit(request, { title: 'Büro-Habit', windows: [{ day_type_id: by.Arbeitstag.id, from: '18:00', to: '19:00' }] });
    await page.goto('/#/habits');
    await expect(page.getByText('Büro-Habit')).toBeVisible();
    await expect(page.locator('.hb-types')).toHaveCount(0);
    await page.getByRole('tab', { name: 'Tagestypen' }).click();
    await expect(page.locator('#pin-types .dt-day')).toHaveCount(7);
    await page.evaluate(() => localStorage.setItem('habits.pinTypes', 'on'));
    await page.goto('/#/habits?t=habits');
    await page.reload();
    await expect(page.locator('.hb-types')).toContainText('Arbeitstag 18:00 bis 19:00');
    await page.evaluate(() => localStorage.removeItem('habits.pinTypes'));
  });

  test('Summe nachtragen: bis zu 35 mal dieses Jahr, zählt in Statistik und Jahresziel, nicht in Serien', async ({ page, request }) => {
    // Höchstens einmal je Tag: Anfang Januar passen noch keine 35 in das Jahr.
    const today = ymd(0);
    const n = Math.min(35, Math.round((Date.parse(today) - Date.parse(`${today.slice(0, 4)}-01-01`)) / 864e5) + 1);
    const gym = await mkHabit(request, { title: 'Gym', freq: 'weekly', per_week: 4 });
    await request.post('/api/period-goals', { data: { period: 'year', habit_id: gym.id, target: 100 } });
    await page.goto(`/#/habits?bearbeiten=${gym.id}`);
    const dlg = page.getByRole('dialog');
    await openSection(page, 'Motivation & Teilen');
    await expect(dlg.getByText('Summe nachtragen')).toBeVisible();
    await dlg.locator('#bf-count').fill(String(n));
    await dlg.getByRole('button', { name: 'Dieses Jahr' }).click();
    await dlg.getByRole('button', { name: 'Nachtragen', exact: true }).click();
    await expect(dlg.getByText(`${n} mal`)).toBeVisible();
    await expect(dlg.getByText(`Nachgetragen insgesamt: ${n}`)).toBeVisible();
    const stats = await (await request.get('/api/stats')).json();
    expect(stats.total).toBe(n);
    expect(stats.active_days).toBe(0);
    const goals = await (await request.get('/api/period-goals')).json();
    expect(goals[0].count).toBe(n);
    // Zu viele für den Zeitraum und Zukunft werden abgelehnt.
    const bad = await request.post(`/api/habits/${gym.id}/backfills`, { data: { from: ymd(-2), to: ymd(-1), count: 5 } });
    expect(bad.status()).toBe(400);
    await dlg.getByRole('button', { name: new RegExp(`Nachtrag ${n} mal löschen`) }).click();
    await page.getByRole('dialog').last().getByRole('button', { name: 'Löschen', exact: true }).click();
    await expect.poll(async () => (await (await request.get('/api/stats')).json()).total).toBe(0);
  });
});
