// Fails when the gzipped web wasm is over the budget (scripts/web-lib.mjs). Usage: node scripts/check-wasm-size.mjs [dir]
// The directory is static/wasm (or the build/wasm copy) and must hold manifest.json.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { budgetProblem, gzipBytes, WASM_GZIP_BUDGET } from './web-lib.mjs';

const dir = process.argv[2] ?? 'static/wasm';
let manifest;
try {
  manifest = JSON.parse(readFileSync(join(dir, 'manifest.json'), 'utf8'));
} catch {
  console.error(`No ${dir}/manifest.json. Build the wasm first: src-tauri/web-tests/build.sh web`);
  process.exit(2);
}
const bytes = readFileSync(join(dir, manifest.wasm));
const gz = gzipBytes(bytes);
console.log(`wasm: ${bytes.length.toLocaleString('en-US')} bytes, ${gz.toLocaleString('en-US')} gzipped (budget ${WASM_GZIP_BUDGET.toLocaleString('en-US')})`);
const problem = budgetProblem(gz);
if (problem) {
  console.error(problem);
  process.exit(1);
}
