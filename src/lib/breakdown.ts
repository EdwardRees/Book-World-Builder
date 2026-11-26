import type { BreakdownUpdate } from './types';

/** Merges a newer breakdown patch over a pending one; later keys win, so debounced edits to different fields combine into one save. */
export function mergePatch(pending: BreakdownUpdate | null, next: BreakdownUpdate): BreakdownUpdate {
  return { ...(pending ?? {}), ...next };
}
