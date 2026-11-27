// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { MAX_COORD } from './boards';
import { createLayoutSaver, createNodeDrag, fitRect, keyMove, moveSentence, pointsBounds, positionMap, toPositions } from './viewLayout';
import type { NodePosition } from './types';

describe('saved positions', () => {
  it('turns rows into a map and drops anything that is not a sane number', () => {
    const rows: NodePosition[] = [
      { node_key: 'a', x: 1, y: 2 }, { node_key: 'b', x: Number.NaN, y: 0 }, { node_key: 'c', x: 0, y: Infinity },
      { node_key: 'd', x: MAX_COORD + 1, y: 0 }, { node_key: 'e', x: -MAX_COORD, y: MAX_COORD }
    ];
    expect([...positionMap(rows).keys()]).toEqual(['a', 'e']);
  });
  it('turns a map back into rows in key order', () => {
    expect(toPositions(new Map([['b', { x: 1, y: 2 }], ['a', { x: 3, y: 4 }]]))).toEqual([{ node_key: 'a', x: 3, y: 4 }, { node_key: 'b', x: 1, y: 2 }]);
  });
});

describe('keyboard steps', () => {
  it('moves by the small step, the large step with Shift, and ignores other keys', () => {
    expect(keyMove('ArrowRight', false, { x: 5, y: 5 })).toEqual({ x: 15, y: 5 });
    expect(keyMove('ArrowUp', false, { x: 5, y: 5 })).toEqual({ x: 5, y: -5 });
    expect(keyMove('ArrowLeft', true, { x: 0, y: 0 })).toEqual({ x: -50, y: 0 });
    expect(keyMove('ArrowDown', true, { x: 0, y: 0 })).toEqual({ x: 0, y: 50 });
    expect(keyMove('a', false, { x: 0, y: 0 })).toBeNull();
    expect(keyMove('Enter', true, { x: 0, y: 0 })).toBeNull();
  });
  it('stays inside the coordinate limits', () => {
    expect(keyMove('ArrowRight', true, { x: MAX_COORD - 10, y: 0 })).toEqual({ x: MAX_COORD, y: 0 });
    expect(keyMove('ArrowUp', true, { x: 0, y: -MAX_COORD })).toEqual({ x: 0, y: -MAX_COORD });
  });
  it('announces whole numbers', () => {
    expect(moveSentence('Mira', 120.4, 339.6)).toBe('Mira moved to 120, 340');
  });
});

describe('fitting the view', () => {
  it('centres the rectangle and zooms to fit, never beyond the maximum', () => {
    const v = fitRect({ x: 0, y: 0, w: 1000, h: 500 }, { width: 600, height: 400 }, 20);
    expect(v.cx).toBe(500);
    expect(v.cy).toBe(250);
    expect(v.zoom).toBeCloseTo(0.56, 2);
    expect(fitRect({ x: 0, y: 0, w: 10, h: 10 }, { width: 600, height: 400 }).zoom).toBe(1.5);
  });
  it('falls back to the default for nothing to show or a stage with no size', () => {
    expect(fitRect(null, { width: 600, height: 400 })).toEqual({ zoom: 1, cx: 0, cy: 0 });
    expect(fitRect({ x: 10, y: 20, w: 100, h: 100 }, { width: 0, height: 0 })).toEqual({ zoom: 1, cx: 60, cy: 70 });
  });
  it('measures the bounds of points', () => {
    expect(pointsBounds([])).toBeNull();
    expect(pointsBounds([{ x: 0, y: 10 }, { x: 100, y: 50 }], 5)).toEqual({ x: -5, y: 5, w: 110, h: 50 });
  });
});

describe('the debounced saver', () => {
  it('sends the latest position of each node in one batch after a pause', async () => {
    vi.useFakeTimers();
    const send = vi.fn(async () => {});
    const q = createLayoutSaver(send, 400);
    q.set('a', 1, 1); q.set('a', 2, 2); q.set('b', 3, 3);
    expect(send).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(500);
    expect(send).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledWith([{ node_key: 'a', x: 2, y: 2 }, { node_key: 'b', x: 3, y: 3 }]);
    vi.useRealTimers();
  });
  it('flush sends at once, cancel drops what is waiting, and a failed send is retried', async () => {
    const send = vi.fn(async (_p: NodePosition[]) => {});
    const q = createLayoutSaver(send, 10_000);
    q.set('a', 1, 1);
    await q.flush();
    expect(send).toHaveBeenCalledTimes(1);
    q.set('b', 1, 1);
    q.cancel();
    await q.flush();
    expect(send).toHaveBeenCalledTimes(1);
    send.mockRejectedValueOnce(new Error('disk full'));
    q.set('c', 5, 5);
    await expect(q.flush()).rejects.toThrow('disk full');
    await q.flush();
    expect(send).toHaveBeenLastCalledWith([{ node_key: 'c', x: 5, y: 5 }]);
  });
});

describe('pointer drag', () => {
  const ev = (type: string, x: number, y: number, over: { button?: number; pointerId?: number } = {}) =>
    Object.assign(new MouseEvent(type, { clientX: x, clientY: y, button: over.button ?? 0, bubbles: true }), { pointerId: over.pointerId ?? 1 }) as unknown as PointerEvent;
  function setup(zoom = 1) {
    const moves: [string, number, number, boolean][] = [];
    const clicks: string[] = [];
    const drag = createNodeDrag({ pos: (id) => (id === 'a' ? { x: 100, y: 100 } : null), zoom: () => zoom, move: (...m) => moves.push(m), click: (id) => clicks.push(id) });
    return { drag, moves, clicks };
  }

  it('moves in world units (pixels divided by zoom) and commits on release', () => {
    const { drag, moves, clicks } = setup(2);
    drag.down(ev('pointerdown', 10, 10), 'a');
    drag.move(ev('pointermove', 50, 30));
    drag.up(ev('pointerup', 50, 30));
    expect(moves).toEqual([['a', 120, 110, false], ['a', 120, 110, true]]);
    expect(clicks).toEqual([]);
    expect(drag.active()).toBe(false);
  });
  it('a press without real movement is a click, not a move', () => {
    const { drag, moves, clicks } = setup();
    drag.down(ev('pointerdown', 10, 10), 'a');
    drag.move(ev('pointermove', 12, 11));
    drag.up(ev('pointerup', 12, 11));
    expect(moves).toEqual([]);
    expect(clicks).toEqual(['a']);
  });
  it('ignores other buttons, unknown nodes and other pointers', () => {
    const { drag, moves } = setup();
    drag.down(ev('pointerdown', 0, 0, { button: 2 }), 'a');
    drag.down(ev('pointerdown', 0, 0), 'ghost');
    expect(drag.active()).toBe(false);
    drag.down(ev('pointerdown', 0, 0), 'a');
    drag.move(ev('pointermove', 100, 100, { pointerId: 2 }));
    expect(moves).toEqual([]);
  });
  it('captures the pointer and stops the event so the stage does not pan', () => {
    const { drag } = setup();
    const target = document.createElement('div');
    target.setPointerCapture = vi.fn();
    const e = ev('pointerdown', 0, 0);
    const stop = vi.spyOn(e, 'stopPropagation');
    Object.defineProperty(e, 'currentTarget', { value: target });
    drag.down(e, 'a');
    expect(target.setPointerCapture).toHaveBeenCalledWith(1);
    expect(stop).toHaveBeenCalled();
  });
  it('a cancelled gesture keeps where the node got to', () => {
    const { drag, moves } = setup();
    drag.down(ev('pointerdown', 0, 0), 'a');
    drag.move(ev('pointermove', 30, 0));
    drag.cancel(ev('pointercancel', 30, 0));
    expect(moves.at(-1)).toEqual(['a', 130, 100, true]);
    expect(drag.active()).toBe(false);
  });
  it('never drags past the coordinate limits', () => {
    const { drag, moves } = setup();
    drag.down(ev('pointerdown', 0, 0), 'a');
    drag.move(ev('pointermove', 1e9, -1e9));
    expect(moves[0]).toEqual(['a', MAX_COORD, -MAX_COORD, false]);
  });
});
