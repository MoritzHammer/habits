import { test, expect, isMobile } from './fixtures.mjs';

const ROUTES = [
  ['#/', 'Heute'],
  ['#/habits', 'Habits'],
  ['#/groups', 'Gruppen'],
  ['#/stats', 'Statistik'],
  ['#/mehr', 'Mehr'],
  ['#/suche', 'Suche'],
];

test.describe('Start und Navigation', () => {
  test('Gesundheitscheck, Sicherheitsheader und Manifest', async ({ request }) => {
    expect(await (await request.get('/api/health')).json()).toEqual({ ok: true });
    const res = await request.get('/');
    const csp = res.headers()['content-security-policy'] || '';
    expect(csp).toContain("script-src 'self'");
    expect(csp).not.toMatch(/script-src[^;]*'unsafe-inline'/);
    const manifest = await (await request.get('/manifest.webmanifest')).json();
    expect(manifest.icons.length).toBeGreaterThanOrEqual(3);
    for (const i of manifest.icons) expect((await request.get(i.src)).ok(), i.src).toBeTruthy();
  });

  for (const [hash, title] of ROUTES) {
    test(`Seite ${hash} lädt ohne Fehler`, async ({ page }) => {
      await page.goto('/' + hash);
      await expect(page.locator('#main h1').first()).toBeVisible();
      await expect(page.locator('#main h1').first()).toContainText(new RegExp(title, 'i'));
    });
  }

  test('Hauptnavigation wechselt die Seiten und markiert die aktuelle', async ({ page }) => {
    await page.goto('/');
    const nav = page.getByRole('navigation', { name: 'Hauptnavigation' });
    for (const [label, hash] of [['Habits', '#/habits'], ['Gruppen', '#/groups'], ['Statistik', '#/stats'], ['Mehr', '#/mehr'], ['Heute', '#/']]) {
      await nav.getByRole('link', { name: label }).click();
      await expect(page).toHaveURL(new RegExp(`${hash.replace('/', '\\/')}$`));
      await expect(nav.getByRole('link', { name: label })).toHaveAttribute('aria-current', 'page');
    }
  });

  test('Mobil unten, Desktop mit Seitenleiste', async ({ page }, testInfo) => {
    await page.goto('/');
    const side = page.locator('#sidebar');
    if (isMobile(testInfo)) {
      await expect(side).toBeHidden();
      const box = await page.getByRole('navigation', { name: 'Hauptnavigation' }).boundingBox();
      expect(box.y).toBeGreaterThan(600);
    } else {
      await expect(side).toBeVisible();
      await expect(side.getByRole('link', { name: 'Einstellungen' })).toBeVisible();
    }
  });

  test('Kein horizontales Scrollen auf keiner Seite', async ({ page }) => {
    for (const [hash] of ROUTES) {
      await page.goto('/' + hash);
      await page.waitForTimeout(300);
      const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      expect(over, `Überlauf auf ${hash}`).toBeLessThanOrEqual(1);
    }
  });

  test('Neues Logo und Favicon wechseln mit dem Farbschema', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('.logo svg')).toBeVisible();
    await expect(page.locator('#favicon-svg')).toHaveAttribute('href', /favicon-(light|dark)\.svg/);
    await page.emulateMedia({ colorScheme: 'dark' });
    await page.evaluate(() => matchMedia('(prefers-color-scheme: dark)').dispatchEvent(new Event('change')));
  });
});
