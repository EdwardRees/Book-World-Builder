/** Helpers for wiki index pages (pure). */
import type { EntryType } from '$lib/types';

export interface IndexLike { name: string; type: EntryType }

/** The A-Z heading for a name: its first letter without accents, uppercased; '#' for digits and symbols. */
export function azLetter(name: string): string {
  const first = name.trim().normalize('NFD').replace(/[̀-ͯ]/g, '').charAt(0).toUpperCase();
  return /^[A-Z]$/.test(first) ? first : /\p{L}/u.test(first) ? first : '#';
}

export interface AzGroup<T> { letter: string; entries: T[] }

/** Groups entries under their first letter, A-Z with '#' last. Entries keep their given order within a group. */
export function azGroups<T extends { name: string }>(entries: T[]): AzGroup<T>[] {
  const sorted = [...entries].sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }));
  const groups: AzGroup<T>[] = [];
  for (const e of sorted) {
    const letter = azLetter(e.name);
    const g = groups.find((x) => x.letter === letter);
    if (g) g.entries.push(e);
    else groups.push({ letter, entries: [e] });
  }
  return groups.sort((a, b) => (a.letter === '#' ? 1 : b.letter === '#' ? -1 : a.letter.localeCompare(b.letter)));
}

/** URL of a wiki entry page. Slugs can contain non-ASCII letters, so they are encoded. */
export function wikiHref(slug: string): string {
  return `/wiki/${encodeURIComponent(slug)}`;
}
