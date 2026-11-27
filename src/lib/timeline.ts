import type { TimelineEvent } from './types';

export interface TimelineGroup { heading: string; events: TimelineEvent[] }

/** Rank of each chapter in story order (the order `chapters` comes in), by id. */
const rankOf = (chapters: { id: string }[]) => new Map(chapters.map((c, i) => [c.id, i]));

/**
 * "As of chapter": keeps events whose chapter link comes at or before `chapterId` in story order (across books).
 * Events with no chapter link carry no story position, so they stay unless `hideUnanchored` is set (the published wiki
 * withholds them below its "everything" horizon; here the default is to keep them, because most events start out
 * unlinked). An event linked to a chapter that is no longer in the list is treated as unanchored. A null or unknown
 * chapter changes nothing. Order is preserved.
 */
export function filterAsOf(events: TimelineEvent[], chapters: { id: string }[], chapterId: string | null, hideUnanchored = false): TimelineEvent[] {
  const ranks = rankOf(chapters);
  const limit = chapterId ? ranks.get(chapterId) : undefined;
  if (limit === undefined) return events;
  return events.filter((e) => {
    const r = e.chapter_id ? ranks.get(e.chapter_id) : undefined;
    return r === undefined ? !hideUnanchored : r <= limit;
  });
}

/**
 * Where "now" is as of a chapter: the latest start day among events linked to chapters at or before it, or null when
 * none is (or no chapter is chosen). Uses the unfiltered events so the marker does not depend on the unanchored option.
 */
export function asOfMarkerDay(events: TimelineEvent[], chapters: { id: string }[], chapterId: string | null): number | null {
  const ranks = rankOf(chapters);
  const limit = chapterId ? ranks.get(chapterId) : undefined;
  if (limit === undefined) return null;
  let day: number | null = null;
  for (const e of events) {
    const r = e.chapter_id ? ranks.get(e.chapter_id) : undefined;
    if (r !== undefined && r <= limit && (day === null || e.from_day > day)) day = e.from_day;
  }
  return day;
}

/**
 * Groups events (already in story-time order from the backend) under their era-and-year heading. Groups appear in
 * the order their first event does, so the chronology is never reshuffled.
 */
export function groupEvents(events: TimelineEvent[]): TimelineGroup[] {
  const groups = new Map<string, TimelineGroup>();
  for (const e of events) {
    const g = groups.get(e.group) ?? { heading: e.group, events: [] };
    g.events.push(e);
    groups.set(e.group, g);
  }
  return [...groups.values()];
}
