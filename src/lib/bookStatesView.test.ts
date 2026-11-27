import { describe, expect, it } from 'vitest';
import { bookStatesView, riskReason } from './bookStatesView';
import type { BookState, RevealPoint } from './types';

const st = (order: number, over: Partial<BookState> = {}): BookState => ({
  id: `s${order}`, entry_id: 'e', book_id: `b${order}`, book_title: `Book ${order}`, series_order: order,
  role: 'cameo', summary: 'notes', status: null, created_at: 'x', updated_at: 'x', ...over
});
const reveal = (order: number): RevealPoint => ({ chapter_id: 'c', book_id: `b${order}`, book_title: `Book ${order}`, series_order: order, kind: 'chapter', number_label: '7', title: 'Twist' });
const states = [st(3), st(1), st(2)];
const ids = (v: { items: BookState[] }) => v.items.map((s) => s.series_order);

describe('bookStatesView', () => {
  it('shows books up to the active book, in story order, when there is no reveal risk', () => {
    const v = bookStatesView({ states, reveal: null, activeOrder: 2, showNotes: true, includeLater: false });
    expect(v.risk).toBe(false);
    expect(v.defaultShowNotes).toBe(true);
    expect(ids(v)).toEqual([1, 2]);
    expect(v.laterCount).toBe(1);
  });
  it('includes later books only when asked', () => {
    const v = bookStatesView({ states, reveal: null, activeOrder: 1, showNotes: true, includeLater: true });
    expect(ids(v)).toEqual([1, 2, 3]);
    expect(v.laterCount).toBe(0);
  });
  it('is a risk when the reveal is in the active book or a later one, and then defaults to hidden', () => {
    for (const order of [2, 3]) {
      const v = bookStatesView({ states, reveal: reveal(order), activeOrder: 2, showNotes: false, includeLater: false });
      expect(v.risk).toBe(true);
      expect(v.defaultShowNotes).toBe(false);
      expect(v.items).toEqual([]);
      expect(v.hiddenNow).toBe(2);
    }
  });
  it('is not a risk when the reveal was in an earlier book', () => {
    const v = bookStatesView({ states, reveal: reveal(1), activeOrder: 2, showNotes: true, includeLater: false });
    expect(v.risk).toBe(false);
    expect(ids(v)).toEqual([1, 2]);
  });
  it('lets the user show notes despite the risk, still limited to the active book', () => {
    const v = bookStatesView({ states, reveal: reveal(3), activeOrder: 2, showNotes: true, includeLater: false });
    expect(ids(v)).toEqual([1, 2]);
  });
  it('fails closed when the active book is unknown', () => {
    const v = bookStatesView({ states, reveal: null, activeOrder: null, showNotes: true, includeLater: false });
    expect(v.items).toEqual([]);
    expect(v.laterCount).toBe(3);
    expect(bookStatesView({ states, reveal: reveal(1), activeOrder: null, showNotes: true, includeLater: false }).risk).toBe(true);
  });
  it('does not change its input', () => {
    const copy = structuredClone(states);
    bookStatesView({ states, reveal: null, activeOrder: 3, showNotes: true, includeLater: true });
    expect(states).toEqual(copy);
  });
  it('explains a risk only when there is one', () => {
    const v = bookStatesView({ states, reveal: reveal(2), activeOrder: 2, showNotes: false, includeLater: false });
    expect(riskReason(reveal(2), v)).toContain('Book 2');
    expect(riskReason(reveal(2), v)).toContain('chapter 7');
    expect(riskReason(null, v)).toBeNull();
    expect(riskReason(reveal(1), { risk: false })).toBeNull();
  });
});
