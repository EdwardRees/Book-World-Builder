import type { TimelineEvent } from './types';

export interface TimelineGroup { heading: string; events: TimelineEvent[] }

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
