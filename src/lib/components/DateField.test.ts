// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import DateField from './DateField.svelte';
import type { StoryDate } from '$lib/types';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

const cal = {
  months: [{ name: 'Frost', days: 30 }, { name: 'Mirrel', days: 20 }],
  eras: [{ id: 'ta', name: 'Third Age', direction: 'up' as const, offset: 0 }]
};

function render(value: StoryDate | null, calendar = cal) {
  const calls: (StoryDate | null)[] = [];
  app = mount(DateField, { target: document.body, props: { label: 'Born', calendar, value, onchange: (d: StoryDate | null) => calls.push(d) } });
  flushSync();
  return calls;
}
const input = (label: string) => [...document.querySelectorAll('label')].find((l) => l.textContent!.trim().startsWith(label))!.querySelector('input,select') as HTMLInputElement | HTMLSelectElement;
const set = (el: HTMLInputElement | HTMLSelectElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); flushSync(); };
const problem = () => document.querySelector('[role=alert]')?.textContent ?? null;

describe('DateField', () => {
  it('is a labelled fieldset of real controls', () => {
    render(null);
    expect(document.querySelector('fieldset legend')!.textContent).toBe('Born');
    expect(input('Era')).not.toBeNull();
    expect(input('Year')).not.toBeNull();
    expect((input('Day') as HTMLInputElement).disabled).toBe(true);
    expect([...document.querySelectorAll('[tabindex]')].length).toBe(0);
  });

  it('omits the era select for a calendar without eras', () => {
    render(null, { months: cal.months, eras: [] });
    expect([...document.querySelectorAll('label')].some((l) => l.textContent!.startsWith('Era'))).toBe(false);
  });

  it('shows the given date and accepts a year alone', () => {
    const calls = render({ era: 'ta', year: 3019, month: 2, day: 5 });
    expect((input('Year') as HTMLInputElement).value).toBe('3019');
    expect((input('Month') as HTMLSelectElement).value).toBe('2');
    expect((input('Day') as HTMLInputElement).value).toBe('5');
    set(input('Month'), '');
    expect(calls.at(-1)).toEqual({ era: 'ta', year: 3019, month: null, day: null });
    expect((input('Day') as HTMLInputElement).disabled).toBe(true);
    set(input('Era'), '');
    expect(calls.at(-1)).toEqual({ era: null, year: 3019, month: null, day: null });
  });

  it('emits month and day and checks the day against the month', () => {
    const calls = render(null);
    set(input('Year'), '12');
    expect(calls.at(-1)).toEqual({ era: null, year: 12, month: null, day: null });
    set(input('Month'), '2');
    set(input('Day'), '21');
    expect(problem()).toContain('Mirrel has 20 days');
    // nothing is emitted for the bad day
    expect(calls.at(-1)).toEqual({ era: null, year: 12, month: 2, day: null });
    set(input('Day'), '20');
    expect(problem()).toBeNull();
    expect(calls.at(-1)).toEqual({ era: null, year: 12, month: 2, day: 20 });
  });

  it('rejects a non-numeric year and a month without a year; clearing everything emits null', () => {
    const calls = render({ era: null, year: 5, month: null, day: null });
    set(input('Year'), 'abc');
    expect(problem()).toContain('whole number');
    expect(calls.length).toBe(0);
    set(input('Month'), '1');
    set(input('Year'), '');
    expect(problem()).toContain('Enter a year');
    set(input('Month'), '');
    expect(calls.at(-1)).toBeNull();
    expect(problem()).toBeNull();
    set(input('Era'), 'ta');
    set(input('Year'), '0');
    expect(problem()).toContain('start at 1');
  });
});
