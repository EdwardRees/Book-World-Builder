// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import TimelineEventForm from './TimelineEventForm.svelte';
import type { CalendarRecord, EntrySummary, TimelineEvent, TimelineEventInput, WorldChapter } from '$lib/types';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

const calendar: CalendarRecord = {
  id: 'cal', world_id: 'w', name: 'Reach', is_default: true, created_at: '', updated_at: '', weekdays: [],
  months: [{ name: 'Frost', days: 30 }], eras: [{ id: 'ta', name: 'Third Age', direction: 'up', offset: 0 }]
};
const entry = (id: string, name: string, type: EntrySummary['type']) => ({ id, name, type, slug: id }) as unknown as EntrySummary;
const entries = [entry('aria', 'Aria', 'character'), entry('bo', 'Bo', 'character'), entry('ford', 'Battle of the Ford', 'event')];
const chapters: WorldChapter[] = [{ id: 'c1', book_id: 'b', book_title: 'Book', kind: 'chapter', number_label: '1', title: 'Ferry', position: 1 }];

function render(event: TimelineEvent | null) {
  const saved: TimelineEventInput[] = [];
  app = mount(TimelineEventForm, { target: document.body, props: { calendar, event, entries, chapters, onsave: (i: TimelineEventInput) => saved.push(i), oncancel: () => {} } });
  flushSync();
  return saved;
}
const q = <T extends Element>(s: string) => document.querySelector(s) as T;
const label = (t: string) => [...document.querySelectorAll('label')].find((l) => l.textContent!.trim().startsWith(t))!.querySelector('input,select,textarea') as HTMLInputElement;
const type = (el: HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); flushSync(); };
const submit = () => { q<HTMLFormElement>('form').dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); flushSync(); };
const fieldYear = (legend: string) => ([...document.querySelectorAll('fieldset.date')].find((f) => f.querySelector('legend')!.textContent === legend)!.querySelector('input[inputmode=numeric]')) as HTMLInputElement;

describe('TimelineEventForm', () => {
  it('needs a title and a start date, then saves a year-only event', () => {
    const saved = render(null);
    submit();
    expect(q('[role=alert]').textContent).toContain('title');
    type(label('Title'), '  The Fall ');
    submit();
    expect(q('[role=alert]').textContent).toContain('start date');
    type(fieldYear('Starts'), '3019');
    submit();
    expect(saved).toEqual([{
      calendar_id: 'cal', title: 'The Fall', summary: null, start: { era: null, year: 3019, month: null, day: null }, end: null,
      entry_id: null, chapter_id: null, participant_ids: []
    }]);
  });

  it('saves end date, chapter and summary, and a linked entry names an untitled event', () => {
    const saved = render(null);
    type(fieldYear('Starts'), '10');
    type(fieldYear('Ends (optional)'), '12');
    type(label('Summary'), 'Fought at dawn');
    type(label('Chapter that shows it'), 'c1');
    // The picker is a combobox; pick the event entry with the keyboard.
    const picker = q<HTMLInputElement>('input[role=combobox]');
    picker.focus();
    picker.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true })); flushSync();
    picker.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true })); flushSync();
    picker.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); flushSync();
    expect(label('Title').value).toBe('Battle of the Ford');
    submit();
    expect(saved[0]).toMatchObject({
      title: 'Battle of the Ford', summary: 'Fought at dawn', chapter_id: 'c1', entry_id: 'ford',
      start: { year: 10 }, end: { year: 12 }
    });
  });

  it('edits an existing event: prefilled, participants removable by button', () => {
    const ev: TimelineEvent = {
      id: 'e1', world_id: 'w', calendar_id: 'cal', title: 'Coronation', summary: 'Crowned', start: { era: 'ta', year: 5, month: 1, day: 2 }, end: null,
      label: '2 Frost 5 Third Age', group: '5 Third Age', from_day: 0, to_day: 1, uncertain: false, entry: null, chapter_id: null, updated_at: '',
      participants: [{ id: 'aria', name: 'Aria', type: 'character' }, { id: 'bo', name: 'Bo', type: 'character' }]
    };
    const saved = render(ev);
    expect(q('form').getAttribute('aria-label')).toBe('Edit event Coronation');
    expect(label('Title').value).toBe('Coronation');
    expect(fieldYear('Starts').value).toBe('5');
    q<HTMLButtonElement>('button[aria-label="Remove participant Aria"]').click(); flushSync();
    expect(q('[role=status]').textContent).toContain('Aria removed');
    submit();
    expect(saved[0].participant_ids).toEqual(['bo']);
    expect(saved[0].start).toEqual({ era: 'ta', year: 5, month: 1, day: 2 });
  });

  it('shows the backend error', () => {
    app = mount(TimelineEventForm, { target: document.body, props: { calendar, event: null, entries, chapters, error: 'The end date comes before the start date.', onsave: () => {}, oncancel: () => {} } });
    flushSync();
    expect(q('[role=alert]').textContent).toContain('end date comes before');
  });
});
