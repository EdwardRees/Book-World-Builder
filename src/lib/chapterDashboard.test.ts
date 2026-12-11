import { describe, expect, it } from 'vitest';
import type { ChapterOverview } from '$lib/types';
import { barPercent, filterChapters, parseLayout, parsePovFilter, parseStatusFilter } from './chapterDashboard';

const row = (id: string, status: ChapterOverview['status'], pov: string | null): ChapterOverview => ({
  id, position: 1, kind: 'chapter', number_label: id, title: id, word_count: 10, status, summary_text: null, pov_entry_id: pov
});
const rows = [row('a', 'draft', 'p1'), row('b', 'final', 'p2'), row('c', 'draft', null), row('d', 'draft', 'gone')];

describe('filterChapters', () => {
  it('returns all rows in order for all/all', () => {
    expect(filterChapters(rows, 'all', 'all')).toEqual(rows);
  });
  it('filters by status only', () => {
    expect(filterChapters(rows, 'final', 'all').map((r) => r.id)).toEqual(['b']);
  });
  it('filters by POV only', () => {
    expect(filterChapters(rows, 'all', 'p1').map((r) => r.id)).toEqual(['a']);
  });
  it('combines status and POV with AND', () => {
    expect(filterChapters(rows, 'draft', 'p2')).toEqual([]);
    expect(filterChapters(rows, 'draft', 'p1').map((r) => r.id)).toEqual(['a']);
  });
  it('none matches a null POV and, when known ids are given, an id missing from them', () => {
    expect(filterChapters(rows, 'all', 'none').map((r) => r.id)).toEqual(['c']);
    expect(filterChapters(rows, 'all', 'none', new Set(['p1', 'p2'])).map((r) => r.id)).toEqual(['c', 'd']);
  });
});

describe('barPercent', () => {
  it('scales, clamps and guards', () => {
    expect(barPercent(50, 200)).toBe(25);
    expect(barPercent(0, 0)).toBe(0);
    expect(barPercent(300, 200)).toBe(100);
    expect(barPercent(-5, 200)).toBe(0);
  });
});

describe('parse helpers', () => {
  it('fall back to defaults on garbage', () => {
    expect(parseLayout('list')).toBe('list');
    expect(parseLayout('zzz')).toBe('cards');
    expect(parseLayout(undefined)).toBe('cards');
    expect(parseStatusFilter('final')).toBe('final');
    expect(parseStatusFilter('zzz')).toBe('all');
    expect(parseStatusFilter(undefined)).toBe('all');
    expect(parsePovFilter('none')).toBe('none');
    expect(parsePovFilter('e1')).toBe('e1');
    expect(parsePovFilter('')).toBe('all');
    expect(parsePovFilter(undefined)).toBe('all');
  });
});
