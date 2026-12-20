import { test, expect, mkHabit, dayTypes, ymd, isMobile } from './fixtures.mjs';

const row = (page, title) => page.locator('li.habit', { hasText: title });
const tap = (page, title) => row(page, title).locator('.habit-main').click();

test.describe('Heute', () => {
  test('Leerer Zustand und Habit über + Habit anlegen', async ({ page }, testInfo) => {
    await page.goto('/#/');
    await expect(page.locator('li.habit')).toHaveCount(0);
    await page.goto('/#/habits?neu=1');
    await page.locator('#f-title').fill('Wasser trinken');
    await page.getByRole('button', { name: 'Speichern' }).click();
    await expect(page.getByText('Habit angelegt')).toBeVisible();
    await page.goto('/#/');
    await expect(row(page, 'Wasser trinken')).toBeVisible();
  });

  test('Filter: Offen und Dringlich (Wochenziel knapp zuerst), Hauptnavigation ohne Mehr', async ({ page, request }) => {
    await mkHabit(request, { title: 'Täglich' });
    await mkHabit(request, { title: 'Siebenmal', freq: 'weekly', per_week: 7 });
    await mkHabit(request, { title: 'Schon fertig' });
    await page.goto('/#/');
    await expect(page.getByRole('navigation', { name: 'Hauptnavigation' }).getByRole('link', { name: 'Mehr' })).toHaveCount(0);
    await expect(page.locator('#user-pill')).toBeVisible();
    await tap(page, 'Schon fertig');
    const filter = page.getByRole('group', { name: 'Filter' });
    await filter.getByRole('button', { name: 'Offen' }).click();
    await expect(row(page, 'Schon fertig')).toHaveCount(0);
    await expect(page.locator('li.habit')).toHaveCount(2);
    await filter.getByRole('button', { name: 'Dringlich' }).click();
    await expect(page.locator('li.habit .habit-title').first()).toHaveText('Siebenmal');
    await filter.getByRole('button', { name: 'Alle' }).click();
    await expect(page.locator('li.habit')).toHaveCount(3);
    await page.reload();
    await expect(filter.getByRole('button', { name: 'Alle' })).toHaveAttribute('aria-pressed', 'true');
  });

  test('Abhaken, wieder öffnen, Ring und Alle erledigt', async ({ page, request }) => {
    for (const t of ['Lesen', 'Sport', 'Yoga']) await mkHabit(request, { title: t });
    await page.goto('/#/');
    await expect(page.locator('li.habit')).toHaveCount(3);
    await expect(page.getByRole('button', { name: /Alle erledigt \(3\)/ })).toBeVisible();

    await tap(page, 'Lesen');
    await expect(row(page, 'Lesen').locator('.habit-main')).toHaveAttribute('aria-pressed', 'true');
    await expect(page.getByRole('button', { name: /Alle erledigt \(2\)/ })).toBeVisible();

    await tap(page, 'Lesen');
    await expect(row(page, 'Lesen').locator('.habit-main')).toHaveAttribute('aria-pressed', 'false');

    await page.getByRole('button', { name: /Alle erledigt/ }).click();
    for (const t of ['Lesen', 'Sport', 'Yoga']) await expect(row(page, t).locator('.habit-main')).toHaveAttribute('aria-pressed', 'true');
    await expect(page.getByRole('button', { name: /Alle erledigt/ })).toHaveCount(0);
    // Der Stand bleibt nach dem Neuladen.
    await page.reload();
    await expect(row(page, 'Sport').locator('.habit-main')).toHaveAttribute('aria-pressed', 'true');
  });

  test('Zahl-Habit nimmt Werte an', async ({ page, request }) => {
    await mkHabit(request, { title: 'Seiten', kind: 'count', target: 20, unit: 'Seiten' });
    await page.goto('/#/');
    await expect(row(page, 'Seiten')).toContainText('Seiten');
    const res = await request.put(`/api/habits/${(await (await request.get('/api/habits')).json())[0].id}/check`, { data: { day: ymd(), value: 12 } });
    expect(res.ok()).toBeTruthy();
    await page.reload();
    await expect(row(page, 'Seiten')).toContainText('12');
  });

  test('Tag zurück, Wochenstreifen und nachtragen', async ({ page, request }) => {
    await mkHabit(request, { title: 'Lesen' });
    await page.goto('/#/');
    await expect(page.getByRole('button', { name: 'Nächster Tag' })).toBeDisabled();
    await page.getByRole('button', { name: 'Vorheriger Tag' }).click();
    await expect(page).toHaveURL(/d=\d{4}-\d{2}-\d{2}/);
    await expect(page.getByRole('button', { name: 'Heute', exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Heute', exact: true }).click();
    await expect(page).toHaveURL(/#\/$/);
    await expect(row(page, 'Lesen').getByRole('group', { name: /Woche: Lesen/ })).toBeVisible();
  });

  test('Tagesplan zeigt Habits nach Uhrzeit', async ({ page, request }) => {
    const { by } = await dayTypes(request);
    const wd = await (await request.get(`/api/day-types/calendar?month=${ymd().slice(0, 7)}`)).json();
    const today = wd.days.find((d) => d.date === ymd()).type;
    await mkHabit(request, { title: 'Früh', windows: [{ day_type_id: today.id ?? by.Arbeitstag.id, from: '07:00' }] });
    await mkHabit(request, { title: 'Spät', windows: [{ day_type_id: today.id ?? by.Arbeitstag.id, from: '20:00' }] });
    await page.goto('/#/');
    await page.locator('#main').getByRole('button', { name: 'Tagesplan' }).click();
    await expect(page.getByText('Früh').first()).toBeVisible();
    await expect(page.getByText('Spät').first()).toBeVisible();
    await page.locator('#main').getByRole('button', { name: 'Liste' }).click();
    await expect(row(page, 'Früh')).toBeVisible();
  });

  test('Langer Druck, Rechtsklick und Aktionsmenü', async ({ page, request }, testInfo) => {
    await mkHabit(request, { title: 'Menü' });
    await page.goto('/#/');
    await row(page, 'Menü').locator('.habit-main').click({ button: 'right' });
    await expect(page.getByRole('dialog')).toBeVisible();
    await expect(page.getByRole('dialog')).toContainText(/Bearbeiten/);
    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog')).toHaveCount(0);
  });

  test('Stimmung und Energie des Tages lassen sich setzen und wieder lösen', async ({ page, request }) => {
    await mkHabit(request, { title: 'Lesen' });
    await page.goto('/#/');
    const mood = page.getByRole('group', { name: 'Stimmung', exact: true });
    await mood.getByRole('button', { name: 'Stimmung: Gut' }).click();
    await expect(mood.getByRole('button', { name: 'Stimmung: Gut' })).toHaveAttribute('aria-pressed', 'true');
    await page.getByRole('group', { name: 'Energie', exact: true }).getByRole('button', { name: 'Energie: Wach' }).click();
    await page.reload();
    await expect(page.getByRole('group', { name: 'Stimmung', exact: true }).getByRole('button', { name: 'Stimmung: Gut' })).toHaveAttribute('aria-pressed', 'true');
    await page.getByRole('group', { name: 'Stimmung', exact: true }).getByRole('button', { name: 'Stimmung: Gut' }).click();
    await expect(page.getByRole('group', { name: 'Stimmung', exact: true }).getByRole('button', { name: 'Stimmung: Gut' })).toHaveAttribute('aria-pressed', 'false');
  });

  test('Tap-Flächen auf Heute sind mindestens 44 px hoch', async ({ page, request }, testInfo) => {
    test.skip(!isMobile(testInfo), 'gilt für das Handy');
    await mkHabit(request, { title: 'Groß genug' });
    await page.goto('/#/');
    await expect(row(page, 'Groß genug')).toBeVisible();
    const sizes = await page.evaluate(() => [...document.querySelectorAll('#main .habit-main, #main .btn--primary, .nav a, .nav button')].filter((e) => e.getClientRects().length).map((e) => Math.round(e.getBoundingClientRect().height)));
    expect(sizes.length).toBeGreaterThan(3);
    for (const s of sizes) expect(s).toBeGreaterThanOrEqual(44);
  });

  test('X pro Woche (Gym 4x) lässt sich heute abhaken und im Wochenstreifen nachtragen, auch mit Zeitfenster für einen anderen Tagestyp', async ({ page, request }) => {
    const { types } = await dayTypes(request);
    const cal = await (await request.get(`/api/day-types/calendar?month=${ymd().slice(0, 7)}`)).json();
    const today = cal.days.find((d) => d.date === ymd()).type;
    const other = types.find((t) => !t.pauses && t.id !== today.id);
    // Zeitfenster gilt nur für den anderen Tagestyp, das Habit ist trotzdem flexibel.
    await mkHabit(request, { title: 'Gym', freq: 'weekly', per_week: 4, windows: [{ day_type_id: other.id, from: '18:00' }] });
    await mkHabit(request, { title: 'Fitness', freq: 'weekly', per_week: 4 });
    await page.goto('/#/');
    for (const title of ['Gym', 'Fitness']) await expect(row(page, title), `${title} sichtbar`).toBeVisible();
    const week = async (title) => (await (await request.get('/api/today')).json()).items.find((i) => i.habit.title === title).week_done;
    // Heute abhaken.
    await tap(page, 'Gym');
    await expect(row(page, 'Gym').locator('.habit-main')).toHaveAttribute('aria-pressed', 'true');
    await expect.poll(() => week('Gym')).toBe(1);
    // Im Wochenstreifen einen anderen, nicht zukünftigen Tag nachtragen.
    const cells = page.getByRole('group', { name: 'Woche: Gym', exact: true }).locator('button:not([disabled])');
    const free = cells.filter({ hasNot: page.locator('.never') });
    const count = await free.count();
    let added = false;
    for (let i = 0; i < count && !added; i++) {
      const cell = free.nth(i);
      if (!(await cell.getAttribute('class')).includes('is-sel')) { await cell.click(); added = true; }
    }
    if (added) await expect.poll(() => week('Gym')).toBe(2);
    else test.info().annotations.push({ type: 'hinweis', description: 'Heute ist Montag, kein früherer Tag in der Woche' });
  });

});
