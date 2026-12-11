import { describe, expect, it } from 'vitest';
import { FONTS } from './bookLayout';
import { mmToPx, STRIP_PX } from './printPreview';
import { bodyCss, clampPage, fitZoom, pageCountFor, pageFromScroll, pageStride, parseReadMode, readerGeometry, READ_ZOOMS, scrollForPage, viewportScrollForPage, pageFromViewportScroll } from './readerPages';
import type { BookLayoutSettings } from './types';

const settings = (over: Partial<BookLayoutSettings['body']> = {}): BookLayoutSettings =>
  ({
    trim: { preset: 'custom', width_mm: 152, height_mm: 229 },
    margins: { inner_mm: 20, outer_mm: 15, top_mm: 18, bottom_mm: 20 },
    body: { font_family: FONTS[0].name, font_size_pt: 11, line_height: 1.4, paragraph_style: 'indent', ...over }
  }) as BookLayoutSettings;

describe('readerPages', () => {
  const g = readerGeometry(settings());
  it('derives the page geometry from the layout', () => {
    expect(g.pageW).toBe(mmToPx(152));
    expect(g.pageH).toBe(mmToPx(229));
    expect(g.side).toBe(mmToPx(17.5));
    expect(g.gap).toBe(2 * g.side);
    expect(g.textW).toBeCloseTo(g.pageW - 2 * g.side, 2);
    expect(g.top).toBe(mmToPx(18));
    expect(g.bottom).toBe(mmToPx(20));
    expect(g.textH).toBeCloseTo(g.pageH - g.top - g.bottom, 2);
  });
  it('treats non-finite settings as zero', () => {
    const s = settings();
    s.margins.inner_mm = NaN;
    expect(Number.isFinite(readerGeometry(s).side)).toBe(true);
  });
  it('counts pages from the scroll width', () => {
    expect(pageCountFor(0, g)).toBe(1);
    expect(pageCountFor(NaN, g)).toBe(1);
    expect(pageCountFor(3 * g.textW + 2 * g.gap, g)).toBe(3);
  });
  it('maps pages to scroll positions and back', () => {
    expect(pageStride(g)).toBe(g.textW + g.gap);
    expect(scrollForPage(2, g)).toBe(2 * pageStride(g));
    expect(pageFromScroll(scrollForPage(2, g), g)).toBe(2);
    expect(pageFromScroll(pageStride(g) * 1.4, g)).toBe(1);
    expect(pageFromScroll(pageStride(g) * 1.6, g)).toBe(2);
    expect(pageFromScroll(NaN, g)).toBe(0);
    expect(pageFromScroll(-50, g)).toBe(0);
  });
  it('clamps pages', () => {
    expect(clampPage(9, 3)).toBe(2);
    expect(clampPage(-1, 3)).toBe(0);
    expect(clampPage(0, 0)).toBe(0);
  });
  it('builds the body css', () => {
    const css = bodyCss(settings());
    expect(css).toContain('font-size:14.67px');
    expect(css).toContain('line-height:1.4');
    expect(css).toContain('--book-indent:1.5em');
    expect(css).toContain('--book-gap:0');
    expect(css).not.toContain('--book-gap:0.8em');
    const spaced = bodyCss(settings({ paragraph_style: 'spaced' }));
    expect(spaced).toContain('--book-gap:0.8em');
    expect(spaced).toContain('--book-indent:0;');
    expect(bodyCss(settings({ font_family: 'Nope' }))).toContain('font-family:serif');
  });
  it('fits the zoom and clamps it', () => {
    expect(fitZoom(1, g)).toBe(25);
    expect(fitZoom(100000, g)).toBe(150);
    expect(fitZoom(NaN, g)).toBe(25);
    const mid = fitZoom(600, g);
    expect(mid).toBe(Math.floor((600 / (g.pageH + 2 * STRIP_PX)) * 100));
  });
  it('offers zoom steps from 50 to 150', () => {
    expect(READ_ZOOMS[0]).toBe(50);
    expect(READ_ZOOMS[READ_ZOOMS.length - 1]).toBe(150);
  });
  it('parses the read mode', () => {
    expect(parseReadMode('reference')).toBe('reference');
    expect(parseReadMode('x')).toBe('book');
    expect(parseReadMode(undefined)).toBe('book');
    expect(parseReadMode(null)).toBe('book');
  });
  it('converts pages to and from the scaled viewport scroll position', () => {
    const s = pageStride(g);
    expect(viewportScrollForPage(2, g, 100)).toBe(2 * s);
    expect(viewportScrollForPage(2, g, 150)).toBeCloseTo(3 * s);
    expect(viewportScrollForPage(1, g, 50)).toBeCloseTo(s / 2);
    expect(pageFromViewportScroll(3 * s, g, 150)).toBe(2);
    expect(pageFromViewportScroll(s / 2, g, 50)).toBe(1);
    expect(pageFromViewportScroll(1.4 * s, g, 100)).toBe(1);
    for (const bad of [0, -10, NaN, Infinity]) {
      expect(viewportScrollForPage(1, g, bad)).toBe(s);
      expect(pageFromViewportScroll(s, g, bad)).toBe(1);
    }
  });
});
