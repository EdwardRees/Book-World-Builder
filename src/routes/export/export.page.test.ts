// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';

const api = vi.hoisted(() => ({
  getBookLayout: vi.fn(async () => ({ saved: true })),
  imagesMissingAlt: vi.fn(async () => [] as unknown[]),
  exportDocx: vi.fn(),
  exportOdt: vi.fn(),
  exportEpub: vi.fn(),
  epubPreview: vi.fn(),
  printDocument: vi.fn(),
  openPrintWindow: vi.fn()
}));
const chapters = [
  { id: 'c1', kind: 'chapter', number_label: '1', title: 'One', word_count: 10 },
  { id: 'c2', kind: 'chapter', number_label: '2', title: 'Two', word_count: 20 }
];
const store = vi.hoisted(() => ({
  manuscript: {
    book: { book_id: 'b1', title: 'The Tide' },
    chapters: [] as unknown[],
    flush: vi.fn(async () => {}),
    open: vi.fn(async () => {})
  },
  chapterLabel: (c: { number_label: string; title: string }) => `Chapter ${c.number_label}. ${c.title}`
}));
store.manuscript.chapters = chapters;
const saveDialog = vi.hoisted(() => vi.fn());
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/stores/manuscript.svelte', () => store);
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ save: saveDialog }));
import Page from './+page.svelte';

let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 8; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const button = (t: string) => [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent!.trim().startsWith(t));
const radio = (name: string) => document.querySelector<HTMLInputElement>(`input[name="format"][value="${name}"]`)!;
const pick = async (v: string) => { radio(v).click(); await settle(); };
const ok = { saved: true, path: '/tmp/The Tide.epub', bytes: 2048, chapters: 2, missing_alt: [], warnings: [] };

beforeEach(async () => {
  api.exportDocx.mockReset().mockResolvedValue({ ...ok, path: '/tmp/The Tide.docx' });
  api.imagesMissingAlt.mockReset().mockResolvedValue([]);
  api.exportOdt.mockReset().mockResolvedValue({ ...ok, path: '/tmp/The Tide.odt' });
  api.exportEpub.mockReset().mockResolvedValue(ok);
  api.epubPreview.mockReset().mockResolvedValue({ css: 'p{margin:0}', pages: [
    { id: 'chapter001', kind: 'chapter', title: 'Chapter 1. One', html: '<p>Hello</p>' },
    { id: 'chapter002', kind: 'chapter', title: 'Chapter 2. Two', html: '<p>World</p>' }
  ] });
  api.printDocument.mockReset().mockResolvedValue({ title: 'The Tide', html: '<!doctype html><html><head></head><body><p>Printed</p></body></html>', page_w_mm: 127, page_h_mm: 203.2,
    margin_inner_mm: 20, margin_outer_mm: 12, margin_top_mm: 18, margin_bottom_mm: 18, chapters: 2, warnings: [] });
  api.openPrintWindow.mockReset().mockResolvedValue(undefined);
  saveDialog.mockReset().mockResolvedValue('/tmp/The Tide');
  app = mount(Page, { target: document.body });
  await settle();
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

describe('export page formats', () => {
  it('defaults to Word and shows the Word-only options', () => {
    expect(radio('docx').checked).toBe(true);
    expect(document.querySelector('input[name="notes"]')).not.toBeNull();
    expect(button('Preview in e-reader')).toBeUndefined();
  });

  it('exports Word through exportDocx', async () => {
    button('Export')!.click();
    await settle();
    expect(saveDialog.mock.calls[0][0].defaultPath).toBe('The Tide.docx');
    expect(api.exportDocx).toHaveBeenCalledOnce();
    expect(api.exportEpub).not.toHaveBeenCalled();
    expect(api.exportDocx.mock.calls[0][1]).toBe('/tmp/The Tide.docx');
  });

  it('exports EPUB through exportEpub with the .epub extension, hiding Word options', async () => {
    await pick('epub');
    expect(document.querySelector('input[name="notes"]')).toBeNull();
    expect(document.querySelector('input[name="layout"]')).toBeNull();
    expect(document.body.textContent).toContain('reflowable EPUB 3');
    button('Export')!.click();
    await settle();
    expect(saveDialog.mock.calls[0][0].defaultPath).toBe('The Tide.epub');
    expect(saveDialog.mock.calls[0][0].filters[0].extensions).toEqual(['epub']);
    expect(api.exportEpub).toHaveBeenCalledWith('b1', '/tmp/The Tide.epub', { chapter_ids: null, allow_missing_alt: false });
    expect(api.exportDocx).not.toHaveBeenCalled();
    expect(document.body.textContent).toContain('Saved');
  });

  it('exports ODT through exportOdt with the .odt extension, keeping the Word options', async () => {
    await pick('odt');
    expect(document.querySelector('input[name="notes"]')).not.toBeNull();
    expect(document.querySelector('input[name="layout"]')).not.toBeNull();
    expect(document.body.textContent).toContain('OpenDocument Text');
    expect(document.body.textContent).toContain('Update Index');
    button('Export')!.click();
    await settle();
    expect(saveDialog.mock.calls[0][0].defaultPath).toBe('The Tide.odt');
    expect(saveDialog.mock.calls[0][0].filters[0].extensions).toEqual(['odt']);
    expect(api.exportOdt).toHaveBeenCalledOnce();
    expect(api.exportOdt.mock.calls[0][0]).toBe('b1');
    expect(api.exportOdt.mock.calls[0][1]).toBe('/tmp/The Tide.odt');
    expect(api.exportOdt.mock.calls[0][2]).toMatchObject({ chapter_ids: null, layout: 'book', notes: 'drop', allow_missing_alt: false });
    expect(api.exportDocx).not.toHaveBeenCalled();
    expect(api.exportEpub).not.toHaveBeenCalled();
    expect(document.body.textContent).toContain('Saved');
  });

  it('blocks ODT export on missing alt text like Word and EPUB', async () => {
    api.imagesMissingAlt.mockResolvedValue([{ chapter_id: 'c1', chapter_kind: 'chapter', chapter_number_label: '1', chapter_title: 'One', asset_id: 'a1', file_name: 'x.png', count: 1, reason: 'no_alt' }]);
    app && unmount(app);
    document.body.innerHTML = '';
    app = mount(Page, { target: document.body });
    await settle();
    await pick('odt');
    expect(button('Export')!.disabled).toBe(true);
    expect(document.body.textContent).toContain('Images missing alt text');
  });

  it('sends only the ticked chapters', async () => {
    await pick('epub');
    document.querySelectorAll<HTMLInputElement>('.checks input')[1].click();
    await settle();
    button('Export')!.click();
    await settle();
    expect(api.exportEpub.mock.calls[0][2].chapter_ids).toEqual(['c1']);
  });

  it('shows an error when the export fails', async () => {
    api.exportEpub.mockRejectedValue('The folder for the export does not exist.');
    await pick('epub');
    button('Export')!.click();
    await settle();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('folder for the export');
  });

  it('opens the e-reader preview from the same chapters and closes it when the selection changes', async () => {
    await pick('epub');
    button('Preview in e-reader')!.click();
    await settle();
    expect(api.epubPreview).toHaveBeenCalledWith('b1', null);
    const frame = document.querySelector<HTMLIFrameElement>('iframe')!;
    expect(frame.getAttribute('sandbox')).toBe('');
    expect(frame.getAttribute('srcdoc')).toContain('<p>Hello</p>');
    document.querySelectorAll<HTMLInputElement>('.checks input')[0].click();
    await settle();
    expect(document.querySelector('iframe')).toBeNull();
  });

  it('previews the print pages and opens the print window with the same options, without the save dialog', async () => {
    await pick('pdf');
    expect(document.body.textContent).toContain('The app does not write the PDF itself');
    button('Show page preview')!.click();
    await settle();
    expect(api.printDocument).toHaveBeenCalledWith('b1', { chapter_ids: null, toc: true, page_numbers: true });
    expect(document.querySelector<HTMLIFrameElement>('iframe')!.getAttribute('srcdoc')).toContain('<p>Printed</p>');
    document.querySelector<HTMLInputElement>('input[type="checkbox"]:not(.checks input)')!.click();
    await settle();
    expect(document.querySelector('iframe')).toBeNull();
    button('Print / Save as PDF')!.click();
    await settle();
    expect(api.openPrintWindow).toHaveBeenCalledTimes(1);
    expect(api.openPrintWindow.mock.calls[0][1].toc).toBe(false);
    expect(saveDialog).not.toHaveBeenCalled();
  });

  it('does not block printing on missing alt text', async () => {
    api.imagesMissingAlt.mockResolvedValue([{ chapter_id: 'c1', chapter_kind: 'chapter', chapter_number_label: '1', chapter_title: 'One', asset_id: 'a', file_name: 'x.png', count: 1, reason: 'no_alt' }]);
    app && unmount(app);
    document.body.innerHTML = '';
    app = mount(Page, { target: document.body });
    await settle();
    await pick('pdf');
    expect(button('Print / Save as PDF')!.disabled).toBe(false);
    expect(document.body.textContent).not.toContain('Images missing alt text');
    api.imagesMissingAlt.mockResolvedValue([]);
  });
});
