import { describe, expect, it } from 'vitest';
import {
  arrowDelta, aspectOf, centerOn, clampDelta, clampView, defaultPath, defaultRegion, descendantIds, initialView,
  insertPointAfter, iconPath, mapForEntry, mapTree, movePoint, normalizedToScreen, panBy, parseCoord, pathMidpoint,
  polygonCentroid, removePoint, safeColor, screenToNormalized, svgPoints, translatePoints, unitsPerPixel, viewBox,
  viewCenter, zoomAt, MAX_ZOOM, PIN_ICONS
} from './maps';
import type { MapSummary } from './types';

const ms = (id: string, name: string, parent: string | null = null, entry: string | null = null): MapSummary => ({
  id, name, parent_map_id: parent, entry_id: entry, entry_name: null, image_asset_id: null, pin_count: 0, region_count: 0, path_count: 0
});

describe('view', () => {
  const aspect = 2;
  it('derives aspect from metadata with a default', () => {
    expect(aspectOf(200, 100)).toBe(2);
    expect(aspectOf(null, null)).toBeCloseTo(4 / 3);
    expect(aspectOf(0, 10)).toBeCloseTo(4 / 3);
  });
  it('starts showing the whole map', () => {
    expect(viewBox(initialView(aspect), aspect)).toEqual({ x: 0, y: 0, w: 2, h: 1 });
  });
  it('zooming keeps the anchor fixed and clamps to the map', () => {
    const v = zoomAt(initialView(aspect), aspect, 2, [0.5, 0.25]);
    const b = viewBox(v, aspect);
    expect(b.w).toBeCloseTo(1);
    // the anchor sits at the same relative screen position (25% across, 25% down)
    expect((0.5 - b.x) / b.w).toBeCloseTo(0.25);
    expect((0.25 - b.y) / b.h).toBeCloseTo(0.25);
    expect(b.x).toBeGreaterThanOrEqual(0);
    expect(zoomAt(initialView(aspect), aspect, 1000).zoom).toBe(MAX_ZOOM);
    expect(zoomAt(initialView(aspect), aspect, 0.001).zoom).toBe(1);
  });
  it('panning is clamped and does nothing at zoom 1', () => {
    expect(panBy(initialView(aspect), aspect, 1, 1)).toEqual(initialView(aspect));
    const z = zoomAt(initialView(aspect), aspect, 4);
    const right = panBy(z, aspect, 10, 0);
    expect(viewBox(right, aspect).x + viewBox(right, aspect).w).toBeCloseTo(2);
    const step = panBy(z, aspect, 0.5, 0);
    expect(step.cx - z.cx).toBeCloseTo((0.5 * aspect) / 4);
  });
  it('clampView repairs out-of-range views and centerOn targets a point', () => {
    expect(clampView({ zoom: 2, cx: -5, cy: 9 }, aspect)).toEqual({ zoom: 2, cx: 0.5, cy: 0.75 });
    const v = centerOn({ zoom: 4, cx: 1, cy: 0.5 }, aspect, [0.25, 0.5]);
    expect(viewCenter(v, aspect)[0]).toBeCloseTo(0.25);
  });
});

describe('coordinate transforms', () => {
  const aspect = 2;
  const box = { x: 0, y: 0, w: 2, h: 1 };
  it('maps client positions to normalized coordinates and back', () => {
    const rect = { left: 100, top: 50, width: 400, height: 200 };
    expect(screenToNormalized(rect, box, aspect, 300, 150)).toEqual([0.5, 0.5]);
    expect(screenToNormalized(rect, box, aspect, 100, 50)).toEqual([0, 0]);
    const s = normalizedToScreen(rect, box, aspect, [0.25, 0.75]);
    expect(s).toEqual({ x: 100, y: 150 });
    const back = screenToNormalized(rect, box, aspect, rect.left + s.x, rect.top + s.y);
    expect(back[0]).toBeCloseTo(0.25); expect(back[1]).toBeCloseTo(0.75);
  });
  it('clamps clicks outside the picture (letter-boxing included)', () => {
    const rect = { left: 0, top: 0, width: 400, height: 400 }; // square container, 2:1 picture -> bars top and bottom
    expect(screenToNormalized(rect, box, aspect, 200, 0)).toEqual([0.5, 0]);
    expect(screenToNormalized(rect, box, aspect, 200, 200)).toEqual([0.5, 0.5]);
    expect(screenToNormalized(rect, box, aspect, 9999, 9999)).toEqual([1, 1]);
    expect(screenToNormalized({ left: 0, top: 0, width: 0, height: 0 }, box, aspect, 1, 1)).toEqual([0.5, 0.5]);
  });
  it('respects a zoomed viewBox', () => {
    const zoomed = viewBox(zoomAt(initialView(aspect), aspect, 2, [1, 0.5]), aspect);
    const rect = { left: 0, top: 0, width: 400, height: 200 };
    const mid = screenToNormalized(rect, zoomed, aspect, 200, 100);
    expect(mid[0]).toBeCloseTo(0.5); expect(mid[1]).toBeCloseTo(0.5);
    expect(unitsPerPixel(rect, zoomed)).toBeCloseTo(1 / 400);
  });
});

describe('keyboard movement', () => {
  it('uses a small step, a large step with Shift, and finer steps when zoomed', () => {
    expect(arrowDelta('ArrowLeft', false)).toEqual([-0.005, 0]);
    expect(arrowDelta('ArrowDown', true)).toEqual([0, 0.05]);
    expect(arrowDelta('ArrowRight', false, 5)![0]).toBeCloseTo(0.001);
    expect(arrowDelta('a', false)).toBeNull();
  });
  it('keeps a moved shape inside the map without distorting it', () => {
    const pts: [number, number][] = [[0.9, 0.5], [0.95, 0.6]];
    const cd = clampDelta(pts, 0.2, 0);
    expect(cd[0]).toBeCloseTo(0.05); expect(cd[1]).toBe(0);
    expect(clampDelta(pts, -2, -2)).toEqual([-0.9, -0.5]);
    const moved = translatePoints(pts, 0.2, 0);
    expect(moved).toEqual([[0.95, 0.5], [1, 0.6]]);
    expect(translatePoints([[0.5, 0.5]], 0.1, -0.1)).toEqual([[0.6, 0.4]]);
    expect(clampDelta([], 1, 1)).toEqual([0, 0]);
  });
});

describe('geometry', () => {
  it('finds polygon centroids', () => {
    const c = polygonCentroid([[0, 0], [1, 0], [1, 1], [0, 1]]);
    expect(c[0]).toBeCloseTo(0.5); expect(c[1]).toBeCloseTo(0.5);
    const t = polygonCentroid([[0, 0], [0.6, 0], [0, 0.6]]);
    expect(t[0]).toBeCloseTo(0.2); expect(t[1]).toBeCloseTo(0.2);
    // winding order does not matter; degenerate shapes fall back to the mean
    expect(polygonCentroid([[0, 1], [1, 1], [1, 0], [0, 0]])[0]).toBeCloseTo(0.5);
    expect(polygonCentroid([[0.1, 0.1], [0.3, 0.3], [0.5, 0.5]])).toEqual([0.3, 0.3].map((n) => expect.closeTo(n)));
    expect(polygonCentroid([])).toEqual([0.5, 0.5]);
  });
  it('finds the midpoint along a path by length', () => {
    expect(pathMidpoint([[0, 0], [1, 0]])).toEqual([0.5, 0]);
    // an L: total length 1.5, halfway is 0.75 along -> 0.25 up the second leg
    const m = pathMidpoint([[0, 0], [1, 0], [1, 0.5]]);
    expect(m[0]).toBeCloseTo(0.75); expect(m[1]).toBeCloseTo(0);
    expect(pathMidpoint([[0.2, 0.2], [0.2, 0.2]])).toEqual([0.2, 0.2]);
    expect(pathMidpoint([])).toEqual([0.5, 0.5]);
  });
  it('formats SVG points in map space', () => {
    expect(svgPoints([[0.5, 0.25], [1, 1]], 2)).toBe('1,0.25 2,1');
  });
});

describe('points table editing', () => {
  const pts: [number, number][] = [[0, 0], [1, 0], [1, 1]];
  it('inserts a midpoint after a row, or offsets after the last', () => {
    expect(insertPointAfter(pts, 0)).toEqual([[0, 0], [0.5, 0], [1, 0], [1, 1]]);
    const last = insertPointAfter(pts, 2);
    expect(last).toHaveLength(4);
    expect(last[3]).toEqual([1, 1]);
  });
  it('removes only above the minimum, and reorders', () => {
    expect(removePoint(pts, 1, 3)).toBe(pts);
    expect(removePoint(pts, 1, 2)).toEqual([[0, 0], [1, 1]]);
    expect(movePoint(pts, 0, 1)).toEqual([[1, 0], [0, 0], [1, 1]]);
    expect(movePoint(pts, 0, -1)).toBe(pts);
    expect(movePoint(pts, 2, 1)).toBe(pts);
  });
  it('builds default shapes that stay in bounds', () => {
    for (const c of [[0.5, 0.5], [0, 0], [1, 1], [0.99, 0.01]] as [number, number][]) {
      for (const p of [...defaultRegion(c), ...defaultPath(c)]) {
        expect(p[0]).toBeGreaterThanOrEqual(0); expect(p[0]).toBeLessThanOrEqual(1);
        expect(p[1]).toBeGreaterThanOrEqual(0); expect(p[1]).toBeLessThanOrEqual(1);
      }
    }
    expect(defaultRegion([0.5, 0.5])).toHaveLength(3);
    expect(defaultPath([0.5, 0.5])).toHaveLength(2);
  });
  it('parses typed coordinates strictly', () => {
    expect(parseCoord('0.25')).toBe(0.25);
    expect(parseCoord(' .5 ')).toBe(0.5);
    expect(parseCoord('1')).toBe(1);
    for (const bad of ['', 'abc', '1.01', '-0.1', '1e-1', '0,5', 'NaN']) expect(parseCoord(bad)).toBeNull();
  });
});

describe('styles', () => {
  it('only lets whitelisted colours into SVG attributes', () => {
    expect(safeColor('#AABBCC')).toBe('#aabbcc');
    expect(safeColor('Teal')).toBe('teal');
    expect(safeColor('red" onload="x')).toBe('var(--accent)');
    expect(safeColor('url(#x)', 'black')).toBe('black');
    expect(safeColor(null)).toBe('var(--accent)');
  });
  it('has a marker shape for every icon', () => {
    const shapes = new Set(PIN_ICONS.map((i) => iconPath(i)));
    expect(shapes.size).toBe(PIN_ICONS.length);
    expect(iconPath(null)).toBe(iconPath('pin'));
  });
});

describe('map tree', () => {
  it('nests sub-maps under parents, sorted by name', () => {
    const rows = mapTree([ms('c', 'Town', 'b'), ms('b', 'Region', 'a'), ms('a', 'World'), ms('z', 'Aaa-other')]);
    expect(rows.map((r) => [r.map.id, r.depth])).toEqual([['z', 0], ['a', 0], ['b', 1], ['c', 2]]);
  });
  it('shows orphans and cycles as roots instead of losing them', () => {
    expect(mapTree([ms('a', 'A', 'gone')]).map((r) => r.depth)).toEqual([0]);
    const cyc = mapTree([ms('a', 'A', 'b'), ms('b', 'B', 'a')]);
    expect(cyc.map((r) => r.map.id).sort()).toEqual(['a', 'b']);
    expect(mapTree([ms('a', 'A', 'a')])).toHaveLength(1);
  });
  it('lists descendants so they are excluded as parents', () => {
    const maps = [ms('a', 'A'), ms('b', 'B', 'a'), ms('c', 'C', 'b'), ms('d', 'D')];
    expect([...descendantIds(maps, 'a')].sort()).toEqual(['a', 'b', 'c']);
    expect([...descendantIds(maps, 'd')]).toEqual(['d']);
  });
  it('finds the map attached to a place for drill-down', () => {
    const maps = [ms('a', 'World'), ms('b', 'Town', 'a', 'e1')];
    expect(mapForEntry(maps, 'e1')?.id).toBe('b');
    expect(mapForEntry(maps, 'e1', 'b')).toBeNull();
    expect(mapForEntry(maps, null)).toBeNull();
    expect(mapForEntry(maps, 'nope')).toBeNull();
  });
});
