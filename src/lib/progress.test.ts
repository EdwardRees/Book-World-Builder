import { describe, expect, it } from 'vitest';
import {
  DEFAULT_WORDS_PER_PAGE, TRIM_SIZES, WORDS_PER_PAGE, estimatePages, parseTrim, percentThrough, positionOf, statusCounts,
  totalWords, wordsPerPage
} from './progress';
import type { ChapterStatus } from './types';

const ch = (id: string, word_count: number, status: ChapterStatus = 'draft') => ({ id, word_count, status });

describe('wordsPerPage', () => {
  it('uses the table for each common trim size', () => {
    for (const t of TRIM_SIZES) expect(wordsPerPage(t)).toEqual({ value: WORDS_PER_PAGE[t], source: 'table' });
    expect(wordsPerPage('5x8').value).toBe(280);
    expect(wordsPerPage('5.5x8.5').value).toBe(325);
    expect(wordsPerPage('6x9').value).toBe(375);
    expect(wordsPerPage('6X9').value).toBe(375);
  });
  it('scales unknown sizes by area and falls back for junk', () => {
    expect(wordsPerPage('7x10')).toEqual({ value: 490, source: 'area' });
    expect(wordsPerPage('4.25x7')).toEqual({ value: 208, source: 'area' });
    expect(wordsPerPage('big')).toEqual({ value: DEFAULT_WORDS_PER_PAGE, source: 'default' });
    expect(wordsPerPage('')).toEqual({ value: DEFAULT_WORDS_PER_PAGE, source: 'default' });
  });
  it('the override wins; zero or negative overrides are ignored', () => {
    expect(wordsPerPage('5x8', 250)).toEqual({ value: 250, source: 'override' });
    expect(wordsPerPage('5x8', 0).source).toBe('table');
    expect(wordsPerPage('5x8', null).source).toBe('table');
    expect(wordsPerPage('5x8', -5).source).toBe('table');
  });
  it('bigger pages hold more words', () => {
    expect(WORDS_PER_PAGE['5x8']).toBeLessThan(WORDS_PER_PAGE['5.5x8.5']);
    expect(WORDS_PER_PAGE['5.5x8.5']).toBeLessThan(WORDS_PER_PAGE['6x9']);
  });
});

describe('estimatePages', () => {
  it('rounds up and handles zero', () => {
    expect(estimatePages(0, 280)).toBe(0);
    expect(estimatePages(1, 280)).toBe(1);
    expect(estimatePages(280, 280)).toBe(1);
    expect(estimatePages(281, 280)).toBe(2);
    expect(estimatePages(80000, 280)).toBe(286);
    expect(estimatePages(80000, 375)).toBe(214);
    expect(estimatePages(-5, 280)).toBe(0);
    expect(estimatePages(100, 0)).toBe(0);
  });
});

describe('percentThrough', () => {
  const chapters = [ch('a', 1000), ch('b', 3000), ch('c', 1000), ch('d', 5000)];
  it('counts words through the current chapter', () => {
    expect(percentThrough(chapters, 'a')).toBe(10);
    expect(percentThrough(chapters, 'b')).toBe(40);
    expect(percentThrough(chapters, 'd')).toBe(100);
  });
  it('is 0 for zero words, unknown or missing chapter, and no chapters', () => {
    expect(percentThrough([ch('a', 0), ch('b', 0)], 'b')).toBe(0);
    expect(percentThrough(chapters, 'zzz')).toBe(0);
    expect(percentThrough(chapters, null)).toBe(0);
    expect(percentThrough([], 'a')).toBe(0);
  });
  it('works for a single chapter and rounds to one decimal', () => {
    expect(percentThrough([ch('only', 500)], 'only')).toBe(100);
    expect(percentThrough([ch('a', 1), ch('b', 2)], 'a')).toBe(33.3);
  });
});

describe('other helpers', () => {
  it('totalWords, positionOf, statusCounts', () => {
    const cs = [ch('a', 10, 'final'), ch('b', 20, 'draft'), ch('c', 5, 'draft'), ch('d', 1, 'revising')];
    expect(totalWords(cs)).toBe(36);
    expect(totalWords([])).toBe(0);
    expect(positionOf(cs, 'c')).toEqual({ index: 3, count: 4 });
    expect(positionOf(cs, 'x')).toBeNull();
    expect(statusCounts(cs)).toEqual({ draft: 2, revising: 1, final: 1 });
    expect(statusCounts([])).toEqual({ draft: 0, revising: 0, final: 0 });
  });
  it('parseTrim', () => {
    expect(parseTrim('5.5x8.5')).toEqual({ w: 5.5, h: 8.5 });
    expect(parseTrim('0x8')).toBeNull();
    expect(parseTrim('5-8')).toBeNull();
  });
});
