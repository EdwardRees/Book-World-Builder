// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { CalendarRecord, TimelineEvent, WorldChapter } from '$lib/types';

const api = vi.hoisted(() => ({
  listCalendars: vi.fn(),
  listEntries: vi.fn(async () => []),
  listWorldChapters: vi.fn(),
  listTimeline: vi.fn(),
  createTimelineEvent: vi.fn(),
  updateTimelineEvent: vi.fn(),
  deleteTimelineEvent: vi.fn(async () => {}),
  createCalendar: vi.fn(),
  updateCalendar: vi.fn(),
  deleteCalendar: vi.fn()
}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(async () => {}) }));
vi.mock('$lib/stores/manuscript.svelte', () => ({ manuscript: { book: { world_id: 'w' }, open: vi.fn(async () => {}) } }));
vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
import Page from './+page.svelte';

// 30 + 20 = 50 days a year; Third Age year 1 starts at absolute year 1.
const calendar: CalendarRecord = {
  id: 'cal', world_id: 'w', name: 'Reach', is_default: true, created_at: '', updated_at: '', weekdays: [],
  months: [{ name: 'Frost', days: 30 }, { name: 'Mirrel', days: 20 }], eras: [{ id: 'ta', name: 'Third Age', direction: 'up', offset: 0 }]
};
const chapters: WorldChapter[] = ['c1', 'c2', 'c3'].map((id, i) => ({ id, book_id: 'b', book_title: 'Book', kind: 'chapter', number_label: String(i + 1), title: `T${i + 1}`, position: i + 1 }));
const ev = (id: string, title: string, year: number, chapter: string | null, extra: Partial<TimelineEvent> = {}): TimelineEvent => ({
  id, world_id: 'w', calendar_id: 'cal', title, summary: null, start: { era: 'ta', year, month: null, day: null }, end: null, label: `${year} Third Age`,
  group: `${year} Third Age`, from_day: year * 50, to_day: year * 50 + 50, uncertain: true, entry: null, chapter_id: chapter, participants: [], updated_at: '', ...extra
});
const events = [ev('e1', 'Founding', 10, 'c1'), ev('e2', 'Siege', 20, 'c2'), ev('e3', 'Peace', 30, null), ev('e4', 'Fall', 40, 'c3')];

let app: ReturnType<typeof mount> | undefined;
beforeEach(() => {
  for (const f of Object.values(api)) f.mockClear();
  api.listCalendars.mockImplementation(async () => [calendar]);
  api.listWorldChapters.mockImplementation(async () => chapters);
  api.listTimeline.mockImplementation(async () => structuredClone(events));
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

const settle = async () => { for (let i = 0; i < 8; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const open = async () => { app = mount(Page, { target: document.body }); await settle(); };
const axisButtons = () => [...document.querySelectorAll<HTMLButtonElement>('button.ev')];
const titles = () => axisButtons().map((b) => b.querySelector('.name')!.textContent);
const listTitles = () => [...document.querySelectorAll('ul[aria-label^="Events in"] li strong')].map((s) => s.textContent);
const press = (el: Element, key: string, init: KeyboardEventInit = {}) => { el.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init })); flushSync(); };
const byText = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim() === t) as HTMLButtonElement;
const choose = async (el: HTMLSelectElement, v: string) => { el.value = v; el.dispatchEvent(new Event('change', { bubbles: true })); await settle(); };
const select = (label: string) => [...document.querySelectorAll('label')].find((l) => l.textContent!.trim().startsWith(label))!.querySelector('select') as HTMLSelectElement;

describe('timeline page: axis and list', () => {
  it('draws the events on the axis in lanes, with the list as the alternative showing the same events', async () => {
    await open();
    expect(titles().sort()).toEqual(['Fall', 'Founding', 'Peace', 'Siege']);
    expect(document.querySelector('.stage')!.getAttribute('aria-label')).toContain('1 lane');
    expect(document.querySelector('.band')).toBeTruthy(); // the era band
    expect(document.querySelectorAll('.tick').length).toBeGreaterThan(1);
    expect(listTitles()).toEqual([]); // list is the other view
    byText('List').click(); flushSync();
    expect(document.querySelector('.stage')).toBeNull();
    expect(listTitles()).toEqual(['Founding', 'Siege', 'Peace', 'Fall']);
    byText('Axis').click(); flushSync();
    expect(titles().length).toBe(4);
  });

  it('marks imprecise events and gives every event a readable label', async () => {
    await open();
    const b = axisButtons().find((x) => x.dataset.ev === 'e1')!;
    expect(b.classList.contains('uncertain')).toBe(true);
    expect(b.getAttribute('aria-label')).toBe('Founding. 10 Third Age (imprecise date)');
    expect(axisButtons().filter((x) => x.tabIndex === 0).length).toBe(1); // roving tab stop
  });

  it('moves between events with the arrow keys in time order, Home and End, and opens one with Enter (click)', async () => {
    await open();
    const first = axisButtons().find((b) => b.dataset.ev === 'e1')!;
    first.focus();
    press(first, 'ArrowRight');
    await settle();
    expect(document.activeElement!.getAttribute('data-ev')).toBe('e2');
    press(document.activeElement!, 'End');
    await settle();
    expect(document.activeElement!.getAttribute('data-ev')).toBe('e4');
    press(document.activeElement!, 'ArrowRight');
    await settle();
    expect(document.activeElement!.getAttribute('data-ev')).toBe('e4');
    press(document.activeElement!, 'Home');
    await settle();
    expect(document.activeElement!.getAttribute('data-ev')).toBe('e1');
    expect([...document.querySelectorAll('[role=status]')].map((s) => s.textContent).join(' ')).toContain('Founding, 10 Third Age. Event 1 of 4.');
    // Enter on a button is a click: opens the detail with Edit and Delete, and focus moves to it.
    (document.activeElement as HTMLButtonElement).click();
    await settle();
    const detail = document.querySelector<HTMLElement>('section.detail')!;
    expect(detail.getAttribute('aria-label')).toBe('Details of Founding');
    expect(document.activeElement).toBe(detail);
    expect(detail.querySelector('button[aria-label="Edit Founding"]')).toBeTruthy();
    // Edit opens the existing form in the same place.
    detail.querySelector<HTMLButtonElement>('button[aria-label="Edit Founding"]')!.click(); flushSync();
    expect(detail.querySelector('form')!.getAttribute('aria-label')).toBe('Edit event Founding');
  });

  it('zooms with + and -, fits with 0 and has buttons for all of it', async () => {
    await open();
    const scale = () => document.querySelector('.scale')!.textContent;
    const before = scale();
    const stage = document.querySelector('.stage')!;
    const btn = axisButtons()[0];
    for (let i = 0; i < 12; i++) press(stage, '+');
    expect(scale()).toBe('months');
    expect(scale()).not.toBe(before);
    expect(document.querySelectorAll('.tick').length).toBeGreaterThan(0);
    press(stage, '0');
    expect(scale()).toBe(before);
    press(btn, '-'); // keys from a focused event bubble to the axis too
    expect(scale()).not.toBe('months');
    (document.querySelector('button[aria-label="Zoom in"]') as HTMLButtonElement).click(); flushSync();
    (document.querySelector('button[aria-label="Zoom out"]') as HTMLButtonElement).click(); flushSync();
    (document.querySelector('button[aria-label="Pan later"]') as HTMLButtonElement).click(); flushSync();
    byText('Fit all').click(); flushSync();
    expect(stage).toBeTruthy();
  });

  it('groups into lanes by era or participant, and shows the lane names', async () => {
    api.listTimeline.mockImplementation(async () => [
      ev('e1', 'Founding', 10, null, { participants: [{ id: 'p1', name: 'Aria', type: 'character' }] }),
      ev('e2', 'Siege', 20, null, { participants: [{ id: 'p1', name: 'Aria', type: 'character' }, { id: 'p2', name: 'Bo', type: 'character' }] })
    ]);
    await open();
    await choose(select('Lanes'), 'era');
    expect([...document.querySelectorAll('.lane h4')].map((h) => h.textContent)).toEqual(['Third Age']);
    await choose(select('Lanes'), 'participant');
    expect([...document.querySelectorAll('.lane h4')].map((h) => h.textContent)).toEqual(['Aria', 'Bo']);
    expect(axisButtons().length).toBe(3); // Siege appears in two lanes
    expect(axisButtons().filter((b) => b.tabIndex === 0).length).toBe(1);
  });

  it('keeps the selection when switching views', async () => {
    await open();
    axisButtons().find((b) => b.dataset.ev === 'e2')!.click();
    await settle();
    byText('List').click(); flushSync();
    expect(document.querySelector('li.selected strong')!.textContent).toBe('Siege');
  });
});

describe('timeline page: as of chapter', () => {
  it('hides later events from both views, keeps unlinked ones, and shows a marker', async () => {
    await open();
    await choose(select('As of chapter'), 'c2');
    expect(titles().sort()).toEqual(['Founding', 'Peace', 'Siege']);
    expect(document.querySelector('.marker .mlabel')!.textContent).toContain('As of Chapter 2');
    expect(document.body.textContent).toContain('1 of 4 events hidden');
    byText('List').click(); flushSync();
    expect(listTitles()).toEqual(['Founding', 'Siege', 'Peace']);
    // Unlinked events can be hidden too.
    const box = [...document.querySelectorAll<HTMLInputElement>('input[type=checkbox]')].find((c) => c.parentElement!.textContent!.includes('Hide events with no chapter'))!;
    box.checked = true; box.dispatchEvent(new Event('change', { bubbles: true })); await settle();
    expect(listTitles()).toEqual(['Founding', 'Siege']);
    await choose(select('As of chapter'), '');
    expect(listTitles().length).toBe(4);
  });

  it('says so when nothing is left', async () => {
    api.listTimeline.mockImplementation(async () => [ev('e4', 'Fall', 40, 'c3')]);
    await open();
    await choose(select('As of chapter'), 'c1');
    expect(document.body.textContent).toContain('No events are linked to that chapter or an earlier one');
  });
});
