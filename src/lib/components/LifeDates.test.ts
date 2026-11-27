// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { AgeInfo, CalendarRecord, LifeDates, StoryDate, TimelineEvent } from '$lib/types';

const calendar: CalendarRecord = {
  id: 'cal', world_id: 'w', name: 'Reach', is_default: true, created_at: '', updated_at: '', weekdays: [],
  months: [{ name: 'Frost', days: 30 }], eras: []
};
const event: TimelineEvent = {
  id: 'ev', world_id: 'w', calendar_id: 'cal', title: 'Coronation', summary: null, start: { era: null, year: 30, month: null, day: null }, end: null,
  label: '30', group: '30', from_day: 30, to_day: 60, uncertain: true, entry: null, chapter_id: null, participants: [], updated_at: ''
};
const other: CalendarRecord = { ...calendar, id: 'cal2', name: 'Tenday', is_default: false, months: [{ name: 'A', days: 10 }] };
const otherEvent: TimelineEvent = { ...event, id: 'ev2', calendar_id: 'cal2', title: 'Feast', label: '31', group: '31' };
let calendarList: CalendarRecord[] = [calendar];
let ageOverride: AgeInfo | null = null;
let life: LifeDates;
const setLifeDates = vi.fn(async (_id: string, born: StoryDate | null, died: StoryDate | null) => {
  const wrap = (d: StoryDate | null) => (d ? { calendar_id: 'cal', date: d, label: String(d.year) } : null);
  life = { born: wrap(born), died: wrap(died) };
  return life;
});
const entryAge = vi.fn(async (_id: string, asOf: StoryDate): Promise<AgeInfo | null> => {
  if (!life.born) return null;
  if (ageOverride) return ageOverride;
  const n = asOf.year - life.born.date.year;
  return { min: n, max: n, status: 'alive', text: String(n), approx: false, note: null };
});
vi.mock('$lib/data', () => ({
  data: {
    listCalendars: async () => calendarList,
    getLifeDates: async () => life,
    listTimeline: async (_w: string, o: { calendarId: string }) => (o.calendarId === 'cal2' ? [otherEvent] : [event]),
    setLifeDates: (...a: Parameters<typeof setLifeDates>) => setLifeDates(...a),
    entryAge: (...a: Parameters<typeof entryAge>) => entryAge(...a)
  }
}));
import LifeDatesComponent from './LifeDates.svelte';

let app: ReturnType<typeof mount> | undefined;
beforeEach(() => { life = { born: null, died: null }; calendarList = [calendar]; ageOverride = null; setLifeDates.mockClear(); entryAge.mockClear(); });
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

const settle = async () => { for (let i = 0; i < 6; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const year = (legend: string) => [...document.querySelectorAll('fieldset.date')].find((f) => f.querySelector('legend')!.textContent!.startsWith(legend))!.querySelector('input[inputmode=numeric]') as HTMLInputElement;
const type = (el: HTMLInputElement | HTMLSelectElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); flushSync(); };

describe('LifeDates', () => {
  it('saves a birth year, keeps the free text alone, and reports the age at an event', async () => {
    let changed = 0;
    app = mount(LifeDatesComponent, { target: document.body, props: { entryId: 'e', worldId: 'w', onchanged: () => changed++ } });
    await settle();
    expect(document.querySelector('legend')!.textContent).toBe('Birth and death dates');
    expect(document.body.textContent).toContain('free-text Born and Died fields above are kept');
    expect(document.querySelector('select[id$="-asof"]')).toBeNull(); // no age picker without a birth date
    type(year('Born'), '10');
    await settle();
    expect(setLifeDates).toHaveBeenCalledWith('e', { era: null, year: 10, month: null, day: null }, null, 'cal');
    expect(changed).toBe(1);
    const sel = document.querySelector<HTMLSelectElement>('select[id$="-asof"]')!;
    expect(sel.labels![0].textContent).toContain('Age as of an event');
    type(sel, 'ev');
    await settle();
    expect(document.body.textContent).toContain('At “Coronation”: Aged 20.');
    type(year('Died'), '60');
    await settle();
    expect(setLifeDates).toHaveBeenLastCalledWith('e', { era: null, year: 10, month: null, day: null }, { era: null, year: 60, month: null, day: null }, 'cal');
    expect(document.body.textContent).toContain('Age at death: 50.');
  });

  it('lists events of every calendar and labels an approximate or unknown age with its reason', async () => {
    calendarList = [calendar, other];
    life = { born: { calendar_id: 'cal', date: { era: null, year: 10, month: 1, day: 5 }, label: '5 Frost 10' }, died: null };
    app = mount(LifeDatesComponent, { target: document.body, props: { entryId: 'e', worldId: 'w', onchanged: () => {} } });
    await settle();
    const sel = document.querySelector<HTMLSelectElement>('select[id$="-asof"]')!;
    expect([...sel.options].map((o) => o.textContent)).toContain('Feast (31, Tenday)');
    ageOverride = { min: 20, max: 20, status: 'alive', text: '20', approx: true, note: 'Approximate: “Reach” and “Tenday” divide the year into different months.' };
    type(sel, 'ev2');
    await settle();
    expect(entryAge).toHaveBeenLastCalledWith('e', otherEvent.start, 'cal2');
    expect(document.body.textContent).toContain('At “Feast”: Aged 20 (approx.).');
    expect(document.body.textContent).toContain('divide the year into different months');
    ageOverride = { min: 0, max: 0, status: 'unknown', text: 'Unknown', approx: false, note: 'The birth date does not fit its calendar.' };
    type(sel, 'ev');
    await settle();
    expect(document.body.textContent).toContain('At “Coronation”: age unknown.');
    expect(document.body.textContent).toContain('The birth date does not fit its calendar.');
  });

  it('shows a rejected save as an alert', async () => {
    setLifeDates.mockRejectedValueOnce('Birth date: nope');
    app = mount(LifeDatesComponent, { target: document.body, props: { entryId: 'e', worldId: 'w', onchanged: () => {} } });
    await settle();
    type(year('Born'), '10');
    await settle();
    expect(document.querySelector('[role=alert]')!.textContent).toContain('nope');
  });
});
