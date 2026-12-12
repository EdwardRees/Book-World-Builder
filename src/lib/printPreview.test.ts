// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { clampZoomIndex, frameHeightPx, mmToPx, mountPrintDocument, previewDocument, previewStyle, sheetBackground, STRIP_PX, ZOOMS } from './printPreview';

const g = { page_w_mm: 127, page_h_mm: 203.2, margin_inner_mm: 20, margin_outer_mm: 12, margin_top_mm: 18, margin_bottom_mm: 18 };

describe('printPreview', () => {
  it('converts millimetres to CSS pixels', () => {
    expect(mmToPx(25.4)).toBe(96);
    expect(mmToPx(0)).toBe(0);
  });
  it('clamps zoom indexes, including junk', () => {
    expect(clampZoomIndex(-3)).toBe(0);
    expect(clampZoomIndex(99)).toBe(ZOOMS.length - 1);
    expect(clampZoomIndex(NaN)).toBe(0);
  });
  it('sizes the page columns from the trim size and averaged margins', () => {
    const css = previewStyle(g, 100);
    expect(css).toContain(`background-size: ${mmToPx(127)}px ${mmToPx(203.2)}px`);
    expect(css).toContain(`column-width: ${(mmToPx(127) - 2 * mmToPx(16)).toFixed(2).replace(/\.?0+$/, '')}px`);
    expect(css).toContain('break-before: column');
    expect(css).toContain('zoom: 1;');
  });
  it('shares the sheet background and lets the paper colour change', () => {
    const w = mmToPx(127), h = mmToPx(203.2);
    expect(sheetBackground(w, h)).toBe(
      `background-image: linear-gradient(90deg, #fff calc(100% - 3px), #bdbdbd 0); background-size: ${w}px ${h}px; background-repeat: repeat-x; background-position: 0 ${STRIP_PX}px;`
    );
    expect(previewStyle(g, 100)).toContain(sheetBackground(w, h));
    const themed = sheetBackground(w, h, 'var(--bg)');
    expect(themed).toContain('var(--bg)');
    expect(themed).not.toContain('#fff');
  });
  it('survives zero, negative and non-finite geometry', () => {
    const css = previewStyle({ ...g, page_w_mm: NaN, margin_inner_mm: -5 }, 9999);
    expect(css).not.toContain('NaN');
    expect(css).toContain('zoom: 3;');
  });
  it('adds the preview style before the closing head tag only', () => {
    const d = previewDocument({ ...g, html: '<html><head><title>t</title></head><body>$& </head></body></html>' }, 75);
    expect(d.indexOf('@media screen')).toBeLessThan(d.indexOf('</head>'));
    expect(d).toContain('$& </head>');
  });
  it('grows the frame with the zoom', () => {
    expect(frameHeightPx(g, 150)).toBeGreaterThan(frameHeightPx(g, 50));
  });
  it('replaces the document, adds a print-hidden toolbar and wires the button', () => {
    const onPrint = vi.fn();
    const btn = mountPrintDocument(window, '<!doctype html><html><head><title>x</title></head><body><p>Book</p></body></html>', onPrint);
    expect(document.body.textContent).toContain('Book');
    expect(document.getElementById('wf-print-bar')).not.toBeNull();
    expect(document.head.textContent).toContain('@media print { #wf-print-bar { display: none');
    btn.click();
    expect(onPrint).toHaveBeenCalledTimes(1);
  });
});
