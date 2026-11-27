import { describe, expect, it } from 'vitest';
import { asOfMarkerDay, filterAsOf, groupEvents } from './timeline';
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

const at = (id: string, chapter: string | null, day: number): TimelineEvent => ({ ...ev(id, 'g'), chapter_id: chapter, from_day: day, to_day: day + 1 });
const chapters = [{ id: 'c1' }, { id: 'c2' }, { id: 'c3' }];
const events = [at('a', 'c1', 10), at('free', null, 20), at('b', 'c2', 30), at('c', 'c3', 40), at('gone', 'deleted', 50)];

describe('filterAsOf', () => {
  it('keeps events linked at or before the chapter, in order, and keeps unlinked ones by default', () => {
    expect(filterAsOf(events, chapters, 'c2').map((e) => e.id)).toEqual(['a', 'free', 'b', 'gone']);
    expect(filterAsOf(events, chapters, 'c1').map((e) => e.id)).toEqual(['a', 'free', 'gone']);
    expect(filterAsOf(events, chapters, 'c3').map((e) => e.id)).toEqual(['a', 'free', 'b', 'c', 'gone']);
  });
  it('can hide events with no chapter (a deleted chapter counts as none)', () => {
    expect(filterAsOf(events, chapters, 'c2', true).map((e) => e.id)).toEqual(['a', 'b']);
  });
  it('changes nothing with no chapter or an unknown one', () => {
    expect(filterAsOf(events, chapters, null)).toBe(events);
    expect(filterAsOf(events, chapters, 'nope', true)).toBe(events);
  });
  it('follows story order across books (the order of the chapter list)', () => {
    const across = [{ id: 'book2-ch1' }, { id: 'book1-ch9' }];
    const evs = [at('x', 'book2-ch1', 1), at('y', 'book1-ch9', 2)];
    expect(filterAsOf(evs, across, 'book2-ch1').map((e) => e.id)).toEqual(['x']);
  });
});

describe('asOfMarkerDay', () => {
  it('is the latest start among events at or before the chapter', () => {
    expect(asOfMarkerDay(events, chapters, 'c2')).toBe(30);
    expect(asOfMarkerDay(events, chapters, 'c1')).toBe(10);
    expect(asOfMarkerDay(events, chapters, 'c3')).toBe(40);
  });
  it('is null with no chapter, an unknown chapter or nothing anchored before it', () => {
    expect(asOfMarkerDay(events, chapters, null)).toBeNull();
    expect(asOfMarkerDay(events, chapters, 'nope')).toBeNull();
    expect(asOfMarkerDay([at('free', null, 5), at('late', 'c3', 5)], chapters, 'c1')).toBeNull();
  });
});
