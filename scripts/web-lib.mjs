// @ts-nocheck (plain node script; the repo has no @types/node)
// Small pure helpers shared by the web build scripts and their tests (src/lib/web/build.test.ts).
import { gzipSync } from 'node:zlib';

/** Gzip size at the strongest level, which is what a CDN serving a precompressed file approximates. */
export function gzipBytes(buf) {
  return gzipSync(buf, { level: 9 }).length;
}

/**
 * The size budget for the gzipped wasm. Measured in Phase 6: 1,688,077 bytes with the web profile and wasm-opt
 * (2,162,584 before). About 7% headroom. Raise the budget on purpose (and say why in WEB.md), never by accident.
 */
export const WASM_GZIP_BUDGET = 1_800_000;

/** Returns null when `size` is within `budget`, otherwise a plain message. */
export function budgetProblem(size, budget = WASM_GZIP_BUDGET) {
  if (size <= budget) return null;
  return `The gzipped wasm is ${size.toLocaleString('en-US')} bytes, over the budget of ${budget.toLocaleString('en-US')} (by ${(size - budget).toLocaleString('en-US')}). See WEB.md, Phase 6.`;
}

/**
 * The Content-Security-Policy for the hosted app. Scripts: same origin plus the hashes of the inline scripts SvelteKit
 * writes into index.html, and wasm compilation (`wasm-unsafe-eval`). Styles allow inline because Svelte and the print
 * and preview frames use style attributes and style elements.
 */
export function appCsp(scriptHashes) {
  const hashes = scriptHashes.map((h) => `'sha256-${h}'`).join(' ');
  return [
    "default-src 'self'",
    `script-src 'self' 'wasm-unsafe-eval' ${hashes}`.trim(),
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data: blob:",
    "font-src 'self' data:",
    "connect-src 'self'",
    "worker-src 'self'",
    "manifest-src 'self'",
    "frame-src 'self' about: data: blob:",
    "object-src 'none'",
    "base-uri 'self'",
    "form-action 'self'",
    "frame-ancestors 'none'",
  ].join('; ');
}

/** The bodies of the inline (no src) script elements in an HTML string. */
export function inlineScripts(html) {
  const out = [];
  for (const m of html.matchAll(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi)) {
    if (!/\bsrc\s*=/.test(m[1]) && m[2].trim() !== '') out.push(m[2]);
  }
  return out;
}
