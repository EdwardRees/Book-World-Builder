import { describe, expect, it } from 'vitest';
import { formatEdited, movedOrder, plural } from './books';
import { groupByBook } from './world';

describe('formatEdited', () => {
  it('formats a date and survives missing or bad input', () => {
    expect(formatEdited('2026-03-03T12:00:00.000Z', 'en-US')).toBe('Mar 3, 2026');
    expect(formatEdited('')).toBe('—');
    expect(formatEdited(null)).toBe('—');
    expect(formatEdited('not a date')).toBe('—');
  });
});

describe('plural', () => {
  it('uses the singular for exactly one', () => {
    expect(plural(1, 'chapter')).toBe('1 chapter');
    expect(plural(0, 'chapter')).toBe('0 chapters');
    expect(plural(1234, 'word')).toBe((1234).toLocaleString() + ' words');
  });
});

describe('movedOrder', () => {
  it('swaps neighbours and refuses to move past the ends', () => {
    expect(movedOrder(['a', 'b', 'c'], 1, -1)).toEqual(['b', 'a', 'c']);
    expect(movedOrder(['a', 'b', 'c'], 1, 1)).toEqual(['a', 'c', 'b']);
    expect(movedOrder(['a', 'b', 'c'], 0, -1)).toBeNull();
    expect(movedOrder(['a', 'b', 'c'], 2, 1)).toBeNull();
    expect(movedOrder(['a'], 0, 1)).toBeNull();
    expect(movedOrder(['a', 'b'], -1, 1)).toBeNull();
  });
  it('does not mutate its input', () => {
    const ids = ['a', 'b'];
    movedOrder(ids, 0, 1);
    expect(ids).toEqual(['a', 'b']);
  });
});

describe('groupByBook', () => {
  const r = (id: string, book: string) => ({ id, book_id: book, book_title: `Book ${book}` });
  it('groups by book keeping story order', () => {
    const g = groupByBook([r('1', 'a'), r('2', 'a'), r('3', 'b'), r('4', 'c'), r('5', 'c')]);
    expect(g.map((x) => [x.book_id, x.book_title, x.items.map((i) => i.id)])).toEqual([
      ['a', 'Book a', ['1', '2']], ['b', 'Book b', ['3']], ['c', 'Book c', ['4', '5']]
    ]);
  });
  it('gives one group for a single book and none for nothing', () => {
    expect(groupByBook([r('1', 'a'), r('2', 'a')])).toHaveLength(1);
    expect(groupByBook([])).toEqual([]);
  });
});
