// Bericht über Verstöße gegen die Regeln des Bauhaus-Kits (docs/KIT-RULES.md). Bricht nie ab.
// Aufruf: node tools/kit-report.mjs [--detail]. Solange das Kit nicht eingespielt ist, fehlt kit.lock.json.
import { readFileSync } from 'node:fs';
import { relative } from 'node:path';
import { checkCss, checkLines, walk } from './check.mjs';

const app = new URL('..', import.meta.url).pathname;
const detail = process.argv.includes('--detail');
const perFile = {};
for (const dir of ['web', 'src']) {
  for (const file of walk(`${app}${dir}`)) {
    if (relative(app, file).startsWith('web/kit/')) continue;
    const ext = file.split('.').pop();
    if (!['css', 'js', 'html', 'rs'].includes(ext)) continue;
    const text = readFileSync(file, 'utf8');
    const lines = text.split('\n');
    const found = [...(ext === 'css' ? checkCss(text) : []), ...checkLines(ext, text)]
      .filter(({ line }) => !/kit-ok:\s*\S/.test(lines[line - 1] || ''));
    if (found.length) perFile[relative(app, file)] = found;
  }
}
let total = 0;
for (const [file, found] of Object.entries(perFile).sort((a, b) => b[1].length - a[1].length)) {
  total += found.length;
  console.log(`${String(found.length).padStart(5)}  ${file}`);
  if (detail) for (const { line, msg } of found) console.log(`         ${line}: ${msg}`);
}
console.log(`\n${total} Verstöße gegen das Kit (nur Bericht).`);
