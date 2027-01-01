// Öffentliche Übersicht (/start, für Besucher auch unter /) und Gruppenverwaltung.
import { test, expect, mkHabit } from './fixtures.mjs';

const list = async (request) => (await (await request.get('/api/public/users')).json()).users;

test.describe('Öffentliche Übersicht', () => {
  test('Ohne Freigabe ist sie leer, mit Mark, Hinweis und Link in die App', async ({ page, request }) => {
    expect(await list(request)).toEqual([]);
    await page.goto('/start');
    await expect(page.getByRole('heading', { name: 'Habits', level: 1 })).toBeVisible();
    await expect(page.locator('svg.pub-mark')).toBeVisible();
    // Das Mark besteht aus neun Kacheln (3 x 3).
    expect(await page.locator('svg.pub-mark > *').count()).toBe(9);
    await expect(page.getByText('Noch hat niemand sein Profil in der Übersicht freigegeben.')).toBeVisible();
    await expect(page.getByRole('link', { name: 'Zur App' })).toHaveAttribute('href', '/app');
  });

  test('Nur wer das Auflisten erlaubt, steht in der Übersicht; Auswahl zeigt die freigegebenen Habits', async ({ page, request }) => {
    const pub = await mkHabit(request, { title: 'Laufen', icon: '🏃' });
    await mkHabit(request, { title: 'Geheim' });
    await request.put(`/api/habits/${pub.id}/public`, { data: { public: true, fields: { streak: true } } });
    // Profil öffentlich, aber nicht gelistet: die Übersicht bleibt leer, der direkte Link geht.
    await request.put('/api/public-settings', { data: { enabled: true, bio: 'Läuft gern' } });
    expect(await list(request)).toEqual([]);
    expect((await request.get('/api/public/u/local')).status()).toBe(200);
    await request.put('/api/public-settings', { data: { enabled: true, show: { list: true } } });
    expect((await list(request)).map((u) => [u.username, u.habits])).toEqual([['local', 1]]);

    await page.goto('/start');
    const card = page.locator('.pub-user').first();
    await expect(card).toContainText('local');
    await expect(card).toContainText('1 Habit');
    await page.getByLabel('Person suchen').fill('zzz');
    await expect(page.getByText('Niemand gefunden.')).toBeVisible();
    await page.getByLabel('Person suchen').fill('loc');
    await card.click();
    await expect(page).toHaveURL(/\/u\/local$/);
    await expect(page.getByText('Laufen')).toBeVisible();
    await expect(page.getByText('Geheim')).toHaveCount(0);
    // Zurück zur Übersicht ohne Neuladen und mit dem Browser-Zurück.
    await page.getByRole('link', { name: 'Alle Personen' }).click();
    await expect(page).toHaveURL(/\/start$/);
    await expect(page.locator('.pub-user')).toHaveCount(1);
    await page.goBack();
    await expect(page).toHaveURL(/\/u\/local$/);
    await expect(page.getByText('Laufen')).toBeVisible();
  });

  test('Der Schalter "In der Übersicht auflisten" steht in den Einstellungen', async ({ page, request }) => {
    await request.put('/api/public-settings', { data: { enabled: true } });
    await page.goto('/#/mehr?s=privat');
    const sw = page.getByRole('switch', { name: /In der Übersicht auflisten/ });
    await expect(sw).toBeVisible();
    await sw.check();
    await expect.poll(async () => (await list(request)).length).toBe(1);
  });

  test('Unbekannte Personen: freundliche Meldung statt Fehlerseite', async ({ page }, testInfo) => {
    testInfo.annotations.push({ type: 'expect-http-errors' });
    await page.goto('/u/gibtesnicht');
    await expect(page.getByText(/gibt es nicht/)).toBeVisible();
    await expect(page.getByRole('link', { name: 'Zur Übersicht' })).toBeVisible();
  });
});

test.describe('Gruppenverwaltung', () => {
  test('Ersteller sieht Verwalten, Übersicht und kann den Code erneuern', async ({ page, request }) => {
    const h = await mkHabit(request, { title: 'Laufen' });
    const code = (await (await request.post(`/api/habits/${h.id}/share`)).json()).code;
    await page.goto('/#/groups');
    await page.getByRole('button', { name: 'Verwalten' }).click();
    const dlg = page.getByRole('dialog');
    await expect(dlg.getByText('Mitglieder', { exact: true })).toBeVisible();
    await expect(dlg.getByText('1/10')).toBeVisible();
    await expect(dlg.getByText('(du), Ersteller')).toBeVisible();
    await expect(dlg.locator('code')).toHaveText(code);
    await dlg.getByRole('button', { name: 'Code erneuern' }).click();
    await page.getByRole('dialog').last().getByRole('button', { name: 'Neuer Code' }).click();
    await expect(dlg.locator('code')).not.toHaveText(code);
    const m = await (await request.get(`/api/habits/${h.id}/manage`)).json();
    expect(m.is_owner).toBe(true);
    expect(m.code).not.toBe(code);
  });
});

test('Die öffentliche Seite folgt dem Gerät, nicht der Wahl in der App', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('habits.theme', 'night'));
  const night = () => page.evaluate(() => document.documentElement.classList.contains('is-night'));
  await page.emulateMedia({ colorScheme: 'light' });
  await page.goto('/start');
  expect(await night()).toBe(false);
  await page.emulateMedia({ colorScheme: 'dark' });
  await expect.poll(night).toBe(true);
});
