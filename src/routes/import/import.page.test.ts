// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { BookSummary } from '$lib/types';

const mkBook = (n: number): BookSummary => ({
  book_id: `b${n}`, world_id: 'w', title: `Book ${n}`, subtitle: null, author: null, series_order: n, trim_size: '5x8', chapter_count: 1, word_count: 0, last_edited: 't'
});
const api = vi.hoisted(() => ({
  previewImport: vi.fn(),
  commitImport: vi.fn(async () => []),
  listChapters: vi.fn(async () => [{ id: 'c1' }])
}));
const store = vi.hoisted(() => ({
  manuscript: {
    book: { book_id: 'b1', title: 'Book 1', world_id: 'w' } as { book_id: string; title: string; world_id: string } | null,
    books: [] as BookSummary[],
    chapters: [] as { id: string }[],
    flush: vi.fn(async () => {}),
    open: vi.fn(async () => {}),
    switchBook: vi.fn(async () => {}),
    refreshBooks: vi.fn(async () => {})
  }
}));
const goto = vi.hoisted(() => vi.fn(async () => {}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/stores/manuscript.svelte', () => store);
vi.mock('$app/navigation', () => ({ goto }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(async () => '/tmp/m.docx') }));
import Page from './+page.svelte';

let app: ReturnType<typeof mount> | undefined;
beforeEach(() => {
  api.previewImport.mockResolvedValue({
    source_name: 'm.docx', format: 'docx', tracked_changes_found: false,
    chapters: [{ kind: 'chapter', number_label: '1', title: 'One', confidence: 1, needs_review: false, word_count: 2, content: { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'a b' }] }] } }]
  });
  for (const f of [api.commitImport, api.listChapters, store.manuscript.open, store.manuscript.switchBook, store.manuscript.refreshBooks, goto]) f.mockClear();
  store.manuscript.book = { book_id: 'b1', title: 'Book 1', world_id: 'w' };
  store.manuscript.books = [mkBook(1), mkBook(2), mkBook(3)];
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

const settle = async () => { for (let i = 0; i < 8; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const button = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim().startsWith(t))!;
async function reviewScreen() {
  app = mount(Page, { target: document.body });
  flushSync();
  button('Choose file').click();
  await settle();
}

describe('import target book', () => {
  it('defaults to the active book and lets you pick another', async () => {
    await reviewScreen();
    const sel = document.querySelector<HTMLSelectElement>('.target select')!;
    expect(sel.labels![0].textContent).toContain('Add to book');
    expect(sel.value).toBe('b1');
    expect(button('Add 1 chapters').textContent).toContain('“Book 1”');
    sel.value = 'b3';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(button('Add 1 chapters').textContent).toContain('“Book 3”');
  });

  it('commits into the chosen book and then switches to it', async () => {
    await reviewScreen();
    const sel = document.querySelector<HTMLSelectElement>('.target select')!;
    sel.value = 'b2';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    button('Add 1 chapters').click();
    await settle();
    expect(api.commitImport).toHaveBeenCalledWith(expect.objectContaining({ bookId: 'b2', sourceName: 'm.docx' }));
    expect(store.manuscript.switchBook).toHaveBeenCalledWith('b2');
    expect(goto).toHaveBeenCalledWith('/write');
  });

  it('imports into the active book without switching when that stays selected', async () => {
    await reviewScreen();
    button('Add 1 chapters').click();
    await settle();
    expect(api.commitImport).toHaveBeenCalledWith(expect.objectContaining({ bookId: 'b1' }));
    expect(store.manuscript.switchBook).not.toHaveBeenCalled();
    expect(api.listChapters).toHaveBeenCalledWith('b1');
  });

  it('shows no picker when the world has a single book', async () => {
    store.manuscript.books = [mkBook(1)];
    await reviewScreen();
    expect(document.querySelector('.target')).toBeNull();
    expect(button('Add 1 chapters').textContent).toContain('“Book 1”');
  });
});
