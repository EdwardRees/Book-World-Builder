import type { ChapterKind, EntryGroup, EntrySummary, EntryType, LayoutSlot } from './types';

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

/** One group (or null = ungrouped) of a type section, with the entries shown under it. */
export interface Block { group: EntryGroup | null; entries: EntrySummary[] }
/** One entry type's section of the list: all its entries, and the same entries split into blocks. */
export interface TypeSection { type: EntryType; label: string; entries: EntrySummary[]; blocks: Block[] }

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

/**
 * Splits entries into one section per type in canonical order (optionally one type, or a name search; empty sections
 * are dropped). Each section's blocks follow the writer's groups (by their order), members in saved order, with the
 * ungrouped entries last. An entry naming an unknown group counts as ungrouped. Empty groups show unless searching.
 */
export function groupEntries(entries: EntrySummary[], filterType: EntryType | 'all' = 'all', search = '', groups: EntryGroup[] = []): TypeSection[] {
  const q = search.trim().toLowerCase();
  return ENTRY_TYPES.filter((t) => filterType === 'all' || t.type === filterType)
    .map((t) => {
      const mine = entries.filter((e) => e.type === t.type && (!q || e.name.toLowerCase().includes(q)));
      const own = groups.filter((g) => g.type === t.type).sort((a, b) => a.sort_order - b.sort_order || (a.id < b.id ? -1 : 1));
      const known = new Set(own.map((g) => g.id));
      const blocks: Block[] = own
        .map((g) => ({ group: g, entries: mine.filter((e) => e.group_id === g.id).sort(compareEntries) }))
        .filter((b) => b.entries.length > 0 || !q);
      const loose = mine.filter((e) => !e.group_id || !known.has(e.group_id)).sort(compareEntries);
      // With groups present the Ungrouped block always shows (when not searching), even empty: it is a drop target.
      if (loose.length > 0 || (!q && own.length > 0)) blocks.push({ group: null, entries: loose });
      return { type: t.type, label: t.plural, entries: blocks.flatMap((b) => b.entries), blocks };
    })
    .filter((s) => s.entries.length > 0);
}

/** The full arrangement of a section as slots: every group of its type (empty ones too), then the ungrouped slot. */
export function layoutOf(section: TypeSection, allGroups: EntryGroup[]): LayoutSlot[] {
  const slots: LayoutSlot[] = allGroups
    .filter((g) => g.type === section.type)
    .sort((a, b) => a.sort_order - b.sort_order || (a.id < b.id ? -1 : 1))
    .map((g) => ({ group_id: g.id, entry_ids: section.blocks.find((b) => b.group?.id === g.id)?.entries.map((e) => e.id) ?? [] }));
  slots.push({ group_id: null, entry_ids: section.blocks.find((b) => b.group === null)?.entries.map((e) => e.id) ?? [] });
  return slots;
}

const cloneSlots = (slots: LayoutSlot[]): LayoutSlot[] => slots.map((s) => ({ group_id: s.group_id, entry_ids: s.entry_ids.slice() }));
const slotOf = (slots: LayoutSlot[], id: string) => slots.findIndex((s) => s.entry_ids.includes(id));

/** Moves `id` one place up (-1) or down (1) inside its own slot; null at the slot's edge or when absent. */
export function moveInLayout(slots: LayoutSlot[], id: string, delta: -1 | 1): LayoutSlot[] | null {
  const k = slotOf(slots, id);
  if (k < 0) return null;
  const next = moveInList(slots[k].entry_ids, id, delta);
  if (!next) return null;
  const out = cloneSlots(slots);
  out[k].entry_ids = next;
  return out;
}

/** Drops `dragId` on `targetId`: reorders inside one slot, or moves into the target's slot just before the target. */
export function dropOnEntry(slots: LayoutSlot[], dragId: string, targetId: string): LayoutSlot[] | null {
  const from = slotOf(slots, dragId);
  const to = slotOf(slots, targetId);
  if (from < 0 || to < 0 || dragId === targetId) return null;
  const out = cloneSlots(slots);
  if (from === to) {
    out[to].entry_ids = dropInList(out[to].entry_ids, dragId, targetId) ?? out[to].entry_ids;
    return out;
  }
  out[from].entry_ids = out[from].entry_ids.filter((x) => x !== dragId);
  out[to].entry_ids.splice(out[to].entry_ids.indexOf(targetId), 0, dragId);
  return out;
}

/** Puts `dragId` at the end of a group's slot (null = the ungrouped slot); null when it is already there. */
export function dropOnGroup(slots: LayoutSlot[], dragId: string, groupId: string | null): LayoutSlot[] | null {
  const from = slotOf(slots, dragId);
  const to = slots.findIndex((s) => s.group_id === groupId);
  if (from < 0 || to < 0) return null;
  if (from === to && slots[to].entry_ids[slots[to].entry_ids.length - 1] === dragId) return null;
  const out = cloneSlots(slots);
  out[from].entry_ids = out[from].entry_ids.filter((x) => x !== dragId);
  out[to].entry_ids.push(dragId);
  return out;
}

/** Swaps a group with its neighbouring group; groups never pass the ungrouped slot. */
export function moveGroupInLayout(slots: LayoutSlot[], groupId: string, delta: -1 | 1): LayoutSlot[] | null {
  const i = slots.findIndex((s) => s.group_id === groupId);
  const j = i + delta;
  if (i < 0 || j < 0 || j >= slots.length || slots[j].group_id === null) return null;
  const out = cloneSlots(slots);
  [out[i], out[j]] = [out[j], out[i]];
  return out;
}

/** Sorts every slot A to Z (case-insensitive, the same name tiebreak as the list). */
export function sortSlotsAlpha(slots: LayoutSlot[], byId: Map<string, EntrySummary>): LayoutSlot[] {
  const name = (id: string) => byId.get(id)?.name ?? '';
  return slots.map((s) => ({
    group_id: s.group_id,
    entry_ids: s.entry_ids.slice().sort((a, b) => name(a).localeCompare(name(b), undefined, { sensitivity: 'base' }) || (a < b ? -1 : 1))
  }));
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
