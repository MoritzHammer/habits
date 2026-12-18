// Startet das echte Binary mit frischer Datenbank, ohne Anmeldung (nur für Tests), und räumt beim Beenden auf.
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const bin = process.env.HABITS_BIN || resolve(here, '../../target/debug/habits');
if (!existsSync(bin)) {
  console.error(`Binary fehlt: ${bin}. Erst "cargo build" ausführen oder HABITS_BIN setzen.`);
  process.exit(1);
}
const port = process.env.PORT || '4173';
const data = mkdtempSync(join(tmpdir(), 'habits-e2e-'));
const child = spawn(bin, [], {
  stdio: 'inherit',
  env: { ...process.env, DATA_DIR: data, AUTH_MODE: 'none', OUTBOUND_ALLOW: '127.0.0.1,localhost', BIND_ADDR: `127.0.0.1:${port}`, NO_PROXY: '127.0.0.1,localhost', no_proxy: '127.0.0.1,localhost', RUST_LOG: 'warn', TZ: 'Europe/Berlin' },
});
const stop = () => { child.kill('SIGTERM'); try { rmSync(data, { recursive: true, force: true }); } catch { /* egal */ } };
for (const sig of ['SIGINT', 'SIGTERM']) process.on(sig, () => { stop(); process.exit(0); });
process.on('exit', stop);
child.on('exit', (code) => process.exit(code ?? 0));
