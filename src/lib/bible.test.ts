import { describe, expect, it } from 'vitest';
import { bibleCsv, bibleTable, bibleText, cellFor, cellState, cellSummary, csvField, filterBible, sortBible } from './bible';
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

describe('CSV and text export', () => {
  const books = [{ book_id: 'b1', title: 'One', series_order: 1 }, { book_id: 'b2', title: 'Two, the sequel', series_order: 2 }];
  it('escapes fields per RFC 4180', () => {
    expect(csvField('plain')).toBe('plain');
    expect(csvField('a,b')).toBe('"a,b"');
    expect(csvField('say "hi"')).toBe('"say ""hi"""');
    expect(csvField('line1\nline2')).toBe('"line1\nline2"');
    expect(csvField('a\r\nb')).toBe('"a\r\nb"');
    expect(csvField('')).toBe('');
    expect(csvField(' padded')).toBe('" padded"');
  });
  it('neutralises spreadsheet formulas with a leading single quote', () => {
    for (const s of ['=1+1', '+SUM(A1)', '-2+3', '@cmd', '\tx', '\rx']) {
      const f = csvField(s);
      expect(f.replace(/^"/, '').startsWith("'")).toBe(true);
    }
    expect(csvField('=HYPERLINK("http://x","y")')).toBe('"\'=HYPERLINK(""http://x"",""y"")"');
    expect(csvField('a=b')).toBe('a=b');
  });
  it('writes a header, one line per row in the given order, CRLF line ends and per-book columns', () => {
    const r = [
      row('1', 'Bram', { first: first(4), cells: [cell('b1', { role: 'cameo', status: 'dead', mention_count: 2, chapter_count: 1 })] }),
      row('2', '=Evil', { aliases: ['A', 'B'], type: 'place' })
    ];
    const csv = bibleCsv({ books }, r);
    const lines = csv.split('\r\n');
    expect(lines.at(-1)).toBe('');
    expect(lines[0]).toBe('Entry,Type,Aliases,First appearance,1. One: Role,1. One: Status,1. One: Mentions,1. One: Chapters,"2. Two, the sequel: Role","2. Two, the sequel: Status","2. Two, the sequel: Mentions","2. Two, the sequel: Chapters"');
    expect(lines[1]).toBe('Bram,Character,,"One, Chapter 4. t",cameo,dead,2,1,,,,');
    expect(lines[2]).toBe("'=Evil,Place,A; B,,,,,,,,,");
  });
  it('writes tab-separated text with cells flattened', () => {
    const r = [row('1', 'A\tB', { aliases: ['x\ny'] })];
    const t = bibleText({ books: [books[0]] }, r);
    const [h, l] = t.split('\n');
    expect(h.split('\t')).toHaveLength(8);
    expect(l.split('\t').slice(0, 3)).toEqual(['A B', 'Character', 'x y']);
    expect(t.endsWith('\n')).toBe(true);
  });
  it('does not mention the book in the first-appearance column for a one-book world', () => {
    expect(bibleTable({ books: [books[0]] }, [row('1', 'A', { first: first(1) })]).body[0][3]).toBe('Chapter 1. t');
  });
});
