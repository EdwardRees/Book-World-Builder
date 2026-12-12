import { describe, expect, it } from 'vitest';
import { ORNAMENT_MAX, ORNAMENT_MIN, cleanSize, effectiveSize } from './ornament';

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
