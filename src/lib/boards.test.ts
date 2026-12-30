import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  LARGE_STEP, LINK_DIRECTIONS, MAX_COORD, MAX_ZOOM, MIN_SIZE, MIN_ZOOM, SMALL_STEP, arrowDelta, arrowheads, boardToScreen, boundsOf, clampSize, clampView,
  connectTargets, createMoveQueue, debounced, describeLink, directionChoices, directionOf, directionSentence, fitView, itemLabel, itemTitle, linkEndpoints, nextFront, nudge,
  panByFraction, panByPixels, parseNumber, placeNew, readingOrder, safeColor, screenToBoard, viewOf, viewTransform, visibleRect, zoomAt
} from './boards';
import type { BoardItem, BoardLink, LinkDirection } from './types';

const item = (id: string, over: Partial<BoardItem> = {}): BoardItem => ({
  id, board_id: 'b', kind: 'note', x: 0, y: 0, width: 100, height: 50, z: 0, pinned: false, text: id, color: null, entry_id: null, entry_name: null,
  entry_type: null, entry_slug: null, entry_summary: null, asset_id: null, asset_alt: null, asset_width: null, asset_height: null, ...over
});
const link = (id: string, from: string, to: string, label: string | null = null, direction: LinkDirection = 'forward'): BoardLink => ({ id, board_id: 'b', from_item_id: from, to_item_id: to, label, direction });
const size = { width: 800, height: 600 };

describe('view geometry', () => {
  it('clamps zoom and centre and survives garbage', () => {
    expect(clampView({ zoom: 99, cx: 1e9, cy: -1e9 })).toEqual({ zoom: MAX_ZOOM, cx: MAX_COORD, cy: -MAX_COORD });
    expect(clampView({ zoom: 0, cx: 0, cy: 0 }).zoom).toBe(MIN_ZOOM);
    expect(clampView({ zoom: NaN, cx: NaN, cy: Infinity })).toEqual({ zoom: 1, cx: 0, cy: 0 });
    expect(viewOf({ view_cx: 5, view_cy: 6, view_zoom: 2 })).toEqual({ zoom: 2, cx: 5, cy: 6 });
  });
  it('round-trips screen and board coordinates', () => {
    const v = { zoom: 2, cx: 100, cy: -50 };
    const [bx, by] = screenToBoard(v, size, 123, 456);
    const [sx, sy] = boardToScreen(v, size, bx, by);
    expect(sx).toBeCloseTo(123);
    expect(sy).toBeCloseTo(456);
    expect(screenToBoard(v, size, 400, 300)).toEqual([100, -50]); // the canvas centre is the view centre
  });
  it('builds a transform that centres the view', () => {
    expect(viewTransform({ zoom: 2, cx: 100, cy: 50 }, size)).toBe('translate(200px, 200px) scale(2)');
  });
  it('zooms keeping the anchor fixed, within limits', () => {
    const v = { zoom: 1, cx: 0, cy: 0 };
    const z = zoomAt(v, size, 2, 600, 300);
    expect(z.zoom).toBe(2);
    expect(screenToBoard(z, size, 600, 300)[0]).toBeCloseTo(screenToBoard(v, size, 600, 300)[0]);
    expect(zoomAt(v, size, 1000).zoom).toBe(MAX_ZOOM);
    expect(zoomAt(v, size, 1e-6).zoom).toBe(MIN_ZOOM);
    expect(zoomAt(v, size, 2)).toEqual({ zoom: 2, cx: 0, cy: 0 }); // default anchor is the centre
  });
  it('pans by pixels and by fractions of the window', () => {
    expect(panByPixels({ zoom: 2, cx: 0, cy: 0 }, 100, -40)).toEqual({ zoom: 2, cx: -50, cy: 20 });
    expect(panByFraction({ zoom: 1, cx: 0, cy: 0 }, size, 0.1, -0.1)).toEqual({ zoom: 1, cx: 80, cy: -60 });
    expect(panByFraction({ zoom: 2, cx: 0, cy: 0 }, size, 0.5, 0).cx).toBe(200);
  });
  it('reports the visible window', () => {
    expect(visibleRect({ zoom: 2, cx: 10, cy: 10 }, size)).toEqual({ x: -190, y: -140, w: 400, h: 300 });
  });
  it('fits every item with a margin and defaults when empty', () => {
    expect(fitView([], size)).toEqual({ zoom: 1, cx: 0, cy: 0 });
    const items = [item('a', { x: 0, y: 0 }), item('b', { x: 1000, y: 500 })];
    expect(boundsOf(items)).toEqual({ x: 0, y: 0, w: 1100, h: 550 });
    const v = fitView(items, size);
    expect(v.cx).toBe(550);
    expect(v.zoom).toBeLessThan(1);
    const r = visibleRect(v, size);
    expect(r.x).toBeLessThanOrEqual(0);
    expect(r.x + r.w).toBeGreaterThanOrEqual(1100);
    expect(fitView([item('a')], size).zoom).toBe(1); // never zooms in past 100%
    expect(boundsOf([])).toBeNull();
  });
});

describe('keyboard rules', () => {
  it('maps arrows to small or large steps and ignores other keys', () => {
    expect(arrowDelta('ArrowLeft', false)).toEqual([-SMALL_STEP, 0]);
    expect(arrowDelta('ArrowRight', true)).toEqual([LARGE_STEP, 0]);
    expect(arrowDelta('ArrowUp', false)).toEqual([0, -SMALL_STEP]);
    expect(arrowDelta('ArrowDown', true)).toEqual([0, LARGE_STEP]);
    expect(arrowDelta('a', false)).toBeNull();
  });
  it('keeps nudged positions within the board limits', () => {
    expect(nudge(5, 5, 10, -20)).toEqual([15, -15]);
    expect(nudge(MAX_COORD - 1, 0, 50, 0)[0]).toBe(MAX_COORD);
    expect(nudge(-MAX_COORD, 0, -50, 0)[0]).toBe(-MAX_COORD);
  });
  it('clamps sizes and parses typed numbers', () => {
    expect(clampSize(1)).toBe(MIN_SIZE);
    expect(clampSize(99999)).toBe(2000);
    expect(clampSize(NaN)).toBe(MIN_SIZE);
    expect(parseNumber(' 12.5 ')).toBe(12.5);
    expect(parseNumber('')).toBeNull();
    expect(parseNumber('abc')).toBeNull();
    expect(parseNumber('Infinity')).toBeNull();
  });
  it('reads items top to bottom, then left to right', () => {
    const order = readingOrder([item('c', { x: 5, y: 100 }), item('b', { x: 50, y: 0 }), item('a', { x: 5, y: 0 })]).map((i) => i.id);
    expect(order).toEqual(['a', 'b', 'c']);
  });
});

describe('placing and naming', () => {
  it('centres a new item on the view and staggers repeats', () => {
    expect(placeNew({ zoom: 1, cx: 0, cy: 0 }, 'note', 0)).toEqual([-100, -80]);
    expect(placeNew({ zoom: 1, cx: 0, cy: 0 }, 'note', 1)).toEqual([-76, -56]);
    expect(placeNew({ zoom: 1, cx: 0, cy: 0 }, 'note', 6)).toEqual([-100, -80]);
  });
  it('finds the next stacking level', () => {
    expect(nextFront([])).toBe(0);
    expect(nextFront([item('a', { z: 3 }), item('b', { z: 1 })])).toBe(4);
  });
  it('titles and labels items by kind', () => {
    expect(itemTitle(item('n', { text: '\n  First line\nsecond' }))).toBe('First line');
    expect(itemTitle(item('n', { text: null }))).toBe('Empty note');
    expect(itemTitle(item('n', { text: 'x'.repeat(100) })).length).toBe(60);
    const e = item('e', { kind: 'entry', entry_name: 'Aria', entry_type: 'character', entry_id: 'x' });
    expect(itemTitle(e)).toBe('Aria');
    expect(itemTitle(item('i', { kind: 'image', asset_alt: 'A map', text: null }))).toBe('A map');
    expect(itemTitle(item('i', { kind: 'image', asset_alt: 'A map', text: 'Caption' }))).toBe('Caption');
    expect(itemLabel(e, [link('l', 'e', 'x'), link('m', 'y', 'e')], true)).toBe('Entry card, character: Aria, 2 connections, selected');
    expect(itemLabel(item('n'), [], false)).toBe('Note: n');
    expect(itemLabel({ ...item('n'), pinned: true }, [], true)).toBe('Note: n, pinned, selected');
    expect(itemLabel(item('n'), [link('l', 'n', 'x')], false)).toBe('Note: n, 1 connection');
  });
  it('only offers items that can still be connected', () => {
    const items = [item('a'), item('b', { y: 10 }), item('c', { y: 20 }), item('d', { y: 30 })];
    const links = [link('1', 'a', 'b'), link('2', 'c', 'a')];
    expect(connectTargets('a', items, links).map((i) => i.id)).toEqual(['d']);
    expect(connectTargets('b', items, links).map((i) => i.id)).toEqual(['c', 'd']);
  });
  it('describes connectors, including a deleted end', () => {
    const items = [item('a', { text: 'Alpha' }), item('b', { text: 'Beta' })];
    expect(describeLink(link('l', 'a', 'b', 'rivals'), items)).toBe('Alpha → Beta (rivals)');
    expect(describeLink(link('l', 'a', 'zz'), items)).toBe('Alpha → Deleted item');
  });
  it('shows the arrowheads in the description of a connector: a dash for a plain line', () => {
    const items = [item('a', { text: 'Alpha' }), item('b', { text: 'Beta' })];
    expect(describeLink(link('l', 'a', 'b', null, 'none'), items)).toBe('Alpha — Beta');
    expect(describeLink(link('l', 'a', 'b', null, 'back'), items)).toBe('Alpha ← Beta');
    expect(describeLink(link('l', 'a', 'b', 'x', 'both'), items)).toBe('Alpha ↔ Beta (x)');
    const old = { ...link('l', 'a', 'b'), direction: undefined } as unknown as BoardLink; // from before arrowheads existed
    expect(describeLink(old, items)).toBe('Alpha — Beta');
    expect(directionOf(old)).toBe('none');
    expect(directionOf({ direction: 'sideways' as LinkDirection })).toBe('none');
  });
  it('names the arrowhead choices by the items they point at, and speaks them', () => {
    expect(directionChoices('Alpha', 'Beta')).toEqual([
      { value: 'none', label: 'No arrowheads' }, { value: 'forward', label: 'Arrow towards Beta' },
      { value: 'back', label: 'Arrow towards Alpha' }, { value: 'both', label: 'Arrows at both ends' }
    ]);
    expect(LINK_DIRECTIONS).toEqual(['none', 'forward', 'back', 'both']);
    expect(directionSentence('forward', 'Alpha', 'Beta')).toBe('Arrow towards Beta');
    expect(directionSentence('back', 'Alpha', 'Beta')).toBe('Arrow towards Alpha');
    expect(directionSentence('both', 'Alpha', 'Beta')).toBe('Arrows at both ends');
    expect(directionSentence('none', 'Alpha', 'Beta')).toBe('No arrowheads');
  });
  it('draws arrowheads at the ends the direction names, pointing along the line', () => {
    const ep = { x1: 0, y1: 0, x2: 100, y2: 0 };
    expect(arrowheads(ep, 'none', 10)).toEqual([]);
    expect(arrowheads(ep, 'forward', 10)).toEqual(['100,0 90,4.5 90,-4.5']);
    expect(arrowheads(ep, 'back', 10)).toEqual(['0,0 10,-4.5 10,4.5']);
    expect(arrowheads(ep, 'both', 10)).toHaveLength(2);
    // Vertical and diagonal lines turn the head with the line.
    expect(arrowheads({ x1: 0, y1: 0, x2: 0, y2: 100 }, 'forward', 10)).toEqual(['0,100 -4.5,90 4.5,90']);
    const diag = arrowheads({ x1: 0, y1: 0, x2: 60, y2: 80 }, 'forward', 10)[0].split(' ');
    expect(diag[0]).toBe('60,80');
    // A line too short to hold a head, or one with no length, gets none (and no NaN).
    expect(arrowheads({ x1: 0, y1: 0, x2: 12, y2: 0 }, 'both', 10)).toEqual([]);
    expect(arrowheads({ x1: 5, y1: 5, x2: 5, y2: 5 }, 'both', 10)).toEqual([]);
  });
  it('only maps known colour names to a fill', () => {
    expect(safeColor('blue')).toBe('#cfe3fa');
    expect(safeColor('red; background:url(x)')).toBe('#ffffff');
    expect(safeColor(null)).toBe('#ffffff');
  });
});

describe('connector endpoints', () => {
  it('clips the centre-to-centre line to each rectangle edge', () => {
    const e = linkEndpoints({ x: 0, y: 0, w: 100, h: 100 }, { x: 300, y: 0, w: 100, h: 100 });
    expect(e).toEqual({ x1: 100, y1: 50, x2: 300, y2: 50 });
    const d = linkEndpoints({ x: 0, y: 0, w: 100, h: 100 }, { x: 300, y: 300, w: 100, h: 100 });
    expect(d.x1).toBeCloseTo(100);
    expect(d.y1).toBeCloseTo(100);
    expect(d.x2).toBeCloseTo(300);
  });
  it('does not blow up for overlapping or identical rectangles', () => {
    const r = { x: 0, y: 0, w: 100, h: 100 };
    expect(linkEndpoints(r, r)).toEqual({ x1: 50, y1: 50, x2: 50, y2: 50 });
    const o = linkEndpoints(r, { x: 10, y: 10, w: 100, h: 100 });
    expect(Object.values(o).every(Number.isFinite)).toBe(true);
  });
});

describe('debouncing', () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  it('runs once after the last call and can be flushed or cancelled', async () => {
    const fn = vi.fn();
    const d = debounced(fn, 100);
    d.call(1); d.call(2); d.call(3);
    expect(d.pending()).toBe(true);
    vi.advanceTimersByTime(99);
    expect(fn).not.toHaveBeenCalled();
    vi.advanceTimersByTime(2);
    expect(fn.mock.calls).toEqual([[3]]);
    d.call(4);
    await d.flush();
    expect(fn.mock.calls).toEqual([[3], [4]]);
    await d.flush(); // nothing pending
    expect(fn).toHaveBeenCalledTimes(2);
    d.call(5); d.cancel();
    vi.advanceTimersByTime(500);
    expect(fn).toHaveBeenCalledTimes(2);
  });

  it('hands a failure of the timed call to onError instead of rejecting unhandled', async () => {
    const onError = vi.fn();
    const d = debounced(async () => { throw new Error('boom'); }, 50, onError);
    d.call();
    await vi.advanceTimersByTimeAsync(60);
    expect(onError).toHaveBeenCalledTimes(1);
    d.call();
    await expect(d.flush()).rejects.toThrow('boom'); // an explicit flush still rejects so callers can react
  });

  it('batches moves, sends only the latest position per item, and flushes on demand', async () => {
    const send = vi.fn(async () => {});
    const q = createMoveQueue(send, 400);
    q.set('a', 1, 1); q.set('b', 2, 2); q.set('a', 10, 10);
    expect(q.size()).toBe(2);
    vi.advanceTimersByTime(399);
    expect(send).not.toHaveBeenCalled();
    vi.advanceTimersByTime(2);
    expect(send).toHaveBeenCalledTimes(1);
    expect(send.mock.calls[0]).toEqual([[{ id: 'a', x: 10, y: 10 }, { id: 'b', x: 2, y: 2 }]]);
    await vi.runAllTimersAsync();
    expect(q.size()).toBe(0);
    q.set('c', 3, 3);
    await q.flush();
    expect(send).toHaveBeenCalledTimes(2);
    q.set('d', 4, 4); q.forget('d');
    await q.flush();
    expect(send).toHaveBeenCalledTimes(2);
  });

  it('sends a size with the position only for a resize, and keeps a waiting size when the item is moved again', async () => {
    const send = vi.fn(async () => {});
    const q = createMoveQueue(send, 400);
    q.set('a', 1, 1, 300, 90);
    q.set('a', 5, 5); // a nudge after the resize: the size still goes out
    q.set('b', 2, 2);
    await q.flush();
    expect(send).toHaveBeenCalledWith([{ id: 'a', x: 5, y: 5, width: 300, height: 90 }, { id: 'b', x: 2, y: 2 }]);
    q.set('a', 6, 6);
    await q.flush();
    expect(send).toHaveBeenLastCalledWith([{ id: 'a', x: 6, y: 6 }]); // sent once, not repeated
  });

  it('keeps positions queued when a send fails so the next flush retries', async () => {
    let fail = true;
    const send = vi.fn(async () => { if (fail) throw new Error('disk full'); });
    const q = createMoveQueue(send, 400);
    q.set('a', 5, 5);
    await expect(q.flush()).rejects.toThrow('disk full');
    expect(q.size()).toBe(1);
    fail = false;
    q.set('b', 6, 6);
    await q.flush();
    expect(send.mock.calls.at(-1)).toEqual([[{ id: 'a', x: 5, y: 5 }, { id: 'b', x: 6, y: 6 }]]);
    expect(q.size()).toBe(0);
    q.set('z', 1, 1);
    q.cancel();
    expect(q.size()).toBe(0);
  });
});
