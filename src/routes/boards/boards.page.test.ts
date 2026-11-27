// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { BoardDetail, BoardItem, BoardItemInput } from '$lib/types';

const mk = (id: string, over: Partial<BoardItem> = {}): BoardItem => ({
  id, board_id: 'b1', kind: 'note', x: 0, y: 0, width: 200, height: 160, z: 0, text: id, color: 'yellow', entry_id: null, entry_name: null,
  entry_type: null, entry_slug: null, entry_summary: null, asset_id: null, asset_alt: null, asset_width: null, asset_height: null, ...over
});
let detail: BoardDetail;
const api = vi.hoisted(() => ({
  listBoards: vi.fn(async () => [{ id: 'b1', name: 'Plot', item_count: detail.items.length, link_count: detail.links.length, updated_at: 't' }]),
  listEntries: vi.fn(async () => [{ id: 'e1', type: 'character', name: 'Aria', slug: 'aria', subtype: null, summary: 'A queen', parent_id: null, collision_count: 0 }]),
  getBoard: vi.fn(async () => structuredClone(detail)),
  createBoard: vi.fn(),
  updateBoard: vi.fn(async (id: string, u: object) => ({ ...detail.board, ...u, id })),
  deleteBoard: vi.fn(async () => {}),
  createBoardItem: vi.fn(async (_b: string, input: BoardItemInput) => mk('new', { kind: input.kind, x: input.x, y: input.y, entry_id: input.entry_id ?? null, entry_name: input.entry_id ? 'Aria' : null, entry_slug: input.entry_id ? 'aria' : null, entry_type: input.entry_id ? 'character' : null, z: 5 })),
  updateBoardItem: vi.fn(async () => mk('a')),
  moveBoardItems: vi.fn(async () => {}),
  deleteBoardItem: vi.fn(async () => {}),
  createBoardLink: vi.fn(async (b: string, from: string, to: string, label: string | null) => ({ id: 'ln', board_id: b, from_item_id: from, to_item_id: to, label })),
  updateBoardLink: vi.fn(),
  deleteBoardLink: vi.fn(async () => {}),
  assetDataUrl: vi.fn(async () => 'data:image/png;base64,AAAA')
}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/assets', () => ({ assetUrl: async () => 'data:image/png;base64,AAAA', pickAndImport: async () => ({ id: 'asset1' }) }));
vi.mock('$lib/stores/manuscript.svelte', () => ({ manuscript: { book: { world_id: 'w' } } }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/boards?board=b1') } }));
vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
import Page from './+page.svelte';

let app: ReturnType<typeof mount> | undefined;
beforeEach(() => {
  vi.useFakeTimers();
  detail = {
    board: { id: 'b1', world_id: 'w', name: 'Plot', view_cx: 1, view_cy: 1, view_zoom: 1, created_at: 't', updated_at: 't' },
    items: [mk('a', { text: 'Alpha' }), mk('b', { text: 'Beta', x: 400 })], links: []
  };
  for (const f of Object.values(api)) if ('mockClear' in f) f.mockClear();
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; vi.useRealTimers(); });

const settle = async () => { for (let i = 0; i < 8; i++) { await vi.advanceTimersByTimeAsync(0); await tick(); } flushSync(); };
const item = (id: string) => document.querySelector<HTMLElement>(`[data-item="${id}"]`)!;
const key = (t: Element, k: string, init: KeyboardEventInit = {}) => { t.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...init })); flushSync(); };
const button = (text: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim().startsWith(text))!;
const field = (label: string) => [...document.querySelectorAll('label')].find((l) => l.textContent!.trim().startsWith(label))!.querySelector('input,select,textarea') as HTMLInputElement;

async function open() {
  app = mount(Page, { target: document.body });
  await settle();
}

describe('boards page', () => {
  it('opens the linked board and shows its items', async () => {
    await open();
    expect(document.querySelector('h1')!.textContent).toBe('Plot');
    expect(item('a').getAttribute('aria-label')).toBe('Note: Alpha');
    expect(api.getBoard).toHaveBeenCalledWith('b1');
  });

  it('batches keyboard moves into one save after a pause', async () => {
    await open();
    item('a').focus();
    await settle();
    key(item('a'), 'ArrowRight');
    key(item('a'), 'ArrowRight');
    key(item('a'), 'ArrowDown', { shiftKey: true });
    expect(item('a').style.left).toBe('20px');
    expect(item('a').style.top).toBe('50px');
    expect(api.moveBoardItems).not.toHaveBeenCalled(); // debounced
    await vi.advanceTimersByTimeAsync(500);
    expect(api.moveBoardItems).toHaveBeenCalledTimes(1);
    expect(api.moveBoardItems).toHaveBeenCalledWith('b1', [{ id: 'a', x: 20, y: 50 }]);
  });

  it('resizes through the form fields and saves the edit after a pause', async () => {
    await open();
    item('a').focus();
    await settle();
    const w = field('Width');
    w.value = '300';
    w.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(item('a').style.width).toBe('300px');
    expect(api.updateBoardItem).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(600);
    expect(api.updateBoardItem).toHaveBeenCalledWith('a', { width: 300 });
  });

  it('Alt+arrow resizes the focused item, announces it and sends the size with the move batch', async () => {
    await open();
    item('a').focus();
    await settle();
    key(item('a'), 'ArrowRight', { altKey: true });
    key(item('a'), 'ArrowRight', { altKey: true });
    key(item('a'), 'ArrowDown', { altKey: true, shiftKey: true });
    expect(item('a').style.width).toBe('220px');
    expect(item('a').style.height).toBe('210px');
    expect(document.querySelector('[aria-live=polite]')!.textContent).toBe('Alpha resized to 220 by 210');
    expect(api.moveBoardItems).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(500);
    expect(api.moveBoardItems).toHaveBeenCalledTimes(1);
    expect(api.moveBoardItems).toHaveBeenCalledWith('b1', [{ id: 'a', x: 0, y: 0, width: 220, height: 210 }]);
    expect(api.updateBoardItem).not.toHaveBeenCalled();
  });

  it('a resize with a handle is saved when the pointer is released', async () => {
    await open();
    item('b').focus();
    await settle();
    const h = document.querySelector<HTMLElement>('[data-handle="se"]')!;
    const ptr = (type: string, x: number, y: number) => { h.dispatchEvent(new MouseEvent(type, { bubbles: true, clientX: x, clientY: y, button: 0 })); flushSync(); };
    ptr('pointerdown', 0, 0);
    ptr('pointermove', 30, 20);
    ptr('pointerup', 30, 20);
    await settle();
    expect(item('b').style.width).toBe('230px');
    expect(api.moveBoardItems).toHaveBeenCalledWith('b1', [{ id: 'b', x: 400, y: 0, width: 230, height: 180 }]);
  });

  it('keeps an image in proportion from the size fields while the lock is on', async () => {
    detail.items.push(mk('p', { kind: 'image', asset_id: 'as', text: null, width: 240, height: 120, x: 900 }));
    await open();
    item('p').focus();
    await settle();
    const w = field('Width');
    w.value = '480';
    w.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(item('p').style.height).toBe('240px');
    await vi.advanceTimersByTimeAsync(600);
    expect(api.updateBoardItem).toHaveBeenCalledWith('p', { width: 480, height: 240 });
    (field('Keep proportions') as HTMLInputElement).click();
    flushSync();
    const h = field('Height');
    h.value = '100';
    h.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(item('p').style.width).toBe('480px');
    expect(item('p').style.height).toBe('100px');
  });

  it('flushes pending changes when the page is closed', async () => {
    await open();
    item('b').focus();
    await settle();
    key(item('b'), 'ArrowLeft', { shiftKey: true });
    unmount(app!); app = undefined;
    await settle();
    expect(api.moveBoardItems).toHaveBeenCalledWith('b1', [{ id: 'b', x: 350, y: 0 }]);
  });

  it('adds a note at the view centre and selects it', async () => {
    await open();
    button('Add note').click();
    await settle();
    expect(api.createBoardItem).toHaveBeenCalledTimes(1);
    const [boardId, input] = api.createBoardItem.mock.calls[0];
    expect(boardId).toBe('b1');
    expect(input.kind).toBe('note');
    expect(item('new')).toBeTruthy();
    expect(document.activeElement).toBe(item('new'));
    expect(document.querySelector('.inspector h2')!.textContent).toContain('Note');
  });

  it('connects from the inspector and disconnects from the list view', async () => {
    await open();
    item('a').focus();
    await settle();
    const sel = field('Connect to');
    sel.value = 'b';
    sel.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    button('Connect').click();
    await settle();
    expect(api.createBoardLink).toHaveBeenCalledWith('b1', 'a', 'b', null);
    expect(document.querySelectorAll('svg.links line')).toHaveLength(1);
    button('List of items and connections').click();
    flushSync();
    expect(document.body.textContent).toContain('Alpha → Beta');
    [...document.querySelectorAll('.list button')].find((b) => b.textContent!.startsWith('Disconnect'))!.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await settle();
    expect(api.deleteBoardLink).toHaveBeenCalledWith('ln');
    expect(document.body.textContent).toContain('Nothing is connected yet');
  });

  it('Delete asks for confirmation, then removes the item and its connectors', async () => {
    detail.links = [{ id: 'l', board_id: 'b1', from_item_id: 'a', to_item_id: 'b', label: null }];
    await open();
    item('a').focus();
    await settle();
    key(item('a'), 'Delete');
    await settle();
    expect(api.deleteBoardItem).not.toHaveBeenCalled();
    expect(document.querySelector('[role=alert]')!.textContent).toContain('Delete this note and its connection?');
    expect(document.activeElement!.textContent).toBe('Yes, delete');
    button('Yes, delete').click();
    await settle();
    expect(api.deleteBoardItem).toHaveBeenCalledWith('a');
    expect(item('a')).toBeNull();
    expect(item('b')).toBeTruthy();
    expect(document.querySelectorAll('svg.links line')).toHaveLength(0);
    expect(document.activeElement).toBe(document.querySelector('[role=application]'));
  });

  it('adding an entry that is already on the board selects its card instead of adding another', async () => {
    detail.items.push(mk('c', { kind: 'entry', entry_id: 'e1', entry_name: 'Aria', entry_slug: 'aria', entry_type: 'character' }));
    await open();
    const picker = document.querySelector<HTMLInputElement>('input[role=combobox]')!;
    picker.focus();
    flushSync();
    document.querySelector<HTMLElement>('[role=option]:nth-child(2)')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.createBoardItem).not.toHaveBeenCalled();
    expect(item('c').classList.contains('selected')).toBe(true);
  });

  it('adds an entry card from the picker', async () => {
    await open();
    document.querySelector<HTMLInputElement>('input[role=combobox]')!.focus();
    flushSync();
    document.querySelector<HTMLElement>('[role=option]:nth-child(2)')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
    await settle();
    expect(api.createBoardItem.mock.calls[0][1]).toMatchObject({ kind: 'entry', entry_id: 'e1' });
    expect(item('new').getAttribute('aria-label')).toContain('Entry card, character: Aria');
  });

  it('reports a failed save instead of losing it silently', async () => {
    api.moveBoardItems.mockRejectedValueOnce(new Error('disk full'));
    await open();
    item('a').focus();
    await settle();
    key(item('a'), 'ArrowRight');
    await vi.advanceTimersByTimeAsync(500);
    await settle();
    expect(document.querySelector('[role=alert]')!.textContent).toContain('disk full');
    // The failed save keeps the position queued; the next save sends it again and succeeds.
    key(item('a'), 'ArrowRight');
    await vi.advanceTimersByTimeAsync(500);
    expect(api.moveBoardItems).toHaveBeenLastCalledWith('b1', [{ id: 'a', x: 20, y: 0 }]);
  });
});
