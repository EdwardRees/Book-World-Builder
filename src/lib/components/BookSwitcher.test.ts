// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import type { BookSummary, ShelfWorld } from '$lib/types';
import BookSwitcher from './BookSwitcher.svelte';

const mk = (n: number): BookSummary => ({
  book_id: `b${n}`, world_id: 'w', title: `Book ${n}`, subtitle: null, author: null, series_order: n, trim_size: '5x8', chapter_count: 0, word_count: 0, last_edited: 't', cover_asset_id: null
});
let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
/** One series world holding `books` (the old single-world shape). */
const one = (books: BookSummary[]): ShelfWorld[] => (books.length ? [{ world_id: 'w', name: 'My World', is_series: books.length > 1, books }] : []);
const render = (books: BookSummary[], activeId: string | null, onselect = vi.fn(), fallbackTitle?: string) => renderShelf(one(books), activeId, onselect, fallbackTitle);
const renderShelf = (shelf: ShelfWorld[], activeId: string | null, onselect = vi.fn(), fallbackTitle?: string) => {
  app = mount(BookSwitcher, { target: document.body, props: { shelf, activeId, onselect, fallbackTitle } });
  flushSync();
  return onselect;
};

describe('BookSwitcher', () => {
  it('is a labelled select with the active book chosen when there are several books', () => {
    render([mk(1), mk(2), mk(3)], 'b2');
    const sel = document.querySelector('select')!;
    expect(sel.labels![0].textContent).toContain('Active book');
    expect([...sel.options].map((o) => o.textContent)).toEqual(['1. Book 1', '2. Book 2', '3. Book 3']);
    expect(sel.value).toBe('b2');
  });
  it('reports the chosen book', () => {
    const onselect = render([mk(1), mk(2)], 'b1');
    const sel = document.querySelector('select')!;
    sel.value = 'b2';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    expect(onselect).toHaveBeenCalledWith('b2');
  });
  it('shows just the title for a single book, and the fallback before anything loads', () => {
    render([mk(1)], 'b1');
    expect(document.querySelector('select')).toBeNull();
    expect(document.body.textContent).toContain('Book 1');
    unmount(app!); document.body.innerHTML = '';
    render([], null, vi.fn(), 'My Fallback');
    expect(document.body.textContent).toContain('My Fallback');
  });
  it('lists the books of every world: series grouped under their name in story order, standalone books on their own', () => {
    const at = (b: BookSummary, world_id: string, series_order: number, title: string) => ({ ...b, world_id, series_order, title });
    renderShelf([
      { world_id: 'w1', name: 'The Saga', is_series: true, books: [at(mk(2), 'w1', 2, 'Two'), at(mk(1), 'w1', 1, 'One')] },
      { world_id: 'w2', name: 'Lone', is_series: false, books: [at(mk(3), 'w2', 1, 'Lone')] },
      { world_id: 'w3', name: 'My World', is_series: true, books: [at(mk(4), 'w3', 1, 'Solo')] }
    ], 'b3');
    const sel = document.querySelector('select')!;
    const groups = [...sel.querySelectorAll('optgroup')];
    expect(groups.map((g) => g.label)).toEqual(['The Saga', 'Untitled series']);
    expect([...groups[0].querySelectorAll('option')].map((o) => o.textContent)).toEqual(['1. One', '2. Two']);
    expect([...groups[1].querySelectorAll('option')].map((o) => o.textContent)).toEqual(['1. Solo']);
    const loose = [...sel.children].filter((c) => c.tagName === 'OPTION');
    expect(loose.map((o) => o.textContent)).toEqual(['Lone']);
    expect(sel.value).toBe('b3');
  });
  it('shows a select for two standalone books in different worlds', () => {
    renderShelf([
      { world_id: 'w1', name: 'A', is_series: false, books: [mk(1)] },
      { world_id: 'w2', name: 'B', is_series: false, books: [{ ...mk(2), world_id: 'w2' }] }
    ], 'b1');
    expect([...document.querySelector('select')!.options].map((o) => o.textContent)).toEqual(['Book 1', 'Book 2']);
  });
});
