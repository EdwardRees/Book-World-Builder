import { data } from '$lib/data';
import { countInDoc, replaceInDoc, type FindOptions } from '$lib/findReplace';
import { chapterLabel } from '$lib/stores/manuscript.svelte';
import type { ReplaceEdit } from '$lib/types';

export interface BookScan {
  chapters: {
    id: string; title: string; label: string;
    /** Matches found (what Next / Previous move through). */
    count: number;
    /** With a replacement: the matches that would change (a match already equal to the replacement is skipped). */
    replaceCount?: number;
    updated_at: string; content: string;
  }[];
  total: number;
  /** With a replacement: the sum of `replaceCount`, the number Replace all will report. */
  replaceTotal?: number;
}

/**
 * Counts matches in every chapter (fetched in the given order, from the database, not the editor).
 * Given a `replacement`, also counts per chapter how many of them a replace would actually change.
 */
export async function scanBook(_bookId: string, ids: string[], query: string, opts: FindOptions, replacement?: string): Promise<BookScan> {
  const chapters: BookScan['chapters'] = [];
  let total = 0;
  let replaceTotal = 0;
  for (const id of ids) {
    const ch = await data.getChapter(id);
    let count = 0;
    let replaceCount = 0;
    if (query) {
      try {
        const doc = JSON.parse(ch.content);
        count = countInDoc(doc, query, opts);
        if (replacement !== undefined) replaceCount = countInDoc(doc, query, opts, replacement);
      } catch {
        // malformed content: treat as no matches so one bad chapter does not fail the scan
      }
    }
    total += count;
    replaceTotal += replaceCount;
    chapters.push({
      id, title: ch.title, label: chapterLabel(ch), count, ...(replacement !== undefined ? { replaceCount } : {}),
      updated_at: ch.updated_at, content: ch.content
    });
  }
  return replacement !== undefined ? { chapters, total, replaceTotal } : { chapters, total };
}

/** The matches Replace all would change in a chapter of a scan (all of them when the scan had no replacement). */
export const toReplace = (c: BookScan['chapters'][number]) => c.replaceCount ?? c.count;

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
    if (toReplace(c) === 0) continue;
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
