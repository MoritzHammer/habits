import { test, expect, mkHabit, isMobile } from './fixtures.mjs';

test.describe('Suche', () => {
  test('Taste / öffnet die Suche, Treffer führen zum Einstellungs-Abschnitt', async ({ page }, testInfo) => {
    await page.goto('/#/');
    await expect(page.locator('#sidebar, .nav').first()).toBeVisible();
    await expect(page.locator('#gs-input, .search-link').first()).toBeAttached();
    await page.keyboard.press('/');
    if (isMobile(testInfo)) {
      await expect(page).toHaveURL(/#\/suche$/);
    }
    const input = page.locator(isMobile(testInfo) ? '#gs-page' : '#gs-input');
    await expect(input).toBeFocused();
    await input.fill('tagestypen');
    const hit = page.getByRole('option', { name: /Tagestypen und Kalender/ });
    await expect(hit).toBeVisible();
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(/#\/mehr\?s=benachrichtigungen&sec=Tagestypen/);
    await expect(page.locator('section.is-found h2')).toHaveText('Tagestypen');
  });

  test('Strg+K öffnet die Suche', async ({ page }, testInfo) => {
    test.skip(isMobile(testInfo), 'Tastatur-Kürzel gelten am Desktop');
    await page.goto('/#/habits?neu=1');
    await page.locator('#f-title').focus();
    await page.keyboard.press('Escape');
    await page.goto('/#/');
    await expect(page.locator('#gs-input')).toBeVisible();
    await page.keyboard.press('Control+k');
    await expect(page.locator('#gs-input')).toBeFocused();
  });

  test('Findet Habits, Ziele, Kategorien und Seiten, Pfeiltasten wählen, Escape schließt', async ({ page, request }, testInfo) => {
    await mkHabit(request, { title: 'Querflöte üben' });
    await request.post('/api/goals', { data: { title: 'Orchester beitreten', color: 'blue' } });
    await request.post('/api/categories', { data: { name: 'Musik', color: 'red' } });
    await page.goto(isMobile(testInfo) ? '/#/suche' : '/#/');
    const input = page.locator(isMobile(testInfo) ? '#gs-page' : '#gs-input');
    await input.fill('querfl');
    await expect(page.getByRole('option', { name: /Querflöte üben/ })).toBeVisible();
    await input.fill('orch');
    await expect(page.getByRole('option', { name: /Orchester beitreten/ })).toBeVisible();
    await input.fill('musik');
    await expect(page.getByRole('option', { name: /Musik/ })).toBeVisible();
    await input.fill('statist');
    await expect(page.getByRole('option', { name: /Statistik/ }).first()).toBeVisible();
    await page.keyboard.press('ArrowDown');
    await expect(page.locator('[role=option][aria-selected=true]')).toHaveCount(1);
    await page.keyboard.press('Escape');
    await expect(page.getByRole('option')).toHaveCount(0);
    await input.fill('xyzxyz');
    await expect(page.getByText('Keine Treffer')).toBeVisible();
  });

  test('Ein Habit-Treffer öffnet den Editor', async ({ page, request }, testInfo) => {
    await mkHabit(request, { title: 'Gitarre' });
    await page.goto(isMobile(testInfo) ? '/#/suche' : '/#/');
    const input = page.locator(isMobile(testInfo) ? '#gs-page' : '#gs-input');
    await input.fill('gitar');
    await page.getByRole('option', { name: /Gitarre/ }).click();
    await expect(page.locator('#f-title')).toHaveValue('Gitarre');
  });

  test('Suchsymbol in der Kopfzeile führt zur Suchseite', async ({ page }) => {
    await page.goto('/#/');
    await page.getByRole('link', { name: 'Suche', exact: true }).click();
    await expect(page).toHaveURL(/#\/suche$/);
  });
});

test.describe('Tastenkürzel', () => {
  test.beforeEach(({}, testInfo) => { test.skip(isMobile(testInfo), 'Tastatur-Kürzel gelten am Desktop'); });

  test('g plus Buchstabe springt zu den Seiten', async ({ page }) => {
    await page.goto('/#/');
    await expect(page.locator('#gs-input')).toBeVisible();
    for (const [keys, hash] of [['gh', '#/habits'], ['gg', '#/groups'], ['gs', '#/stats'], ['ge', '#/mehr'], ['gt', '#/']]) {
      await page.keyboard.press(keys[0]);
      await page.keyboard.press(keys[1]);
      await expect(page).toHaveURL(new RegExp(`${hash.replace('/', '\\/')}$`));
    }
  });

  test('n legt ein neues Habit an, d wechselt Tag und Nacht, m blendet die Seitenleiste aus', async ({ page }) => {
    await page.goto('/#/');
    await expect(page.locator('#gs-input')).toBeVisible();
    await page.keyboard.press('n');
    await expect(page.locator('#f-title')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.locator('#f-title')).toHaveCount(0);
    const before = await page.evaluate(() => document.documentElement.dataset.theme);
    await page.keyboard.press('d');
    await expect.poll(() => page.evaluate(() => document.documentElement.dataset.theme)).not.toBe(before);
    await page.keyboard.press('d');
    await expect.poll(() => page.evaluate(() => document.documentElement.dataset.theme)).toBe(before);
    await expect(page.locator('#sidebar')).toBeVisible();
    await page.keyboard.press('m');
    await expect(page.locator('#sidebar')).toBeHidden();
    await page.keyboard.press('m');
    await expect(page.locator('#sidebar')).toBeVisible();
  });

  test('Pfeile wechseln den Tag, ? zeigt die Übersicht', async ({ page, request }) => {
    await mkHabit(request, { title: 'Lesen' });
    await page.goto('/#/');
    await expect(page.locator('li.habit')).toHaveCount(1);
    await page.keyboard.press('ArrowLeft');
    await expect(page).toHaveURL(/d=\d{4}-\d{2}-\d{2}/);
    await expect(page.getByRole('button', { name: 'Heute', exact: true })).toBeVisible();
    await page.keyboard.press('ArrowRight');
    await expect(page).toHaveURL(/#\/$/);
    await page.keyboard.press('?');
    const dlg = page.getByRole('dialog', { name: 'Tastenkürzel' });
    await expect(dlg).toBeVisible();
    await expect(dlg.locator('.shortcut-row')).toHaveCount(14);
    await page.keyboard.press('Escape');
    await expect(dlg).toHaveCount(0);
  });

  test('In Eingabefeldern und bei offenem Fenster wirken die Kürzel nicht', async ({ page }) => {
    await page.goto('/#/habits?neu=1');
    await page.locator('#f-title').fill('ghg');
    await expect(page.locator('#f-title')).toHaveValue('ghg');
    await expect(page).toHaveURL(/#\/habits/);
    await page.keyboard.press('Escape');
    await page.goto('/#/mehr?s=hilfe&sec=Tastenkürzel');
    await expect(page.locator('section.is-found')).toContainText('Tastenkürzel');
  });
});
