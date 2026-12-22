import { test, expect, mkHabit, ymd } from './fixtures.mjs';
import { csvToImport } from '../../web/js/importers.js';

test.describe('Timer, Zusammenhänge, Import', () => {
  test('Timer: starten, stoppen, Minuten werden zum Wert addiert; Lauf bleibt nach Neuladen', async ({ page, request }) => {
    const lesen = await mkHabit(request, { title: 'Lesen', kind: 'count', target: 30, unit: 'Min' });
    await mkHabit(request, { title: 'Seiten', kind: 'count', target: 20, unit: 'Seiten' });
    await page.goto('/#/timer');
    await expect(page.locator('#main h1')).toHaveText('Timer');
    await expect(page.getByRole('button', { name: 'Timer für Seiten starten' })).toHaveCount(0);
    await page.getByRole('button', { name: 'Timer für Lesen starten' }).click();
    await expect(page.getByRole('timer')).toBeVisible();
    await page.reload();
    await expect(page.getByRole('timer')).toBeVisible();
    // Zeit vordatieren: seit 12 Minuten laufend.
    await page.evaluate(() => { const t = JSON.parse(localStorage.getItem('habits.timer')); t.started -= 12 * 60000; localStorage.setItem('habits.timer', JSON.stringify(t)); });
    await page.reload();
    await page.getByRole('button', { name: 'Stoppen und eintragen' }).click();
    await expect(page.getByText(/12 Min bei Lesen eingetragen/)).toBeVisible();
    const view = await (await request.get(`/api/today?date=${ymd()}`)).json();
    const it = view.items.find((i) => i.habit.id === lesen.id);
    expect(it.value).toBeGreaterThanOrEqual(12);
    expect(it.value).toBeLessThan(13);
    await expect(page.getByRole('timer')).toHaveCount(0);
  });

  test('Timer ohne passende Habits zeigt einen Hinweis', async ({ page }) => {
    await page.goto('/#/timer');
    await expect(page.getByText(/braucht ein Habit mit Zahl in Minuten/)).toBeVisible();
  });

  test('Zusammenhänge erscheinen in der Übersicht, wenn Stimmung mit und ohne Habit vorliegt', async ({ page, request }) => {
    const gym = await mkHabit(request, { title: 'Gym' });
    for (let i = 1; i <= 6; i++) {
      const date = ymd(-i);
      const withGym = i <= 3;
      if (withGym) await request.put(`/api/habits/${gym.id}/check`, { data: { date, done: true } });
      await request.put('/api/mood', { data: { date, mood: withGym ? 5 : 2 } });
    }
    await page.goto('/#/');
    const card = page.locator('.today-insights');
    await expect(card.getByRole('heading', { name: 'Zusammenhänge' })).toBeVisible();
    await expect(card).toContainText('Gym');
    await expect(card).toContainText('Stimmung Ø 5 mit, 2 ohne (+3)');
  });

  test('Loop-CSV wird für den Import umgewandelt, Import legt Habits und Einträge an', async ({ request }) => {
    const csv = 'Date,Lesen,Laufen\n2024-03-03,2,0\n2024-03-02,0,3\n2024-03-01,2,2\n';
    const data = csvToImport(csv);
    expect(data.habits.map((h) => h.title)).toEqual(['Lesen', 'Laufen']);
    expect(data.habits[0].checks).toHaveLength(2);
    expect(data.habits[1].checks.map((c) => c.status).sort()).toEqual(['done', 'skip']);
    const r = await (await request.post('/api/import', { data })).json();
    expect(r.created).toBe(2);
    expect(r.checks).toBe(4);
    expect(csvToImport('foo,bar\n1,2')).toBeNull();
  });

  test('Importieren per Dateiwahl: Loop-CSV in den Einstellungen', async ({ page, request }) => {
    await page.goto('/#/mehr?s=daten&sec=Daten sichern');
    await page.locator('input[type=file]').first().setInputFiles({ name: 'Checkmarks.csv', mimeType: 'text/csv', buffer: Buffer.from('Date,Meditieren\n2024-05-01,2\n2024-05-02,2\n') });
    // Erst die Vorschau, nichts ist geschrieben.
    await expect(page.getByRole('dialog', { name: 'Import prüfen' })).toBeVisible();
    await expect(page.getByText(/1 neue Habit, 0 schon vorhanden/)).toBeVisible();
    expect((await (await request.get('/api/habits')).json()).map((h) => h.title)).not.toContain('Meditieren');
    await page.getByRole('button', { name: 'Importieren', exact: true }).click();
    await expect(page.getByText(/1 neu, 0 vorhanden, 2 Einträge/)).toBeVisible();
    expect((await (await request.get('/api/habits')).json()).map((h) => h.title)).toContain('Meditieren');
  });

  test('Überschriften in den Einstellungen laufen nicht über zwei Zeilen', async ({ page }) => {
    for (const s of ['konto', 'darstellung', 'benachrichtigungen', 'privat', 'kalender', 'hilfe', 'daten']) {
      await page.goto(`/#/mehr?s=${s}`);
      await expect(page.locator('.settings-page section').first()).toBeVisible();
      const wrapped = await page.evaluate(() => [...document.querySelectorAll('.settings-page h2, .settings-row .panel-title, #main h1')]
        .filter((el) => el.offsetParent && el.getBoundingClientRect().height > parseFloat(getComputedStyle(el).lineHeight || '0') * 1.5)
        .map((el) => el.textContent));
      expect(wrapped, `mehrzeilige Überschriften auf ${s}`).toEqual([]);
      const cut = await page.evaluate(() => [...document.querySelectorAll('.settings-page h2, #main h1')].filter((el) => el.scrollWidth > el.clientWidth + 1).map((el) => el.textContent));
      expect(cut, `abgeschnittene Überschriften auf ${s}`).toEqual([]);
    }
    await page.goto('/#/mehr');
    const rows = await page.evaluate(() => [...document.querySelectorAll('.settings-row .panel-title')]
      .filter((el) => el.getBoundingClientRect().height > parseFloat(getComputedStyle(el).lineHeight || '0') * 1.5).map((el) => el.textContent));
    expect(rows).toEqual([]);
  });
});

test.describe('Apple Health', () => {
  test('Zuordnung Trainingsart zu Habit anlegen und entfernen; Upload mit Schlüssel setzt den Tag', async ({ page, request }) => {
    const gym = await mkHabit(request, { title: 'Gym' });
    await page.goto('/#/mehr?s=daten&sec=Apple Health');
    await expect(page.getByRole('heading', { name: 'Apple Health' })).toBeVisible();
    await page.getByLabel('Trainingsart', { exact: true }).fill('Traditional Strength Training');
    await page.getByLabel('Habit', { exact: true }).selectOption({ label: 'Gym' });
    await page.getByRole('button', { name: 'Zuordnen' }).click();
    await expect(page.getByText('zählt für Gym')).toBeVisible();
    const key = (await (await request.post('/api/tokens', { data: { name: 'Health' } })).json()).token;
    const day = ymd(-2);
    const up = await request.post('/api/hook/import', { headers: { Authorization: `Bearer ${key}` }, data: { items: [{ type: 'traditional strength training', date: day, duration: '55 min' }] } });
    expect((await up.json()).written).toBe(1);
    const view = await (await request.get(`/api/today?date=${day}`)).json();
    expect(view.items.find((i) => i.habit.id === gym.id).done).toBe(true);
    await page.getByRole('button', { name: /Zuordnung Traditional Strength Training entfernen/i }).click();
    await expect(page.getByText('Noch keine Zuordnung.')).toBeVisible();
  });
});
