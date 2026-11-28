// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import type { CalendarRecord, TimelineEvent } from '$lib/types';
import { labelWidth } from '$lib/timelineAxis';
import TimelineAxis from './TimelineAxis.svelte';

const calendar: CalendarRecord = {
  id: 'c', world_id: 'w', name: 'Reckoning', months: [{ name: 'Frost', days: 30 }, { name: 'Ash', days: 30 }], weekdays: [], eras: [],
  is_default: true, created_at: '', updated_at: ''
};
const day = (n: number) => ({ era: null, year: 1, month: 1, day: n });
const ev = (id: string, title: string, d: number): TimelineEvent => ({
  id, world_id: 'w', calendar_id: 'c', title, summary: null, start: day(d), end: null, label: `${d} Frost 1`, group: '1',
  from_day: d, to_day: d + 1, uncertain: false, entry: null, chapter_id: null, participants: [], updated_at: ''
});

// jsdom has no ResizeObserver (Svelte's bind:clientWidth uses it); the axis falls back to a default width.
globalThis.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} } as unknown as typeof ResizeObserver;

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

describe('TimelineAxis event labels', () => {
  it('gives a single-day event a button as wide as its label, so the title is not clipped to a couple of letters', () => {
    const events = [ev('a', 'The Bell Rings Under the Quay', 1), ev('b', 'Ys', 20)];
    app = mount(TimelineAxis, { target: document.body, props: { events, calendar, mode: 'all', onopen: () => {} } });
    flushSync();
    const width = (id: string) => parseFloat(document.querySelector<HTMLElement>(`[data-ev="${id}"]`)!.style.width);
    expect(width('a')).toBeGreaterThanOrEqual(labelWidth('The Bell Rings Under the Quay'));
    expect(width('a')).toBeGreaterThan(100);
    expect(width('b')).toBeGreaterThanOrEqual(24);
  });
});
