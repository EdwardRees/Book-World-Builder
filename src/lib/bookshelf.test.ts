import { describe, expect, it } from 'vitest';
import { parseHomeView, seriesDisplayName, shelfItems, spineColors } from './bookshelf';
import type { BookSummary, ShelfWorld } from './types';
import { contrastRatio } from './themes/contrast';

describe('parseHomeView', () => {
  it('keeps manage', () => {
    expect(parseHomeView('manage')).toBe('manage');
  });
  it('falls back to shelf', () => {
    for (const v of [undefined, null, '', 'cards', 'SHELF', 'shelf']) expect(parseHomeView(v)).toBe('shelf');
  });
});

describe('spineColors', () => {
  it('is deterministic', () => {
    expect(spineColors('book-1')).toEqual(spineColors('book-1'));
  });
  it('varies between ids', () => {
    const bgs = new Set(Array.from({ length: 20 }, (_, i) => spineColors(`id-${i}`).bg));
    expect(bgs.size).toBeGreaterThanOrEqual(5);
  });
  it('always has readable text on a hex background', () => {
    for (let i = 0; i < 200; i++) {
      const { bg, fg } = spineColors(`generated-${i}-${i * 7919}`);
      expect(bg).toMatch(/^#[0-9a-f]{6}$/);
      expect(fg).toMatch(/^#[0-9a-f]{6}$/);
      expect(contrastRatio(fg, bg)!).toBeGreaterThanOrEqual(4.5);
    }
  });
});

const book = (id: string, world: string): BookSummary => ({
  book_id: id, world_id: world, title: id, subtitle: null, author: null, series_order: 1, trim_size: '5x8',
  chapter_count: 1, word_count: 0, last_edited: 't', cover_asset_id: null
});

describe('shelfItems', () => {
  it('shelfItems groups series and keeps standalone books single', () => {
    const shelf: ShelfWorld[] = [
      { world_id: 'w1', name: 'Solo', is_series: false, books: [book('a', 'w1')] },
      { world_id: 'w2', name: 'The Saga', is_series: true, books: [book('b', 'w2'), book('c', 'w2')] },
      { world_id: 'w3', name: 'Named', is_series: true, books: [book('d', 'w3')] },
      { world_id: 'w4', name: 'Other', is_series: false, books: [book('e', 'w4')] }
    ];
    expect(shelfItems(shelf)).toEqual([
      { kind: 'book', worldId: 'w1', book: shelf[0].books[0] },
      { kind: 'series', worldId: 'w2', name: 'The Saga', books: shelf[1].books },
      { kind: 'series', worldId: 'w3', name: 'Named', books: shelf[2].books },
      { kind: 'book', worldId: 'w4', book: shelf[3].books[0] }
    ]);
  });
  it('puts a series\' books in story order', () => {
    const [x, y] = [{ ...book('x', 'w'), series_order: 2 }, { ...book('y', 'w'), series_order: 1 }];
    const [item] = shelfItems([{ world_id: 'w', name: 'S', is_series: true, books: [x, y] }]);
    expect(item.kind === 'series' && item.books.map((b) => b.book_id)).toEqual(['y', 'x']);
  });
  it('drops a world with no books and never hides a book', () => {
    expect(shelfItems([{ world_id: 'w', name: 'x', is_series: false, books: [] }])).toEqual([]);
  });
});

describe('seriesDisplayName', () => {
  it('seriesDisplayName maps My World and blanks', () => {
    for (const n of ['', '   ', 'My World']) expect(seriesDisplayName(n)).toBe('Untitled series');
    expect(seriesDisplayName('The Saga')).toBe('The Saga');
  });
});
