// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';

const api = vi.hoisted(() => ({
  getBookLayout: vi.fn(async () => ({ saved: true })),
  imagesMissingAlt: vi.fn(async () => [] as unknown[]),
  exportDocx: vi.fn(),
  exportEpub: vi.fn(),
  epubPreview: vi.fn()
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
  api.exportEpub.mockReset().mockResolvedValue(ok);
  api.epubPreview.mockReset().mockResolvedValue({ css: 'p{margin:0}', pages: [
    { id: 'chapter001', kind: 'chapter', title: 'Chapter 1. One', html: '<p>Hello</p>' },
    { id: 'chapter002', kind: 'chapter', title: 'Chapter 2. Two', html: '<p>World</p>' }
  ] });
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
});
