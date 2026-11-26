import type { ChapterStatus, ChapterSummary } from './types';

/**
 * Typical words per printed page by trim size (inches, 'WxH'). These are rough, commonly quoted figures
 * for trade-paperback fiction with ordinary margins, 11 to 12 pt type and 1.15 to 1.3 line spacing; real
 * layouts vary a lot (font, margins, chapter openers, dialogue), so the result is only ever an estimate.
 */
export const WORDS_PER_PAGE: Record<string, number> = {
  '5x8': 280,
  '5.25x8': 295,
  '5.5x8.5': 325,
  '6x9': 375
};
/** Sizes offered in the picker. */
export const TRIM_SIZES = Object.keys(WORDS_PER_PAGE);
/** Other trim sizes scale by page area: about this many words per square inch (5x8 = 280). */
export const WORDS_PER_SQUARE_INCH = 7;
export const DEFAULT_WORDS_PER_PAGE = 300;

export type WppSource = 'override' | 'table' | 'area' | 'default';

export function parseTrim(trim: string): { w: number; h: number } | null {
  const m = /^(\d+(?:\.\d+)?)x(\d+(?:\.\d+)?)$/i.exec(trim.trim());
  if (!m) return null;
  const w = Number(m[1]), h = Number(m[2]);
  return w > 0 && h > 0 ? { w, h } : null;
}

/** Words per page: the author's override, else the table, else a scaled guess from the page area. */
export function wordsPerPage(trim: string, override?: number | null): { value: number; source: WppSource } {
  if (override && override > 0) return { value: Math.round(override), source: 'override' };
  const key = trim.trim().toLowerCase();
  if (key in WORDS_PER_PAGE) return { value: WORDS_PER_PAGE[key], source: 'table' };
  const t = parseTrim(key);
  if (t) return { value: Math.max(50, Math.round(t.w * t.h * WORDS_PER_SQUARE_INCH)), source: 'area' };
  return { value: DEFAULT_WORDS_PER_PAGE, source: 'default' };
}

/** Whole pages needed for `words` (0 words = 0 pages). */
export function estimatePages(words: number, wpp: number): number {
  if (!(words > 0) || !(wpp > 0)) return 0;
  return Math.ceil(words / wpp);
}

export function totalWords(chapters: Pick<ChapterSummary, 'word_count'>[]): number {
  return chapters.reduce((n, c) => n + c.word_count, 0);
}

/** Percent (0 to 100, one decimal) of the book's words up to and including the current chapter. */
export function percentThrough(chapters: Pick<ChapterSummary, 'id' | 'word_count'>[], currentId: string | null | undefined): number {
  const total = totalWords(chapters);
  const i = chapters.findIndex((c) => c.id === currentId);
  if (total <= 0 || i < 0) return 0;
  return Math.round((totalWords(chapters.slice(0, i + 1)) / total) * 1000) / 10;
}

export function positionOf(chapters: { id: string }[], currentId: string | null | undefined): { index: number; count: number } | null {
  const i = chapters.findIndex((c) => c.id === currentId);
  return i < 0 ? null : { index: i + 1, count: chapters.length };
}

export function statusCounts(chapters: Pick<ChapterSummary, 'status'>[]): Record<ChapterStatus, number> {
  const out: Record<ChapterStatus, number> = { draft: 0, revising: 0, final: 0 };
  for (const c of chapters) if (c.status in out) out[c.status]++;
  return out;
}
