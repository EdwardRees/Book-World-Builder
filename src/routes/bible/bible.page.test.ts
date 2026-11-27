// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { BibleCell, BibleRow, SeriesBible } from '$lib/types';

const cell = (book_id: string, over: Partial<BibleCell> = {}): BibleCell => ({ book_id, mention_count: 0, chapter_count: 0, role: null, status: null, has_summary: false, ...over });
const first = (rank: number, book_id = 'b1') => ({ book_id, book_title: 'One', chapter_id: `c${rank}`, kind: 'chapter' as const, number_label: String(rank), title: 'Start', rank });
const bible: SeriesBible = {
  books: [{ book_id: 'b1', title: 'One', series_order: 1 }, { book_id: 'b2', title: 'Two', series_order: 2 }, { book_id: 'b3', title: 'Three', series_order: 3 }],
  rows: [
    { entry_id: 'e1', name: 'Aria', slug: 'aria', type: 'character', aliases: ['the Ferrywoman'], first: first(2), cells: [cell('b1', { role: 'protagonist', status: 'alive', mention_count: 5, chapter_count: 2 }), cell('b3', { mention_count: 1, chapter_count: 1 })] },
    { entry_id: 'e2', name: 'Bram', slug: 'bram', type: 'character', aliases: [], first: first(1), cells: [cell('b2', { role: 'cameo', has_summary: true })] },
    { entry_id: 'e3', name: 'Tower', slug: 'tower', type: 'place', aliases: [], first: null, cells: [] }
  ] satisfies BibleRow[]
};
const api = vi.hoisted(() => ({ seriesBible: vi.fn() }));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/stores/manuscript.svelte', () => ({ manuscript: { book: { world_id: 'w' }, flush: async () => {} } }));
import Page from './+page.svelte';

let app: ReturnType<typeof mount> | undefined;
beforeEach(async () => {
  api.seriesBible.mockReset();
  api.seriesBible.mockResolvedValue(structuredClone(bible));
  app = mount(Page, { target: document.body });
  await settle();
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const settle = async () => { for (let i = 0; i < 8; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const names = () => [...document.querySelectorAll('tbody th a')].map((a) => a.textContent);
const sortButton = (t: string) => [...document.querySelectorAll<HTMLButtonElement>('thead button')].find((b) => b.textContent!.startsWith(t))!;
const type = (el: HTMLInputElement | HTMLSelectElement, v: string) => { el.value = v; el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true })); flushSync(); };

describe('series bible page', () => {
  it('asks for the active world and shows a column per book plus entry and first appearance', () => {
    expect(api.seriesBible).toHaveBeenCalledWith('w');
    expect([...document.querySelectorAll('thead th')].map((h) => h.textContent!.trim().replace(/ [▲▼]$/, ''))).toEqual(['Entry', 'First appearance', '1. One', '2. Two', '3. Three']);
    expect(names()).toEqual(['Aria', 'Bram', 'Tower']);
  });
  it('shows role, status and mention counts per book, and dashes where there is nothing', () => {
    const aria = document.querySelector('[data-entry="e1"]')!;
    expect(aria.querySelector('[data-book="b1"]')!.textContent).toContain('protagonist, alive');
    expect(aria.querySelector('[data-book="b1"]')!.textContent).toContain('5 mentions');
    expect(aria.querySelector('[data-book="b2"]')!.textContent!.trim()).toBe('–');
    expect(aria.querySelector('[data-book="b3"]')!.textContent).toContain('1 mention');
    expect(document.querySelector('[data-entry="e2"] [data-book="b2"]')!.textContent).toContain('cameo');
    expect(document.querySelector('[data-entry="e3"] [data-col="first"]')!.textContent).toContain('Not mentioned');
  });
  it('links each row to its entry', () => {
    expect(document.querySelector<HTMLAnchorElement>('[data-entry="e2"] a')!.getAttribute('href')).toBe('/world?entry=e2');
  });
  it('sorts with header buttons and reports aria-sort', () => {
    const th = (t: string) => sortButton(t).closest('th')!;
    expect(th('Entry').getAttribute('aria-sort')).toBe('ascending');
    expect(th('First').getAttribute('aria-sort')).toBe('none');
    sortButton('First').click(); flushSync();
    expect(names()).toEqual(['Bram', 'Aria', 'Tower']);
    expect(th('First').getAttribute('aria-sort')).toBe('ascending');
    sortButton('First').click(); flushSync();
    expect(names()).toEqual(['Aria', 'Bram', 'Tower']);
    expect(th('First').getAttribute('aria-sort')).toBe('descending');
    sortButton('Entry').click(); flushSync();
    expect(names()).toEqual(['Aria', 'Bram', 'Tower']);
    sortButton('Entry').click(); flushSync();
    expect(names()).toEqual(['Tower', 'Bram', 'Aria']);
  });
  it('filters by type and by alias-aware search, and says when nothing matches', () => {
    type(document.querySelector('select')!, 'place');
    expect(names()).toEqual(['Tower']);
    type(document.querySelector('select')!, 'all');
    type(document.querySelector('input[type="search"]')!, 'ferrywoman');
    expect(names()).toEqual(['Aria']);
    expect(document.querySelector('[role="status"]')!.textContent).toBe('1 of 3 entries');
    type(document.querySelector('input[type="search"]')!, 'zzz');
    expect(document.querySelector('table')).toBeNull();
    expect(document.body.textContent).toContain('No entries match.');
  });
  it('shows load errors', async () => {
    unmount(app!);
    document.body.innerHTML = '';
    api.seriesBible.mockRejectedValue('boom');
    app = mount(Page, { target: document.body });
    await settle();
    expect(document.querySelector('[role="alert"]')!.textContent).toBe('boom');
  });
});
