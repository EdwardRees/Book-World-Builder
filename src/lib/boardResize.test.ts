// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { HANDLES, createResizeDrag, keyResize, resizeBox, sameBox, sizeSentence } from './boardResize';
import type { Box } from './boardResize';

const box: Box = { x: 100, y: 100, width: 200, height: 100 };

describe('resizeBox', () => {
  it('moves only the dragged edges and keeps the opposite side fixed', () => {
    expect(resizeBox(box, 'e', 30, 99)).toEqual({ x: 100, y: 100, width: 230, height: 100 });
    expect(resizeBox(box, 's', 99, 20)).toEqual({ x: 100, y: 100, width: 200, height: 120 });
    expect(resizeBox(box, 'w', -40, 99)).toEqual({ x: 60, y: 100, width: 240, height: 100 });
    expect(resizeBox(box, 'n', 99, -25)).toEqual({ x: 100, y: 75, width: 200, height: 125 });
    expect(resizeBox(box, 'se', 10, 20)).toEqual({ x: 100, y: 100, width: 210, height: 120 });
    expect(resizeBox(box, 'nw', 10, 20)).toEqual({ x: 110, y: 120, width: 190, height: 80 });
    expect(resizeBox(box, 'ne', 10, -20)).toEqual({ x: 100, y: 80, width: 210, height: 120 });
    expect(resizeBox(box, 'sw', -10, 20)).toEqual({ x: 90, y: 100, width: 210, height: 120 });
  });

  it('never goes below the minimum size and keeps the far edge in place', () => {
    const r = resizeBox(box, 'w', 500, 0);
    expect(r.width).toBe(40);
    expect(r.x + r.width).toBe(300);
    const t = resizeBox(box, 'n', 0, 900);
    expect(t.height).toBe(40);
    expect(t.y + t.height).toBe(200);
    expect(resizeBox(box, 'e', -500, 0).width).toBe(40);
    expect(resizeBox(box, 'se', -500, -500)).toMatchObject({ width: 40, height: 40 });
  });

  it('never goes above the maximum size', () => {
    expect(resizeBox(box, 'e', 99999, 0).width).toBe(2000);
    const r = resizeBox(box, 'w', -99999, 0);
    expect(r.width).toBe(2000);
    expect(r.x + r.width).toBe(300);
  });

  it('keeps the proportion on a corner, following the larger change', () => {
    expect(resizeBox(box, 'se', 100, 0, { lockAspect: true })).toEqual({ x: 100, y: 100, width: 300, height: 150 });
    expect(resizeBox(box, 'se', 0, 100, { lockAspect: true })).toEqual({ x: 100, y: 100, width: 400, height: 200 });
    // From the top-left the bottom-right corner stays put.
    const r = resizeBox(box, 'nw', -100, -50, { lockAspect: true });
    expect(r).toEqual({ x: 0, y: 50, width: 300, height: 150 });
    expect(r.x + r.width).toBe(300);
    expect(r.y + r.height).toBe(200);
  });

  it('scales around the centre line when an edge is dragged with the proportion locked', () => {
    expect(resizeBox(box, 'e', 100, 0, { lockAspect: true })).toEqual({ x: 100, y: 75, width: 300, height: 150 });
    expect(resizeBox(box, 's', 0, 100, { lockAspect: true })).toEqual({ x: 0, y: 100, width: 400, height: 200 });
  });

  it('keeps the proportion at the limits too', () => {
    const r = resizeBox(box, 'se', -900, -900, { lockAspect: true });
    expect(r.width / r.height).toBeCloseTo(2);
    expect(Math.min(r.width, r.height)).toBe(40);
    const big = resizeBox(box, 'se', 9999, 9999, { lockAspect: true });
    expect(big.width).toBe(2000);
    expect(big.height).toBe(1000);
  });

  it('works on a box that is already at the limits and rounds to whole numbers', () => {
    const thin: Box = { x: 0, y: 0, width: 40, height: 40 };
    expect(resizeBox(thin, 'se', -5, -5)).toEqual(thin);
    expect(resizeBox(box, 'e', 0.4, 0).width).toBe(200);
    expect(resizeBox(box, 'e', 0.6, 0).width).toBe(201);
  });

  it('handles every handle name', () => {
    expect(HANDLES).toHaveLength(8);
    for (const h of HANDLES) {
      const r = resizeBox(box, h, 10, 10);
      expect(Number.isFinite(r.x + r.y + r.width + r.height)).toBe(true);
    }
  });
});

describe('keyResize', () => {
  it('grows with Right and Down and shrinks with Left and Up, from the top-left corner', () => {
    expect(keyResize('ArrowRight', false, box)).toEqual({ x: 100, y: 100, width: 210, height: 100 });
    expect(keyResize('ArrowLeft', false, box)).toEqual({ x: 100, y: 100, width: 190, height: 100 });
    expect(keyResize('ArrowDown', true, box)).toEqual({ x: 100, y: 100, width: 200, height: 150 });
    expect(keyResize('ArrowUp', true, box)).toEqual({ x: 100, y: 100, width: 200, height: 50 });
    expect(keyResize('a', false, box)).toBeNull();
  });

  it('stops at the minimum and the maximum', () => {
    expect(keyResize('ArrowLeft', true, { x: 0, y: 0, width: 60, height: 60 })).toMatchObject({ width: 40 });
    expect(keyResize('ArrowRight', true, { x: 0, y: 0, width: 1990, height: 60 })).toMatchObject({ width: 2000 });
    expect(sameBox(keyResize('ArrowLeft', false, { x: 0, y: 0, width: 40, height: 40 })!, { x: 0, y: 0, width: 40, height: 40 })).toBe(true);
  });

  it('keeps the proportion for a locked item', () => {
    const r = keyResize('ArrowRight', false, box, { lockAspect: true })!;
    expect(r.width / r.height).toBeCloseTo(2.1 / 1.05);
    expect(r.width).toBe(210);
  });
});

describe('sizeSentence', () => {
  it('speaks whole numbers', () => {
    expect(sizeSentence('Alpha', { width: 210.4, height: 99.6 })).toBe('Alpha resized to 210 by 100');
  });
});

describe('createResizeDrag', () => {
  const ev = (type: string, x: number, y: number, extra: Partial<PointerEventInit> = {}) =>
    Object.assign(new MouseEvent(type, { clientX: x, clientY: y, button: 0, bubbles: true, ...extra }), { pointerId: 1 }) as unknown as PointerEvent;

  function setup(zoom = 1, lock = false) {
    const calls: [string, Box, boolean][] = [];
    const drag = createResizeDrag({
      box: (id) => (id === 'a' ? box : null), zoom: () => zoom, lock: () => lock,
      resize: (id, b, _e, commit) => calls.push([id, b, commit])
    });
    return { drag, calls };
  }

  it('resizes in board units, so zoom is respected, and commits on release', () => {
    const { drag, calls } = setup(2);
    drag.down(ev('pointerdown', 0, 0), 'a', 'se');
    drag.move(ev('pointermove', 1, 0)); // under the threshold
    expect(calls).toEqual([]);
    drag.move(ev('pointermove', 40, 20));
    drag.up(ev('pointerup', 40, 20));
    expect(calls).toEqual([['a', { x: 100, y: 100, width: 220, height: 110 }, false], ['a', { x: 100, y: 100, width: 220, height: 110 }, true]]);
    expect(drag.active()).toBe(false);
  });

  it('Shift, or a lock from the host, keeps the proportions', () => {
    const { drag, calls } = setup();
    drag.down(ev('pointerdown', 0, 0), 'a', 'se');
    drag.move(ev('pointermove', 100, 0, { shiftKey: true }));
    expect(calls[0][1]).toEqual({ x: 100, y: 100, width: 300, height: 150 });
    drag.up(ev('pointerup', 100, 0));
    const locked = setup(1, true);
    locked.drag.down(ev('pointerdown', 0, 0), 'a', 'e');
    locked.drag.move(ev('pointermove', 100, 0));
    expect(locked.calls[0][1].height).toBe(150);
  });

  it('commits where the drag got to when it is cancelled, and ignores a missing item or the wrong button', () => {
    const { drag, calls } = setup();
    drag.down(ev('pointerdown', 0, 0, { button: 2 }), 'a', 'se');
    drag.down(ev('pointerdown', 0, 0), 'gone', 'se');
    expect(drag.active()).toBe(false);
    drag.down(ev('pointerdown', 0, 0), 'a', 'e');
    drag.move(ev('pointermove', 10, 0));
    drag.cancel();
    expect(calls.at(-1)).toEqual(['a', { x: 100, y: 100, width: 210, height: 100 }, true]);
    expect(drag.active()).toBe(false);
  });

  it('lets the caller adjust the box (snapping) unless proportions are locked', () => {
    const adjust = vi.fn((b: Box) => ({ ...b, width: 250 }));
    const calls: Box[] = [];
    const drag = createResizeDrag({ box: () => box, zoom: () => 1, lock: () => false, resize: (_i, b) => calls.push(b) }, adjust);
    drag.down(ev('pointerdown', 0, 0), 'a', 'e');
    drag.move(ev('pointermove', 10, 0));
    expect(calls[0].width).toBe(250);
    drag.move(ev('pointermove', 20, 0, { shiftKey: true }));
    expect(adjust).toHaveBeenCalledTimes(1);
  });
});
