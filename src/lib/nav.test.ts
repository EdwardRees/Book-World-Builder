import { describe, expect, it } from 'vitest';
import { CHROMELESS_ROUTES, NAV, claimedRoutes, locate } from './nav';

/** Route patterns of every real page under src/routes, e.g. `/wiki/[slug]`. */
function realRoutes(): string[] {
  const files = Object.keys(import.meta.glob('/src/routes/**/+page.svelte'));
  return files.map((f) => f.replace('/src/routes', '').replace(/\/\+page\.svelte$/, '') || '/');
}

describe('nav config', () => {
  it('finds the real routes (guards the glob itself)', () => {
    expect(realRoutes().length).toBeGreaterThan(15);
    expect(realRoutes()).toContain('/write');
  });
  it('covers every real route exactly once', () => {
    const claimed = claimedRoutes().map((c) => c.route);
    for (const r of realRoutes()) {
      if (CHROMELESS_ROUTES.includes(r)) continue;
      expect(claimed.filter((c) => c === r), `route ${r}`).toHaveLength(1);
    }
  });
  it('lists no route twice and no route that does not exist', () => {
    const claimed = claimedRoutes().map((c) => c.route);
    expect(new Set(claimed).size).toBe(claimed.length);
    const real = realRoutes();
    for (const c of claimed) expect(real, `unknown route ${c}`).toContain(c);
  });
  it('keeps chrome-less routes out of the navigation', () => {
    for (const r of CHROMELESS_ROUTES) expect(claimedRoutes().map((c) => c.route)).not.toContain(r);
  });
  it('has unique area ids and every area has pages', () => {
    expect(new Set(NAV.map((a) => a.id)).size).toBe(NAV.length);
    for (const a of NAV) expect(a.pages.length).toBeGreaterThan(0);
  });
  it('maps pathnames to the area and page', () => {
    expect(locate('/write')?.area.id).toBe('write');
    expect(locate('/wiki/some-slug')?.page.href).toBe('/wiki');
    expect(locate('/world/templates')?.page.href).toBe('/world');
    expect(locate('/export')?.page.href).toBe('/export');
    expect(locate('/export/style')?.page.href).toBe('/export/style');
    expect(locate('/export/wiki')?.area.id).toBe('publish');
    expect(locate('/backup')?.area.id).toBe('system');
    expect(locate('/worldly')).toBeNull();
    expect(locate('/print')).toBeNull();
  });
});
