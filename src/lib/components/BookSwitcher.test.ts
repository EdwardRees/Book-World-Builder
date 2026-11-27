// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import type { BookSummary } from '$lib/types';
import BookSwitcher from './BookSwitcher.svelte';

const mk = (n: number): BookSummary => ({
  book_id: `b${n}`, world_id: 'w', title: `Book ${n}`, subtitle: null, author: null, series_order: n, trim_size: '5x8', chapter_count: 0, word_count: 0, last_edited: 't', cover_asset_id: null
});
let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const render = (books: BookSummary[], activeId: string | null, onselect = vi.fn(), fallbackTitle?: string) => {
  app = mount(BookSwitcher, { target: document.body, props: { books, activeId, onselect, fallbackTitle } });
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
});
