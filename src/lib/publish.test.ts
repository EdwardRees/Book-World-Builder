import { describe, expect, it } from 'vitest';
import { filterStatuses, horizonFor, plural, sizeLabel } from './publish';
import type { WikiEntryStatus } from './types';

const row = (name: string, type: WikiEntryStatus['type'], included: boolean): WikiEntryStatus => ({ id: name, name, type, reveal_chapter_id: null, included });

describe('horizonFor', () => {
  it('builds each kind and refuses an unset book or chapter', () => {
    expect(horizonFor('everything', '', '')).toEqual({ kind: 'everything' });
    expect(horizonFor('book', 'b1', 'c1')).toEqual({ kind: 'book', id: 'b1' });
    expect(horizonFor('chapter', 'b1', 'c1')).toEqual({ kind: 'chapter', id: 'c1' });
    expect(horizonFor('book', '', 'c1')).toBeNull();
    expect(horizonFor('chapter', 'b1', '')).toBeNull();
  });
});

describe('filterStatuses', () => {
  const rows = [row('Mira', 'character', true), row('Zorblax', 'character', false), row('Harbor', 'place', true)];
  it('matches names and types, case-insensitively', () => {
    expect(filterStatuses(rows, 'ZOR').map((r) => r.name)).toEqual(['Zorblax']);
    expect(filterStatuses(rows, 'place').map((r) => r.name)).toEqual(['Harbor']);
    expect(filterStatuses(rows, '  ').length).toBe(3);
  });
  it('can list withheld entries first', () => {
    expect(filterStatuses(rows, '', true)[0].name).toBe('Zorblax');
  });
});

describe('labels', () => {
  it('formats sizes and plurals', () => {
    expect(sizeLabel(10)).toBe('10 B');
    expect(sizeLabel(2048)).toBe('2 KB');
    expect(sizeLabel(3 * 1024 * 1024)).toBe('3.0 MB');
    expect(plural(1, 'entry', 'entries')).toBe('1 entry');
    expect(plural(2, 'page')).toBe('2 pages');
  });
});
