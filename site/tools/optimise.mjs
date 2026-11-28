// Lossless recompression of the screenshots in site/img/ with zopflipng (https://github.com/google/zopfli).
//   node site/tools/optimise.mjs
// Skips quietly if zopflipng is not installed. Prints each file's size so you can check the ~300 KB budget.

import { execFileSync } from 'node:child_process';
import { readdirSync, renameSync, statSync, unlinkSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const dir = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'img');
let haveTool = true;
try { execFileSync('zopflipng', ['--help'], { stdio: 'ignore' }); } catch { haveTool = false; }
if (!haveTool) console.log('zopflipng not found: leaving the PNGs as captured.');

for (const f of readdirSync(dir).filter((n) => n.endsWith('.png')).sort()) {
  const file = path.join(dir, f);
  if (haveTool) {
    const tmp = file + '.tmp';
    try {
      execFileSync('zopflipng', ['-y', '--iterations=5', file, tmp], { stdio: 'ignore' });
      if (statSync(tmp).size < statSync(file).size) renameSync(tmp, file); else unlinkSync(tmp);
    } catch { /* keep the original */ }
  }
  console.log(f.padEnd(18), Math.round(statSync(file).size / 1024) + ' KB');
}
