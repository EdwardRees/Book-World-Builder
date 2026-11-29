// @ts-nocheck (reads files with node; the repo has no @types/node)
import { describe, expect, it } from 'vitest';
import { existsSync, readFileSync } from 'node:fs';
import { appCsp, budgetProblem, gzipBytes, inlineScripts, WASM_GZIP_BUDGET } from '../../../scripts/web-lib.mjs';

describe('web build helpers', () => {
  it('reports a size over the budget in plain words and accepts one within it', () => {
    expect(budgetProblem(WASM_GZIP_BUDGET)).toBeNull();
    expect(budgetProblem(WASM_GZIP_BUDGET + 1)).toMatch(/over the budget/);
  });

  it('finds only inline scripts', () => {
    const html = '<script src="a.js"></script><script>var x=1</script><script type="module">import("./a.js")</script><script> </script>';
    expect(inlineScripts(html)).toEqual(['var x=1', 'import("./a.js")']);
  });

  it('builds a policy that allows wasm and workers but not inline or remote scripts', () => {
    const csp = appCsp(['abc=']);
    expect(csp).toContain("script-src 'self' 'wasm-unsafe-eval' 'sha256-abc='");
    expect(csp).toContain("worker-src 'self'");
    expect(csp).not.toContain("'unsafe-eval'");
    expect(csp).not.toMatch(/script-src[^;]*unsafe-inline/);
    expect(csp).toContain("frame-ancestors 'none'");
  });

  it('ships a deploy config with the caching and type headers', () => {
    const cfg = JSON.parse(readFileSync('web/vercel.json', 'utf8'));
    const sources = cfg.headers.map((h: { source: string }) => h.source);
    expect(sources).toEqual(expect.arrayContaining(['/_app/immutable/(.*)', '/wasm/(.*)', '/service-worker.js']));
    expect(JSON.stringify(cfg)).toContain('application/wasm');
    expect(JSON.stringify(cfg)).toContain('__CSP__');
    expect(cfg.rewrites[0].destination).toBe('/index.html');
  });

  // Runs when the web wasm has been built (src-tauri/web-tests/build.sh web), like the other wasm tests.
  const manifest = 'static/wasm/manifest.json';
  it.skipIf(!existsSync(manifest))('keeps the gzipped wasm within the size budget', () => {
    const { wasm } = JSON.parse(readFileSync(manifest, 'utf8'));
    const size = gzipBytes(readFileSync(`static/wasm/${wasm}`));
    expect(budgetProblem(size)).toBeNull();
  });
});
