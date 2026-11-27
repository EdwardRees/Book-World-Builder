import type { BibleCell, BibleRow, EntryType } from './types';

export type BibleSortKey = 'name' | 'first';
export type SortDir = 'asc' | 'desc';

const collator = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true });

/** Rows of one type (or all) whose name, aliases, or any recorded role or status contains the text (case-insensitive). */
export function filterBible(rows: BibleRow[], type: EntryType | 'all', query: string): BibleRow[] {
  const q = query.trim().toLowerCase();
  return rows.filter((r) => {
    if (type !== 'all' && r.type !== type) return false;
    if (!q) return true;
    const haystack = [r.name, ...r.aliases, ...r.cells.flatMap((c) => [c.role ?? '', c.status ?? ''])];
    return haystack.some((t) => t.toLowerCase().includes(q));
  });
}

/**
 * Sorts by name, or by first appearance in story order (entries never mentioned go last whichever the direction).
 * Ties fall back to the name so the order is stable.
 */
export function sortBible(rows: BibleRow[], key: BibleSortKey, dir: SortDir): BibleRow[] {
  const sign = dir === 'asc' ? 1 : -1;
  return [...rows].sort((a, b) => {
    if (key === 'first') {
      const [x, y] = [a.first?.rank, b.first?.rank];
      if (x === undefined && y !== undefined) return 1;
      if (y === undefined && x !== undefined) return -1;
      if (x !== undefined && y !== undefined && x !== y) return sign * (x - y);
      return collator.compare(a.name, b.name);
    }
    return sign * collator.compare(a.name, b.name) || collator.compare(a.entry_id, b.entry_id);
  });
}

/** The state part of a cell ("protagonist, alive"); empty when no state is recorded. */
export function cellState(c: BibleCell | undefined): string {
  return [c?.role, c?.status].filter(Boolean).join(', ');
}

/** Screen-reader and tooltip text for a cell, e.g. "protagonist, alive; 12 mentions in 3 chapters". */
export function cellSummary(c: BibleCell | undefined): string {
  if (!c) return 'Not mentioned, no state';
  const parts: string[] = [];
  const st = cellState(c);
  if (st) parts.push(st);
  else if (c.has_summary) parts.push('summary recorded');
  parts.push(c.mention_count === 0 ? 'not mentioned' : `${c.mention_count} ${c.mention_count === 1 ? 'mention' : 'mentions'} in ${c.chapter_count} ${c.chapter_count === 1 ? 'chapter' : 'chapters'}`);
  return parts.join('; ');
}

/** The cell for a book, if the entry has one there. */
export function cellFor(row: BibleRow, bookId: string): BibleCell | undefined {
  return row.cells.find((c) => c.book_id === bookId);
}
