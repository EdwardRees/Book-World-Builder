// Sets the app version everywhere it lives.
// Usage: pnpm version:set 3.1.0   (or: node scripts/set-version.mjs 3.1.0)
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const next = process.argv[2];
if (!next || !/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(next)) {
	console.error('Usage: node scripts/set-version.mjs <version>   e.g. 3.1.0');
	process.exit(1);
}

const root = new URL('../', import.meta.url);
const path = (p) => fileURLToPath(new URL(p, root));

// file, pattern (group 1 = text before the version, group 2 = the old version, group 3 = text after)
const targets = [
	['package.json', /^(\s*"version":\s*")([^"]+)(")/m],
	['src-tauri/tauri.conf.json', /^(\s*"version":\s*")([^"]+)(")/m],
	['src-tauri/Cargo.toml', /^(version\s*=\s*")([^"]+)(")/m],
	// Cargo.lock: only the app's own package entry
	['src-tauri/Cargo.lock', /(name = "inkally"\nversion = ")([^"]+)(")/]
];

for (const [file, re] of targets) {
	const p = path(file);
	const text = readFileSync(p, 'utf8');
	const m = text.match(re);
	if (!m) {
		console.error(`✗ ${file}: could not find a version to change`);
		process.exit(1);
	}
	writeFileSync(p, text.replace(re, `$1${next}$3`));
	console.log(`✓ ${file}: ${m[2]} → ${next}`);
}

console.log(`\nDone. Remember to add ${next} to CHANGELOG.md, then tag with: git tag v${next}`);
