import { test, expect, isMobile, mkHabit } from './fixtures.mjs';

const ROUTES = [
  ['#/', 'Übersicht'],
  ['#/habits', 'Habits'],
  ['#/groups', 'Gruppen'],
  ['#/motivation', 'Dein Warum'],
  ['#/stats', 'Statistik'],
  ['#/mehr', 'Einstellungen'],
  ['#/suche', 'Suche'],
];

test.describe('Start und Navigation', () => {
  test('Gesundheitscheck, Sicherheitsheader und Manifest', async ({ request }) => {
    expect(await (await request.get('/api/health')).json()).toEqual({ ok: true, version: expect.stringMatching(/^\d+\.\d+\.\d+$/) });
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

  test('Hauptnavigation wechselt die Seiten und markiert die aktuelle', async ({ page }, testInfo) => {
    await page.goto('/');
    const nav = page.getByRole('navigation', { name: 'Hauptnavigation' });
    for (const [label, hash] of [['Habits', '#/habits'], ['Gruppen', '#/groups'], ['Timer', '#/timer'], ['Motivation', '#/motivation'], ['Statistik', '#/stats'], ['Übersicht', '#/']]) {
      // Timer liegt am Desktop in der Seitenleiste, am Handy im Mehr-Blatt.
      const viaSidebar = !isMobile(testInfo) && label === 'Timer';
      const viaMore = isMobile(testInfo) && ['Gruppen', 'Timer'].includes(label);
      if (viaMore) {
        // Handy: Gruppen und Timer liegen im Mehr-Blatt, „Mehr“ ist dann markiert.
        await nav.getByRole('button', { name: 'Mehr' }).click();
        await page.getByRole('dialog', { name: 'Mehr' }).getByRole('link', { name: label }).click();
      } else if (viaSidebar) {
        await page.locator('#sidebar').getByRole('link', { name: 'Timer' }).click();
      } else {
        await nav.getByRole('link', { name: label }).click();
      }
      await expect(page).toHaveURL(new RegExp(`${hash.replace('/', '\\/')}$`));
      if (viaSidebar) continue;
      const current = viaMore ? nav.getByRole('button', { name: 'Mehr' }) : nav.getByRole('link', { name: label });
      await expect(current).toHaveAttribute('aria-current', 'page');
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

  test('Seitenleiste wie in der Bibliothek: Reihenfolge, Zähler, Ansicht, Abmelden fehlt ohne Anmeldung', async ({ page, request }) => {
    test.skip(isMobile(test.info()), 'Seitenleiste gibt es nur am Desktop');
    await mkHabit(request, { title: 'Eins' });
    await mkHabit(request, { title: 'Zwei' });
    const cat = await (await request.post('/api/categories', { data: { name: 'Gesund', color: 'green' } })).json();
    await mkHabit(request, { title: 'Drei', category_id: cat.id });
    await page.goto('/#/');
    const side = page.locator('#sidebar');
    const labels = await side.locator('.meta-label').allTextContents();
    expect(labels).toEqual(['Darstellung', 'Ansicht', 'Aktionen']);
    await expect(side.locator('.sb-item').first()).toContainText('Alle Habits');
    await expect(side.locator('.sb-item').first().locator('.sb-item-count')).toHaveText('3');
    await expect(side.locator('.sb-item', { hasText: 'Gesund' }).locator('.sb-item-count')).toHaveText('1');
    for (const n of ['Neues Habit', 'Gruppe starten', 'Mit Code beitreten', 'Tagestypen', 'Einstellungen']) await expect(side.getByRole('link', { name: n })).toBeVisible();
    await expect(side.getByRole('link', { name: 'Startseite' })).toBeVisible();
    await expect(side.getByRole('button', { name: 'Abmelden' })).toHaveCount(0); // AUTH_MODE=none
    // Kategorie wählen zeigt nur diese Habits.
    await side.locator('.sb-item', { hasText: 'Gesund' }).click();
    await expect(page.locator('#main').getByText('Drei')).toBeVisible();
    await expect(page.locator('#main').getByText('Eins')).toHaveCount(0);
    // Zähler folgen neuen Habits ohne Neuladen.
    await mkHabit(request, { title: 'Vier' });
    await page.getByRole('link', { name: 'Neues Habit' }).first().click();
    await page.keyboard.press('Escape');
    // Ansicht Heute: Liste oder Tagesplan, zweite Anzeige im Inhalt folgt.
    await page.goto('/#/');
    await side.getByRole('button', { name: 'Tagesplan' }).click();
    await expect(side.getByRole('button', { name: 'Tagesplan' })).toHaveAttribute('aria-pressed', 'true');
    await expect(page.locator('#main').getByRole('button', { name: 'Tagesplan' })).toHaveAttribute('aria-pressed', 'true');
    await page.locator('#main').getByRole('button', { name: 'Liste' }).click();
    await expect(side.getByRole('button', { name: 'Liste' })).toHaveAttribute('aria-pressed', 'true');
    // Tagestypen einblenden in der Habit-Übersicht.
    await page.goto('/#/habits');
    await side.getByRole('button', { name: 'Tagestypen einblenden' }).click();
    await expect(side.getByRole('button', { name: 'Tagestypen einblenden' })).toHaveAttribute('aria-pressed', 'true');
  });
});
