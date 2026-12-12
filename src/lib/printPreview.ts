// Pure helpers for the print page preview: zoom steps and the style that turns the print document into page-like
// frames in a script-free iframe. The preview is an approximation: pages are CSS columns of the text area, so
// breaks differ from what the print engine does (see README, "Print / PDF").
import type { PrintDocument } from '$lib/types';

export const ZOOMS = [50, 75, 100, 125, 150] as const;
export const DEFAULT_ZOOM_INDEX = 1;
export const clampZoomIndex = (i: number): number => Math.max(0, Math.min(ZOOMS.length - 1, Math.trunc(i) || 0));

/** CSS pixels (96 per inch) for millimetres. */
export const mmToPx = (mm: number): number => Math.round(((mm * 96) / 25.4) * 100) / 100;

export type Geometry = Pick<PrintDocument, 'page_w_mm' | 'page_h_mm' | 'margin_inner_mm' | 'margin_outer_mm' | 'margin_top_mm' | 'margin_bottom_mm'>;

/** Strip gap above and below the pages, in CSS pixels (before zoom). */
export const STRIP_PX = 12;

/** The tiled sheet declarations (one sheet per `pageW` with a thin edge line), `paper` being the sheet colour. */
export function sheetBackground(pageW: number, pageH: number, paper = '#fff'): string {
  return (
    `background-image: linear-gradient(90deg, ${paper} calc(100% - 3px), #bdbdbd 0); ` +
    `background-size: ${pageW}px ${pageH}px; background-repeat: repeat-x; background-position: 0 ${STRIP_PX}px;`
  );
}

/**
 * Screen-only style appended to the print document. Pages are columns: one column is the text area, the gap is both
 * side margins (inner and outer are averaged, so mirroring is not shown), and a tiled background draws the sheets.
 * Chapters and matter start a new column. Width and height values come from numbers only.
 */
export function previewStyle(g: Geometry, zoomPercent: number): string {
  const num = (v: number) => (Number.isFinite(v) ? Math.max(0, v) : 0);
  const w = mmToPx(num(g.page_w_mm));
  const h = mmToPx(num(g.page_h_mm));
  const side = mmToPx((num(g.margin_inner_mm) + num(g.margin_outer_mm)) / 2);
  const top = mmToPx(num(g.margin_top_mm));
  const textW = Math.max(20, +(w - 2 * side).toFixed(2));
  const textH = Math.max(20, +(h - top - mmToPx(num(g.margin_bottom_mm))).toFixed(2));
  const z = Math.max(25, Math.min(300, Math.round(zoomPercent))) / 100;
  return (
    `@media screen {` +
    `html { zoom: ${z}; background-color: #6b6b6b; ${sheetBackground(w, h)} min-height: ${h + 2 * STRIP_PX}px; } ` +
    `body { box-sizing: content-box; margin: ${STRIP_PX + top}px 0 ${STRIP_PX}px ${side}px; width: ${textW}px; height: ${textH}px; ` +
    `column-width: ${textW}px; column-gap: ${2 * side}px; column-fill: auto; overflow: visible; } ` +
    `div.pb-title, div.pb-toc, div.pb-copyright, div.pb-dedication, div.pb-epigraph, div.pb-chapter, div.pb-back { break-before: column; } ` +
    `}`
  );
}

/** The iframe document: the print document with the preview style added before `</head>`. */
export function previewDocument(doc: Pick<PrintDocument, 'html'> & Geometry, zoomPercent: number): string {
  const style = `<style>${previewStyle(doc, zoomPercent).replace(/<\/style/gi, '<\\/style')}</style>`;
  return doc.html.replace('</head>', () => style + '</head>');
}

/** Iframe height in CSS pixels for a zoom: one page strip plus room for the horizontal scrollbar. */
export function frameHeightPx(g: Geometry, zoomPercent: number): number {
  return Math.round((mmToPx(g.page_h_mm) + 2 * STRIP_PX) * (zoomPercent / 100)) + 24;
}

/**
 * Turns the current document of the print window into the print document and adds a toolbar that stays out of the
 * printout. Event listeners are attached after `document.open()` (which clears them). Returns the print button.
 */
export function mountPrintDocument(win: Window, html: string, onPrint: () => void): HTMLButtonElement {
  const d = win.document;
  d.open();
  d.write(html);
  d.close();
  const style = d.createElement('style');
  style.textContent =
    '@media print { #wf-print-bar { display: none !important; } } ' +
    '@media screen { body { padding-top: 3.2rem !important; } #wf-print-bar { position: fixed; top: 0; left: 0; right: 0; display: flex; gap: 0.8rem; align-items: center; ' +
    'padding: 0.5rem 1rem; background: #f2f2f2; color: #222; border-bottom: 1px solid #bbb; font: 14px system-ui, sans-serif; z-index: 10; } }';
  d.head.appendChild(style);
  const bar = d.createElement('div');
  bar.id = 'wf-print-bar';
  const btn = d.createElement('button');
  btn.type = 'button';
  btn.textContent = 'Print / Save as PDF…';
  btn.addEventListener('click', onPrint);
  const note = d.createElement('span');
  note.textContent = 'In the print dialog choose "Save as PDF". Pick the paper size that matches your trim size if asked.';
  bar.append(btn, note);
  d.body.prepend(bar);
  return btn;
}
