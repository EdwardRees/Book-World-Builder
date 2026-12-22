import { seriesDisplayName } from '$lib/bookshelf';
import type { JoinChoice, JoinPreview, ShelfWorld } from '$lib/types';

/** Where a book can join: a series (by its display name) or another standalone book ("Combine with <title>", with
 *  that book's title). */
export type JoinTarget = { worldId: string; label: string; standalone: boolean; title?: string };

/** Every matched entry kept separate: nothing merges unless the writer chooses it. One choice per incoming entry. */
export function defaultChoices(preview: JoinPreview): JoinChoice[] {
  const seen = new Set<string>();
  return preview.matches.flatMap((m) => (seen.has(m.incoming_id) ? [] : (seen.add(m.incoming_id), [{ incoming_id: m.incoming_id, merge_into: null }])));
}

/** Sets one incoming entry to merge into `seriesId`, or back to keep separate with null. Returns a new list. */
export function setMerge(choices: JoinChoice[], incomingId: string, seriesId: string | null): JoinChoice[] {
  return choices.map((c) => (c.incoming_id === incomingId ? { ...c, merge_into: seriesId } : c));
}

/** Every world the book could join, in shelf order, except its own. A world not flagged as a series is a standalone book. */
export function joinTargets(shelf: ShelfWorld[], bookId: string): JoinTarget[] {
  const own = shelf.find((w) => w.books.some((b) => b.book_id === bookId))?.world_id;
  return shelf.flatMap((w): JoinTarget[] => {
    if (w.world_id === own) return [];
    if (w.is_series) return [{ worldId: w.world_id, label: seriesDisplayName(w.name), standalone: false }];
    const title = w.books[0]?.title;
    return title === undefined ? [] : [{ worldId: w.world_id, label: `Combine with ${title}`, standalone: true, title }];
  });
}
