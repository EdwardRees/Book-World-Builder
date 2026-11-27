/** Pure helpers for the Publish wiki page. */
import type { WikiEntryStatus, WikiHorizon } from './types';

export type HorizonMode = 'everything' | 'book' | 'chapter';

/** The horizon the form describes, or null while the chosen book or chapter is not set yet. */
export function horizonFor(mode: HorizonMode, bookId: string, chapterId: string): WikiHorizon | null {
  if (mode === 'everything') return { kind: 'everything' };
  if (mode === 'book') return bookId ? { kind: 'book', id: bookId } : null;
  return chapterId ? { kind: 'chapter', id: chapterId } : null;
}

/** Entries whose name or type contains the text (case-insensitive); withheld ones first when `withheldFirst`. */
export function filterStatuses(rows: WikiEntryStatus[], query: string, withheldFirst = false): WikiEntryStatus[] {
  const q = query.trim().toLowerCase();
  const out = rows.filter((r) => !q || r.name.toLowerCase().includes(q) || r.type.includes(q));
  return withheldFirst ? [...out].sort((a, b) => Number(a.included) - Number(b.included)) : out;
}

export function sizeLabel(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024).toLocaleString()} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

export const plural = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString()} ${n === 1 ? one : many}`;
