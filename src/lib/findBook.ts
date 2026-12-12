import { data } from '$lib/data';
import { countInDoc, replaceInDoc, type FindOptions } from '$lib/findReplace';
import { chapterLabel } from '$lib/stores/manuscript.svelte';
import type { ReplaceEdit } from '$lib/types';

export interface BookScan {
  chapters: { id: string; title: string; label: string; count: number; updated_at: string; content: string }[];
  total: number;
}

/** Counts matches in every chapter (fetched in the given order, from the database, not the editor). */
export async function scanBook(_bookId: string, ids: string[], query: string, opts: FindOptions): Promise<BookScan> {
  const chapters: BookScan['chapters'] = [];
  let total = 0;
  for (const id of ids) {
    const ch = await data.getChapter(id);
    let count = 0;
    if (query) {
      try {
        count = countInDoc(JSON.parse(ch.content), query, opts);
      } catch {
        // malformed content: treat as no matches so one bad chapter does not fail the scan
      }
    }
    total += count;
    chapters.push({ id, title: ch.title, label: chapterLabel(ch), count, updated_at: ch.updated_at, content: ch.content });
  }
  return { chapters, total };
}

/** Replaces in every chapter with matches in one atomic backend call; a stale scan or any failure rejects with the backend message. */
export async function replaceInBook(
  bookId: string,
  scan: BookScan,
  query: string,
  replacement: string,
  opts: FindOptions
): Promise<{ replaced: number; chapters: number }> {
  const edits: ReplaceEdit[] = [];
  let replaced = 0;
  for (const c of scan.chapters) {
    if (c.count === 0) continue;
    const r = replaceInDoc(JSON.parse(c.content), query, replacement, opts);
    if (r.count === 0) continue;
    replaced += r.count;
    edits.push({ chapter_id: c.id, content: JSON.stringify(r.doc), expected_updated_at: c.updated_at });
  }
  if (edits.length === 0) return { replaced: 0, chapters: 0 };
  try {
    await data.replaceInChapters(bookId, edits);
  } catch (e) {
    throw e instanceof Error ? e : new Error(String(e));
  }
  return { replaced, chapters: edits.length };
}
