// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { wikiHref } from '$lib/wiki';
import type { FamilyGraph, NodePosition } from '$lib/types';

let saved: NodePosition[];
const api = vi.hoisted(() => ({
  listEntries: vi.fn(),
  listWorldChapters: vi.fn(async () => []),
  getFamilyGraph: vi.fn(),
  listViewLayout: vi.fn(),
  saveViewLayout: vi.fn(async () => {}),
  resetViewLayout: vi.fn(async () => 1)
}));
const goto = vi.hoisted(() => vi.fn(async () => {}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$app/navigation', () => ({ goto }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/family?entry=k') } }));
vi.mock('$lib/stores/manuscript.svelte', () => ({ manuscript: { book: { world_id: 'w' } } }));
vi.mock('$lib/assets', () => ({ thumbUrl: async () => 'data:image/png;base64,AAAA' }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ save: vi.fn() }));
vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
import Page from './+page.svelte';

const node = (id: string, name: string) => ({ id, name, slug: name.toLowerCase(), profile_asset_id: null, born: null, died: null });
const family: FamilyGraph = {
  focus_id: 'k',
  nodes: [node('d', 'Dad'), node('k', 'Kid'), node('m', 'Mira')],
  links: [
    { id: 'l1', parent_id: 'm', child_id: 'k', kind: 'biological', child_order: null, start_chapter_id: null, end_chapter_id: null, notes: null },
    { id: 'l2', parent_id: 'd', child_id: 'k', kind: 'biological', child_order: null, start_chapter_id: null, end_chapter_id: null, notes: null }
  ],
  partnerships: [{ id: 'p1', entry_a_id: 'm', entry_b_id: 'd', kind: 'marriage', start_chapter_id: null, end_chapter_id: null, end_reason: null, notes: null }],
  sibling_links: []
};

let app: ReturnType<typeof mount> | undefined;
beforeEach(() => {
  vi.useFakeTimers();
  saved = [];
  for (const f of Object.values(api)) f.mockClear();
  goto.mockClear();
  api.listEntries.mockImplementation(async () => family.nodes.map((n) => ({ ...n, type: 'character', subtype: null, summary: null, parent_id: null, collision_count: 0 })));
  api.getFamilyGraph.mockImplementation(async () => structuredClone(family));
  api.listViewLayout.mockImplementation(async () => structuredClone(saved));
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; vi.useRealTimers(); });

const settle = async () => { for (let i = 0; i < 8; i++) { await vi.advanceTimersByTimeAsync(0); await tick(); } flushSync(); };
const person = (id: string) => document.querySelector<SVGGElement>(`[data-person="${id}"]`)!;
const at = (id: string): [number, number] => {
  const r = person(id).querySelector('rect.card')!;
  return [Number(r.getAttribute('x')), Number(r.getAttribute('y'))];
};
const key = (t: Element, k: string, init: KeyboardEventInit = {}) => { t.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...init })); flushSync(); };
const pointer = (t: Element, type: string, x: number, y: number) => { t.dispatchEvent(new MouseEvent(type, { clientX: x, clientY: y, button: 0, bubbles: true, cancelable: true })); flushSync(); };
const button = (text: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim().startsWith(text))!;
const live = () => document.querySelector('.moves')!.textContent;
const edges = () => [...document.querySelectorAll('svg path[fill="none"]')].map((p) => p.getAttribute('d'));

async function open() {
  app = mount(Page, { target: document.body });
  await settle();
}

describe('family page: moving cards', () => {
  it('draws the cards in the reading order of the computed layout', async () => {
    await open();
    expect([...document.querySelectorAll('.person')].map((g) => g.getAttribute('data-person'))).toEqual(['d', 'm', 'k'].sort((a, b) => (at(a)[1] - at(b)[1]) || (at(a)[0] - at(b)[0])));
    expect(api.listViewLayout).toHaveBeenCalledWith('w', 'family');
  });

  it('applies saved offsets on top of the computed position', async () => {
    await open();
    const [x0, y0] = at('k');
    unmount(app!); app = undefined;
    document.body.innerHTML = '';
    saved = [{ node_key: 'k', x: 120, y: 30 }];
    await open();
    expect(at('k')).toEqual([x0 + 120, y0 + 30]);
    expect(person('k').getAttribute('aria-label')).toContain('moved from its computed place');
    expect(button('Reset layout').textContent).toContain('(1)');
  });

  it('arrow keys move the card (Shift further), announce it and save the offset after a pause', async () => {
    await open();
    const [x0, y0] = at('k');
    person('k').focus();
    key(person('k'), 'ArrowRight');
    key(person('k'), 'ArrowDown', { shiftKey: true });
    expect(at('k')).toEqual([x0 + 10, y0 + 50]);
    expect(live()).toBe(`Kid moved to ${Math.round(x0 + 10)}, ${Math.round(y0 + 50)}`);
    expect(api.saveViewLayout).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(500);
    expect(api.saveViewLayout).toHaveBeenCalledTimes(1);
    expect(api.saveViewLayout).toHaveBeenCalledWith('w', 'family', [{ node_key: 'k', x: 10, y: 50 }]);
  });

  it('the connectors follow the moved card', async () => {
    await open();
    const before = edges();
    key(person('k'), 'ArrowRight', { shiftKey: true });
    const after = edges();
    expect(after).not.toEqual(before);
    expect(after.length).toBe(before.length);
  });

  it('moving a card does not reorder the DOM, so keyboard focus is kept', async () => {
    await open();
    const order = () => [...document.querySelectorAll('.person')].map((g) => g.getAttribute('data-person'));
    const before = order();
    person('k').focus();
    for (let i = 0; i < 12; i++) key(person('k'), 'ArrowUp', { shiftKey: true }); // far above its parents
    expect(order()).toEqual(before);
    expect(document.activeElement).toBe(person('k'));
  });

  it('moving a card back to its computed place saves a zero offset and clears the reset count', async () => {
    await open();
    key(person('k'), 'ArrowRight');
    expect(button('Reset layout').hasAttribute('disabled')).toBe(false);
    key(person('k'), 'ArrowLeft');
    expect(button('Reset layout').hasAttribute('disabled')).toBe(true);
    await vi.advanceTimersByTimeAsync(500);
    expect(api.saveViewLayout).toHaveBeenCalledWith('w', 'family', [{ node_key: 'k', x: 0, y: 0 }]);
  });

  it('dragging with the pointer moves the card, saves on release and does not open the page', async () => {
    await open();
    const [x0, y0] = at('m');
    const view0 = document.querySelector('[role=application] svg')!.getAttribute('viewBox');
    pointer(person('m'), 'pointerdown', 50, 50);
    pointer(person('m'), 'pointermove', 110, 80);
    const [x1, y1] = at('m');
    expect(document.querySelector('[role=application] svg')!.getAttribute('viewBox')).toBe(view0); // the stage did not pan too
    expect(x1).toBeGreaterThan(x0);
    expect(y1).toBeGreaterThan(y0);
    expect(api.saveViewLayout).not.toHaveBeenCalled();
    pointer(person('m'), 'pointerup', 110, 80);
    await settle();
    expect(api.saveViewLayout).toHaveBeenCalledWith('w', 'family', [{ node_key: 'm', x: x1 - x0, y: y1 - y0 }]);
    expect(goto).not.toHaveBeenCalled();
    expect(live()).toContain('Mira moved to');
  });

  it('a click opens the wiki page, Enter too, F centres the tree, a screen reader click works', async () => {
    await open();
    pointer(person('m'), 'pointerdown', 5, 5);
    pointer(person('m'), 'pointerup', 5, 5);
    expect(goto).toHaveBeenCalledWith(wikiHref('mira'));
    key(person('d'), 'Enter');
    expect(goto).toHaveBeenCalledWith(wikiHref('dad'));
    key(person('d'), 'f');
    expect(goto).toHaveBeenCalledWith('/family?entry=d', expect.anything());
    goto.mockClear();
    person('k').dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 0 }));
    expect(goto).toHaveBeenCalledWith(wikiHref('kid'));
    goto.mockClear();
    person('k').dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 })); // the pointer path already handled it
    expect(goto).not.toHaveBeenCalled();
    expect(api.saveViewLayout).not.toHaveBeenCalled();
  });

  it('Esc leaves the card for the canvas', async () => {
    await open();
    person('k').focus();
    key(person('k'), 'Escape');
    expect(document.activeElement).toBe(document.querySelector('[role=application]'));
  });

  it('Reset layout puts every card back, deletes the rows and drops a save that was still waiting', async () => {
    await open();
    const home = [at('k'), at('m')];
    key(person('k'), 'ArrowRight', { shiftKey: true });
    key(person('m'), 'ArrowDown', { shiftKey: true });
    expect(button('Reset layout').textContent).toContain('(2)');
    button('Reset layout').click();
    await settle();
    expect(api.resetViewLayout).toHaveBeenCalledWith('w', 'family');
    expect([at('k'), at('m')]).toEqual(home);
    expect(button('Reset layout').hasAttribute('disabled')).toBe(true);
    expect(live()).toContain('Layout reset');
    await vi.advanceTimersByTimeAsync(1000);
    expect(api.saveViewLayout).not.toHaveBeenCalled();
  });

  it('flushes a pending save when the page is left', async () => {
    await open();
    key(person('d'), 'ArrowLeft', { shiftKey: true });
    unmount(app!); app = undefined;
    await settle();
    expect(api.saveViewLayout).toHaveBeenCalledWith('w', 'family', [{ node_key: 'd', x: -50, y: 0 }]);
  });

  it('reports a failed save and retries it', async () => {
    api.saveViewLayout.mockRejectedValueOnce(new Error('disk full'));
    await open();
    key(person('k'), 'ArrowRight');
    await vi.advanceTimersByTimeAsync(500);
    await settle();
    expect(document.querySelector('[role=alert]')!.textContent).toContain('disk full');
    key(person('k'), 'ArrowRight');
    await vi.advanceTimersByTimeAsync(500);
    expect(api.saveViewLayout).toHaveBeenLastCalledWith('w', 'family', [{ node_key: 'k', x: 20, y: 0 }]);
  });
});

describe('family page: zoom and the list alternative', () => {
  it('zoom buttons and keys change the zoom', async () => {
    await open();
    const zoomText = () => document.querySelector<HTMLButtonElement>('button[aria-label^="Reset zoom"]')!.textContent;
    const z0 = Number.parseInt(zoomText()!);
    button('+').click();
    flushSync();
    expect(Number.parseInt(zoomText()!)).toBeGreaterThan(z0);
    key(document.querySelector('[role=application]')!, '0');
    expect(zoomText()).toBe('100%');
  });

  it('the list view still shows the family as nested lists', async () => {
    await open();
    button('List').click();
    flushSync();
    expect(document.querySelector('[data-person]')).toBeNull();
    expect(document.querySelector('ul.outline')!.textContent).toContain('Mira');
  });
});

describe('family page: whole family option', () => {
  const box = () => [...document.querySelectorAll<HTMLInputElement>('label.chk input')].find((i) => i.parentElement!.textContent!.trim() === 'Whole family')!;
  const summary = () => document.querySelector('.summary')!.textContent!;

  it('is unchecked by default and asks for the ordinary tree', async () => {
    await open();
    expect(box().checked).toBe(false);
    expect(api.getFamilyGraph).toHaveBeenLastCalledWith('k', 2, 2, false, false, null);
    expect(summary()).not.toContain('Showing the nearest');
  });

  it('checking it reloads with wholeFamily=true and keeps focus on the checkbox', async () => {
    await open();
    api.getFamilyGraph.mockClear();
    box().focus();
    box().click();
    await settle();
    expect(api.getFamilyGraph).toHaveBeenCalledTimes(1);
    expect(api.getFamilyGraph).toHaveBeenLastCalledWith('k', 2, 2, false, true, null);
    expect(document.activeElement).toBe(box());
  });

  it('still reloads with the spouses option on top, and keeps saved offsets', async () => {
    saved = [{ node_key: 'k', x: 120, y: 30 }];
    await open();
    box().click();
    document.querySelector<HTMLInputElement>('label.chk input')!.click();
    await settle();
    expect(api.getFamilyGraph).toHaveBeenLastCalledWith('k', 2, 2, true, true, null);
    expect(person('k').getAttribute('aria-label')).toContain('moved from its computed place');
  });

  it('shows the cap note in the summary line when the graph was cut', async () => {
    api.getFamilyGraph.mockImplementation(async () => ({ ...structuredClone(family), truncated_from: 212 }));
    await open();
    expect(summary()).toContain(`Showing the nearest ${family.nodes.length} of 212 people`);
    expect(document.querySelector('.summary')!.getAttribute('role')).toBe('status');
  });

  it('shows nothing extra when truncated_from is null or absent, and the list view still works', async () => {
    api.getFamilyGraph.mockImplementation(async () => ({ ...structuredClone(family), truncated_from: null }));
    await open();
    expect(summary()).not.toContain('Showing the nearest');
    button('List').click();
    flushSync();
    expect(document.querySelector('ul.outline')!.textContent).toContain('Mira');
  });
});
