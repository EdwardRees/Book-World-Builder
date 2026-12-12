import { describe, expect, it } from 'vitest';
import { createOrnamentDrag, ornamentKey } from './ornamentResize';

function setup(start = 50, textWidth = 600) {
  const calls: Array<[number, boolean]> = [];
  let captured = false;
  const drag = createOrnamentDrag({ size: () => start, textWidth: () => textWidth, set: (s, c) => calls.push([s, c]) });
  const ev = (x: number, extra: object = {}) => ({ clientX: x, pointerId: 1, button: 0, currentTarget: { setPointerCapture: () => { captured = true; } }, stopPropagation() {}, preventDefault() {}, ...extra }) as unknown as PointerEvent;
  return { calls, drag, ev, captured: () => captured };
}

describe('createOrnamentDrag', () => {
  it('+60px over 600px raises the size by 20 points (handle tracks the pointer), live then one commit', () => {
    const { calls, drag, ev, captured } = setup();
    drag.down(ev(100));
    expect(captured()).toBe(true);
    drag.move(ev(160));
    expect(calls).toEqual([[70, false]]);
    drag.up(ev(160));
    expect(calls).toEqual([[70, false], [70, true]]);
  });
  it('clamps at 10 and 100', () => {
    const a = setup(95);
    a.drag.down(a.ev(0)); a.drag.move(a.ev(300)); a.drag.up(a.ev(300));
    expect(a.calls.at(-1)).toEqual([100, true]);
    const b = setup(15);
    b.drag.down(b.ev(300)); b.drag.move(b.ev(0)); b.drag.up(b.ev(0));
    expect(b.calls.at(-1)).toEqual([10, true]);
  });
  it('a 2px move never calls set', () => {
    const { calls, drag, ev } = setup();
    drag.down(ev(100)); drag.move(ev(102)); drag.up(ev(102));
    expect(calls).toEqual([]);
  });
  it('cancel restores the start size only if it moved', () => {
    const a = setup();
    a.drag.down(a.ev(0)); a.drag.move(a.ev(60)); a.drag.cancel();
    expect(a.calls.at(-1)).toEqual([50, true]);
    a.drag.up(a.ev(60)); // no longer dragging
    expect(a.calls).toHaveLength(2);
    const b = setup();
    b.drag.down(b.ev(0)); b.drag.move(b.ev(1)); b.drag.cancel();
    expect(b.calls).toEqual([]);
  });
  it('a zero or NaN text width keeps the start size, never NaN', () => {
    for (const w of [0, NaN]) {
      const { calls, drag, ev } = setup(50, w);
      drag.down(ev(0)); drag.move(ev(60)); drag.up(ev(60));
      expect(calls).toEqual([[50, false], [50, true]]);
    }
  });
  it('ignores a second pointer', () => {
    const { calls, drag, ev } = setup();
    drag.down(ev(0)); drag.move(ev(60, { pointerId: 2 })); drag.up(ev(60, { pointerId: 2 }));
    expect(calls).toEqual([]);
    drag.down(ev(0, { pointerId: 3 })); // already dragging
    drag.cancel();
  });
  it('ignores other pointers and non-primary buttons', () => {
    const { calls, drag, ev } = setup();
    drag.down(ev(0, { button: 2 })); drag.move(ev(60)); drag.up(ev(60));
    expect(calls).toEqual([]);
  });
});

describe('ornamentKey', () => {
  it('maps keys', () => {
    expect(ornamentKey('ArrowRight', false, 50)).toBe(51);
    expect(ornamentKey('ArrowUp', false, 50)).toBe(51);
    expect(ornamentKey('ArrowLeft', false, 50)).toBe(49);
    expect(ornamentKey('ArrowDown', false, 50)).toBe(49);
    expect(ornamentKey('ArrowRight', true, 50)).toBe(60);
    expect(ornamentKey('ArrowDown', true, 50)).toBe(40);
    expect(ornamentKey('Home', false, 50)).toBe(10);
    expect(ornamentKey('End', false, 50)).toBe(100);
    expect(ornamentKey('a', false, 50)).toBeNull();
  });
  it('clamps', () => {
    expect(ornamentKey('ArrowRight', true, 95)).toBe(100);
    expect(ornamentKey('ArrowLeft', true, 15)).toBe(10);
  });
});
