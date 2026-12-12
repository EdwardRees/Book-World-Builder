import { describe, expect, it } from 'vitest';
import { ORNAMENT_MAX, ORNAMENT_MIN, cleanSize, effectiveSize, ornamentBox } from './ornament';

describe('cleanSize', () => {
  it('keeps whole numbers 10 to 100', () => {
    expect([ORNAMENT_MIN, ORNAMENT_MAX]).toEqual([10, 100]);
    expect(cleanSize(10)).toBe(10);
    expect(cleanSize(100)).toBe(100);
    expect(cleanSize(55)).toBe(55);
  });
  it('drops anything else', () => {
    for (const v of [9, 101, 12.5, '40', null, NaN, undefined, 0, 500, Infinity, true]) expect(cleanSize(v)).toBeNull();
  });
});

describe('effectiveSize', () => {
  it('own beats the default', () => expect(effectiveSize(30, 60)).toBe(30));
  it('invalid own falls to the default', () => expect(effectiveSize('big', 60)).toBe(60));
  it('both invalid gives null', () => expect(effectiveSize(500, null)).toBeNull());
  it('uses the default when there is no own size', () => expect(effectiveSize(null, 45)).toBe(45));
});

describe('ornamentBox', () => {
  it('50% of a 400x600 box for a square picture', () => expect(ornamentBox(50, 1, 400, 600)).toEqual({ w: 200, h: 200 }));
  it('100% of a square is capped to a third of the height', () => expect(ornamentBox(100, 1, 400, 600)).toEqual({ w: 200, h: 200 }));
  it('a 1:5 tall picture is capped by height', () => {
    expect(ornamentBox(10, 0.2, 400, 600)).toEqual({ w: 40, h: 200 });
    const b = ornamentBox(50, 0.2, 400, 600);
    expect(b.h).toBeCloseTo(200);
    expect(b.w).toBeCloseTo(40);
  });
  it('a 5:1 wide picture at 100% fills the width', () => expect(ornamentBox(100, 5, 400, 600)).toEqual({ w: 400, h: 80 }));
  it('treats a bad aspect as 1', () => {
    expect(ornamentBox(50, 0, 400, 600)).toEqual({ w: 200, h: 200 });
    expect(ornamentBox(50, NaN, 400, 600)).toEqual({ w: 200, h: 200 });
    expect(ornamentBox(50, -2, 400, 600)).toEqual({ w: 200, h: 200 });
  });
});
