// Pure geometry for the paged Read view: page size, text area, column stride and zoom, all in CSS pixels.
import { fontCss, trimSize } from '$lib/bookLayout';
import { mmToPx, STRIP_PX, ZOOMS } from '$lib/printPreview';
import type { BookLayoutSettings } from '$lib/types';

export interface ReaderGeometry { pageW: number; pageH: number; side: number; top: number; bottom: number; textW: number; textH: number; gap: number }
export type ReadMode = 'book' | 'reference';
export const READ_ZOOMS: readonly number[] = ZOOMS;

const n = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) ? Math.max(0, v) : 0);

/** Pages are columns of the text area; the gap is both side margins (inner and outer averaged). */
export function readerGeometry(s: BookLayoutSettings): ReaderGeometry {
  const { w, h } = trimSize(s);
  const pageW = mmToPx(n(w));
  const pageH = mmToPx(n(h));
  const side = mmToPx((n(s.margins.inner_mm) + n(s.margins.outer_mm)) / 2);
  const top = mmToPx(n(s.margins.top_mm));
  const bottom = mmToPx(n(s.margins.bottom_mm));
  return {
    pageW, pageH, side, top, bottom,
    textW: Math.max(20, +(pageW - 2 * side).toFixed(2)),
    textH: Math.max(20, +(pageH - top - bottom).toFixed(2)),
    gap: 2 * side
  };
}

/** Declarations for the reading body: font, size, leading and the book's paragraph fallback. */
export function bodyCss(s: BookLayoutSettings): string {
  const px = +((n(s.body.font_size_pt) * 96) / 72).toFixed(2);
  const indent = s.body.paragraph_style === 'indent' ? '1.5em' : '0';
  const gap = s.body.paragraph_style === 'spaced' ? '0.8em' : '0';
  return `font-family:${fontCss(s.body.font_family)};font-size:${px}px;line-height:${n(s.body.line_height)};--book-indent:${indent};--book-gap:${gap};`;
}

export const pageStride = (g: ReaderGeometry): number => g.textW + g.gap;

export function pageCountFor(scrollWidth: number, g: ReaderGeometry): number {
  return Math.max(1, Math.round((n(scrollWidth) + g.gap) / pageStride(g)));
}

export function pageFromScroll(scrollLeft: number, g: ReaderGeometry): number {
  return Math.round(n(scrollLeft) / pageStride(g));
}

export const scrollForPage = (page: number, g: ReaderGeometry): number => n(page) * pageStride(g);

/** Zoom percent as a scale factor; anything unusable counts as 100%. */
export const zoomScale = (zoom: number): number => (Number.isFinite(zoom) && zoom > 0 ? zoom / 100 : 1);

/** The viewport's scrollLeft for a page when the strip is drawn scaled by `zoom` percent (transform, not CSS zoom). */
export const viewportScrollForPage = (page: number, g: ReaderGeometry, zoom: number): number => scrollForPage(page, g) * zoomScale(zoom);

/** The nearest page for a viewport scrollLeft in scaled pixels. */
export const pageFromViewportScroll = (scrollLeft: number, g: ReaderGeometry, zoom: number): number =>
  pageFromScroll(n(scrollLeft) / zoomScale(zoom), g);

export function clampPage(page: number, pages: number): number {
  return Math.max(0, Math.min(Math.max(1, Math.trunc(n(pages))) - 1, Math.trunc(Number.isFinite(page) ? page : 0)));
}

/** Zoom percent that fits a page strip in the viewport height, clamped to 25..150. */
export function fitZoom(viewportHeightPx: number, g: ReaderGeometry): number {
  const z = Math.floor((n(viewportHeightPx) / (g.pageH + 2 * STRIP_PX)) * 100);
  return Math.max(25, Math.min(150, z));
}

export const parseReadMode = (v: string | undefined | null): ReadMode => (v === 'reference' ? 'reference' : 'book');
