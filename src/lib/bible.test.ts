import { describe, expect, it } from 'vitest';
import { cellFor, cellState, cellSummary, filterBible, sortBible } from './bible';
import type { BibleCell, BibleRow } from './types';

const cell = (book_id: string, over: Partial<BibleCell> = {}): BibleCell => ({ book_id, mention_count: 0, chapter_count: 0, role: null, status: null, has_summary: false, ...over });
const row = (id: string, name: string, over: Partial<BibleRow> = {}): BibleRow => ({ entry_id: id, name, slug: id, type: 'character', aliases: [], first: null, cells: [], ...over });
const first = (rank: number) => ({ book_id: 'b1', book_title: 'One', chapter_id: `c${rank}`, kind: 'chapter' as const, number_label: String(rank), title: 't', rank });

const rows = [
  row('1', 'Bram', { first: first(4), cells: [cell('b1', { role: 'cameo', status: 'dead', mention_count: 2, chapter_count: 1 })] }),
  row('2', 'aria', { aliases: ['the Ferrywoman'], first: first(1) }),
  row('3', 'Tower', { type: 'place', first: first(9) }),
  row('4', 'Unused')
];

describe('bible helpers', () => {
  it('filters by type', () => {
    expect(filterBible(rows, 'place', '').map((r) => r.name)).toEqual(['Tower']);
    expect(filterBible(rows, 'all', '')).toHaveLength(4);
  });
  it('searches names, aliases, roles and statuses, ignoring case and blanks', () => {
    expect(filterBible(rows, 'all', 'ferry').map((r) => r.name)).toEqual(['aria']);
    expect(filterBible(rows, 'all', ' CAMEO ').map((r) => r.name)).toEqual(['Bram']);
    expect(filterBible(rows, 'all', 'dead').map((r) => r.name)).toEqual(['Bram']);
    expect(filterBible(rows, 'place', 'ferry')).toEqual([]);
  });
  it('sorts by name case-insensitively in both directions', () => {
    expect(sortBible(rows, 'name', 'asc').map((r) => r.name)).toEqual(['aria', 'Bram', 'Tower', 'Unused']);
    expect(sortBible(rows, 'name', 'desc').map((r) => r.name)).toEqual(['Unused', 'Tower', 'Bram', 'aria']);
  });
  it('sorts by first appearance in story order, never-mentioned entries last either way', () => {
    expect(sortBible(rows, 'first', 'asc').map((r) => r.name)).toEqual(['aria', 'Bram', 'Tower', 'Unused']);
    expect(sortBible(rows, 'first', 'desc').map((r) => r.name)).toEqual(['Tower', 'Bram', 'aria', 'Unused']);
  });
  it('does not mutate its input', () => {
    const copy = [...rows];
    sortBible(rows, 'first', 'desc');
    expect(rows).toEqual(copy);
  });
  it('describes cells', () => {
    const c = rows[0].cells[0];
    expect(cellState(c)).toBe('cameo, dead');
    expect(cellSummary(c)).toBe('cameo, dead; 2 mentions in 1 chapter');
    expect(cellSummary(undefined)).toBe('Not mentioned, no state');
    expect(cellSummary(cell('b', { has_summary: true }))).toBe('summary recorded; not mentioned');
    expect(cellFor(rows[0], 'b1')).toBe(c);
    expect(cellFor(rows[0], 'zz')).toBeUndefined();
  });
});
