import { describe, expect, it } from 'vitest';
import {
  BAR_MIN_PX, MAX_PPD, MIN_PPD, axisTicks, daysPerYear, ensureVisible, eraBands, eventExtent, fitView, laneEvents, layoutLanes, niceStep, packRows,
  panView, placeBands, scaleLabel, stepForKey, stepId, toDay, toX, yearLabel, zoomView
} from './timelineAxis';
import type { AxisView } from './timelineAxis';
import type { CalendarEra, CalendarMonth, TimelineEvent } from './types';

// The same calendar as the Rust test `events_carry_their_axis_span`: Frost 30 + Mirrel 20 = 50 days a year.
const months: CalendarMonth[] = [{ name: 'Frost', days: 30 }, { name: 'Mirrel', days: 20 }];
const eras: CalendarEra[] = [
  { id: 'ta', name: 'Third Age', direction: 'up', offset: 0 },
  { id: 'fa', name: 'Fourth Age', direction: 'up', offset: 3020 },
  { id: 'pre', name: 'Before', direction: 'down', offset: 1 }
];

const ev = (id: string, from: number, to: number, extra: Partial<TimelineEvent> = {}): TimelineEvent => ({
  id, world_id: 'w', calendar_id: 'c', title: id, summary: null, start: { era: 'ta', year: 1, month: null, day: null }, end: null, label: id, group: 'g',
  from_day: from, to_day: to, uncertain: false, entry: null, chapter_id: null, participants: [], updated_at: '', ...extra
});

describe('view maths', () => {
  const v: AxisView = { start: 100, ppd: 2 };
  it('converts between days and pixels', () => {
    expect(toX(v, 100)).toBe(0);
    expect(toX(v, 150)).toBe(100);
    expect(toDay(v, 100)).toBe(150);
    expect(daysPerYear(months)).toBe(50);
  });
  it('fits a range with a margin and never divides by zero', () => {
    const f = fitView(0, 100, 464, 32);
    expect(f.ppd).toBeCloseTo(4.0);
    expect(toX(f, 0)).toBeCloseTo(32);
    expect(toX(f, 100)).toBeCloseTo(432);
    const point = fitView(500, 500, 400);
    expect(Number.isFinite(point.ppd) && point.ppd > 0).toBe(true);
    expect(fitView(0, 1e15, 400).ppd).toBe(MIN_PPD);
    expect(fitView(0, 1, 400).ppd).toBeLessThanOrEqual(MAX_PPD);
  });
  it('zooms around a pixel, keeping its day in place, within limits', () => {
    const z = zoomView(v, 2, 100);
    expect(toDay(z, 100)).toBeCloseTo(toDay(v, 100));
    expect(z.ppd).toBe(4);
    expect(zoomView(v, 1e30, 0).ppd).toBe(MAX_PPD);
    expect(zoomView(v, 1e-30, 0).ppd).toBe(MIN_PPD);
    expect(zoomView(v, NaN, 0).ppd).toBe(v.ppd);
  });
  it('pans by pixels (dragging right shows earlier days)', () => {
    expect(panView(v, 20).start).toBe(90);
    expect(panView(v, -20).start).toBe(110);
  });
  it('brings an event into view only when needed, and centres one that is too wide', () => {
    expect(ensureVisible(v, 400, 130, 140)).toBe(v);
    const right = ensureVisible(v, 400, 400, 410);
    expect(toX(right, 410)).toBeCloseTo(400 - 48);
    const left = ensureVisible(v, 400, 0, 10);
    expect(toX(left, 0)).toBeCloseTo(48);
    const wide = ensureVisible(v, 400, 0, 1000);
    expect((toX(wide, 0) + toX(wide, 1000)) / 2).toBeCloseTo(200);
  });
  it('stays finite at extreme years', () => {
    const f = fitView(1e9 * 50, 1e9 * 50 + 1e6, 800);
    expect(Number.isFinite(f.start)).toBe(true);
    expect(toX(f, 1e9 * 50 + 5e5)).toBeCloseTo(400, 0);
  });
});

describe('eras', () => {
  it('draws bands from the documented rule', () => {
    const b = eraBands(eras);
    expect(b.map((x) => [x.name, x.fromYear, x.toYear])).toEqual([
      ['Before', null, 1],
      ['Third Age', 1, 3021],
      ['Fourth Age', 3021, null]
    ]);
    const gregorian: CalendarEra[] = [{ id: 'ce', name: 'CE', direction: 'up', offset: 0 }, { id: 'bce', name: 'BCE', direction: 'down', offset: 1 }, { id: 'old', name: 'Deep', direction: 'down', offset: -1000 }];
    expect(eraBands(gregorian).map((x) => [x.name, x.fromYear, x.toYear])).toEqual([['Deep', null, -1000], ['BCE', -1000, 1], ['CE', 1, null]]);
    expect(eraBands([])).toEqual([]);
  });
  it('labels years with the era that holds them', () => {
    expect(yearLabel(eras, 3019)).toBe('3019 Third Age');
    expect(yearLabel(eras, 3022)).toBe('2 Fourth Age');
    expect(yearLabel(eras, 0)).toBe('1 Before');
    expect(yearLabel(eras, -10)).toBe('11 Before');
    expect(yearLabel([], 7)).toBe('7');
  });
  it('clips bands to the visible width and leaves out those off screen', () => {
    const v: AxisView = { start: 3000 * 50, ppd: 0.1 }; // 5 px per year: 200px shows 40 years
    const bands = placeBands(eras, months, v, 200);
    expect(bands.map((x) => x.name)).toEqual(['Third Age', 'Fourth Age']);
    expect(bands[0].x0).toBe(0);
    expect(bands[0].x1).toBeCloseTo((3021 * 50 - 3000 * 50) * 0.1);
    expect(bands[1].x1).toBe(200);
  });
});

describe('ticks', () => {
  it('picks 1, 2, 5, 10 steps', () => {
    expect([0.2, 1, 1.1, 2, 3, 5, 6, 10, 11, 49, 51].map(niceStep)).toEqual([1, 1, 2, 2, 5, 5, 10, 10, 20, 50, 100]);
  });
  it('shows year ticks at low zoom, labelled with the era, and only the visible ones', () => {
    const low: AxisView = { start: 3015 * 50, ppd: 0.5 }; // 25 px per year
    const t = axisTicks(low, 800, months, eras);
    expect(t.every((x) => x.kind === 'year')).toBe(true);
    expect(t.length).toBeGreaterThan(5);
    expect(t.length).toBeLessThan(40);
    const gaps = t.slice(1).map((x, i) => x.x - t[i].x);
    expect(Math.min(...gaps)).toBeGreaterThanOrEqual(72 - 1e-6);
    expect(t.find((x) => x.label === '3020 Third Age')).toBeTruthy();
    expect(t.find((x) => x.label === '5 Fourth Age')?.day).toBe(3025 * 50);
    expect(scaleLabel(low, months)).toBe('every 5 years');
    expect(scaleLabel({ start: 0, ppd: 2 }, months)).toBe('every year');
  });
  it('never makes more than a few hundred ticks, even over a billion years', () => {
    const v = fitView(0, 1e9 * 50, 1000);
    expect(axisTicks(v, 1000, months, eras).length).toBeLessThanOrEqual(400);
    expect(axisTicks(v, 1000, months, eras).length).toBeGreaterThan(2);
    expect(Number.isFinite(axisTicks(v, 1000, months, eras)[0].x)).toBe(true);
  });
  it('shows month ticks at high zoom with the year on the first month, matching the backend day index', () => {
    const v: AxisView = { start: 5 * 50 - 20, ppd: 8 }; // 400 px per year: 200 px per month
    expect(scaleLabel(v, months)).toBe('months');
    const t = axisTicks(v, 800, months, eras);
    expect(t.every((x) => x.kind === 'month')).toBe(true);
    // Same numbers as the Rust test: day_index(year 5, month 2, day 1) is 5 * 50 + 30 and year 5 starts at 5 * 50.
    expect(t.some((x) => x.label === 'Mirrel' && x.day === 5 * 50 + 30)).toBe(true);
    const first = t.find((x) => x.major && x.label.startsWith('Frost'))!;
    expect(first.label).toBe('Frost 5 Third Age');
    expect(first.day).toBe(250);
    expect(first.x).toBeCloseTo(20 * 8);
    // An exact event on 3 Mirrel of year 5 (backend: from_day 282) sits two days after its month tick.
    expect(toX(v, 282) - toX(v, 280)).toBeCloseTo(16);
  });
});

describe('lanes', () => {
  const a = ev('a', 0, 1, { start: { era: 'ta', year: 1, month: null, day: null }, participants: [{ id: 'p1', name: 'Aria', type: 'character' }], entry: { id: 'e1', name: 'The Siege', type: 'event' } });
  const b = ev('b', 5, 6, { start: { era: 'fa', year: 1, month: null, day: null }, participants: [{ id: 'p1', name: 'Aria', type: 'character' }, { id: 'p2', name: 'Bo', type: 'character' }] });
  const c = ev('c', 9, 10, { start: { era: null, year: 1, month: null, day: null } });
  const d = ev('d', 12, 13, { start: { era: 'zz', year: 1, month: null, day: null } });
  it('puts everything in one lane', () => {
    const l = laneEvents([a, b, c], 'all', eras);
    expect(l.map((x) => [x.label, x.events.length])).toEqual([['All events', 3]]);
  });
  it('groups by era with the empty era last', () => {
    expect(laneEvents([c, a, b, d], 'era', eras).map((x) => [x.label, x.events.map((e) => e.id)])).toEqual([
      ['Third Age', ['a']], ['Fourth Age', ['b']], ['Unknown era', ['d']], ['No era', ['c']]
    ]);
  });
  it('groups by participant: an event shows in every participant lane, none in "No participants"', () => {
    const l = laneEvents([a, b, c], 'participant', eras);
    expect(l.map((x) => [x.label, x.events.map((e) => e.id)])).toEqual([['Aria', ['a', 'b']], ['Bo', ['b']], ['No participants', ['c']]]);
  });
  it('groups by linked event entry', () => {
    expect(laneEvents([a, b], 'entry', eras).map((x) => [x.label, x.events.length])).toEqual([['The Siege', 1], ['No linked entry', 1]]);
  });
});

describe('packing', () => {
  it('uses the first row that is free, counting the label', () => {
    const r = packRows([
      { x: 0, w: 10, label: 100 },
      { x: 50, w: 10, label: 100 }, // runs into the first label: second row
      { x: 120, w: 10, label: 40 }, // first row is free again (0 + 100 + gap 10 <= 120)
      { x: 125, w: 10, label: 40 } // collides with the third, and the second row ends at 150: third row
    ]);
    expect(r).toEqual({ rows: [0, 1, 0, 2], count: 3 });
  });
  it('lets a wide bar hold its own label', () => {
    expect(packRows([{ x: 0, w: 300, label: 80 }, { x: 305, w: 10, label: 50 }]).rows).toEqual([0, 1]);
    expect(packRows([{ x: 0, w: 300, label: 80 }, { x: 320, w: 10, label: 50 }]).rows).toEqual([0, 0]);
  });
  it('lays out lanes: markers for single days, bars for ranges, no overlap within a row, one tab stop per event', () => {
    const v: AxisView = { start: 0, ppd: 5 };
    const day = ev('day', 0, 1);
    const range = ev('range', 5, 50);
    const near = ev('near-by-with-a-long-title', 6, 7);
    const lanes = laneEvents([day, range, near], 'participant', eras);
    const laid = layoutLanes(lanes, v);
    expect(laid).toHaveLength(1);
    const items = laid[0].items;
    expect(items.find((i) => i.event.id === 'day')).toMatchObject({ range: false, w: BAR_MIN_PX, x: 0 });
    expect(items.find((i) => i.event.id === 'range')).toMatchObject({ range: true, w: 225 });
    expect(new Set(items.map((i) => i.row)).size).toBe(laid[0].rows);
    for (const row of new Set(items.map((i) => i.row))) {
      const inRow = items.filter((i) => i.row === row).sort((p, q) => p.x - q.x);
      inRow.slice(1).forEach((it, k) => expect(it.x).toBeGreaterThanOrEqual(inRow[k].x + inRow[k].w));
    }
    // In participant mode an event appears in several lanes but only the first has the tab stop.
    const multi = layoutLanes(
      laneEvents([ev('m', 0, 1, { participants: [{ id: 'p1', name: 'Aria', type: 'character' }, { id: 'p2', name: 'Bo', type: 'character' }] })], 'participant', eras),
      v
    );
    expect(multi.map((l) => l.items[0].primary)).toEqual([true, false]);
  });
  it('gives an empty lane one row', () => {
    expect(layoutLanes([{ key: 'k', label: 'x', events: [] }], { start: 0, ppd: 1 })[0].rows).toBe(1);
  });
});

describe('extent and keyboard', () => {
  it('finds the extent', () => {
    expect(eventExtent([])).toBeNull();
    expect(eventExtent([ev('a', 5, 9), ev('b', 2, 3)])).toEqual([2, 9]);
  });
  const ids = ['a', 'b', 'c'];
  it('steps through events in time order and stops at the ends', () => {
    expect(stepId(ids, 'a', 'next')).toBe('b');
    expect(stepId(ids, 'c', 'next')).toBe('c');
    expect(stepId(ids, 'a', 'prev')).toBe('a');
    expect(stepId(ids, 'b', 'first')).toBe('a');
    expect(stepId(ids, 'b', 'last')).toBe('c');
    expect(stepId(ids, null, 'next')).toBe('a');
    expect(stepId(ids, 'gone', 'prev')).toBe('c');
    expect(stepId([], 'a', 'next')).toBeNull();
  });
  it('maps keys to steps', () => {
    expect(['ArrowRight', 'ArrowLeft', 'Home', 'End', 'x'].map(stepForKey)).toEqual(['next', 'prev', 'first', 'last', null]);
  });
});
