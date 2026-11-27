// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import CalendarEditor from './CalendarEditor.svelte';
import type { CalendarInput, CalendarRecord } from '$lib/types';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

const record: CalendarRecord = {
  id: 'c1', world_id: 'w', name: 'Reach', is_default: false, created_at: '', updated_at: '', weekdays: ['Sun', 'Moon'],
  months: [{ name: 'Frost', days: 30 }, { name: 'Mirrel', days: 20 }],
  eras: [{ id: 'ta', name: 'Third Age', direction: 'up', offset: 0 }]
};

function render(calendar: CalendarRecord | null, error: string | null = null) {
  const saved: CalendarInput[] = [];
  let cancelled = 0;
  app = mount(CalendarEditor, { target: document.body, props: { calendar, error, onsave: (i: CalendarInput) => saved.push(i), oncancel: () => cancelled++ } });
  flushSync();
  return { saved, cancelled: () => cancelled };
}
const q = <T extends Element>(s: string) => document.querySelector(s) as T;
const btn = (label: string) => q<HTMLButtonElement>(`button[aria-label="${label}"]`);
const byText = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent === t) as HTMLButtonElement;
const type = (el: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); flushSync(); };
const submit = () => { q<HTMLFormElement>('form').dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); flushSync(); };

describe('CalendarEditor', () => {
  it('shows an existing calendar with every control labelled and a real button', () => {
    render(record);
    expect(q('form').getAttribute('aria-label')).toBe('Edit calendar Reach');
    expect(q<HTMLInputElement>('input[aria-label="Month 2 name"]').value).toBe('Mirrel');
    expect(q<HTMLInputElement>('input[aria-label="Month 2 days"]').value).toBe('20');
    expect(q<HTMLInputElement>('input[aria-label="Era 1 name"]').value).toBe('Third Age');
    expect(btn('Move month 1 up').disabled).toBe(true);
    expect(btn('Move month 2 down').disabled).toBe(true);
    expect([...document.querySelectorAll('[tabindex]')].length).toBe(0);
  });

  it('saves the edited calendar, keeping era ids and cleaning names and weekdays', () => {
    const { saved } = render(record);
    type(q('input[aria-label="Month 1 name"]'), '  Deepfrost ');
    type(q('textarea'), 'Sun\n\n Moon \nStar');
    btn('Move month 2 up').click(); flushSync();
    submit();
    expect(saved).toHaveLength(1);
    expect(saved[0]).toEqual({
      name: 'Reach',
      months: [{ name: 'Mirrel', days: 20 }, { name: 'Deepfrost', days: 30 }],
      weekdays: ['Sun', 'Moon', 'Star'],
      eras: [{ id: 'ta', name: 'Third Age', direction: 'up', offset: 0 }],
      is_default: false
    });
  });

  it('offers to move dates with their months only when the backend refuses a month move', () => {
    render(record, 'The event "Siege" would no longer fit this calendar.');
    expect(byText('Move dates with their months and save')).toBeUndefined();
    document.body.innerHTML = '';
    const { saved } = render(record, 'Months moved: this change moves Frost (position 2 of 2 now), which 1 stored date uses.');
    expect(document.querySelector('[role=alert]')!.textContent).toContain('Months moved:');
    btn('Move month 1 down').click(); flushSync();
    byText('Move dates with their months and save').click(); flushSync();
    expect(saved).toHaveLength(1);
    expect(saved[0].remap_dates).toBe(true);
    expect(saved[0].months.map((m) => m.name)).toEqual(['Mirrel', 'Frost']);
    submit();
    expect(saved[1].remap_dates).toBeUndefined();
  });

  it('adds and removes months and eras; a new era has a blank id', () => {
    const { saved } = render(null);
    type(q('input'), 'Elvish');
    type(q('input[aria-label="Month 1 name"]'), 'Spring');
    byText('Add month').click(); flushSync();
    type(q('input[aria-label="Month 2 name"]'), 'Autumn');
    type(q('input[aria-label="Month 2 days"]'), '45');
    byText('Add era').click(); flushSync();
    type(q('input[aria-label="Era 1 name"]'), 'Before');
    type(q('select[aria-label="Era 1 direction"]'), 'down');
    type(q('input[aria-label="Era 1 offset"]'), '1');
    expect(q('[role=status]').textContent).toContain('Era 1 added');
    submit();
    expect(saved[0].months).toEqual([{ name: 'Spring', days: 30 }, { name: 'Autumn', days: 45 }]);
    expect(saved[0].eras).toEqual([{ id: '', name: 'Before', direction: 'down', offset: 1 }]);
    btn('Remove month 1').click(); flushSync();
    expect(q('[role=status]').textContent).toContain('Month 1 removed');
    expect(btn('Remove month 1').disabled).toBe(true); // the last month cannot be removed
    btn('Remove era 1').click(); flushSync();
    expect(document.querySelector('input[aria-label="Era 1 name"]')).toBeNull();
  });

  it('refuses locally invalid input with a message and does not save', () => {
    const { saved } = render(record);
    type(q('input[aria-label="Month 1 days"]'), '0');
    submit();
    expect(q('[role=alert]').textContent).toContain('Frost needs a whole number of days');
    type(q('input[aria-label="Month 1 days"]'), '30');
    type(q('input[aria-label="Era 1 name"]'), ' ');
    submit();
    expect(q('[role=alert]').textContent).toContain('Era 1 needs a name');
    expect(saved).toHaveLength(0);
  });

  it('shows the backend error and lets the author cancel; the default calendar cannot be un-defaulted here', () => {
    const r = render({ ...record, is_default: true }, 'The event "Siege" would no longer fit this calendar.');
    expect(q('[role=alert]').textContent).toContain('Siege');
    expect(q<HTMLInputElement>('input[type=checkbox]').disabled).toBe(true);
    byText('Cancel').click();
    expect(r.cancelled()).toBe(1);
  });
});
