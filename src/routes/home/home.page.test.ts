// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { BookSummary } from '$lib/types';

const mk = (n: number): BookSummary => ({
  book_id: `b${n}`, world_id: 'w', title: `Book ${n}`, subtitle: null, author: null, series_order: n, trim_size: '5x8', chapter_count: n, word_count: n * 10, last_edited: '2026-01-02T00:00:00Z'
});
const api = vi.hoisted(() => ({ bookDeleteImpact: vi.fn(async () => ({ chapter_count: 1, word_count: 10, cleared_references: 0 })) }));
const m = vi.hoisted(() => ({
  manuscript: {
    book: { book_id: 'b1', title: 'Book 1', world_id: 'w' },
    books: [] as BookSummary[],
    error: null as string | null,
    flush: vi.fn(async () => {}),
    refreshBooks: vi.fn(async () => {}),
    switchBook: vi.fn(async () => {}),
    createBook: vi.fn(async (title: string) => ({ book_id: 'b9', title })),
    updateAnyBook: vi.fn(async () => {}),
    reorderBooks: vi.fn(async () => {}),
    deleteBook: vi.fn(async () => ({}))
  }
}));
const goto = vi.hoisted(() => vi.fn(async () => {}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/stores/manuscript.svelte', () => m);
vi.mock('$app/navigation', () => ({ goto }));
import Page from './+page.svelte';

let app: ReturnType<typeof mount> | undefined;
beforeEach(() => {
  m.manuscript.books = [mk(1), mk(2), mk(3)];
  for (const f of [...Object.values(m.manuscript).filter((v) => typeof v === 'function'), goto] as ReturnType<typeof vi.fn>[]) f.mockClear();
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
    expect(document.querySelectorAll('ol.books > li')).toHaveLength(3);
    expect(document.querySelector('h1')!.textContent).toBe('Your world');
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
    expect(m.manuscript.reorderBooks).toHaveBeenCalledWith(['b2', 'b1', 'b3']);
    btn('b2', 'down').click();
    await settle();
    expect(m.manuscript.reorderBooks).toHaveBeenLastCalledWith(['b1', 'b3', 'b2']);
  });
  it('creating a book makes it active', async () => {
    const form = document.querySelector<HTMLFormElement>('form.create')!;
    const title = form.querySelector<HTMLInputElement>('#new-book-title')!;
    title.value = 'Fourth';
    title.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(m.manuscript.createBook).toHaveBeenCalledWith('Fourth', null, null);
    expect(m.manuscript.switchBook).toHaveBeenCalledWith('b9');
  });
  it('deleting goes through the confirmation to the store', async () => {
    btn('b2', 'delete').click();
    await settle();
    expect(api.bookDeleteImpact).toHaveBeenCalledWith('b2');
    [...document.querySelectorAll('button')].find((b) => b.textContent!.trim() === 'Delete book')!.click();
    await settle();
    expect(m.manuscript.deleteBook).toHaveBeenCalledWith('b2');
  });
});
