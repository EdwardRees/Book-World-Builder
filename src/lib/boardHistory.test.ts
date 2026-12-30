import { describe, expect, it } from 'vitest';
import { HISTORY_LIMIT, createHistory, geoOf, invert, isNoop, mergeCommands } from './boardHistory';
import type { BoardCommand, GeoBox } from './boardHistory';
import type { BoardItem } from './types';

const g = (id: string, x: number, y = 0, width = 100, height = 50): GeoBox => ({ id, x, y, width, height });
const move = (from: number, to: number, ids = ['a'], label = 'Move'): BoardCommand => ({ type: 'geometry', label, before: ids.map((i) => g(i, from)), after: ids.map((i) => g(i, to)) });
const note = (id: string): BoardItem => ({
  id, board_id: 'b', kind: 'note', x: 1, y: 2, width: 3 + 40, height: 4 + 40, z: 0, pinned: false, text: id, color: null, entry_id: null, entry_name: null, entry_type: null,
  entry_slug: null, entry_summary: null, asset_id: null, asset_alt: null, asset_width: null, asset_height: null
});

describe('invert', () => {
  it('swaps before and after and turns add into remove', () => {
    const m = move(0, 10);
    expect(invert(m)).toEqual({ type: 'geometry', label: 'Move', before: [g('a', 10)], after: [g('a', 0)] });
    expect(invert(invert(m))).toEqual(m);
    const add: BoardCommand = { type: 'add', label: 'Add note', items: [note('a')], links: [] };
    expect(invert(add)).toEqual({ ...add, type: 'remove' });
    expect(invert(invert(add))).toEqual(add);
    const p: BoardCommand = { type: 'patch', label: 'Colour', before: [{ id: 'a', color: null }], after: [{ id: 'a', color: 'blue' }] };
    expect(invert(p)).toMatchObject({ before: [{ id: 'a', color: 'blue' }], after: [{ id: 'a', color: null }] });
    const l: BoardCommand = { type: 'linkpatch', label: 'Label', before: { id: 'l', label: null }, after: { id: 'l', label: 'x' } };
    expect(invert(l)).toMatchObject({ before: { label: 'x' }, after: { label: null } });
  });
});

describe('mergeCommands', () => {
  it('joins consecutive moves of the same items with the same label into one from the first start to the last end', () => {
    expect(mergeCommands(move(0, 10), move(10, 20))).toEqual(move(0, 20));
    expect(mergeCommands(move(0, 10, ['a', 'b']), move(10, 20, ['b', 'a']))).toMatchObject({ before: [g('a', 0), g('b', 0)], after: [g('b', 20), g('a', 20)] });
  });

  it('does not join different items, labels or kinds', () => {
    expect(mergeCommands(move(0, 10, ['a']), move(10, 20, ['b']))).toBeNull();
    expect(mergeCommands(move(0, 10, ['a']), move(10, 20, ['a', 'b']))).toBeNull();
    expect(mergeCommands(move(0, 10, ['a'], 'Move'), move(10, 20, ['a'], 'Resize'))).toBeNull();
    expect(mergeCommands(move(0, 10), { type: 'add', label: 'Move', items: [], links: [] })).toBeNull();
  });

  it('joins typing into one edit, but not edits of different fields', () => {
    const t = (a: string, b: string): BoardCommand => ({ type: 'patch', label: 'Edit text', before: [{ id: 'a', text: a }], after: [{ id: 'a', text: b }] });
    expect(mergeCommands(t('', 'h'), t('h', 'hi'))).toEqual(t('', 'hi'));
    const c: BoardCommand = { type: 'patch', label: 'Edit text', before: [{ id: 'a', color: null }], after: [{ id: 'a', color: 'blue' }] };
    expect(mergeCommands(t('', 'h'), c)).toBeNull();
    const l = (a: string | null, b: string | null): BoardCommand => ({ type: 'linkpatch', label: 'Edit label', before: { id: 'l', label: a }, after: { id: 'l', label: b } });
    expect(mergeCommands(l(null, 'x'), l('x', 'xy'))).toEqual(l(null, 'xy'));
    expect(mergeCommands(l(null, 'x'), { type: 'linkpatch', label: 'Edit label', before: { id: 'other', label: 'x' }, after: { id: 'other', label: 'y' } })).toBeNull();
  });
});

describe('isNoop', () => {
  it('is true for a change that ended where it started', () => {
    expect(isNoop(move(5, 5))).toBe(true);
    expect(isNoop(move(5, 6))).toBe(false);
    expect(isNoop({ type: 'linkpatch', label: 'x', before: { id: 'l', label: 'a' }, after: { id: 'l', label: 'a' } })).toBe(true);
    expect(isNoop({ type: 'patch', label: 'x', before: [{ id: 'a', color: 'blue' }], after: [{ id: 'a', color: 'blue' }] })).toBe(true);
    expect(isNoop({ type: 'add', label: 'x', items: [], links: [] })).toBe(false);
  });
});

describe('createHistory', () => {
  it('undoes and redoes in order and reports what is possible', () => {
    const h = createHistory();
    expect([h.canUndo(), h.canRedo(), h.undoLabel(), h.undo(), h.redo()]).toEqual([false, false, null, null, null]);
    h.push(move(0, 1, ['a'], 'One'));
    h.push(move(0, 2, ['b'], 'Two'));
    expect([h.canUndo(), h.undoLabel(), h.canRedo()]).toEqual([true, 'Two', false]);
    expect(h.undo()!.label).toBe('Two');
    expect([h.undoLabel(), h.redoLabel(), h.canRedo()]).toEqual(['One', 'Two', true]);
    expect(h.undo()!.label).toBe('One');
    expect(h.undo()).toBeNull();
    expect(h.redo()!.label).toBe('One');
    expect(h.redo()!.label).toBe('Two');
    expect(h.redo()).toBeNull();
    expect(h.size()).toBe(2);
  });

  it('a new step clears the redo stack', () => {
    const h = createHistory();
    h.push(move(0, 1, ['a'], 'One'));
    h.undo();
    expect(h.canRedo()).toBe(true);
    h.push(move(0, 1, ['b'], 'Other'));
    expect(h.canRedo()).toBe(false);
    expect(h.redoLabel()).toBeNull();
  });

  it('is bounded: the oldest steps are dropped first', () => {
    const h = createHistory(3);
    for (let i = 0; i < 5; i++) h.push(move(0, 1, [`i${i}`], `Step ${i}`));
    expect(h.size()).toBe(3);
    expect([h.undo()!.label, h.undo()!.label, h.undo()!.label, h.undo()]).toEqual(['Step 4', 'Step 3', 'Step 2', null]);
    expect(HISTORY_LIMIT).toBe(100);
    const big = createHistory();
    for (let i = 0; i < 250; i++) big.push(move(0, 1, [`i${i}`], `Step ${i}`));
    expect(big.size()).toBe(100);
    expect(big.undoLabel()).toBe('Step 249');
  });

  it('coalesces a run of nudges or a drag into one step until it is sealed', () => {
    const h = createHistory();
    h.push(move(0, 10), { coalesce: true });
    h.push(move(10, 20), { coalesce: true });
    h.push(move(20, 30), { coalesce: true });
    expect(h.size()).toBe(1);
    h.seal(); // the drag ended, or the person paused
    h.push(move(30, 40), { coalesce: true });
    expect(h.size()).toBe(2);
    expect(h.undo()).toEqual(move(30, 40));
    expect(h.undo()).toEqual(move(0, 30));
    expect(h.undo()).toBeNull();
  });

  it('does not merge into a step that was pushed without coalescing, or after an undo, redo or other step', () => {
    const h = createHistory();
    h.push(move(0, 10)); // not coalescing: closed
    h.push(move(10, 20), { coalesce: true });
    expect(h.size()).toBe(2);
    h.push({ type: 'add', label: 'Add note', items: [note('n')], links: [] });
    h.push(move(20, 30), { coalesce: true });
    expect(h.size()).toBe(4);
    h.undo();
    h.redo();
    h.push(move(30, 40), { coalesce: true });
    expect(h.size()).toBe(5); // a fresh step after undo/redo
  });

  it('a coalesced step does not merge across different items', () => {
    const h = createHistory();
    h.push(move(0, 10, ['a']), { coalesce: true });
    h.push(move(0, 10, ['b']), { coalesce: true });
    expect(h.size()).toBe(2);
  });

  it('clear empties both stacks', () => {
    const h = createHistory();
    h.push(move(0, 1));
    h.undo();
    h.push(move(0, 2));
    h.clear();
    expect([h.canUndo(), h.canRedo(), h.size()]).toEqual([false, false, 0]);
  });

  it('can put a step back when applying it failed', () => {
    const h = createHistory();
    h.push(move(0, 1, ['a'], 'One'));
    const c = h.undo()!;
    h.unundo(c);
    expect([h.canUndo(), h.canRedo()]).toEqual([true, false]);
    const d = h.undo()!;
    h.redo();
    h.unredo(d);
    expect([h.canUndo(), h.canRedo()]).toEqual([false, true]);
  });
});

describe('geoOf', () => {
  it('snapshots the geometry of the listed items', () => {
    expect(geoOf([note('a'), note('b')], ['b'])).toEqual([{ id: 'b', x: 1, y: 2, width: 43, height: 44 }]);
  });
});
