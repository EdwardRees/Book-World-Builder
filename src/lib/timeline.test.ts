import { describe, expect, it } from 'vitest';
import { groupEvents } from './timeline';
import type { TimelineEvent } from './types';

const ev = (id: string, group: string): TimelineEvent => ({
  id, world_id: 'w', calendar_id: 'c', title: id, summary: null, start: { era: null, year: 1, month: null, day: null }, end: null,
  label: group, group, from_day: 0, to_day: 1, uncertain: false, entry: null, chapter_id: null, participants: [], updated_at: ''
});

describe('groupEvents', () => {
  it('keeps the backend order and groups by year heading', () => {
    const g = groupEvents([ev('a', '3019 Third Age'), ev('b', '3019 Third Age'), ev('c', '1 Fourth Age'), ev('d', '3019 Third Age')]);
    expect(g.map((x) => [x.heading, x.events.map((e) => e.id)])).toEqual([
      ['3019 Third Age', ['a', 'b', 'd']],
      ['1 Fourth Age', ['c']]
    ]);
  });
  it('is empty for no events', () => expect(groupEvents([])).toEqual([]));
});
