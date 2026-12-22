import { test, expect, mkHabit, ymd, openSection } from './fixtures.mjs';

test.describe('Motivation', () => {
  test('Grund, Identität und Belohnung im Editor, Anzeige im Reiter', async ({ page, request }) => {
    await mkHabit(request, { title: 'Schreiben' });
    await page.goto('/#/habits');
    await page.getByText('Schreiben').first().click();
    await openSection(page, 'Motivation & Teilen');
    await page.locator('#f-why').fill('Klar im Kopf');
    await page.locator('#f-identity').fill('Ich bin jemand, der schreibt');
    await page.locator('#f-reward').fill('Neues Buch');
    await page.getByRole('button', { name: 'Speichern' }).click();
    await expect(page.getByText('Gespeichert')).toBeVisible();
    await page.goto('/#/motivation');
    await expect(page.locator('.mot-habit', { hasText: 'Schreiben' })).toContainText('Klar im Kopf');
    await expect(page.locator('.mot-habit', { hasText: 'Schreiben' })).toContainText('Ich bin jemand, der schreibt: 0 Stimmen');
  });

  test('Schlechter Tag: Eintrag mit Stimmung, bleibt in der Liste und setzt die Tagesstimmung', async ({ page }) => {
    await page.goto('/#/motivation');
    await page.locator('#mot-text').fill('Heute war alles zäh.');
    await page.getByRole('group', { name: 'Stimmung' }).getByRole('button', { name: 'Stimmung: Schlecht' }).click();
    await page.getByRole('button', { name: 'Aufschreiben' }).click();
    await expect(page.locator('.mot-note')).toContainText('Heute war alles zäh.');
    await expect(page.locator('.mot-note')).toContainText('Schlecht');
    await page.getByRole('button', { name: 'Eintrag löschen' }).click();
    await page.getByRole('button', { name: 'Löschen', exact: true }).click();
    await expect(page.locator('.mot-note')).toHaveCount(0);
  });

  test('Gestern verpasst: Hinweis und Markierung auf der Übersicht', async ({ page, request }) => {
    const h = await mkHabit(request, { title: 'Lesen' });
    await request.put(`/api/habits/${h.id}/check`, { data: { date: ymd(-2), done: true } });
    await request.put(`/api/habits/${h.id}/motivation`, { data: { why: 'Ruhe am Abend' } });
    await page.goto('/#/');
    await expect(page.locator('.mot-hint.is-missed')).toContainText('Lesen');
    await expect(page.locator('.mot-hint.is-missed')).toContainText('Ruhe am Abend');
    await expect(page.locator('li.habit[data-missed]')).toHaveCount(1);
  });

  test('Eigene Zitate und Stolz-Sachen anlegen und löschen', async ({ page }) => {
    await page.goto('/#/motivation');
    await page.locator('#mot-item').fill('Einfach anfangen.');
    await page.getByRole('group', { name: 'Art' }).getByRole('button', { name: 'Zitat' }).click();
    await page.getByLabel('Quelle').fill('Ich selbst');
    await page.getByRole('button', { name: 'Hinzufügen' }).click();
    await expect(page.locator('.mot-items .mot-note')).toContainText('Einfach anfangen.');
    await expect(page.locator('.mot-items .mot-note')).toContainText('Ich selbst');
    await page.locator('.mot-items').getByRole('button', { name: 'Eintrag löschen' }).click();
    await page.getByRole('button', { name: 'Löschen', exact: true }).click();
    await expect(page.locator('.mot-items .mot-note')).toHaveCount(0);
  });
});
