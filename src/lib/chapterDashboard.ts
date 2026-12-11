import type { ChapterOverview, ChapterStatus } from '$lib/types';

export type StatusFilter = 'all' | ChapterStatus;
/** 'all', 'none' (no POV set) or a bible entry id. */
export type PovFilter = 'all' | 'none' | string;

/** Rows matching both filters. 'none' matches a null POV, or one not in `knownPovIds` when given. */
export function filterChapters(rows: ChapterOverview[], status: StatusFilter, pov: PovFilter, knownPovIds?: Set<string>): ChapterOverview[] {
  return rows.filter((r) => {
    if (status !== 'all' && r.status !== status) return false;
    if (pov === 'all') return true;
    if (pov === 'none') return r.pov_entry_id == null || (knownPovIds != null && !knownPovIds.has(r.pov_entry_id));
    return r.pov_entry_id === pov;
  });
}

/** Bar width as a 0-100 whole percent of the longest chapter. */
export function barPercent(words: number, maxWords: number): number {
  if (!(maxWords > 0)) return 0;
  return Math.min(100, Math.max(0, Math.round((words / maxWords) * 100)));
}

export const parseLayout = (v: string | undefined | null): 'cards' | 'list' => (v === 'list' ? 'list' : 'cards');
export const parseStatusFilter = (v: string | undefined | null): StatusFilter =>
  v === 'draft' || v === 'revising' || v === 'final' ? v : 'all';
export const parsePovFilter = (v: string | undefined | null): PovFilter => (v ? v : 'all');
