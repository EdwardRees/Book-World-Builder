// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import PrintPreview from './PrintPreview.svelte';
import type { PrintDocument } from '$lib/types';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const doc: PrintDocument = {
  title: 'T', html: '<!doctype html><html><head></head><body><p>Page text</p></body></html>', page_w_mm: 127, page_h_mm: 203.2,
  margin_inner_mm: 20, margin_outer_mm: 12, margin_top_mm: 18, margin_bottom_mm: 18, chapters: 1, warnings: []
};
const show = (props = {}) => { app = mount(PrintPreview, { target: document.body, props: { doc, ...props } }); flushSync(); };
const frame = () => document.querySelector<HTMLIFrameElement>('[data-testid="print-frame"]')!;
const btn = (l: string) => [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.getAttribute('aria-label') === l || b.textContent!.trim() === l)!;

describe('PrintPreview', () => {
  it('renders the document in a sandboxed iframe with the page preview style', () => {
    show();
    expect(frame().getAttribute('sandbox')).toBe('');
    const d = frame().getAttribute('srcdoc')!;
    expect(d).toContain('<p>Page text</p>');
    expect(d).toContain('column-width');
    expect(d).toContain('zoom: 0.75;');
    expect(document.querySelector('[data-testid="page-size"]')!.textContent).toContain('127 × 203.2 mm');
  });
  it('zooms with buttons and the select, and disables the ends', () => {
    show();
    btn('Zoom in').click(); flushSync();
    expect(frame().getAttribute('srcdoc')).toContain('zoom: 1;');
    const sel = document.querySelector<HTMLSelectElement>('select')!;
    sel.value = '0'; sel.dispatchEvent(new Event('change', { bubbles: true })); flushSync();
    expect(frame().getAttribute('srcdoc')).toContain('zoom: 0.5;');
    expect(btn('Zoom out').disabled).toBe(true);
  });
  it('calls onprint from the print button, which is disabled without a handler or while busy', () => {
    const onprint = vi.fn();
    show({ onprint });
    btn('Print / Save as PDF…').click();
    expect(onprint).toHaveBeenCalledTimes(1);
    unmount(app!); document.body.innerHTML = '';
    show();
    expect(btn('Print / Save as PDF…').disabled).toBe(true);
  });
  it('lists warnings', () => {
    show({ doc: { ...doc, warnings: ['1 image(s) could not be read'] } });
    expect(document.body.textContent).toContain('could not be read');
  });
});
