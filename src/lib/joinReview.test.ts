import { describe, expect, it } from 'vitest';
import { defaultChoices, joinTargets, setMerge } from './joinReview';
import type { BookSummary, JoinPreview, MatchCandidate, ShelfWorld } from './types';

const book = (id: string, world: string, title = id): BookSummary => ({
  book_id: id, world_id: world, title, subtitle: null, author: null, series_order: 1, trim_size: '5x8',
  chapter_count: 1, word_count: 10, last_edited: 't', cover_asset_id: null
});
const match = (incoming: string, series: string): MatchCandidate => ({
  incoming_id: incoming, incoming_name: incoming.toUpperCase(), entry_type: 'character', series_id: series, series_name: series.toUpperCase()
});
const preview = (matches: MatchCandidate[]): JoinPreview => ({ book_id: 'b', target_world_id: 'w', target_is_standalone: false, matches, moving_entries: 4 });

describe('defaultChoices', () => {
  it('keeps every matched entry separate', () => {
    expect(defaultChoices(preview([match('a', 'x'), match('b', 'y')]))).toEqual([
      { incoming_id: 'a', merge_into: null },
      { incoming_id: 'b', merge_into: null }
    ]);
  });
  it('is empty with no matches, and lists an incoming entry once', () => {
    expect(defaultChoices(preview([]))).toEqual([]);
    expect(defaultChoices(preview([match('a', 'x'), match('a', 'y')]))).toEqual([{ incoming_id: 'a', merge_into: null }]);
  });
});

describe('setMerge', () => {
  const start = [{ incoming_id: 'a', merge_into: null }, { incoming_id: 'b', merge_into: null }];
  it('sets one entry to merge, leaving the others and the input alone', () => {
    const next = setMerge(start, 'b', 'y');
    expect(next).toEqual([{ incoming_id: 'a', merge_into: null }, { incoming_id: 'b', merge_into: 'y' }]);
    expect(start[1].merge_into).toBeNull();
  });
  it('sets it back to keep separate with null', () => {
    expect(setMerge(setMerge(start, 'a', 'x'), 'a', null)).toEqual(start);
  });
  it('ignores an id that is not listed', () => {
    expect(setMerge(start, 'zzz', 'x')).toEqual(start);
  });
});

describe('joinTargets', () => {
  const shelf: ShelfWorld[] = [
    { world_id: 'w1', name: 'The Saga', is_series: true, books: [book('s1', 'w1'), book('s2', 'w1')] },
    { world_id: 'w2', name: 'Lone', is_series: false, books: [book('lone', 'w2', 'Lone Star')] },
    { world_id: 'w3', name: 'My World', is_series: true, books: [book('t1', 'w3'), book('t2', 'w3')] },
    { world_id: 'w4', name: 'Solo Saga', is_series: true, books: [book('one', 'w4', 'Only One')] },
    { world_id: 'w5', name: 'Other', is_series: false, books: [book('other', 'w5', 'Other Book')] }
  ];
  it('lists series by name and standalone books as "Combine with", leaving out the book\'s own world', () => {
    expect(joinTargets(shelf, 'lone')).toEqual([
      { worldId: 'w1', label: 'The Saga', standalone: false },
      { worldId: 'w3', label: 'Untitled series', standalone: false },
      { worldId: 'w4', label: 'Solo Saga', standalone: false },
      { worldId: 'w5', label: 'Combine with Other Book', standalone: true, title: 'Other Book' }
    ]);
  });
  it('a book in a named series of one can join any other world', () => {
    expect(joinTargets(shelf, 'one').map((t) => t.worldId)).toEqual(['w1', 'w2', 'w3', 'w5']);
  });
  it('is empty when there is nowhere else to go', () => {
    expect(joinTargets([shelf[1]], 'lone')).toEqual([]);
  });
});
