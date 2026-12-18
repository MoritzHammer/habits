// Erzeugt die README-Screenshots mit Demo-Daten (frische Datenbank, echtes Binary).
// Aufruf: cd tests/e2e && node screenshots.mjs   (vorher cargo build)
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, request as pwRequest } from 'playwright';

const here = dirname(fileURLToPath(import.meta.url));
const bin = process.env.HABITS_BIN || resolve(here, '../../target/debug/habits');
const out = resolve(here, '../../docs/screenshots');
mkdirSync(out, { recursive: true });
const port = '4179';
const base = `http://127.0.0.1:${port}`;
const data = mkdtempSync(join(tmpdir(), 'habits-shots-'));
const child = spawn(bin, [], { stdio: 'inherit', env: { ...process.env, DATA_DIR: data, AUTH_MODE: 'none', BIND_ADDR: `127.0.0.1:${port}`, NO_PROXY: '127.0.0.1', no_proxy: '127.0.0.1', RUST_LOG: 'warn' } });
const stop = () => { child.kill('SIGTERM'); rmSync(data, { recursive: true, force: true }); };
process.on('exit', stop);

const ymd = (off = 0) => new Date(Date.now() + off * 864e5).toLocaleDateString('sv-SE', { timeZone: 'Europe/Berlin' });
for (let i = 0; i < 50; i++) { try { if ((await fetch(`${base}/api/health`)).ok) break; } catch { /* warten */ } await new Promise((r) => setTimeout(r, 200)); }

const api = await pwRequest.newContext({ baseURL: base });
const put = async (p, d) => api.put(p, { data: d });
await put('/api/me/onboarding', { onboarding_done: true, tour_done: true });
const mk = async (b) => (await (await api.post('/api/habits', { data: b })).json());
const start = ymd(-120);
const habits = [
  await mk({ title: 'Laufen', icon: '🏃', freq: 'weekly', per_week: 3, start_date: start }),
  await mk({ title: 'Lesen', icon: '📖', kind: 'count', target: 20, unit: 'Seiten', start_date: start }),
  await mk({ title: 'Meditieren', icon: '🧘', start_date: start, reminder_time: '07:30' }),
  await mk({ title: 'Wasser trinken', icon: '💧', kind: 'count', target: 8, unit: 'Gläser', start_date: start }),
  await mk({ title: 'Gitarre üben', icon: '🎸', start_date: start }),
];
let seed = 7;
const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
for (let d = 120; d >= 1; d--) {
  for (const h of habits) {
    if (rnd() < 0.72) await api.put(`/api/habits/${h.id}/check`, { data: h.kind === 'count' ? { date: ymd(-d), value: Math.round(h.target * (0.6 + rnd() * 0.7)) } : { date: ymd(-d), done: true } });
  }
}
for (const x of habits.slice(0, 3)) await api.put(`/api/habits/${x.id}/public`, { data: { public: true, fields: { streak: true, strength: true, activity: true } } });
await api.put('/api/public-settings', { data: { enabled: true, bio: 'Läuft, liest und meditiert.', show: { list: true, stats: true, heatmap: true } } });
await api.put(`/api/habits/${habits[2].id}/check`, { data: { done: true } });
await api.put(`/api/habits/${habits[1].id}/check`, { data: { value: 12 } });

const browser = await chromium.launch();
const shots = [
  ['heute', '#/'], ['habits', '#/habits'], ['statistik', '#/stats'],
  ['tagestypen', '#/mehr?s=benachrichtigungen&sec=Tagestypen'], ['einstellungen', '#/mehr'],
  ['oeffentlich', '/start'],
];
for (const [name, ctxOpts] of [['mobil', { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true }], ['desktop', { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 }]]) {
  for (const scheme of ['light', 'dark']) {
    const ctx = await browser.newContext({ ...ctxOpts, baseURL: base, locale: 'de-DE', timezoneId: 'Europe/Berlin', colorScheme: scheme, serviceWorkers: 'block' });
    const page = await ctx.newPage();
    for (const [n, hash] of shots) {
      if (scheme === 'dark' && !['heute', 'statistik'].includes(n)) continue;
      await page.goto(hash.startsWith('/') ? hash : '/' + hash);
      await page.reload();
      await page.waitForSelector('h1, .pub-user');
      await page.waitForTimeout(700);
      await page.screenshot({ path: join(out, `${n}-${name}${scheme === 'dark' ? '-dunkel' : ''}.png`) });
    }
    await ctx.close();
  }
}
await browser.close();
stop();
process.exit(0);
