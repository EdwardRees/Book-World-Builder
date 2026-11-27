// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import ListFieldEditor from './ListFieldEditor.svelte';
import type { ListItem } from '$lib/types';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

function render(value: ListItem[]) {
  const calls: ListItem[][] = [];
  app = mount(ListFieldEditor, { target: document.body, props: { label: 'Limits', help: 'What it cannot do.', value, onchange: (i: ListItem[]) => calls.push(i) } });
  flushSync();
  return calls;
}
const btn = (label: string) => document.querySelector(`button[aria-label="${label}"]`) as HTMLButtonElement;
const texts = () => [...document.querySelectorAll<HTMLInputElement>('input[placeholder="Item"]')].map((i) => i.value);
const type = (el: HTMLInputElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); el.dispatchEvent(new Event('change', { bubbles: true })); flushSync(); };

describe('ListFieldEditor', () => {
  it('is labelled, with every control a real button or input', () => {
    render([{ text: 'No iron' }, { text: 'Not at night', note: 'new moon aside' }]);
    expect(document.querySelector('fieldset legend')!.textContent).toBe('Limits');
    expect(texts()).toEqual(['No iron', 'Not at night']);
    expect(document.querySelector('input[aria-label="Limits, item 2 note"]')).not.toBeNull();
    expect(btn('Move Limits item 1 up').disabled).toBe(true);
    expect(btn('Move Limits item 2 down').disabled).toBe(true);
    expect([...document.querySelectorAll('[tabindex]')].length).toBe(0);
  });

  it('adds, edits, reorders and removes items, committing cleaned lists', () => {
    const calls = render([{ text: 'A' }, { text: 'B' }]);
    btn('Move Limits item 2 up').click(); flushSync();
    expect(texts()).toEqual(['B', 'A']);
    expect(calls.at(-1)).toEqual([{ text: 'B' }, { text: 'A' }]);
    (document.querySelector('button[id$="-add"]') as HTMLButtonElement).click(); flushSync();
    expect(texts()).toEqual(['B', 'A', '']);
    type(document.querySelectorAll<HTMLInputElement>('input[placeholder="Item"]')[2], ' C ');
    expect(calls.at(-1)).toEqual([{ text: 'B' }, { text: 'A' }, { text: 'C' }]);
    btn('Remove Limits item 1').click(); flushSync();
    expect(texts().map((t) => t.trim())).toEqual(['A', 'C']);
    expect(calls.at(-1)).toEqual([{ text: 'A' }, { text: 'C' }]);
    expect(document.querySelector('[role=status]')!.textContent).toContain('removed');
  });

  it('flags a note without text and does not save until fixed', () => {
    const calls = render([{ text: 'A' }]);
    type(document.querySelector<HTMLInputElement>('input[aria-label="Limits, item 1 note"]')!, 'n');
    expect(calls.at(-1)).toEqual([{ text: 'A', note: 'n' }]);
    const n = calls.length;
    type(document.querySelector<HTMLInputElement>('input[placeholder="Item"]')!, '');
    expect(document.querySelector('[role=alert]')!.textContent).toMatch(/needs some text/);
    expect(calls.length).toBe(n);
  });
});
