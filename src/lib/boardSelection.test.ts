import { describe, expect, it } from 'vitest';
import {
  addId, allIds, clickSelection, countItems, describeSelection, idsInRect, marqueeSelection, moveBoxes, pressSelection, pruneSelection,
  rectFromPoints, sameIds, selectionBounds, toggleId
} from './boardSelection';
import type { BoardItem } from './types';

const mk = (id: string, x: number, y: number, w = 100, h = 50, text = id): BoardItem => ({
  id, board_id: 'b', kind: 'note', x, y, width: w, height: h, z: 0, pinned: false, text, color: null, entry_id: null, entry_name: null, entry_type: null,
  entry_slug: null, entry_summary: null, asset_id: null, asset_alt: null, asset_width: null, asset_height: null
});
const items = [mk('a', 0, 0), mk('b', 200, 0), mk('c', 0, 100), mk('d', 200, 100)];

describe('selection basics', () => {
  it('compares, toggles and adds without duplicates', () => {
    expect(sameIds(['a', 'b'], ['a', 'b'])).toBe(true);
    expect(sameIds(['a', 'b'], ['b', 'a'])).toBe(false);
    expect(toggleId(['a'], 'b')).toEqual(['a', 'b']);
    expect(toggleId(['a', 'b'], 'a')).toEqual(['b']);
    expect(addId(['a'], 'a')).toEqual(['a']);
    expect(addId(['a'], 'b')).toEqual(['a', 'b']);
  });

  it('a plain click selects only that item, a modifier click toggles it', () => {
    expect(clickSelection(['a', 'b'], 'c', false)).toEqual(['c']);
    expect(clickSelection(['a', 'b'], 'c', true)).toEqual(['a', 'b', 'c']);
    expect(clickSelection(['a', 'b'], 'b', true)).toEqual(['a']);
  });

  it('pressing an item decides what a drag will move', () => {
    expect(pressSelection(['a', 'b'], 'a', false)).toEqual({ selection: ['a', 'b'], drag: ['a', 'b'] }); // the whole group
    expect(pressSelection(['a', 'b'], 'c', false)).toEqual({ selection: ['c'], drag: ['c'] });
    expect(pressSelection(['a'], 'c', true)).toEqual({ selection: ['a', 'c'], drag: ['a', 'c'] });
    expect(pressSelection(['a', 'c'], 'c', true)).toEqual({ selection: ['a'], drag: [] }); // removed: the rest does not move
    expect(pressSelection(['a'], 'a', true)).toEqual({ selection: [], drag: [] }); // removed: nothing to drag
    expect(pressSelection([], 'a', false)).toEqual({ selection: ['a'], drag: ['a'] });
  });
});

describe('marquee', () => {
  it('builds a rectangle whichever way the drag went', () => {
    expect(rectFromPoints(50, 60, 10, 20)).toEqual({ x: 10, y: 20, w: 40, h: 40 });
    expect(rectFromPoints(10, 20, 50, 60)).toEqual({ x: 10, y: 20, w: 40, h: 40 });
  });

  it('selects every item the rectangle touches, in reading order', () => {
    expect(idsInRect(items, { x: -10, y: -10, w: 400, h: 400 })).toEqual(['a', 'b', 'c', 'd']);
    expect(idsInRect(items, { x: 50, y: 10, w: 200, h: 10 })).toEqual(['a', 'b']);
    expect(idsInRect(items, { x: 150, y: 60, w: 10, h: 10 })).toEqual([]); // the gap between items
    expect(idsInRect(items, { x: 99, y: 49, w: 2, h: 2 })).toEqual(['a']);
    expect(idsInRect(items, { x: 100, y: 0, w: 50, h: 50 })).toEqual([]); // touching an edge only is not overlap
    expect(idsInRect([], { x: 0, y: 0, w: 5, h: 5 })).toEqual([]);
  });

  it('adds to the earlier selection only with a modifier', () => {
    expect(marqueeSelection(['c'], ['a', 'b'], false)).toEqual(['a', 'b']);
    expect(marqueeSelection(['c'], ['a', 'c'], true)).toEqual(['c', 'a']);
    expect(marqueeSelection([], [], true)).toEqual([]);
  });
});

describe('selection helpers', () => {
  it('selects all in reading order', () => {
    expect(allIds([items[3], items[1], items[2], items[0]])).toEqual(['a', 'b', 'c', 'd']);
    expect(allIds([])).toEqual([]);
  });

  it('prunes ids of items that are gone and keeps the same array when nothing changed', () => {
    const ids = ['a', 'z'];
    expect(pruneSelection(ids, items)).toEqual(['a']);
    const same = ['a', 'b'];
    expect(pruneSelection(same, items)).toBe(same);
  });

  it('computes the bounds of a selection', () => {
    expect(selectionBounds(items, ['a', 'd'])).toEqual({ x: 0, y: 0, w: 300, h: 150 });
    expect(selectionBounds(items, [])).toBeNull();
    expect(selectionBounds(items, ['nope'])).toBeNull();
  });

  it('moves boxes together and keeps them inside the coordinate limits', () => {
    const b = [{ id: 'a', x: 0, y: 0, width: 10, height: 10 }, { id: 'b', x: 99_990, y: -99_990, width: 10, height: 10 }];
    expect(moveBoxes(b, 5, 5)[0]).toEqual({ id: 'a', x: 5, y: 5, width: 10, height: 10 });
    expect(moveBoxes(b, 50, -50)[1]).toMatchObject({ x: 100_000, y: -100_000 });
  });

  it('describes the selection for a live region', () => {
    expect(describeSelection(items, [])).toBe('Nothing selected');
    expect(describeSelection(items, ['a'])).toBe('a selected');
    expect(describeSelection(items, ['a', 'b', 'c'])).toBe('3 items selected');
    expect(countItems(1)).toBe('1 item');
    expect(countItems(2)).toBe('2 items');
  });
});
