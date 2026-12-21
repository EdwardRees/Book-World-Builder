// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { BookSummary } from '$lib/types';

const mk = (n: number): BookSummary => ({
  book_id: `b${n}`, world_id: 'w', title: `Book ${n}`, subtitle: null, author: null, series_order: n, trim_size: '5x8', chapter_count: n, word_count: n * 10, last_edited: '2026-01-02T00:00:00Z', cover_asset_id: null
});
const api = vi.hoisted(() => ({
  bookDeleteImpact: vi.fn(async () => ({ chapter_count: 1, word_count: 10, cleared_references: 0, world_deleted: false, entry_count: 4 })),
  safetyBackup: vi.fn(async () => {}),
  reorderBooks: vi.fn(async (_w: string, _ids: string[]) => []),
  createBook: vi.fn(async (_w: string, title: string) => ({ book_id: 'b8', title })),
  nameSeries: vi.fn(async () => ({})),
  getAsset: vi.fn(async (id: string) => ({ id, alt_text: 'A ship' })),
  setBookCover: vi.fn(async (_b: string, _a: string | null, _alt?: string | null) => 'alt' as string | null),
  deleteAsset: vi.fn(async (_id: string, _force?: boolean) => ({ deleted: true }))
}));
const assets = vi.hoisted(() => ({
  assetUrl: vi.fn(async (id: string) => `data:image/png;base64,${id}`),
  forgetAsset: vi.fn(),
  pickAndImport: vi.fn(async (_w: string): Promise<{ id: string; alt_text: string } | null> => ({ id: 'new', alt_text: '' }))
}));
const m = vi.hoisted(() => ({
  manuscript: {
    book: { book_id: 'b1', title: 'Book 1', world_id: 'w' },
    ready: true,
    books: [] as BookSummary[],
    /** One series holding `books`, as listShelf would return it. */
    get shelf() { return [{ world_id: 'w', name: 'My World', is_series: true, books: this.books }]; },
    worldEpoch: 0,
    error: null as string | null,
    refreshShelf: vi.fn(async () => {}),
    createStandalone: vi.fn(async (title: string) => ({ book_id: 'b9', title, world_id: 'w9' })),
    flush: vi.fn(async () => {}),
    refreshBooks: vi.fn(async () => {}),
    switchBook: vi.fn(async () => {}),
    updateAnyBook: vi.fn(async () => {}),
    deleteBook: vi.fn(async () => ({}))
  }
}));
const goto = vi.hoisted(() => vi.fn(async () => {}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/assets', () => assets);
vi.mock('$lib/stores/manuscript.svelte', () => m);
vi.mock('$app/navigation', () => ({ goto }));
const webState = vi.hoisted(() => ({ active: false }));
vi.mock('$lib/stores/web.svelte', () => ({ web: webState }));
vi.mock('$lib/stores/settings.svelte', () => ({ settings: { loaded: true, homeView: 'manage', setHomeView: vi.fn(async () => {}) } }));
import Page from './+page.svelte';

let app: ReturnType<typeof mount> | undefined;
beforeEach(() => {
  m.manuscript.books = [mk(1), mk(2), mk(3)];
  for (const f of [...Object.values(m.manuscript).filter((v) => typeof v === 'function'), goto, api.safetyBackup, api.reorderBooks] as ReturnType<typeof vi.fn>[]) f.mockClear();
  app = mount(Page, { target: document.body });
  flushSync();
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const settle = async () => { for (let i = 0; i < 8; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const btn = (id: string, act: string) => document.querySelector<HTMLButtonElement>(`[data-book="${id}"] [data-act="${act}"]`)!;

describe('world home page', () => {
  it('refreshes the book list when opened and shows a card per book', async () => {
    await settle();
    expect(m.manuscript.flush).toHaveBeenCalled();
    expect(m.manuscript.refreshBooks).toHaveBeenCalled();
    expect(m.manuscript.refreshShelf).toHaveBeenCalled();
    expect(document.querySelectorAll('ol.books > li')).toHaveLength(3);
    expect(document.querySelector('h1')!.textContent).toBe('Your books');
  });
  it('opening a book makes it active and goes to the editor', async () => {
    btn('b3', 'open').click();
    await settle();
    expect(m.manuscript.switchBook).toHaveBeenCalledWith('b3');
    expect(goto).toHaveBeenCalledWith('/write');
  });
  it('moving sends the whole new order', async () => {
    btn('b2', 'up').click();
    await settle();
    expect(api.reorderBooks).toHaveBeenCalledWith('w', ['b2', 'b1', 'b3']);
    expect(m.manuscript.refreshShelf).toHaveBeenCalled();
    btn('b2', 'down').click();
    await settle();
    expect(api.reorderBooks).toHaveBeenLastCalledWith('w', ['b1', 'b3', 'b2']);
  });
  it('creating a book makes a standalone book and makes it active', async () => {
    const form = document.querySelector<HTMLFormElement>('form.create')!;
    const title = form.querySelector<HTMLInputElement>('#new-book-title')!;
    title.value = 'Fourth';
    title.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(m.manuscript.createStandalone).toHaveBeenCalledWith('Fourth', null, null);
    expect(m.manuscript.switchBook).toHaveBeenCalledWith('b9');
  });
  it('deleting goes through the confirmation to the store', async () => {
    btn('b2', 'delete').click();
    await settle();
    expect(api.bookDeleteImpact).toHaveBeenCalledWith('b2');
    [...document.querySelectorAll('button')].find((b) => b.textContent!.trim() === 'Delete book')!.click();
    await settle();
    expect(api.safetyBackup).toHaveBeenCalledOnce();
    expect(m.manuscript.deleteBook).toHaveBeenCalledWith('b2');
    expect(api.safetyBackup.mock.invocationCallOrder[0]).toBeLessThan(m.manuscript.deleteBook.mock.invocationCallOrder[0]);
    expect(m.manuscript.refreshShelf).toHaveBeenCalled();
  });
  it('saves pending edits before the safety backup, and names the backup in the status', async () => {
    await settle();
    m.manuscript.flush.mockClear();
    api.safetyBackup.mockResolvedValueOnce('safety-20260301T093000Z.zip' as never);
    btn('b2', 'delete').click();
    await settle();
    [...document.querySelectorAll('button')].find((b) => b.textContent!.trim() === 'Delete book')!.click();
    await settle();
    expect(m.manuscript.flush).toHaveBeenCalled();
    expect(m.manuscript.flush.mock.invocationCallOrder[0]).toBeLessThan(api.safetyBackup.mock.invocationCallOrder[0]);
    expect(document.querySelector('[role=status]')!.textContent).toContain('safety-20260301T093000Z.zip');
  });
  it('in the browser the delete confirmation links to the Backup page', async () => {
    unmount(app!);
    document.body.innerHTML = '';
    webState.active = true;
    try {
      app = mount(Page, { target: document.body });
      flushSync();
      btn('b2', 'delete').click();
      await settle();
      expect(document.querySelector('[data-book="b2"] [role=group] a[href="/backup"]')).not.toBeNull();
    } finally {
      webState.active = false;
    }
  });
});

describe('book covers on the home page', () => {
  const alt = () => document.querySelector<HTMLInputElement>('.cover-form input')!;
  const save = () => document.querySelector<HTMLButtonElement>('[data-act="save-cover"]')!;
  const typeAlt = (v: string) => { alt().value = v; alt().dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };
  beforeEach(() => { for (const f of [api.setBookCover, api.deleteAsset, assets.pickAndImport, api.getAsset]) f.mockClear(); });

  it('shows the cover image of a book that has one, with its alt text', async () => {
    unmount(app!);
    document.body.innerHTML = '';
    m.manuscript.books = [{ ...mk(1), cover_asset_id: 'a1' }, mk(2)];
    app = mount(Page, { target: document.body });
    await settle();
    const img = document.querySelector<HTMLImageElement>('[data-book="b1"] img.cover')!;
    expect(img.getAttribute('src')).toBe('data:image/png;base64,a1');
    expect(img.alt).toBe('A ship');
    expect(document.querySelector('[data-book="b2"] img.cover')).toBeNull();
  });
  it('chooses an image, requires alt text, then sets the cover and refreshes', async () => {
    btn('b2', 'cover').click();
    await settle();
    document.querySelector<HTMLButtonElement>('[data-act="choose-cover"]')!.click();
    await settle();
    expect(assets.pickAndImport).toHaveBeenCalledWith('w');
    expect(save().disabled).toBe(true); // the image has no alt text yet
    typeAlt('  A lighthouse  ');
    expect(save().disabled).toBe(false);
    document.querySelector<HTMLFormElement>('.cover-form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.setBookCover).toHaveBeenCalledWith('b2', 'new', 'A lighthouse');
    expect(m.manuscript.refreshBooks).toHaveBeenCalled();
    expect(document.querySelector('.cover-form')).toBeNull();
  });
  it('does nothing when the file dialog is cancelled', async () => {
    assets.pickAndImport.mockResolvedValueOnce(null);
    btn('b1', 'cover').click();
    await settle();
    document.querySelector<HTMLButtonElement>('[data-act="choose-cover"]')!.click();
    await settle();
    expect(save().disabled).toBe(true);
    expect(api.setBookCover).not.toHaveBeenCalled();
  });
  it('replacing a cover removes the old image when nothing else uses it; removing the cover does too', async () => {
    unmount(app!);
    document.body.innerHTML = '';
    m.manuscript.books = [{ ...mk(1), cover_asset_id: 'old' }];
    app = mount(Page, { target: document.body });
    await settle();
    btn('b1', 'cover').click();
    await settle();
    document.querySelector<HTMLButtonElement>('[data-act="choose-cover"]')!.click();
    await settle();
    typeAlt('New look');
    document.querySelector<HTMLFormElement>('.cover-form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.setBookCover).toHaveBeenCalledWith('b1', 'new', 'New look');
    expect(api.deleteAsset).toHaveBeenCalledWith('old', false);
    api.deleteAsset.mockClear();
    btn('b1', 'cover').click();
    await settle();
    document.querySelector<HTMLButtonElement>('[data-act="remove-cover"]')!.click();
    await settle();
    expect(api.setBookCover).toHaveBeenLastCalledWith('b1', null);
    expect(api.deleteAsset).toHaveBeenCalledWith('old', false);
  });
  it('shows an error from saving and keeps the form', async () => {
    api.setBookCover.mockRejectedValueOnce('Describe the cover image (alt text) before using it as the cover.');
    btn('b1', 'cover').click();
    await settle();
    document.querySelector<HTMLButtonElement>('[data-act="choose-cover"]')!.click();
    await settle();
    typeAlt('x');
    document.querySelector<HTMLFormElement>('.cover-form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(document.querySelector('[role=alert]')!.textContent).toContain('alt text');
    expect(document.querySelector('.cover-form')).not.toBeNull();
  });
  it('Escape closes the cover form', async () => {
    btn('b1', 'cover').click();
    await settle();
    document.querySelector('.cover-form')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await settle();
    expect(document.querySelector('.cover-form')).toBeNull();
  });
});
