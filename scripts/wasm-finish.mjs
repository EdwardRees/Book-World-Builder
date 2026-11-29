// Copies the wasm-bindgen web output into the app's static folder under content-hashed names and writes
// manifest.json ({ js, wasm }), which vite.config.js reads at build time so the worker knows the names.
// Hashed names let the host cache them forever; a new wasm is a new URL. Usage: node scripts/wasm-finish.mjs <in> <out>
import { createHash } from 'node:crypto';
import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { gzipBytes } from './web-lib.mjs';

const [inDir, outDir] = process.argv.slice(2);
if (!inDir || !outDir) {
  console.error('usage: wasm-finish.mjs <wasm-bindgen output dir> <static/wasm dir>');
  process.exit(2);
}
const hash = (buf) => createHash('sha256').update(buf).digest('hex').slice(0, 12);

const wasmBytes = readFileSync(join(inDir, 'worldforge_lib_bg.wasm'));
const jsBytes = readFileSync(join(inDir, 'worldforge_lib.js'));
const wasm = `worldforge_lib_bg.${hash(wasmBytes)}.wasm`;
const js = `worldforge_lib.${hash(jsBytes)}.js`;

rmSync(outDir, { recursive: true, force: true });
mkdirSync(outDir, { recursive: true });
copyFileSync(join(inDir, 'worldforge_lib_bg.wasm'), join(outDir, wasm));
copyFileSync(join(inDir, 'worldforge_lib.js'), join(outDir, js));
writeFileSync(join(outDir, 'manifest.json'), JSON.stringify({ js, wasm }) + '\n');
console.log(`${outDir}: ${wasm} ${wasmBytes.length} bytes (${gzipBytes(wasmBytes)} gzipped), ${js}`);
