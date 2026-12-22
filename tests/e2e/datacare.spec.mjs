import { test, expect } from './fixtures.mjs';

test.describe('Datenpflege', () => {
  test('Überblick zählt, Einträge lassen sich filtern und löschen', async ({ page, request }) => {
    await request.post('/api/import', { data: { format: 'habits', habits: [{ title: 'Lesen', checks: [{ day: '2025-03-01' }, { day: '2025-03-02', note: 'Kapitel 3' }] }] } });
    await page.goto('/#/daten');
    await expect(page.getByRole('heading', { name: 'Datenpflege' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Deine Daten' })).toBeVisible();
    await page.getByRole('group').getByRole('button', { name: 'Einträge' }).click();
    await expect(page.getByText('2 Einträge.')).toBeVisible();
    await page.getByRole('searchbox').fill('Kapitel');
    await expect(page.getByText('1 Eintrag.')).toBeVisible();
    await page.getByRole('checkbox', { name: /Lesen .* wählen/ }).check();
    await page.getByRole('button', { name: 'Löschen' }).click();
    await page.getByRole('dialog').getByRole('button', { name: 'Löschen' }).click();
    await expect(page.getByText('Keine Einträge gefunden.')).toBeVisible();
    const left = await (await request.get('/api/data/entries')).json();
    expect(left.total).toBe(1);
  });

  test('Dubletten werden gefunden und zusammengeführt', async ({ page, request }) => {
    await request.post('/api/import', { data: { format: 'habits', habits: [{ title: 'Sport', checks: [{ day: '2025-03-01' }] }, { title: 'sport!', checks: [{ day: '2025-03-02' }] }] } });
    await page.goto('/#/daten?t=dubletten');
    await expect(page.getByText(/Sport: 1 Eintrag/)).toBeVisible();
    await page.getByRole('button', { name: /In „Sport“ zusammenführen/ }).first().click();
    await page.getByRole('dialog').getByRole('button', { name: 'Zusammenführen' }).click();
    await expect(page.getByText('Keine gleichnamigen Habits gefunden.')).toBeVisible();
    expect((await (await request.get('/api/habits')).json()).length).toBe(1);
  });

  test('Aufräumen und Status laden ohne Fehler', async ({ page }) => {
    await page.goto('/#/daten?t=aufraeumen');
    await expect(page.getByText('Alles aufgeräumt')).toBeVisible();
    await page.goto('/#/daten?t=status');
    await expect(page.getByText('Radicale (Erinnerungen im Kalender)')).toBeVisible();
  });
});
