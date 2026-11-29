// Builds the frontend for one target. Usage: node scripts/build.mjs desktop|web   (`pnpm build` and `pnpm build:web`)
//
// desktop: the Tauri app. It must not carry the browser's wasm engine or a service worker, so after the build they are
//          removed if they are there (static/wasm is copied into build/ by SvelteKit whenever it exists).
// web:     the hosted app. Requires the wasm (src-tauri/web-tests/build.sh web), then finishes the output for Vercel:
//          checks the size budget, writes build/vercel.json with the Content-Security-Policy and headers. See WEB.md.
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { appCsp, budgetProblem, gzipBytes, inlineScripts } from './web-lib.mjs';
import { createHash } from 'node:crypto';

const root = fileURLToPath(new URL('..', import.meta.url));
const target = process.argv[2];
if (target !== 'desktop' && target !== 'web') {
  console.error('usage: node scripts/build.mjs desktop|web');
  process.exit(2);
}
const out = join(root, 'build');

if (target === 'web' && !existsSync(join(root, 'static/wasm/manifest.json'))) {
  console.error('The web build needs the wasm engine first: src-tauri/web-tests/build.sh web');
  process.exit(1);
}

const run = spawnSync('pnpm', ['exec', 'vite', 'build'], {
  cwd: root,
  stdio: 'inherit',
  shell: process.platform === 'win32',
  env: { ...process.env, WF_TARGET: target },
});
if (run.status !== 0) process.exit(run.status ?? 1);

if (target === 'desktop') {
  for (const name of ['wasm', 'service-worker.js']) {
    if (existsSync(join(out, name))) {
      rmSync(join(out, name), { recursive: true, force: true });
      console.log(`desktop build: removed build/${name} (it belongs to the web build only)`);
    }
  }
} else {
  const manifest = JSON.parse(readFileSync(join(out, 'wasm/manifest.json'), 'utf8'));
  const problem = budgetProblem(gzipBytes(readFileSync(join(out, 'wasm', manifest.wasm))));
  if (problem) {
    console.error(problem);
    process.exit(1);
  }
  if (!existsSync(join(out, 'service-worker.js'))) {
    console.error('build/service-worker.js is missing: the web build must include the service worker.');
    process.exit(1);
  }
  rmSync(join(out, 'wasm/manifest.json')); // only the build reads it
  const html = readFileSync(join(out, 'index.html'), 'utf8');
  const hashes = inlineScripts(html).map((s) => createHash('sha256').update(s).digest('base64'));
  const template = readFileSync(join(root, 'web/vercel.json'), 'utf8');
  writeFileSync(join(out, 'vercel.json'), template.replace('__CSP__', appCsp(hashes)));
  console.log(`web build: wrote build/vercel.json (CSP allows ${hashes.length} inline script(s) by hash)`);
}
