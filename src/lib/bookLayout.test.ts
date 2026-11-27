import { describe, expect, it } from 'vitest';
import { defaultLayout } from '$lib/testing/bookLayoutFixture';
import { FONTS, formatNumber, previewMetrics, sampleHeading, toRoman, toWords, TRIM_PRESETS, trimSize, validateLayout } from './bookLayout';

describe('validateLayout', () => {
  it('accepts the defaults', () => {
    expect(validateLayout(defaultLayout())).toEqual({});
  });
  it('reports each bad field under its own key', () => {
    const s = defaultLayout();
    s.margins.inner_mm = 2;
    s.body.font_size_pt = 40;
    s.body.line_height = 0.5;
    s.body.font_family = 'Comic Sans';
    s.scene_break_glyph = '';
    s.chapter.drop_mm = 500;
    s.matter.dedication.text = 'x'.repeat(1001);
    expect(Object.keys(validateLayout(s)).sort()).toEqual(['body.font_family', 'body.font_size_pt', 'body.line_height', 'chapter.drop_mm', 'margins.inner_mm', 'matter.dedication', 'scene_break_glyph']);
  });
  it('checks custom size ranges only for custom, and that margins leave room', () => {
    const s = defaultLayout();
    s.trim.width_mm = 5;
    expect(validateLayout(s)).toEqual({});
    s.trim.preset = 'custom';
    expect(validateLayout(s)['trim.width_mm']).toContain('between 90 and 300');
    s.trim.width_mm = 100;
    s.margins.inner_mm = 30;
    s.margins.outer_mm = 30;
    expect(validateLayout(s)['margins']).toContain('text width');
  });
  it('rejects no number with no title, glyphs that are too long and empty numeric fields', () => {
    const s = defaultLayout();
    s.chapter.number_format = 'none';
    s.chapter.show_title = false;
    s.scene_break_glyph = '123456789';
    (s.margins as { top_mm: number | null }).top_mm = null;
    const e = validateLayout(s);
    expect(e['chapter.show_title']).toContain('number or a title');
    expect(e['scene_break_glyph']).toContain('1 to 8');
    expect(e['margins.top_mm']).toContain('Top margin');
  });
});

describe('headings and numbers', () => {
  it('writes numbers in the chosen style', () => {
    expect(toRoman(1994)).toBe('MCMXCIV');
    expect(toRoman(0)).toBeNull();
    expect(toWords(21)).toBe('Twenty-One');
    expect(toWords(100)).toBeNull();
    expect(formatNumber(100, 'word')).toBe('100');
    expect(sampleHeading(5, 'The Long Table', 'number', true)).toBe('Chapter 5. The Long Table');
    expect(sampleHeading(5, 'The Long Table', 'word', true)).toBe('Chapter Five. The Long Table');
    expect(sampleHeading(5, 'The Long Table', 'roman', false)).toBe('Chapter V');
    expect(sampleHeading(5, 'The Long Table', 'none', true)).toBe('The Long Table');
  });
});

describe('presets and preview geometry', () => {
  it('has the documented presets and font whitelist', () => {
    expect(TRIM_PRESETS.map((t) => t.id)).toEqual(['pocket', 'digest', 'trade', 'royal', 'a5', 'letter', 'a4']);
    expect(FONTS.map((f) => f.name)).toContain('Garamond');
    const s = defaultLayout();
    s.trim.preset = 'a5';
    expect(trimSize(s)).toEqual({ w: 148, h: 210 });
  });
  it('scales margins and type from the page width', () => {
    const s = defaultLayout();
    const m = previewMetrics(s, 152);
    expect(m.pageH).toBeCloseTo(229);
    expect(m.padInner).toBeCloseTo(20);
    expect(m.fontPx).toBeCloseTo(11 * (25.4 / 72));
    expect(m.indentPx).toBeCloseTo(1.5 * m.fontPx);
    expect(m.gapPx).toBe(0);
    s.body.paragraph_style = 'spaced';
    expect(previewMetrics(s, 152).indentPx).toBe(0);
    expect(previewMetrics(s, 152).gapPx).toBeGreaterThan(0);
  });
});
