// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';

const api = vi.hoisted(() => ({
  listEntries: vi.fn(),
  ambiguousReviewList: vi.fn(),
  listTemplates: vi.fn(),
  clearEntryOrder: vi.fn(),
  listEntryGroups: vi.fn(),
  createEntryGroup: vi.fn(),
  renameEntryGroup: vi.fn(),
  deleteEntryGroup: vi.fn(),
  setEntryGroupCollapsed: vi.fn(),
  saveEntryLayout: vi.fn()
}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/world') } }));
vi.mock('$lib/stores/manuscript.svelte', () => ({ manuscript: { book: { book_id: 'b1', world_id: 'w' } } }));
import Page from './+page.svelte';

type E = { id: string; name: string; type: string; sort_order?: number | null; group_id?: string | null };
type G = { id: string; world_id: string; type: string; name: string; sort_order: number; collapsed: boolean };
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
type Slot = { group_id: string | null; entry_ids: string[] };
const slot = (group_id: string | null, ...entry_ids: string[]): Slot => ({ group_id, entry_ids });
let groupsData: G[] = [];
let entriesData: () => E[] = base;
/** What the backend returns for a saved layout: positions 1..n across the slots, group ids from the slots. */
const layoutResult = (slots: Slot[]) => {
  let n = 0;
  const entries = slots.flatMap((s) => s.entry_ids.map((id) => ({ ...entriesData().find((e) => e.id === id)!, sort_order: ++n, group_id: s.group_id })));
  const groups = slots.filter((s) => s.group_id).map((s, i) => ({ ...groupsData.find((g) => g.id === s.group_id)!, sort_order: i + 1 }));
  return { entries, groups };
};
const setFilter = async (v: string) => { const s = document.querySelector<HTMLSelectElement>('.filters select')!; s.value = v; s.dispatchEvent(new Event('change', { bubbles: true })); await settle(); };
const setSearch = async (v: string) => { const i = document.querySelector<HTMLInputElement>('input[type="search"]')!; i.value = v; i.dispatchEvent(new Event('input', { bubbles: true })); await settle(); };

beforeEach(() => {
  api.listEntries.mockReset().mockImplementation(async () => entriesData());
  api.ambiguousReviewList.mockReset().mockResolvedValue([]);
  api.listTemplates.mockReset().mockResolvedValue([]);
  groupsData = [];
  entriesData = base;
  api.listEntryGroups.mockReset().mockImplementation(async () => groupsData);
  api.createEntryGroup.mockReset();
  api.renameEntryGroup.mockReset();
  api.deleteEntryGroup.mockReset().mockResolvedValue(undefined);
  api.setEntryGroupCollapsed.mockReset();
  api.saveEntryLayout.mockReset().mockImplementation(async (_w: string, _t: string, slots: Slot[]) => layoutResult(slots));
  api.clearEntryOrder.mockReset().mockImplementation(async () => base().filter((e) => e.type === 'character'));
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

describe('World page ordering', () => {
  it('Alt+ArrowUp moves an entry, keeps focus and announces it', async () => {
    await show();
    alt('c2', 'ArrowUp');
    await settle(); await frame();
    expect(api.saveEntryLayout).toHaveBeenCalledWith('w', 'character', [slot(null, 'c2', 'c1', 'c3')]);
    expect(names().slice(0, 3)).toEqual(['Bob', 'Alice', 'Cara']);
    expect(document.activeElement).toBe(entry('c2'));
    expect(document.querySelector('[role="status"]')!.textContent).toBe('Bob moved to position 1 of 3');
  });

  it('does nothing at the edges', async () => {
    await show();
    alt('c1', 'ArrowUp');
    alt('c3', 'ArrowDown');
    await settle();
    expect(api.saveEntryLayout).not.toHaveBeenCalled();
  });

  it('drops a dragged entry onto another', async () => {
    await show();
    li('c3').dispatchEvent(new Event('dragstart', { bubbles: true }));
    li('c1').dispatchEvent(new Event('dragover', { bubbles: true, cancelable: true }));
    li('c1').dispatchEvent(new Event('drop', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.saveEntryLayout).toHaveBeenCalledWith('w', 'character', [slot(null, 'c3', 'c1', 'c2')]);
  });

  it.each([['filter'], ['search']])('turns reordering off while a %s is active', async (kind) => {
    await show();
    if (kind === 'filter') await setFilter('character'); else await setSearch('a');
    expect(li('c1').draggable).toBe(false);
    alt('c3', 'ArrowUp');
    await settle();
    expect(api.saveEntryLayout).not.toHaveBeenCalled();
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
    api.saveEntryLayout.mockRejectedValue('disk full');
    await show();
    const calls = api.listEntries.mock.calls.length;
    alt('c2', 'ArrowDown');
    await settle();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('disk full');
    expect(api.listEntries.mock.calls.length).toBeGreaterThan(calls);
  });

  it('ignores a second move while the first is pending', async () => {
    let release!: (v: unknown) => void;
    api.saveEntryLayout.mockImplementationOnce((_w: string, _t: string, slots: Slot[]) => new Promise((r) => { release = () => r(layoutResult(slots)); }));
    await show();
    alt('c2', 'ArrowUp');
    alt('c2', 'ArrowUp');
    await settle();
    expect(api.saveEntryLayout).toHaveBeenCalledTimes(1);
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
    expect(api.saveEntryLayout).not.toHaveBeenCalled();
  });

  it('blocks dragstart while filtering', async () => {
    await show();
    await setFilter('character');
    li('c3').dispatchEvent(new Event('dragstart', { bubbles: true }));
    li('c1').dispatchEvent(new Event('drop', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.saveEntryLayout).not.toHaveBeenCalled();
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
    api.saveEntryLayout.mockRejectedValue('bad');
    await show();
    const calls = api.listEntries.mock.calls.length;
    li('c3').dispatchEvent(new Event('dragstart', { bubbles: true }));
    li('c1').dispatchEvent(new Event('drop', { bubbles: true, cancelable: true }));
    await settle();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('bad');
    expect(api.listEntries.mock.calls.length).toBeGreaterThan(calls);
  });

  it('clears the error after a later successful move', async () => {
    api.saveEntryLayout.mockRejectedValueOnce('bad');
    await show();
    alt('c2', 'ArrowUp');
    await settle();
    expect(document.querySelector('[role="alert"]')).not.toBeNull();
    alt('c2', 'ArrowUp');
    await settle();
    expect(document.querySelector('[role="alert"]')).toBeNull();
  });

  it('shows friendly text for a stale list and refreshes', async () => {
    api.saveEntryLayout.mockRejectedValue('Invalid: reorder list must contain every entry of that type exactly once');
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

describe('World page groups', () => {
  const g = (id: string, name: string, sort_order: number, collapsed = false): G => ({ id, world_id: 'w', type: 'character', name, sort_order, collapsed });
  const grouped = (): E[] => [
    { id: 'c1', name: 'Alice', type: 'character', sort_order: 1, group_id: 'g1' },
    { id: 'c2', name: 'Bob', type: 'character', sort_order: 2, group_id: 'g1' },
    { id: 'c3', name: 'Cara', type: 'character', sort_order: 3, group_id: null },
    { id: 'p1', name: 'Harbor', type: 'place' }
  ];
  beforeEach(() => { groupsData = [g('g1', 'Smith family', 1)]; entriesData = grouped; });
  afterEach(async () => { await frame(); }); // let a move's delayed focus land before the page is unmounted
  const click = (sel: string) => document.querySelector<HTMLElement>(sel)!.click();
  const heads = () => [...document.querySelectorAll('[data-group-name]')].map((h) => h.textContent!.trim());
  const status = () => document.querySelector('[role="status"]')!.textContent;

  it('renders groups as headers with their members, then an Ungrouped block', async () => {
    await show();
    expect(heads()).toEqual(['Smith family', 'Ungrouped']);
    expect(names().slice(0, 3)).toEqual(['Alice', 'Bob', 'Cara']);
    expect(li('c1').closest('[data-block]')!.getAttribute('data-block')).toBe('g1');
    expect(li('c3').closest('[data-block]')!.getAttribute('data-block')).toBe('ungrouped');
  });

  it('shows no group chrome for a type without groups', async () => {
    await show();
    expect(document.querySelectorAll('[data-block="ungrouped"]')).toHaveLength(2); // character + place, both plain
    expect(document.querySelector('[data-block="ungrouped"] [data-group-name]')?.textContent).toBe('Ungrouped'); // character has a group
    expect(document.querySelectorAll('[aria-label^="Move "][aria-label$=" to group"]')).toHaveLength(3); // characters only
  });

  it('New group creates an empty group and shows it', async () => {
    api.createEntryGroup.mockImplementation(async (_w: string, _t: string, name: string) => { const ng = g('g2', name, 2); groupsData = [...groupsData, ng]; return ng; });
    await show();
    click('[aria-label="New group in Characters"]');
    await settle();
    const input = document.querySelector<HTMLInputElement>('input[aria-label="Group name"]')!;
    input.value = 'Harrow family';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.form!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.createEntryGroup).toHaveBeenCalledWith('w', 'character', 'Harrow family');
    expect(heads()).toEqual(['Smith family', 'Harrow family', 'Ungrouped']);
  });

  it('collapse hides the members and saves it', async () => {
    api.setEntryGroupCollapsed.mockImplementation(async (id: string, c: boolean) => { groupsData = [{ ...groupsData[0], collapsed: c }]; return groupsData[0]; });
    await show();
    click('[aria-label="Collapse Smith family"]');
    await settle();
    expect(api.setEntryGroupCollapsed).toHaveBeenCalledWith('g1', true);
    expect(document.querySelector('[data-entry="c1"]')).toBeNull();
    expect(document.querySelector('[aria-label="Expand Smith family"]')!.getAttribute('aria-expanded')).toBe('false');
  });

  it('the Move to group menu saves the layout and announces it', async () => {
    await show();
    const sel = document.querySelector<HTMLSelectElement>('[aria-label="Move Cara to group"]')!;
    sel.value = 'g1';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    await settle(); await frame();
    expect(api.saveEntryLayout).toHaveBeenCalledWith('w', 'character', [slot('g1', 'c1', 'c2', 'c3'), slot(null)]);
    expect(status()).toBe('Cara moved to Smith family, position 3 of 3');
    expect(li('c3').closest('[data-block]')!.getAttribute('data-block')).toBe('g1');
  });

  it('dragging an entry onto a group header appends it to that group', async () => {
    await show();
    li('c3').dispatchEvent(new Event('dragstart', { bubbles: true }));
    const head = document.querySelector('[data-group="g1"]')!;
    const over = new Event('dragover', { bubbles: true, cancelable: true });
    head.dispatchEvent(over);
    expect(over.defaultPrevented).toBe(true);
    head.dispatchEvent(new Event('drop', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.saveEntryLayout).toHaveBeenCalledWith('w', 'character', [slot('g1', 'c1', 'c2', 'c3'), slot(null)]);
  });

  it('dragging onto an entry of another group moves it there, before that entry', async () => {
    await show();
    li('c3').dispatchEvent(new Event('dragstart', { bubbles: true }));
    li('c2').dispatchEvent(new Event('drop', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.saveEntryLayout).toHaveBeenCalledWith('w', 'character', [slot('g1', 'c1', 'c3', 'c2'), slot(null)]);
  });

  it('Alt+ArrowDown stays inside the group', async () => {
    await show();
    alt('c2', 'ArrowDown');
    await settle();
    expect(api.saveEntryLayout).not.toHaveBeenCalled();
    alt('c1', 'ArrowDown');
    await settle();
    expect(api.saveEntryLayout).toHaveBeenCalledWith('w', 'character', [slot('g1', 'c2', 'c1'), slot(null, 'c3')]);
  });

  it('groups can be moved down past another group', async () => {
    groupsData = [g('g1', 'Smith family', 1), g('g2', 'Harrow family', 2)];
    await show();
    click('[aria-label="Move Smith family down"]');
    await settle();
    expect(api.saveEntryLayout).toHaveBeenCalledWith('w', 'character', [slot('g2'), slot('g1', 'c1', 'c2'), slot(null, 'c3')]);
  });

  it('renames a group', async () => {
    api.renameEntryGroup.mockImplementation(async (_id: string, name: string) => { groupsData = [{ ...groupsData[0], name }]; return groupsData[0]; });
    await show();
    click('[aria-label="Rename Smith family"]');
    await settle();
    const input = document.querySelector<HTMLInputElement>('input[aria-label="Group name"]')!;
    expect(input.value).toBe('Smith family');
    input.value = 'Smiths';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.form!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.renameEntryGroup).toHaveBeenCalledWith('g1', 'Smiths');
    expect(heads()[0]).toBe('Smiths');
  });

  it('deleting a group asks first and keeps its entries, now ungrouped', async () => {
    api.deleteEntryGroup.mockImplementation(async () => { groupsData = []; entriesData = () => grouped().map((e) => ({ ...e, group_id: null })); });
    await show();
    click('[aria-label="Delete Smith family group"]');
    await settle();
    expect(api.deleteEntryGroup).not.toHaveBeenCalled();
    expect(document.body.textContent).toContain('The 2 entries in it stay, ungrouped.');
    click('[data-confirm-delete="g1"]');
    await settle();
    expect(api.deleteEntryGroup).toHaveBeenCalledWith('g1');
    expect(heads()).toEqual([]);
    expect(names().slice(0, 3)).toEqual(['Alice', 'Bob', 'Cara']);
  });

  it('a search keeps matches under their group and hides empty blocks, with reordering off', async () => {
    await show();
    await setSearch('ali');
    expect(names()).toEqual(['Alice']);
    expect(heads()).toEqual(['Smith family']);
    expect(li('c1').draggable).toBe(false);
  });

  it('Sort A-Z with groups sorts inside each group and saves the layout', async () => {
    entriesData = () => [
      { id: 'c1', name: 'Alice', type: 'character', sort_order: 2, group_id: 'g1' },
      { id: 'c2', name: 'Bob', type: 'character', sort_order: 1, group_id: 'g1' },
      { id: 'c3', name: 'Cara', type: 'character', sort_order: 3, group_id: null }
    ];
    await show();
    expect(names()).toEqual(['Bob', 'Alice', 'Cara']);
    click('[aria-label="Sort Characters A to Z"]');
    await settle();
    expect(api.saveEntryLayout).toHaveBeenCalledWith('w', 'character', [slot('g1', 'c1', 'c2'), slot(null, 'c3')]);
    expect(api.clearEntryOrder).not.toHaveBeenCalled();
  });

  it('keeps an Ungrouped drop target when everything is grouped, and an entry can be dragged out to it', async () => {
    entriesData = () => grouped().map((e) => (e.id === 'c3' ? { ...e, group_id: 'g1' } : e));
    await show();
    expect(heads()).toEqual(['Smith family', 'Ungrouped']);
    li('c2').dispatchEvent(new Event('dragstart', { bubbles: true }));
    const head = document.querySelector('[data-group="ungrouped"]')!;
    head.dispatchEvent(new Event('dragover', { bubbles: true, cancelable: true }));
    head.dispatchEvent(new Event('drop', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.saveEntryLayout).toHaveBeenCalledWith('w', 'character', [slot('g1', 'c1', 'c3'), slot(null, 'c2')]);
  });

  describe('keyboard focus after group actions', () => {
    it('Delete moves focus to its confirm button, and confirming returns focus to the type heading', async () => {
      api.deleteEntryGroup.mockImplementation(async () => { groupsData = []; entriesData = () => grouped().map((e) => ({ ...e, group_id: null })); });
      await show();
      click('[aria-label="Delete Smith family group"]');
      await settle(); await frame();
      expect(document.activeElement).toBe(document.querySelector('[data-confirm-delete="g1"]'));
      expect(document.querySelector('[aria-label="Delete Smith family group"]')!.getAttribute('aria-expanded')).toBe('true');
      click('[data-confirm-delete="g1"]');
      await settle(); await frame();
      expect(document.activeElement).toBe(document.getElementById('g-character'));
    });
    it('moving a group keeps focus on the button that was used', async () => {
      groupsData = [g('g1', 'Smith family', 1), g('g2', 'Harrow family', 2)];
      await show();
      click('[aria-label="Move Smith family down"]');
      await settle(); await frame();
      expect(document.activeElement).toBe(document.querySelector('[aria-label="Move Smith family down"]'));
    });
    it('creating a group focuses its new header, and renaming returns focus to it', async () => {
      api.createEntryGroup.mockImplementation(async (_w: string, _t: string, name: string) => { const ng = g('g2', name, 2); groupsData = [...groupsData, ng]; return ng; });
      api.renameEntryGroup.mockImplementation(async (id: string, name: string) => { groupsData = groupsData.map((x) => (x.id === id ? { ...x, name } : x)); return groupsData.find((x) => x.id === id)!; });
      await show();
      click('[aria-label="New group in Characters"]');
      await settle();
      const submit = async (v: string) => {
        const input = document.querySelector<HTMLInputElement>('input[aria-label="Group name"]')!;
        input.value = v; input.dispatchEvent(new Event('input', { bubbles: true }));
        input.form!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
        await settle(); await frame();
      };
      await submit('Harrow family');
      expect(document.activeElement).toBe(document.getElementById('grp-g2'));
      click('[aria-label="Rename Harrow family"]');
      await settle();
      await submit('Harrows');
      expect(document.activeElement).toBe(document.getElementById('grp-g2'));
    });
  });
});
