import { describe, expect, it } from 'vitest';
import { parseHomeView, spineColors } from './bookshelf';
import { contrastRatio } from './themes/contrast';

describe('parseHomeView', () => {
  it('keeps manage', () => {
    expect(parseHomeView('manage')).toBe('manage');
  });
  it('falls back to shelf', () => {
    for (const v of [undefined, null, '', 'cards', 'SHELF', 'shelf']) expect(parseHomeView(v)).toBe('shelf');
  });
});

describe('spineColors', () => {
  it('is deterministic', () => {
    expect(spineColors('book-1')).toEqual(spineColors('book-1'));
  });
  it('varies between ids', () => {
    const bgs = new Set(Array.from({ length: 20 }, (_, i) => spineColors(`id-${i}`).bg));
    expect(bgs.size).toBeGreaterThanOrEqual(5);
  });
  it('always has readable text on a hex background', () => {
    for (let i = 0; i < 200; i++) {
      const { bg, fg } = spineColors(`generated-${i}-${i * 7919}`);
      expect(bg).toMatch(/^#[0-9a-f]{6}$/);
      expect(fg).toMatch(/^#[0-9a-f]{6}$/);
      expect(contrastRatio(fg, bg)!).toBeGreaterThanOrEqual(4.5);
    }
  });
});
