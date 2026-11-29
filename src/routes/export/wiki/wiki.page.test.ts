// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';

const report = (over: Record<string, unknown> = {}) => ({
  horizon_label: 'Book One, Chapter 1. The Ferry',
  entries: [
    { id: 'e1', name: 'Mira', type: 'character', reveal_chapter_id: null, included: true },
    { id: 'e2', name: 'Zorblax', type: 'character', reveal_chapter_id: 'c2', included: false }
  ],
  included: 1, withheld: 1,
  relationships_included: 1, relationships_withheld: 2, memberships_included: 0, memberships_withheld: 1,
  events_included: 1, events_withheld: 2, states_included: 0,
  name_mentions: [], warnings: [], pages: 4, files: 6, bytes: 4096,
  ...over
});
const api = vi.hoisted(() => ({
  listBooks: vi.fn(),
  listWorldChapters: vi.fn(),
  listThemes: vi.fn(),
  wikiSitePreview: vi.fn(),
  exportWikiSite: vi.fn(),
  setEntryReveal: vi.fn()
}));
const store = vi.hoisted(() => ({
  manuscript: { book: { book_id: 'b1', world_id: 'w1', title: 'Book One' }, flush: vi.fn(async () => {}) }
}));
const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/stores/manuscript.svelte', () => store);
vi.mock('@tauri-apps/plugin-dialog', () => dialog);
import Page from './+page.svelte';

const books = [
  { book_id: 'b1', world_id: 'w1', title: 'Book One' },
  { book_id: 'b2', world_id: 'w1', title: 'Book Two' }
];
const chapters = [
  { id: 'c1', book_id: 'b1', book_title: 'Book One', kind: 'chapter', number_label: '1', title: 'The Ferry', position: 1 },
  { id: 'c2', book_id: 'b1', book_title: 'Book One', kind: 'chapter', number_label: '2', title: 'The Stranger', position: 2 },
  { id: 'c3', book_id: 'b2', book_title: 'Book Two', kind: 'chapter', number_label: '1', title: 'Return', position: 1 }
];

let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 10; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const button = (t: string) => [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent!.trim().startsWith(t))!;
const radio = (v: string) => document.querySelector<HTMLInputElement>(`input[name="horizon"][value="${v}"]`)!;
const lastOptions = () => api.wikiSitePreview.mock.calls.at(-1)![1];

beforeEach(async () => {
  (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {}; // the desktop app; the browser case is tested below
  api.listBooks.mockReset().mockResolvedValue(books);
  api.listWorldChapters.mockReset().mockResolvedValue(chapters);
  api.listThemes.mockReset().mockResolvedValue({ themes: [{ id: 'sepia', name: 'Sepia', variables: {} }], warnings: [], dir: '' });
  api.wikiSitePreview.mockReset().mockResolvedValue(report());
  api.exportWikiSite.mockReset().mockResolvedValue({ path: '/tmp/site', kind: 'folder', files: 6, bytes: 4096, included: 1, withheld: 1, warnings: [] });
  api.setEntryReveal.mockReset().mockResolvedValue(undefined);
  dialog.open.mockReset().mockResolvedValue('/tmp/site');
  dialog.save.mockReset().mockResolvedValue('/tmp/wiki');
  app = mount(Page, { target: document.body });
  await settle();
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__; });

describe('publish wiki page', () => {
  it('previews through the active book by default and shows the counts', () => {
    expect(api.wikiSitePreview).toHaveBeenCalledWith('w1', { horizon: { kind: 'book', id: 'b1' }, include_states: false, include_relationships: true, include_timeline: true, theme: 'light' });
    expect(document.body.textContent).toContain('1 entry');
    expect(document.body.textContent).toContain('1 of 3 relationships');
    expect(document.body.textContent).toContain('1 of 3 timeline events');
  });

  it('shows withheld names to the author with their reveal chapter', () => {
    const details = [...document.querySelectorAll('details')].find((d) => d.textContent!.includes('left out'))!;
    expect(details.textContent).toContain('Zorblax');
    expect(details.textContent).toContain('revealed at Book One, Chapter 2. The Stranger');
  });

  it('changes the horizon with the form controls and refreshes the preview', async () => {
    radio('chapter').click();
    await settle();
    expect(lastOptions().horizon).toEqual({ kind: 'chapter', id: 'c1' });
    const sel = document.querySelector<HTMLSelectElement>('select[aria-label="Chapter"]')!;
    sel.value = 'c3';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(lastOptions().horizon).toEqual({ kind: 'chapter', id: 'c3' });
    radio('everything').click();
    await settle();
    expect(lastOptions().horizon).toEqual({ kind: 'everything' });
  });

  it('keeps per-book states off until ticked, and passes the other options', async () => {
    const box = [...document.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')];
    const states = box.find((b) => b.parentElement!.textContent!.includes('Per-book entry states'))!;
    expect(states.checked).toBe(false);
    states.click();
    box.find((b) => b.parentElement!.textContent!.includes('Timeline'))!.click();
    await settle();
    expect(lastOptions()).toMatchObject({ include_states: true, include_timeline: false, include_relationships: true });
    const theme = document.querySelector<HTMLSelectElement>('select[aria-label="Theme"]')!;
    expect([...theme.options].map((o) => o.value)).toContain('sepia');
  });

  it('sets a reveal point from a select and refreshes', async () => {
    const sel = document.querySelector<HTMLSelectElement>('select[aria-label="Reveal chapter for Mira"]')!;
    sel.value = 'c3';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(api.setEntryReveal).toHaveBeenCalledWith('e1', 'c3');
    const callsBefore = api.wikiSitePreview.mock.calls.length;
    const never = document.querySelector<HTMLSelectElement>('select[aria-label="Reveal chapter for Zorblax"]')!;
    expect(never.value).toBe('c2');
    never.value = '';
    never.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(api.setEntryReveal).toHaveBeenLastCalledWith('e2', null);
    expect(api.wikiSitePreview.mock.calls.length).toBeGreaterThan(callsBefore);
  });

  it('filters the reveal table', async () => {
    const input = document.querySelector<HTMLInputElement>('input[type="search"]')!;
    input.value = 'zor';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await settle();
    expect(document.querySelectorAll('tbody tr').length).toBe(1);
    expect(document.querySelector('tbody')!.textContent).toContain('Zorblax');
  });

  it('exports to a chosen folder with the same options', async () => {
    button('Export to a folder')!.click();
    await settle();
    expect(dialog.open.mock.calls[0][0]).toMatchObject({ directory: true });
    expect(api.exportWikiSite).toHaveBeenCalledWith('w1', '/tmp/site', lastOptions());
    expect(document.body.textContent).toContain('Saved');
    expect(document.body.textContent).toContain('Open index.html');
  });

  it('exports a zip, adding the extension, and does nothing when a dialog is cancelled', async () => {
    button('Export as .zip')!.click();
    await settle();
    expect(api.exportWikiSite.mock.calls[0][1]).toBe('/tmp/wiki.zip');
    api.exportWikiSite.mockClear();
    dialog.save.mockResolvedValue(null);
    dialog.open.mockResolvedValue(null);
    button('Export as .zip')!.click();
    button('Export to a folder')!.click();
    await settle();
    expect(api.exportWikiSite).not.toHaveBeenCalled();
  });

  it('shows backend errors and warnings', async () => {
    api.exportWikiSite.mockRejectedValue('That folder is not empty.');
    button('Export to a folder')!.click();
    await settle();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('not empty');
    api.wikiSitePreview.mockResolvedValue(report({ warnings: ['1 withheld entry is still named in text.'], name_mentions: [{ withheld_name: 'Zorblax', pages: ['Harbor'] }] }));
    radio('everything').click();
    await settle();
    expect(document.querySelector('.warn')!.textContent).toContain('still named');
    expect(document.querySelector('.warn details')!.textContent).toContain('Zorblax is named on: Harbor');
  });

  it('blocks export until a preview exists', async () => {
    api.wikiSitePreview.mockRejectedValue('boom');
    radio('everything').click();
    await settle();
    expect(button('Export to a folder')!.disabled).toBe(true);
    expect(button('Export as .zip')!.disabled).toBe(true);
  });

  it('in a browser: no folder option, and the zip is a download named wiki.zip', async () => {
    unmount(app!);
    document.body.innerHTML = '';
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    dialog.save.mockRejectedValue(new TypeError('no Tauri here')); // what the native dialog does outside the desktop app
    api.exportWikiSite.mockResolvedValue({ path: 'wiki.zip', kind: 'zip', files: 6, bytes: 4096, included: 1, withheld: 1, warnings: [] });
    app = mount(Page, { target: document.body });
    await settle();
    expect(button('Export to a folder')).toBeUndefined();
    button('Download as .zip').click();
    await settle();
    expect(api.exportWikiSite.mock.calls[0][1]).toEqual({ webSave: true, name: 'wiki.zip' });
    expect(document.body.textContent).toContain('Downloaded');
    expect(document.body.textContent).toContain('wiki.zip');
  });
});
