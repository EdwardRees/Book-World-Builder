// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { BookSummary } from '$lib/types';

const mk = (n: number, cover: string | null = null): BookSummary => ({
  book_id: `b${n}`, world_id: 'w', title: `Book ${n}`, subtitle: null, author: null, series_order: n, trim_size: '5x8', chapter_count: n, word_count: n * 10, last_edited: '2026-01-02T00:00:00Z', cover_asset_id: cover
});
const api = vi.hoisted(() => ({
  bookDeleteImpact: vi.fn(async () => ({ chapter_count: 1, word_count: 10, cleared_references: 0, world_deleted: false, entry_count: 4 })),
  safetyBackup: vi.fn(async () => {}),
  reorderBooks: vi.fn(async (_w: string, _ids: string[]) => []),
  createBook: vi.fn(async (_w: string, title: string) => ({ book_id: 'b8', title })),
  nameSeries: vi.fn(async () => ({})),
  getAsset: vi.fn(async (id: string) => ({ id, alt_text: 'A ship' })),
  setBookCover: vi.fn(async () => 'alt' as string | null),
  deleteAsset: vi.fn(async () => ({ deleted: true }))
}));
const assets = vi.hoisted(() => ({
  assetUrl: vi.fn(async (id: string) => `data:image/png;base64,${id}`),
  forgetAsset: vi.fn(),
  pickAndImport: vi.fn(async () => null)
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
    createBook: vi.fn(async (title: string) => ({ book_id: 'b9', title })),
    updateAnyBook: vi.fn(async () => {}),
    reorderBooks: vi.fn(async () => {}),
    deleteBook: vi.fn(async () => ({}))
  }
}));
const store = vi.hoisted(() => ({ settings: null as never }));
const goto = vi.hoisted(() => vi.fn(async () => {}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/assets', () => assets);
vi.mock('$lib/stores/manuscript.svelte', () => m);
vi.mock('$app/navigation', () => ({ goto }));
vi.mock('$lib/stores/settings.svelte', async () => {
  const { reactive } = await import('$lib/testing/reactive.svelte');
  const settings = reactive({ loaded: true, homeView: 'shelf', setHomeView: vi.fn(async (v: string) => { settings.homeView = v; }) });
  store.settings = settings as never;
  return { settings };
});
import Page from './+page.svelte';
import { load } from '../+page';

type S = { loaded: boolean; homeView: string; setHomeView: ReturnType<typeof vi.fn> };
const st = () => store.settings as unknown as S;
let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 8; i++) { await tick(); await Promise.resolve(); } flushSync(); };
async function show() { app = mount(Page, { target: document.body }); await settle(); }
beforeEach(() => {
  m.manuscript.books = [mk(1), mk(2), mk(3)];
  st().loaded = true;
  st().homeView = 'shelf';
  st().setHomeView.mockClear();
  goto.mockClear();
  (m.manuscript as { book: unknown }).book = { book_id: 'b1', title: 'Book 1', world_id: 'w' };
  (m.manuscript as { ready: boolean }).ready = true;
  m.manuscript.switchBook.mockClear();
  m.manuscript.createStandalone.mockClear();
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const radio = (label: string) => [...document.querySelectorAll<HTMLInputElement>('input[type=radio]')].find((r) => r.parentElement!.textContent!.trim() === label)!;

describe('bookshelf home', () => {
  it('shows the shelf by default with a View choice, and not the cards manager', async () => {
    await show();
    expect(document.querySelectorAll('[data-book]')).toHaveLength(3);
    expect(document.querySelector('button.add')).not.toBeNull();
    expect(document.querySelector('a[href="/world"]')).not.toBeNull();
    expect(document.querySelector('form.create')).toBeNull();
    const group = document.querySelector('[role="radiogroup"]')!;
    expect(group.getAttribute('aria-label')).toBe('View');
    expect(radio('Shelf').checked).toBe(true);
    expect(radio('Manage')).toBeTruthy();
  });
  it('choosing Manage saves it and shows the manager instead of the shelf', async () => {
    await show();
    radio('Manage').click();
    await settle();
    expect(st().setHomeView).toHaveBeenCalledWith('manage');
    expect(document.querySelector('form.create')).not.toBeNull();
    expect(document.querySelector('a[href="/world"]')).toBeNull();
  });
  it('starts in the manager when Manage was remembered', async () => {
    st().homeView = 'manage';
    await show();
    expect(document.querySelector('form.create')).not.toBeNull();
    expect(document.querySelector('a[href="/world"]')).toBeNull();
  });
  it('opening a shelf book makes it active and goes to the editor', async () => {
    await show();
    document.querySelector<HTMLButtonElement>('[data-book="b3"] button.book')!.click();
    await settle();
    expect(m.manuscript.switchBook).toHaveBeenCalledWith('b3');
    expect(goto).toHaveBeenCalledWith('/write');
  });
  it('the + book shows Manage for this visit only (not saved) and focuses the title field; creating makes the book active', async () => {
    await show();
    document.querySelector<HTMLButtonElement>('button.add')!.click();
    await settle();
    expect(st().setHomeView).not.toHaveBeenCalled();
    expect(document.querySelector('ul.books')).toBeNull();
    const title = document.querySelector<HTMLInputElement>('#new-book-title')!;
    expect(document.activeElement).toBe(title);
    title.value = 'Fourth';
    title.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    document.querySelector('form.create')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(m.manuscript.createStandalone).toHaveBeenCalledWith('Fourth', null, null);
    expect(m.manuscript.switchBook).toHaveBeenCalledWith('b9');
  });
  it('opening Manage directly does not take focus; only the + action puts the cursor in the title field', async () => {
    st().homeView = 'manage';
    await show();
    const title = document.querySelector<HTMLInputElement>('#new-book-title')!;
    expect(title).not.toBeNull();
    expect(document.activeElement).not.toBe(title);
  });
  it('after +, picking Shelf returns to the shelf and saves that choice', async () => {
    await show();
    document.querySelector<HTMLButtonElement>('button.add')!.click();
    await settle();
    radio('Shelf').click();
    await settle();
    expect(st().setHomeView).toHaveBeenCalledWith('shelf');
    expect(document.querySelector('ul.books')).not.toBeNull();
    expect(document.querySelector('form.create')).toBeNull();
  });
  it('shows no shelf (so no +) until the active book is known', async () => {
    (m.manuscript as { book: unknown }).book = null;
    await show();
    expect(document.querySelector('ul.books')).toBeNull();
    expect(document.querySelector('button.add')).toBeNull();
  });
  it('after +, picking the already-checked Manage saves it as the launch view', async () => {
    await show();
    document.querySelector<HTMLButtonElement>('button.add')!.click();
    await settle();
    expect(radio('Manage').checked).toBe(true);
    expect(st().setHomeView).not.toHaveBeenCalled();
    radio('Manage').click();
    await settle();
    expect(st().setHomeView).toHaveBeenCalledWith('manage');
  });
  it('shows neither Manage nor the shelf while the manuscript is not ready, even with settings loaded', async () => {
    (m.manuscript as { book: unknown }).book = null;
    (m.manuscript as { ready: boolean }).ready = false;
    await show();
    expect(document.querySelector('form.create')).toBeNull();
    expect(document.querySelector('ul.books')).toBeNull();
    expect(document.querySelector('h1')!.textContent).toBe('Loading…');
  });
  it('shows Manage, not a dead end, when settings have loaded and no book is active', async () => {
    (m.manuscript as { book: unknown }).book = null;
    await show();
    expect(document.querySelector('form.create')).not.toBeNull();
    expect(document.querySelector('ul.books')).toBeNull();
    expect(document.querySelector('h1')!.textContent).not.toBe('Loading…');
  });
  it('shows a book cover image on the shelf', async () => {
    m.manuscript.books = [mk(1, 'a1'), mk(2)];
    await show();
    const img = document.querySelector<HTMLImageElement>('ul.books img')!;
    expect(img.getAttribute('src')).toBe('data:image/png;base64,a1');
    expect(img.alt).toBe('A ship');
  });
});

describe('before settings have loaded', () => {
  it('shows neither view nor the toggle, then the saved view with no shelf flash', async () => {
    st().loaded = false;
    st().homeView = 'shelf'; // the real default until load() applies the saved choice
    let shelfSeen = false;
    const obs = new MutationObserver(() => { if (document.querySelector('ul.books')) shelfSeen = true; });
    obs.observe(document.body, { childList: true, subtree: true });
    await show();
    expect(document.querySelector('ul.books')).toBeNull();
    expect(document.querySelector('form.create')).toBeNull();
    expect(document.querySelector('[role="radiogroup"]')).toBeNull();
    expect(document.querySelector('h1')).not.toBeNull();
    st().homeView = 'manage';
    st().loaded = true;
    await settle();
    obs.disconnect();
    expect(document.querySelector('form.create')).not.toBeNull();
    expect(document.querySelector('[role="radiogroup"]')).not.toBeNull();
    expect(shelfSeen).toBe(false);
  });
});

describe('launch redirect', () => {
  it('sends / to /home', () => {
    let thrown: { status: number; location: string } | undefined;
    try { (load as () => void)(); } catch (e) { thrown = e as typeof thrown; }
    expect(thrown?.status).toBe(307);
    expect(thrown?.location).toBe('/home');
  });
});
