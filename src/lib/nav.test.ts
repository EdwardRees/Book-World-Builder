import { describe, expect, it } from 'vitest';
import { CHROMELESS_ROUTES, NAV, areaTarget, claimedRoutes, locate, navFor, parseLastPages, withVisit } from './nav';

/** Route patterns of every real page under src/routes, e.g. `/wiki/[slug]`. */
function realRoutes(): string[] {
  const files = Object.keys(import.meta.glob('/src/routes/**/+page.svelte'));
  return files.map((f) => f.replace('/src/routes', '').replace(/\/\+page\.svelte$/, '') || '/');
}

describe('optional features', () => {
  const hrefs = (n: typeof NAV) => n.flatMap((a) => a.pages.map((p) => p.href));
  it('list Extensions only on the desktop and only once switched on', () => {
    expect(hrefs(navFor(true))).not.toContain('/extensions');
    expect(hrefs(navFor(true, NAV, new Set(['extensions'])))).toContain('/extensions');
    expect(hrefs(navFor(false, NAV, new Set(['extensions'])))).not.toContain('/extensions');
  });
});

describe('desktop-only pages', () => {
  const hrefs = (n: typeof NAV) => n.flatMap((a) => a.pages.map((p) => p.href));
  it('are listed on the desktop and left out of the browser version', () => {
    expect(hrefs(navFor(true))).toContain('/local-ai');
    expect(hrefs(navFor(false))).not.toContain('/local-ai');
    expect(hrefs(navFor(false))).toContain('/backup');
  });
  it('never leave an empty area behind', () => {
    const only: typeof NAV = [{ id: 'x', label: 'X', description: '', pages: [{ href: '/x', label: 'X', description: '', desktopOnly: true }] }, ...NAV];
    expect(navFor(false, only).map((a) => a.id)).not.toContain('x');
  });
});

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

describe('last page per area', () => {
  it('records the page of the visited path in its area, by page href', () => {
    const a = withVisit({}, '/wiki/some-slug');
    expect(a).toEqual({ world: '/wiki' });
    const b = withVisit(a, '/export/style');
    expect(b).toEqual({ world: '/wiki', publish: '/export/style' });
    expect(withVisit(b, '/world/templates').world).toBe('/world');
  });
  it('leaves the map alone (same object) for unknown, chrome-less or already remembered paths', () => {
    const m = { world: '/wiki' };
    expect(withVisit(m, '/print')).toBe(m);
    expect(withVisit(m, '/nowhere')).toBe(m);
    expect(withVisit(m, '/wiki/x')).toBe(m);
  });
  it('opens the remembered page, falling back to the first page of the area', () => {
    expect(areaTarget('world', { world: '/timeline' })).toBe('/timeline');
    expect(areaTarget('world', {})).toBe('/world');
    expect(areaTarget('write', { world: '/timeline' })).toBe('/write');
    expect(areaTarget('nope', {})).toBeNull();
  });
  it('ignores a remembered page that is not in the area any more', () => {
    expect(areaTarget('world', { world: '/removed-page' })).toBe('/world');
    expect(areaTarget('world', { world: '/write' })).toBe('/world'); // a page of another area
  });
  it('parses the stored value and drops stale or malformed entries', () => {
    expect(parseLastPages(JSON.stringify({ world: '/atlas', publish: '/export/style' }))).toEqual({ world: '/atlas', publish: '/export/style' });
    expect(parseLastPages(JSON.stringify({ world: '/gone', ghost: '/write', book: 5, write: '/world' }))).toEqual({});
    for (const bad of [null, undefined, '', 'not json', '[]', '"x"', '12']) expect(parseLastPages(bad)).toEqual({});
  });
  it('every page of the config round-trips', () => {
    for (const a of NAV) for (const p of a.pages) {
      expect(areaTarget(a.id, parseLastPages(JSON.stringify({ [a.id]: p.href })))).toBe(p.href);
    }
  });
});
