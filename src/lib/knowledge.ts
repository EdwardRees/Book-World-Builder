import { chapterOptionLabel, isMultiBook } from './graph';
import type { Fact, Stance, WorldChapter } from './types';

/** Chapter selector options in story order (book prefix only when the world has several books). */
export function chapterOptions(chapters: WorldChapter[]): { id: string; label: string }[] {
  const multi = isMultiBook(chapters);
  return chapters.map((c) => ({ id: c.id, label: chapterOptionLabel(c, multi) }));
}

/** A chapter's label by id, or the fallback when it is null or unknown. */
export function chapterLabelOf(chapters: WorldChapter[], id: string | null, fallback: string): string {
  const c = id ? chapters.find((x) => x.id === id) : undefined;
  return c ? chapterOptionLabel(c, isMultiBook(chapters)) : fallback;
}

export const STANCE_LABEL: Record<Stance, string> = { knows: 'Knows', believes: 'Believes', suspects: 'Suspects' };

/** "Chapter 3", or "From the start" for an open learned-at, or a note when its chapter was deleted. */
export function learnedText(chapters: WorldChapter[], r: { learned_chapter_id: string | null; learned_cleared: boolean }): string {
  if (r.learned_chapter_id) return chapterLabelOf(chapters, r.learned_chapter_id, 'Unknown chapter');
  return r.learned_cleared ? 'Chapter deleted (reads as from the start)' : 'From the start';
}

/** Where the reader learns the fact. */
export function revealText(chapters: WorldChapter[], f: Pick<Fact, 'reveal_chapter_id'>): string {
  return f.reveal_chapter_id ? chapterLabelOf(chapters, f.reveal_chapter_id, 'Unknown chapter') : 'From the start';
}

/** A short label for a fact in a select, e.g. "The queen lives (about Aria)" with a lie marker. */
export function factLabel(f: Fact, max = 80): string {
  const t = f.text.replace(/\s+/g, ' ').trim();
  const text = t.length > max ? `${t.slice(0, max - 1)}…` : t;
  return `${text}${f.is_true ? '' : ' [lie or rumour]'}${f.about_entry_name ? ` (about ${f.about_entry_name})` : ''}`;
}
