// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import BookStates from './BookStates.svelte';
import type { BookState, BookSummary } from '$lib/types';

const book = (n: number): BookSummary => ({ book_id: `b${n}`, world_id: 'w', title: `Book ${n}`, subtitle: null, author: null, series_order: n, trim_size: '5x8', chapter_count: 1, word_count: 1, last_edited: 't', cover_asset_id: null });
const state = (n: number, over: Partial<BookState> = {}): BookState => ({ id: `s${n}`, entry_id: 'e', book_id: `b${n}`, book_title: `Book ${n}`, series_order: n, role: 'cameo', summary: null, status: null, created_at: 't', updated_at: 't', ...over });

let app: ReturnType<typeof mount> | undefined;
const onsave = vi.fn(async () => {});
const onclear = vi.fn(async () => {});
const settle = async () => { for (let i = 0; i < 6; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const li = (n: number) => document.querySelector<HTMLElement>(`[data-book="b${n}"]`)!;
const button = (n: number, text: string) => [...li(n).querySelectorAll('button')].find((b) => b.textContent!.trim().startsWith(text))!;

function render(states: BookState[], mentionCounts: Record<string, number> = {}) {
  app = mount(BookStates, { target: document.body, props: { books: [book(1), book(2), book(3)], states, mentionCounts, onsave, onclear } });
  flushSync();
}
beforeEach(() => { onsave.mockClear(); onclear.mockClear(); });
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

describe('BookStates', () => {
  it('lists books in the given order with states, hints and add buttons', () => {
    render([state(1, { role: 'protagonist', status: 'alive', summary: 'A scribe.' })], { b1: 4, b2: 3, b3: 1 });
    expect([...document.querySelectorAll('h4')].map((h) => h.textContent)).toEqual(['1. Book 1', '2. Book 2', '3. Book 3']);
    expect(li(1).textContent).toContain('protagonist');
    expect(li(1).textContent).toContain('alive');
    expect(li(1).textContent).toContain('A scribe.');
    expect(li(2).textContent).toContain('Appears 3 times, no state recorded.');
    expect(li(3).textContent).toContain('Appears once, no state recorded.');
    expect(button(2, 'Add state')).toBeTruthy();
  });
  it('shows a plain note when there are no mentions and no state, and a hint when a state exists but no mentions', () => {
    render([state(1)], {});
    expect(li(1).textContent).toContain('Not mentioned in this book yet.');
    expect(li(2).textContent).toContain('No state recorded.');
  });
  it('adds a state with the keyboard-reachable form and moves focus to it, then back', async () => {
    render([], { b2: 2 });
    button(2, 'Add state').click();
    await settle();
    const role = li(2).querySelector<HTMLInputElement>('input[maxlength="60"]')!;
    expect(document.activeElement).toBe(role);
    role.value = 'protagonist';
    role.dispatchEvent(new Event('input', { bubbles: true }));
    const summary = li(2).querySelector<HTMLTextAreaElement>('textarea')!;
    summary.value = 'Starts in exile.';
    summary.dispatchEvent(new Event('input', { bubbles: true }));
    li(2).querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(onsave).toHaveBeenCalledWith('b2', { role: 'protagonist', status: '', summary: 'Starts in exile.' });
    expect(li(2).querySelector('form')).toBeNull();
  });
  it('refuses an empty form without calling save, and Escape cancels', async () => {
    render([], {});
    button(1, 'Add state').click();
    await settle();
    li(1).querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(onsave).not.toHaveBeenCalled();
    expect(li(1).querySelector('[role="alert"]')!.textContent).toContain('Enter a role');
    li(1).querySelector('form')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await settle();
    expect(li(1).querySelector('form')).toBeNull();
    expect(document.activeElement).toBe(button(1, 'Add state'));
  });
  it('prefills when editing and shows the error when saving fails, keeping the form open', async () => {
    onsave.mockRejectedValueOnce('Role is too long');
    render([state(1, { role: 'cameo', status: 'dead', summary: 'x' })], {});
    button(1, 'Edit').click();
    await settle();
    expect(li(1).querySelector<HTMLInputElement>('input[maxlength="60"]')!.value).toBe('cameo');
    li(1).querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(li(1).querySelector('[role="alert"]')!.textContent).toContain('Role is too long');
    expect(li(1).querySelector('form')).not.toBeNull();
  });
  it('clearing asks first', async () => {
    render([state(2)], {});
    button(2, 'Clear').click();
    await settle();
    expect(onclear).not.toHaveBeenCalled();
    button(2, 'Keep it').click();
    await settle();
    expect(button(2, 'Edit')).toBeTruthy();
    button(2, 'Clear').click();
    await settle();
    button(2, 'Clear state').click();
    await settle();
    expect(onclear).toHaveBeenCalledWith('b2');
  });
});
