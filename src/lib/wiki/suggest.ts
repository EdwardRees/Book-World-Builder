/** Pure helpers behind the `[[` suggestion list. */
import { normalizeTarget } from './links';
import type { EntryType } from '$lib/types';

/** One name or alias an entry can be linked by. */
export interface WikiTarget {
  entryId: string;
  /** The entry's name. */
  name: string;
  /** The text to link with: the name itself or one of its aliases. */
  text: string;
  type: EntryType;
}

export interface SuggestItem {
  key: string;
  /** What the link will say. */
  text: string;
  /** The entry it points at; null for "use as typed" (a link to an entry that doesn't exist yet). */
  entryId: string | null;
  detail: string;
}

export const MAX_SUGGESTIONS = 8;
const lc = (s: string) => normalizeTarget(s).toLowerCase();

/** The entry a link text points at right now (name or alias, ignoring case); null if none. First wins. */
export function resolveTargetText(targets: readonly WikiTarget[], text: string): string | null {
  const key = lc(text);
  if (!key) return null;
  return (targets.find((t) => lc(t.text) === key && lc(t.name) === key) ?? targets.find((t) => lc(t.text) === key))?.entryId ?? null;
}

/**
 * Suggestions for the text typed after `[[`: names and aliases containing it (prefix matches first, then
 * alphabetical), one row per distinct (entry, text), and finally "use as typed" when nothing matches exactly.
 */
export function suggestItems(targets: readonly WikiTarget[], query: string, limit = MAX_SUGGESTIONS): SuggestItem[] {
  const q = lc(query);
  const seen = new Set<string>();
  const hits = targets
    .filter((t) => !q || lc(t.text).includes(q) || lc(t.name).includes(q))
    .filter((t) => {
      const k = `${t.entryId}|${lc(t.text)}`;
      if (seen.has(k)) return false;
      seen.add(k);
      return true;
    })
    .sort((a, b) => {
      const pa = lc(a.text).startsWith(q) ? 0 : 1;
      const pb = lc(b.text).startsWith(q) ? 0 : 1;
      return pa - pb || a.text.localeCompare(b.text, undefined, { sensitivity: 'base' });
    });
  const items: SuggestItem[] = hits.slice(0, limit).map((t) => ({
    key: `${t.entryId}|${t.text}`,
    text: t.text,
    entryId: t.entryId,
    detail: lc(t.text) === lc(t.name) ? t.type : `alias of ${t.name}`
  }));
  const typed = normalizeTarget(query);
  if (typed && !targets.some((t) => lc(t.text) === lc(typed))) {
    items.push({ key: `typed|${typed}`, text: typed, entryId: null, detail: 'No entry yet (a broken link until you create one)' });
  }
  return items;
}
