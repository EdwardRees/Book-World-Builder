import type { ChapterKind, EntrySummary, EntryType } from './types';

export const ENTRY_TYPES: { type: EntryType; label: string; plural: string }[] = [
  { type: 'character', label: 'Character', plural: 'Characters' },
  { type: 'faction', label: 'Faction', plural: 'Factions' },
  { type: 'family', label: 'Family', plural: 'Families' },
  { type: 'place', label: 'Place', plural: 'Places' },
  { type: 'item', label: 'Item', plural: 'Items' },
  { type: 'event', label: 'Event', plural: 'Events' },
  { type: 'concept', label: 'Concept', plural: 'Concepts' },
  { type: 'system', label: 'System', plural: 'Systems' },
  { type: 'other', label: 'Other', plural: 'Other' }
];

export const typeLabel = (t: EntryType) => ENTRY_TYPES.find((x) => x.type === t)?.label ?? t;

export interface EntryGroup { type: EntryType; label: string; entries: EntrySummary[] }

/** Ordered entries (sort_order set) first by that order, then the rest by name, then id. */
function compareEntries(a: EntrySummary, b: EntrySummary): number {
  const ao = a.sort_order ?? null;
  const bo = b.sort_order ?? null;
  if (ao !== null && bo !== null && ao !== bo) return ao - bo;
  if (ao !== null && bo === null) return -1;
  if (ao === null && bo !== null) return 1;
  return a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
}

/** Moves `id` one place up (-1) or down (1); null when it is absent or already at the edge. */
export function moveInList(ids: string[], id: string, delta: -1 | 1): string[] | null {
  const i = ids.indexOf(id);
  const j = i + delta;
  if (i < 0 || j < 0 || j >= ids.length) return null;
  const out = ids.slice();
  [out[i], out[j]] = [out[j], out[i]];
  return out;
}

/** Moves `dragId` to the position of `targetId`; null when nothing changes. */
export function dropInList(ids: string[], dragId: string, targetId: string): string[] | null {
  if (dragId === targetId) return null;
  const from = ids.indexOf(dragId);
  const to = ids.indexOf(targetId);
  if (from < 0 || to < 0) return null;
  const out = ids.slice();
  out.splice(from, 1);
  out.splice(to, 0, dragId);
  return out;
}

/** Manual reordering only makes sense on the full, unsearched list. */
export function canReorder(filter: EntryType | 'all', search: string): boolean {
  return filter === 'all' && search.trim() === '';
}

/** Groups entries by type in canonical order, optionally restricted to one type or a name search. Empty groups are dropped. */
export function groupEntries(entries: EntrySummary[], filterType: EntryType | 'all' = 'all', search = ''): EntryGroup[] {
  const q = search.trim().toLowerCase();
  return ENTRY_TYPES.filter((t) => filterType === 'all' || t.type === filterType)
    .map((t) => ({
      type: t.type,
      label: t.plural,
      entries: entries
        .filter((e) => e.type === t.type && (!q || e.name.toLowerCase().includes(q)))
        .sort(compareEntries)
    }))
    .filter((g) => g.entries.length > 0);
}

/** "Chapter 3. The Ferry", "Prologue", matching the outline's labels. */
export function chapterRefLabel(c: { kind: ChapterKind | string; number_label: string | null; title: string }): string {
  if (c.kind === 'chapter') return `Chapter ${c.number_label ?? ''}${c.title ? '. ' + c.title : ''}`.trim();
  return c.title || c.kind.replace(/_/g, ' ');
}

export interface BookGroup<T> { book_id: string; book_title: string; items: T[] }

/** Groups rows (appearances, chapters) by book, keeping the incoming order, which is story order. */
export function groupByBook<T extends { book_id: string; book_title: string }>(items: T[]): BookGroup<T>[] {
  const groups: BookGroup<T>[] = [];
  for (const it of items) {
    let g = groups.find((x) => x.book_id === it.book_id);
    if (!g) groups.push((g = { book_id: it.book_id, book_title: it.book_title, items: [] }));
    g.items.push(it);
  }
  return groups;
}

/** Human sentence for an alias that collides with other entries. */
export function collisionMessage(names: string[]): string {
  if (names.length === 0) return '';
  const list = names.length <= 2 ? names.join(' and ') : `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`;
  return `Also used by ${list}. Mark it ambiguous on each entry to leave it out of the counts until you've reviewed it.`;
}

/** Entries whose name contains the query (case-insensitive), name-sorted, prefix matches first. */
export function filterEntriesByName<T extends { name: string }>(entries: T[], query: string): T[] {
  const q = query.trim().toLowerCase();
  const byName = [...entries].sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }));
  if (!q) return byName;
  const hits = byName.filter((e) => e.name.toLowerCase().includes(q));
  return [...hits.filter((e) => e.name.toLowerCase().startsWith(q)), ...hits.filter((e) => !e.name.toLowerCase().startsWith(q))];
}
