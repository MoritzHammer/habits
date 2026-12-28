import { test, expect, mkHabit } from './fixtures.mjs';

// 1x1 PNG
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64');

test.describe('Beweisfotos und Freundesgruppe', () => {
  test('Beweis-Habit lässt sich nur mit Foto abhaken, Foto landet im Feed', async ({ page, request }) => {
    const gym = await mkHabit(request, { title: 'Gym' });
    expect((await request.put(`/api/habits/${gym.id}/proof-mode`, { data: { mode: 'photo' } })).status()).toBe(204);
    const crew = await (await request.post('/api/crews', { data: { name: 'Gym-Gang', penalty: 'Döner', keep_days: 7 } })).json();
    await page.goto('/');
    await expect(page.getByText(/Foto nötig/)).toBeVisible();
    await page.locator('.habit-main', { hasText: 'Gym' }).click();
    await expect(page.getByRole('dialog', { name: 'Beweisfoto' })).toBeVisible();
    const send = page.getByRole('button', { name: 'Senden und abhaken' });
    await expect(send).toBeDisabled();
    await page.locator('input[type=file]').setInputFiles({ name: 'gym.png', mimeType: 'image/png', buffer: PNG });
    await expect(page.locator('.proof-preview')).toBeVisible();
    await send.click();
    await expect(page.getByRole('dialog', { name: 'Beweisfoto' })).toHaveCount(0);
    await expect(page.locator('.habit-main', { hasText: 'Gym' })).toHaveAttribute('aria-pressed', 'true');

    await page.goto(`/#/crew?c=${crew.id}`);
    await expect(page.locator('#main h1')).toHaveText('Freundesgruppe');
    await expect(page.locator('.proof-card')).toHaveCount(1);
    await expect(page.locator('.proof-card img')).toBeVisible();
    await page.getByRole('button', { name: 'Wertung' }).click();
    await expect(page.getByText('1. ')).toBeVisible();
  });
});
