// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';

const api = vi.hoisted(() => ({
  listEntries: vi.fn(),
  ambiguousReviewList: vi.fn(),
  listTemplates: vi.fn(),
  reorderEntries: vi.fn(),
  clearEntryOrder: vi.fn()
}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/world') } }));
vi.mock('$lib/stores/manuscript.svelte', () => ({ manuscript: { book: { book_id: 'b1', world_id: 'w' } } }));
import Page from './+page.svelte';

type E = { id: string; name: string; type: string; sort_order?: number | null };
const base = (): E[] => [
  { id: 'c1', name: 'Alice', type: 'character' },
  { id: 'c2', name: 'Bob', type: 'character' },
  { id: 'c3', name: 'Cara', type: 'character' },
  { id: 'p1', name: 'Harbor', type: 'place' }
];
let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 10; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const show = async () => { app = mount(Page, { target: document.body }); await settle(); };
const entry = (id: string) => document.querySelector<HTMLButtonElement>(`[data-entry="${id}"]`)!;
const names = () => [...document.querySelectorAll('[data-entry]')].map((b) => b.textContent!.trim());
const alt = (id: string, key: string) => { entry(id).dispatchEvent(new KeyboardEvent('keydown', { key, altKey: true, bubbles: true, cancelable: true })); };
const li = (id: string) => entry(id).closest('li')!;
const frame = () => new Promise((r) => setTimeout(r, 80));
const ordered = (ids: string[]) => ids.map((id, i) => ({ ...base().find((e) => e.id === id)!, sort_order: i }));
const setFilter = async (v: string) => { const s = document.querySelector<HTMLSelectElement>('.filters select')!; s.value = v; s.dispatchEvent(new Event('change', { bubbles: true })); await settle(); };
const setSearch = async (v: string) => { const i = document.querySelector<HTMLInputElement>('input[type="search"]')!; i.value = v; i.dispatchEvent(new Event('input', { bubbles: true })); await settle(); };

beforeEach(() => {
  api.listEntries.mockReset().mockImplementation(async () => base());
  api.ambiguousReviewList.mockReset().mockResolvedValue([]);
  api.listTemplates.mockReset().mockResolvedValue([]);
  api.reorderEntries.mockReset().mockImplementation(async (_w: string, _t: string, ids: string[]) => ordered(ids));
  api.clearEntryOrder.mockReset().mockImplementation(async () => base().filter((e) => e.type === 'character'));
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

describe('World page ordering', () => {
  it('Alt+ArrowUp moves an entry, keeps focus and announces it', async () => {
    await show();
    alt('c2', 'ArrowUp');
    await settle(); await frame();
    expect(api.reorderEntries).toHaveBeenCalledWith('w', 'character', ['c2', 'c1', 'c3']);
    expect(names().slice(0, 3)).toEqual(['Bob', 'Alice', 'Cara']);
    expect(document.activeElement).toBe(entry('c2'));
    expect(document.querySelector('[role="status"]')!.textContent).toBe('Bob moved to position 1 of 3');
  });

  it('does nothing at the edges', async () => {
    await show();
    alt('c1', 'ArrowUp');
    alt('c3', 'ArrowDown');
    await settle();
    expect(api.reorderEntries).not.toHaveBeenCalled();
  });

  it('drops a dragged entry onto another', async () => {
    await show();
    li('c3').dispatchEvent(new Event('dragstart', { bubbles: true }));
    li('c1').dispatchEvent(new Event('dragover', { bubbles: true, cancelable: true }));
    li('c1').dispatchEvent(new Event('drop', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.reorderEntries).toHaveBeenCalledWith('w', 'character', ['c3', 'c1', 'c2']);
  });

  it.each([['filter'], ['search']])('turns reordering off while a %s is active', async (kind) => {
    await show();
    if (kind === 'filter') await setFilter('character'); else await setSearch('a');
    expect(li('c1').draggable).toBe(false);
    alt('c3', 'ArrowUp');
    await settle();
    expect(api.reorderEntries).not.toHaveBeenCalled();
    expect(document.body.textContent).toContain('Clear the filter and search to reorder');
    if (kind === 'filter') await setFilter('all'); else await setSearch('');
    expect(li('c1').draggable).toBe(true);
    expect(document.body.textContent).not.toContain('Clear the filter and search to reorder');
  });

  it('Sort A-Z clears the order, and only shows on ordered groups', async () => {
    api.listEntries.mockImplementation(async () => [
      { id: 'c1', name: 'Alice', type: 'character', sort_order: 1 },
      { id: 'c2', name: 'Bob', type: 'character', sort_order: 0 },
      { id: 'c3', name: 'Cara', type: 'character', sort_order: 2 },
      { id: 'p1', name: 'Harbor', type: 'place' }
    ]);
    await show();
    expect(names().slice(0, 3)).toEqual(['Bob', 'Alice', 'Cara']);
    expect(document.querySelectorAll('button.sort')).toHaveLength(1);
    document.querySelector<HTMLButtonElement>('[aria-label="Sort Characters A to Z"]')!.click();
    await settle();
    expect(api.clearEntryOrder).toHaveBeenCalledWith('w', 'character');
    expect(names().slice(0, 3)).toEqual(['Alice', 'Bob', 'Cara']);
    expect(document.querySelector('button.sort')).toBeNull();
  });

  it('shows a failed reorder and reloads the list', async () => {
    api.reorderEntries.mockRejectedValue('disk full');
    await show();
    const calls = api.listEntries.mock.calls.length;
    alt('c2', 'ArrowDown');
    await settle();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('disk full');
    expect(api.listEntries.mock.calls.length).toBeGreaterThan(calls);
  });

  it('ignores a second move while the first is pending', async () => {
    let release!: (v: unknown) => void;
    api.reorderEntries.mockImplementationOnce((_w: string, _t: string, ids: string[]) => new Promise((r) => { release = () => r(ordered(ids)); }));
    await show();
    alt('c2', 'ArrowUp');
    alt('c2', 'ArrowUp');
    await settle();
    expect(api.reorderEntries).toHaveBeenCalledTimes(1);
    release(null);
    await settle();
    expect(names().slice(0, 3)).toEqual(['Bob', 'Alice', 'Cara']);
  });

  it('after Sort A-Z announces and focuses the group heading', async () => {
    api.listEntries.mockImplementation(async () => [
      { id: 'c1', name: 'Alice', type: 'character', sort_order: 1 },
      { id: 'c2', name: 'Bob', type: 'character', sort_order: 0 }
    ]);
    await show();
    document.querySelector<HTMLButtonElement>('button.sort')!.click();
    await settle(); await frame();
    expect(document.activeElement).toBe(document.getElementById('g-character'));
    expect(document.querySelector('[role="status"]')!.textContent).toBe('Characters sorted A to Z');
  });

  it('disables Sort A-Z while filtering', async () => {
    api.listEntries.mockImplementation(async () => [
      { id: 'c1', name: 'Alice', type: 'character', sort_order: 1 },
      { id: 'c2', name: 'Bob', type: 'character', sort_order: 0 }
    ]);
    await show();
    await setFilter('character');
    expect(document.querySelector<HTMLButtonElement>('button.sort')!.disabled).toBe(true);
  });

  it('ignores a drop from another type', async () => {
    await show();
    li('p1').dispatchEvent(new Event('dragstart', { bubbles: true }));
    const over = new Event('dragover', { bubbles: true, cancelable: true });
    li('c1').dispatchEvent(over);
    expect(over.defaultPrevented).toBe(false);
    li('c1').dispatchEvent(new Event('drop', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.reorderEntries).not.toHaveBeenCalled();
  });

  it('blocks dragstart while filtering', async () => {
    await show();
    await setFilter('character');
    li('c3').dispatchEvent(new Event('dragstart', { bubbles: true }));
    li('c1').dispatchEvent(new Event('drop', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.reorderEntries).not.toHaveBeenCalled();
  });

  it('shows a failed Sort A-Z', async () => {
    api.listEntries.mockImplementation(async () => [{ id: 'c1', name: 'Alice', type: 'character', sort_order: 1 }]);
    api.clearEntryOrder.mockRejectedValue('nope');
    await show();
    document.querySelector<HTMLButtonElement>('button.sort')!.click();
    await settle();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('nope');
  });

  it('shows a failed drop and reloads', async () => {
    api.reorderEntries.mockRejectedValue('bad');
    await show();
    const calls = api.listEntries.mock.calls.length;
    li('c3').dispatchEvent(new Event('dragstart', { bubbles: true }));
    li('c1').dispatchEvent(new Event('drop', { bubbles: true, cancelable: true }));
    await settle();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('bad');
    expect(api.listEntries.mock.calls.length).toBeGreaterThan(calls);
  });

  it('clears the error after a later successful move', async () => {
    api.reorderEntries.mockRejectedValueOnce('bad');
    await show();
    alt('c2', 'ArrowUp');
    await settle();
    expect(document.querySelector('[role="alert"]')).not.toBeNull();
    alt('c2', 'ArrowUp');
    await settle();
    expect(document.querySelector('[role="alert"]')).toBeNull();
  });

  it('shows friendly text for a stale list and refreshes', async () => {
    api.reorderEntries.mockRejectedValue('Invalid: reorder list must contain every entry of that type exactly once');
    await show();
    const calls = api.listEntries.mock.calls.length;
    alt('c2', 'ArrowUp');
    await settle();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('The list changed. It has been refreshed');
    expect(api.listEntries.mock.calls.length).toBeGreaterThan(calls);
  });

  it('sets drag data on dragstart', async () => {
    await show();
    const setData = vi.fn();
    const ev = new Event('dragstart', { bubbles: true }) as Event & { dataTransfer?: unknown };
    ev.dataTransfer = { setData, effectAllowed: '' };
    li('c3').dispatchEvent(ev);
    expect(setData).toHaveBeenCalledWith('text/plain', 'c3');
    expect((ev.dataTransfer as { effectAllowed: string }).effectAllowed).toBe('move');
  });
});
