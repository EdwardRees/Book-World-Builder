// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import type { BookSummary } from '$lib/types';
import { shelfItems, type ShelfItem } from '$lib/bookshelf';
import BookShelf from './BookShelf.svelte';
import Harness from '$lib/testing/BookShelfHarness.svelte';

const mk = (n: number, over: Partial<BookSummary> = {}): BookSummary => ({
  book_id: `b${n}`, world_id: 'w', title: `Book ${n}`, subtitle: null, author: null, series_order: n, trim_size: '5x8',
  chapter_count: n * 2, word_count: n * 1000, last_edited: '2026-03-03T12:00:00.000Z', cover_asset_id: null, ...over
});

const onopen = vi.fn();
const oncreate = vi.fn();
let app: ReturnType<typeof mount> | undefined;

/** The books as one series, through `shelfItems` as the page does (an empty list is an empty shelf). */
const series = (books: BookSummary[]): ShelfItem[] => shelfItems([{ world_id: 'w', name: 'Saga', is_series: true, books }]);
function render(books: BookSummary[], extra: Record<string, unknown> = {}) {
  onopen.mockClear(); oncreate.mockClear();
  app = mount(BookShelf, { target: document.body, props: { items: series(books), activeId: 'b2', onopen, oncreate, worldHref: '/world', ...extra } });
  flushSync();
}
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

const bookButtons = () => [...document.querySelectorAll<HTMLButtonElement>('ul li button')].filter((b) => b.getAttribute('aria-label') !== 'Add a book');

describe('BookShelf', () => {
  it('renders books in series_order', () => {
    render([mk(3), mk(1), mk(2)]);
    expect(bookButtons().map((b) => b.getAttribute('aria-label'))).toEqual([
      'Book 1, 2 chapters, 1,000 words', 'Book 2, 4 chapters, 2,000 words, active book', 'Book 3, 6 chapters, 3,000 words'
    ]);
  });

  it('marks only the active book with text and in its name', () => {
    render([mk(1), mk(2)]);
    expect(document.body.textContent!.match(/Active/g)).toHaveLength(1);
    expect(bookButtons()[1].textContent).toContain('Active');
    expect(bookButtons()[0].getAttribute('aria-label')).not.toContain('active book');
  });

  it('opens a book', () => {
    render([mk(1), mk(2)]);
    bookButtons()[0].click();
    expect(onopen).toHaveBeenCalledWith('b1');
  });

  it('adds a book', () => {
    render([mk(1)]);
    document.querySelector<HTMLButtonElement>('button[aria-label="Add a book"]')!.click();
    expect(oncreate).toHaveBeenCalledOnce();
  });

  it('always links to the world, even with no books', () => {
    render([]);
    const a = document.querySelector<HTMLAnchorElement>('a[href="/world"]')!;
    expect(a.textContent!.trim()).toBe('World');
    expect(a.getAttribute('aria-label')).toBe('Open the world: entries, wiki and bible');
    expect(document.querySelector('button[aria-label="Add a book"]')).not.toBeNull();
  });

  it('says whose world the World book opens: the series of the active book, or the active standalone book', () => {
    render([mk(1), mk(2)]);
    expect(document.querySelector('a[href="/world"]')!.getAttribute('aria-label')).toBe('Open the world of Saga: entries, wiki and bible');
    unmount(app!);
    document.body.innerHTML = '';
    const items = shelfItems([
      { world_id: 'w', name: 'Saga', is_series: true, books: [mk(1)] },
      { world_id: 'w2', name: 'Solo world', is_series: false, books: [mk(2, { world_id: 'w2', title: 'Lone Star' })] }
    ]);
    app = mount(BookShelf, { target: document.body, props: { items, activeId: 'b2', onopen, oncreate, worldHref: '/world' } });
    flushSync();
    expect(document.querySelector('a[href="/world"]')!.getAttribute('aria-label')).toBe('Open the world of Lone Star: entries, wiki and bible');
  });

  it('limits a series name to 80 characters, as the backend does', () => {
    render([mk(1)], { onnameseries: vi.fn(async () => {}) });
    document.querySelector<HTMLButtonElement>('[data-act="rename-series"]')!.click();
    flushSync();
    expect(document.querySelector('form.name-series input')!.getAttribute('maxlength')).toBe('80');
  });

  it('shows a cover image and falls back to the generated cover on error', () => {
    render([mk(1)], { covers: { b1: { assetId: 'a', url: 'blob:x', alt: 'A red door' } } });
    const img = document.querySelector<HTMLImageElement>('img')!;
    expect(img.alt).toBe('A red door');
    img.dispatchEvent(new Event('error'));
    flushSync();
    expect(document.querySelector('img')).toBeNull();
    expect(document.querySelector('.generated')).not.toBeNull();
  });

  it('uses the generated cover when there is no cover url', () => {
    render([mk(1)], { covers: { b1: { assetId: 'a', url: null, alt: '' } } });
    expect(document.querySelector('img')).toBeNull();
    expect(document.querySelector('.generated')).not.toBeNull();
  });

  it('handles very long titles and shows titles as plain text', () => {
    render([mk(1, { title: 'A'.repeat(300) }), mk(2, { title: '<b>x</b>' })]);
    expect(document.body.textContent).toContain('A'.repeat(300));
    expect(document.body.textContent).toContain('<b>x</b>');
    expect(document.querySelector('b')).toBeNull();
  });

  it('puts the full title first in the hover text', () => {
    render([mk(1, { title: 'A Very Long Title', subtitle: 'Sub', author: 'Ann' })]);
    const t = document.querySelector('li button.book')!.getAttribute('title')!;
    expect(t.startsWith('A Very Long Title. Sub. by Ann. Last edited')).toBe(true);
  });

  it('retries the cover when its url changes after a load failure', () => {
    const h = mount(Harness, { target: document.body, props: { items: series([mk(1)]), covers: { b1: { assetId: 'a', url: 'blob:old', alt: 'Old' } } } });
    flushSync();
    document.querySelector('img')!.dispatchEvent(new Event('error'));
    flushSync();
    expect(document.querySelector('img')).toBeNull();
    h.setCovers({ b1: { assetId: 'b', url: 'blob:new', alt: 'New' } });
    flushSync();
    const img = document.querySelector<HTMLImageElement>('img')!;
    expect(img.alt).toBe('New');
    img.dispatchEvent(new Event('error'));
    flushSync();
    expect(document.querySelector('img')).toBeNull();
    unmount(h);
  });
});
