import { describe, expect, it } from 'vitest';
import { BUILTIN_THEMES } from './index';
import { contrastRatio, parseColor } from './contrast';
import { AA_TEXT, mix, suggestFromAccent } from './palette';
import { validateColor } from './validate';

const [light, dark, hc] = BUILTIN_THEMES;
const base = (t: typeof light) => ({ bg: t.variables['--bg'], fg: t.variables['--fg'], surface: t.variables['--surface'] });
const PICKS = ['#7a4fd6', '#ffea00', '#ff0000', '#00ff00', '#0000ff', '#888888', '#000000', '#ffffff', '#f4a261', '#2a9d8f', 'rgb(200 30 90)', '#abc'];

describe('suggestFromAccent', () => {
  it('keeps a pick that already passes, unchanged', () => {
    const s = suggestFromAccent({ pick: light.variables['--accent'], ...base(light) })!;
    expect(s.variables['--accent']).toBe('#7a4fd6');
    expect(s.adjusted).toBe(false);
  });
  it('darkens a too-pale pick on a light page and lightens a too-dark one on a dark page', () => {
    const l = suggestFromAccent({ pick: '#ffea00', ...base(light) })!;
    expect(l.adjusted).toBe(true);
    expect(parseColor(l.variables['--accent'])!.r).toBeLessThan(255);
    expect(contrastRatio(l.variables['--accent'], light.variables['--bg'])!).toBeGreaterThanOrEqual(AA_TEXT);
    const d = suggestFromAccent({ pick: '#220044', ...base(dark) })!;
    expect(d.adjusted).toBe(true);
    expect(contrastRatio(d.variables['--accent'], dark.variables['--bg'])!).toBeGreaterThanOrEqual(AA_TEXT);
  });
  it('every suggestion passes AA on the page, 3:1 on cards and 4.5:1 for text on the selection, for any pick and built-in theme', () => {
    for (const t of [light, dark, hc]) {
      for (const pick of PICKS) {
        const s = suggestFromAccent({ pick, ...base(t) })!;
        expect(s, `${t.id} ${pick}`).not.toBeNull();
        const v = s.variables;
        expect(contrastRatio(v['--accent'], t.variables['--bg'])!, `${t.id} ${pick} accent on page`).toBeGreaterThanOrEqual(AA_TEXT);
        expect(contrastRatio(t.variables['--bg'], v['--accent'])!, `${t.id} ${pick} label on accent`).toBeGreaterThanOrEqual(AA_TEXT);
        expect(contrastRatio(v['--accent'], t.variables['--surface'])!, `${t.id} ${pick} accent on cards`).toBeGreaterThanOrEqual(3);
        expect(contrastRatio(v['--m-character'], t.variables['--bg'])!, `${t.id} ${pick} mention`).toBeGreaterThanOrEqual(AA_TEXT);
        expect(contrastRatio(t.variables['--fg'], v['--accent-soft'])!, `${t.id} ${pick} text on selection`).toBeGreaterThanOrEqual(AA_TEXT);
        expect(s.ratios.accentOnPage).toBeGreaterThanOrEqual(AA_TEXT);
      }
    }
  });
  it('produces values the theme editor and the Rust loader accept', () => {
    const s = suggestFromAccent({ pick: 'rgb(200 30 90)', ...base(light) })!;
    for (const v of Object.values(s.variables)) {
      expect(v).toMatch(/^#[0-9a-f]{6}$/);
      expect(validateColor(v)).toBeNull();
    }
  });
  it('handles a mid-tone page by moving toward whichever of black or white contrasts more', () => {
    const s = suggestFromAccent({ pick: '#808080', bg: '#777777', fg: '#000000', surface: '#707070' })!;
    expect(contrastRatio(s.variables['--accent'], '#777777')!).toBeGreaterThanOrEqual(AA_TEXT);
  });
  it('works without a surface colour', () => {
    const s = suggestFromAccent({ pick: '#7a4fd6', bg: '#ffffff', fg: '#000000' })!;
    expect(s.ratios.accentOnCards).toBeNull();
    expect(s.ratios.accentOnPage).toBeGreaterThan(4.5);
  });
  it('is null when a colour cannot be parsed (named colours, empty, injection text)', () => {
    expect(suggestFromAccent({ pick: 'tomato', ...base(light) })).toBeNull();
    expect(suggestFromAccent({ pick: '', ...base(light) })).toBeNull();
    expect(suggestFromAccent({ pick: '#7a4fd6; x', ...base(light) })).toBeNull();
    expect(suggestFromAccent({ pick: '#7a4fd6', bg: 'hsl(0 0% 100%)', fg: '#000' })).toBeNull();
    expect(suggestFromAccent({ pick: '#7a4fd6', bg: '#fff', fg: 'red' })).toBeNull();
  });
  it('does not change its input and is deterministic', () => {
    const input = { pick: '#ffea00', ...base(light) };
    const copy = { ...input };
    expect(suggestFromAccent(input)).toEqual(suggestFromAccent(input));
    expect(input).toEqual(copy);
  });
});

describe('mix', () => {
  it('blends linearly and clamps at the ends', () => {
    expect(mix({ r: 0, g: 0, b: 0, a: 1 }, { r: 200, g: 100, b: 50, a: 1 }, 0.5)).toEqual({ r: 100, g: 50, b: 25, a: 1 });
    expect(mix({ r: 10, g: 20, b: 30, a: 1 }, { r: 200, g: 100, b: 50, a: 1 }, 0)).toEqual({ r: 10, g: 20, b: 30, a: 1 });
    expect(mix({ r: 10, g: 20, b: 30, a: 1 }, { r: 200, g: 100, b: 50, a: 1 }, 1)).toEqual({ r: 200, g: 100, b: 50, a: 1 });
  });
});
