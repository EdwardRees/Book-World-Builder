// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { BoardDetail, BoardItem, BoardItemInput, BoardItemRestore, BoardLinkRestore, LinkDirection } from '$lib/types';

const mk = (id: string, over: Partial<BoardItem> = {}): BoardItem => ({
  id, board_id: 'b1', kind: 'note', x: 0, y: 0, width: 200, height: 160, z: 0, pinned: false, text: id, color: 'yellow', entry_id: null, entry_name: null,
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
  moveBoardItems: vi.fn(async (_b: string, _moves: unknown[]): Promise<string[]> => []),
  deleteBoardItem: vi.fn(async () => {}),
  deleteBoardItems: vi.fn(async (): Promise<string[]> => []),
  reorderBoardItems: vi.fn(async (_b: string, _ids: string[], _op: string): Promise<{ id: string; z: number }[]> => []),
  restoreBoardItems: vi.fn(async (b: string, items: BoardItemRestore[], links: BoardLinkRestore[]) => ({
    items: items.map((i) => mk(i.id, { ...i, entry_name: i.entry_id ? 'Aria' : null, entry_slug: i.entry_id ? 'aria' : null, entry_type: i.entry_id ? ('character' as const) : null })),
    links: links.map((l) => ({ ...l, board_id: b }))
  })),
  createBoardLink: vi.fn(async (b: string, from: string, to: string, label: string | null, direction: LinkDirection = 'none') => ({ id: 'ln', board_id: b, from_item_id: from, to_item_id: to, label, direction })),
  setBoardLinkDirection: vi.fn(async (id: string, direction: LinkDirection) => ({ id, board_id: 'b1', from_item_id: 'a', to_item_id: 'b', label: null, direction })),
  updateBoardLink: vi.fn(),
  deleteBoardLink: vi.fn(async () => {}),
  getSetting: vi.fn(async (_k: string): Promise<string | null> => null),
  setSetting: vi.fn(async (_k: string, _v: string) => {}),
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

  describe('multi-select', () => {
    const ctrlA = () => { document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'a', ctrlKey: true, bubbles: true, cancelable: true })); flushSync(); };

    it('Ctrl+A selects everything, shows a count in the panel and announces it', async () => {
      await open();
      ctrlA();
      await vi.advanceTimersByTimeAsync(300);
      flushSync();
      expect(item('a').classList.contains('selected') && item('b').classList.contains('selected')).toBe(true);
      expect(document.querySelector('.inspector h2')!.textContent).toBe('2 items selected');
      expect(document.querySelector('[aria-live=polite]')!.textContent).toBe('2 items selected.');
    });

    it('Ctrl+A in a text field is left to the field', async () => {
      await open();
      const input = document.querySelector<HTMLInputElement>('input[type=text]')!;
      input.focus();
      const ev = new KeyboardEvent('keydown', { key: 'a', ctrlKey: true, bubbles: true, cancelable: true });
      input.dispatchEvent(ev);
      expect(ev.defaultPrevented).toBe(false);
      expect(item('a').classList.contains('selected')).toBe(false);
    });

    it('the Select all button does the same', async () => {
      await open();
      button('Select all').click();
      flushSync();
      expect(document.querySelector('.inspector h2')!.textContent).toBe('2 items selected');
    });

    it('arrow keys move the whole group in one saved batch and announce it', async () => {
      await open();
      ctrlA();
      item('a').focus();
      await settle();
      key(item('a'), 'ArrowRight', { shiftKey: true });
      expect(item('a').style.left).toBe('50px');
      expect(item('b').style.left).toBe('450px');
      expect(document.querySelector('[aria-live=polite]')!.textContent).toBe('2 items moved to 50, 0');
      await vi.advanceTimersByTimeAsync(500);
      expect(api.moveBoardItems).toHaveBeenCalledTimes(1);
      expect(api.moveBoardItems).toHaveBeenCalledWith('b1', [{ id: 'a', x: 50, y: 0 }, { id: 'b', x: 450, y: 0 }]);
    });

    it('colours every selected item from the panel', async () => {
      await open();
      ctrlA();
      const sel = field('Colour for all');
      sel.value = 'blue';
      sel.dispatchEvent(new Event('change', { bubbles: true }));
      flushSync();
      expect(item('a').style.getPropertyValue('--fill')).toBe('#cfe3fa');
      expect(item('b').style.getPropertyValue('--fill')).toBe('#cfe3fa');
      await vi.advanceTimersByTimeAsync(600);
      expect(api.updateBoardItem).toHaveBeenCalledWith('a', { color: 'blue' });
      expect(api.updateBoardItem).toHaveBeenCalledWith('b', { color: 'blue' });
    });

    it('Delete asks once for the group, then deletes it in one call with its connectors', async () => {
      detail.items.push(mk('c', { x: 800, text: 'Gamma' }));
      detail.links = [{ id: 'l', board_id: 'b1', from_item_id: 'a', to_item_id: 'c', label: null, direction: 'none' }];
      await open();
      item('a').focus();
      await settle();
      key(item('a'), ' ', { shiftKey: true });
      key(item('a'), 'Tab');
      key(item('b'), ' ');
      expect(document.querySelector('.inspector h2')!.textContent).toBe('2 items selected');
      key(item('b'), 'Delete');
      await settle();
      expect(api.deleteBoardItems).not.toHaveBeenCalled();
      expect(document.querySelector('.inspector [role=alert]')!.textContent).toContain('Delete these 2 items and their connection?');
      expect(document.activeElement!.textContent).toBe('Yes, delete');
      button('Yes, delete').click();
      await settle();
      expect(api.deleteBoardItems).toHaveBeenCalledWith('b1', ['a', 'b']);
      expect(api.deleteBoardItem).not.toHaveBeenCalled();
      expect(item('a')).toBeNull();
      expect(item('b')).toBeNull();
      expect(item('c')).toBeTruthy();
      expect(document.querySelectorAll('svg.links line')).toHaveLength(0);
      expect(document.querySelector('[aria-live=polite]')!.textContent).toBe('Deleted 2 items.');
    });

    it('Cancel keeps the group', async () => {
      await open();
      ctrlA();
      key(item('a'), 'Delete');
      await settle();
      button('Cancel').click();
      flushSync();
      expect(api.deleteBoardItems).not.toHaveBeenCalled();
      expect(document.querySelector('.inspector h2')!.textContent).toBe('2 items selected');
    });

    it('the list view has checkboxes for a keyboard-only selection', async () => {
      await open();
      button('List of items and connections').click();
      flushSync();
      const boxes = [...document.querySelectorAll<HTMLInputElement>('fieldset input[type=checkbox]')];
      boxes[0].click();
      boxes[1].click();
      flushSync();
      expect(document.querySelector('.inspector h2')!.textContent).toBe('2 items selected');
    });

    it('items that disappear leave the selection', async () => {
      await open();
      ctrlA();
      key(item('a'), 'Delete');
      await settle();
      button('Cancel').click();
      flushSync();
      // select only b, delete it: the panel goes back to the empty state
      item('b').focus();
      await settle();
      key(item('b'), 'Delete');
      await settle();
      button('Yes, delete').click();
      await settle();
      expect(document.querySelector('.inspector h2')!.textContent).toBe('Selected item');
    });
  });

  describe('connector arrowheads', () => {
    const select = (label: string, value: string) => {
      const el = [...document.querySelectorAll('label')].find((l) => l.textContent!.trim().startsWith(label))!.querySelector('select')!;
      el.value = value;
      el.dispatchEvent(new Event('change', { bubbles: true }));
      flushSync();
    };
    const arrows = () => document.querySelectorAll('svg.links polygon').length;
    const live = () => document.querySelector('[aria-live=polite]')!.textContent;
    const withLink = (direction: LinkDirection) => { detail.links = [{ id: 'l', board_id: 'b1', from_item_id: 'a', to_item_id: 'b', label: null, direction }]; };

    it('draws a head only where the direction says', async () => {
      withLink('both');
      await open();
      expect(arrows()).toBe(2);
    });

    it('sets the arrowheads from the connection\'s form, announces it, and draws them', async () => {
      withLink('none');
      await open();
      item('a').focus();
      await settle();
      expect(arrows()).toBe(0);
      select('Arrowheads', 'forward');
      await settle();
      expect(api.setBoardLinkDirection).toHaveBeenCalledWith('l', 'forward');
      expect(arrows()).toBe(1);
      expect(live()).toBe('Arrow towards Beta between Alpha and Beta.');
      select('Arrowheads', 'forward'); // unchanged: nothing is sent
      await settle();
      expect(api.setBoardLinkDirection).toHaveBeenCalledTimes(1);
    });

    it('a new connection can be made with arrowheads, and a plain one is sent as before', async () => {
      await open();
      item('a').focus();
      await settle();
      const sel = field('Connect to');
      sel.value = 'b';
      sel.dispatchEvent(new Event('change', { bubbles: true }));
      flushSync();
      select('Arrowheads', 'back');
      button('Connect').click();
      await settle();
      expect(api.createBoardLink).toHaveBeenCalledWith('b1', 'a', 'b', null, 'back');
      expect(arrows()).toBe(1);
    });

    it('undoes and redoes a change of arrowheads', async () => {
      withLink('none');
      await open();
      item('a').focus();
      await settle();
      select('Arrowheads', 'both');
      await settle();
      expect(arrows()).toBe(2);
      document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true, cancelable: true }));
      await settle();
      expect(api.setBoardLinkDirection).toHaveBeenLastCalledWith('l', 'none');
      expect(arrows()).toBe(0);
      expect(live()).toBe('Undid: Change arrowheads.');
      document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'y', ctrlKey: true, bubbles: true, cancelable: true }));
      await settle();
      expect(api.setBoardLinkDirection).toHaveBeenLastCalledWith('l', 'both');
      expect(arrows()).toBe(2);
    });

    it('the list view shows the direction', async () => {
      withLink('back');
      await open();
      button('List of items and connections').click();
      flushSync();
      expect(document.body.textContent).toContain('Alpha ← Beta');
    });
  });

  describe('snapping settings', () => {
    it('starts with guides on and the grid off, and remembers a change in the app settings', async () => {
      await open();
      const guides = field('Alignment guides') as HTMLInputElement, grid = field('Snap to grid') as HTMLInputElement;
      expect([guides.checked, grid.checked, field('Grid size').value]).toEqual([true, false, '20']);
      const saved = () => { const c = api.setSetting.mock.calls.at(-1)!; return [c[0], JSON.parse(c[1])]; };
      grid.click();
      flushSync();
      expect(saved()).toEqual(['boards.snap', { grid: true, gridSize: 20, guides: true }]);
      const size = field('Grid size');
      size.value = '35';
      size.dispatchEvent(new Event('change', { bubbles: true }));
      flushSync();
      expect(saved()).toEqual(['boards.snap', { grid: true, gridSize: 35, guides: true }]);
      size.value = '9999';
      size.dispatchEvent(new Event('change', { bubbles: true }));
      flushSync();
      expect(size.value).toBe('200'); // clamped to the allowed range, and shown that way
    });

    it('restores the saved settings, ignoring anything invalid', async () => {
      api.getSetting.mockResolvedValueOnce(JSON.stringify({ grid: true, gridSize: 40, guides: false }));
      await open();
      expect([(field('Alignment guides') as HTMLInputElement).checked, (field('Snap to grid') as HTMLInputElement).checked, field('Grid size').value]).toEqual([false, true, '40']);
    });

    it('survives a broken saved value and a failing settings store', async () => {
      api.getSetting.mockResolvedValueOnce('{not json');
      api.setSetting.mockRejectedValueOnce(new Error('disk full'));
      await open();
      expect((field('Alignment guides') as HTMLInputElement).checked).toBe(true);
      (field('Snap to grid') as HTMLInputElement).click();
      await settle();
      expect((field('Snap to grid') as HTMLInputElement).checked).toBe(true);
      expect(document.querySelector('[role=alert]')).toBeNull();
    });
  });

  describe('undo and redo', () => {
    const ctrl = (k: string, init: KeyboardEventInit = {}, target: Element = document.body) => {
      const ev = new KeyboardEvent('keydown', { key: k, ctrlKey: true, bubbles: true, cancelable: true, ...init });
      target.dispatchEvent(ev);
      flushSync();
      return ev;
    };
    const live = () => document.querySelector('[aria-live=polite]')!.textContent;
    const undoBtn = () => button('Undo') as HTMLButtonElement;
    const redoBtn = () => button('Redo') as HTMLButtonElement;
    const sent = () => api.moveBoardItems.mock.calls.map((c) => c[1]);

    it('starts with nothing to undo or redo', async () => {
      await open();
      expect([undoBtn().disabled, redoBtn().disabled]).toEqual([true, true]);
      ctrl('z');
      await settle();
      expect(live()).toBe('Nothing to undo.');
    });

    it('a run of arrow-key nudges is one undo step, and redo puts it back', async () => {
      await open();
      item('a').focus();
      await settle();
      key(item('a'), 'ArrowRight');
      key(item('a'), 'ArrowRight');
      key(item('a'), 'ArrowDown', { shiftKey: true });
      expect([undoBtn().disabled, undoBtn().title]).toEqual([false, 'Undo Move Alpha (Ctrl/Cmd+Z)']);
      ctrl('z');
      await settle();
      expect([item('a').style.left, item('a').style.top]).toEqual(['0px', '0px']);
      expect(live()).toBe('Undid: Move Alpha.');
      expect([undoBtn().disabled, redoBtn().disabled]).toEqual([true, false]);
      ctrl('z', { shiftKey: true });
      await settle();
      expect([item('a').style.left, item('a').style.top]).toEqual(['20px', '50px']);
      expect(live()).toBe('Redid: Move Alpha.');
      ctrl('z');
      await settle();
      ctrl('y');
      await settle();
      expect([item('a').style.left, item('a').style.top]).toEqual(['20px', '50px']);
      await vi.advanceTimersByTimeAsync(500);
      expect(sent().at(-1)).toEqual([{ id: 'a', x: 20, y: 50 }]);
    });

    it('a pause between nudges makes separate steps', async () => {
      await open();
      item('a').focus();
      await settle();
      key(item('a'), 'ArrowRight');
      await vi.advanceTimersByTimeAsync(1000);
      key(item('a'), 'ArrowRight');
      ctrl('z');
      await settle();
      expect(item('a').style.left).toBe('10px');
      ctrl('z');
      await settle();
      expect(item('a').style.left).toBe('0px');
    });

    it('undoes a resize, including a size that was only queued', async () => {
      await open();
      item('a').focus();
      await settle();
      key(item('a'), 'ArrowRight', { altKey: true });
      key(item('a'), 'ArrowRight', { altKey: true });
      expect(item('a').style.width).toBe('220px');
      ctrl('z');
      await settle();
      expect(item('a').style.width).toBe('200px');
      expect(live()).toBe('Undid: Resize Alpha.');
      await vi.advanceTimersByTimeAsync(500);
      expect(sent().at(-1)).toEqual([{ id: 'a', x: 0, y: 0, width: 200, height: 160 }]);
    });

    it('undoes a group move as one step', async () => {
      await open();
      ctrl('a');
      item('a').focus();
      await settle();
      key(item('a'), 'ArrowRight', { shiftKey: true });
      key(item('a'), 'ArrowRight', { shiftKey: true });
      expect(item('b').style.left).toBe('500px');
      ctrl('z');
      await settle();
      expect([item('a').style.left, item('b').style.left]).toEqual(['0px', '400px']);
      expect(live()).toBe('Undid: Move 2 items.');
    });

    it('undoes and redoes a colour change on several items', async () => {
      await open();
      ctrl('a');
      const sel = field('Colour for all');
      sel.value = 'blue';
      sel.dispatchEvent(new Event('change', { bubbles: true }));
      flushSync();
      ctrl('z');
      await settle();
      expect(item('a').style.getPropertyValue('--fill')).toBe('#fff3a8');
      expect(item('b').style.getPropertyValue('--fill')).toBe('#fff3a8');
      await vi.advanceTimersByTimeAsync(600);
      expect(api.updateBoardItem).toHaveBeenCalledWith('a', { color: 'yellow' });
      ctrl('y');
      await settle();
      expect(item('b').style.getPropertyValue('--fill')).toBe('#cfe3fa');
    });

    it('typing in the text field is one step; Ctrl+Z inside the field is left to the field', async () => {
      await open();
      item('a').focus();
      await settle();
      const ta = field('Text') as unknown as HTMLTextAreaElement;
      for (const t of ['A', 'Al', 'Alp']) { ta.value = t; ta.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); }
      expect(item('a').textContent).toContain('Alp');
      const inField = ctrl('z', {}, ta);
      expect(inField.defaultPrevented).toBe(false);
      expect(item('a').textContent).toContain('Alp');
      undoBtn().click();
      await settle();
      expect(item('a').textContent).toContain('Alpha');
      expect(live()).toBe('Undid: Edit text.');
    });

    it('undoes a delete by restoring the items and their connectors with the same ids and positions', async () => {
      detail.items = [mk('a', { text: 'Alpha', x: 7, y: 9, width: 321, height: 99, z: 4, color: null }), mk('b', { text: 'Beta', x: 400 })];
      detail.links = [{ id: 'l', board_id: 'b1', from_item_id: 'a', to_item_id: 'b', label: 'rivals', direction: 'both' }];
      await open();
      item('a').focus();
      await settle();
      key(item('a'), 'Delete');
      await settle();
      button('Yes, delete').click();
      await settle();
      expect(item('a')).toBeNull();
      expect(document.querySelectorAll('svg.links line')).toHaveLength(0);
      ctrl('z');
      await settle();
      expect(api.restoreBoardItems).toHaveBeenCalledTimes(1);
      const [boardId, items, links] = api.restoreBoardItems.mock.calls[0];
      expect(boardId).toBe('b1');
      expect(items).toEqual([{ id: 'a', kind: 'note', x: 7, y: 9, width: 321, height: 99, z: 4, pinned: false, text: 'Alpha', color: null, entry_id: null, asset_id: null }]);
      expect(links).toEqual([{ id: 'l', from_item_id: 'a', to_item_id: 'b', label: 'rivals', direction: 'both' }]);
      expect(item('a').style.left).toBe('7px');
      expect(document.querySelectorAll('svg.links line')).toHaveLength(1);
      expect(live()).toBe('Undid: Delete Alpha.');
      ctrl('y');
      await settle();
      expect(api.deleteBoardItem).toHaveBeenCalledTimes(2);
      expect(item('a')).toBeNull();
    });

    it('undoes a group delete in one restore call', async () => {
      await open();
      ctrl('a');
      key(item('a'), 'Delete');
      await settle();
      button('Yes, delete').click();
      await settle();
      ctrl('z');
      await settle();
      expect(api.restoreBoardItems.mock.calls[0][1].map((i) => i.id)).toEqual(['a', 'b']);
      expect(item('a') && item('b')).toBeTruthy();
    });

    it('undoes adding a note by deleting it, and redo restores the same item', async () => {
      await open();
      button('Add note').click();
      await settle();
      expect(live()).toBe('Added note.');
      ctrl('z');
      await settle();
      expect(api.deleteBoardItem).toHaveBeenCalledWith('new');
      expect(item('new')).toBeNull();
      ctrl('z', { shiftKey: true });
      await settle();
      expect(api.restoreBoardItems.mock.calls[0][1][0]).toMatchObject({ id: 'new', kind: 'note' });
      expect(item('new')).toBeTruthy();
    });

    it('undoes connecting and disconnecting', async () => {
      await open();
      item('a').focus();
      await settle();
      const sel = field('Connect to');
      sel.value = 'b';
      sel.dispatchEvent(new Event('change', { bubbles: true }));
      flushSync();
      button('Connect').click();
      await settle();
      expect(document.querySelectorAll('svg.links line')).toHaveLength(1);
      ctrl('z');
      await settle();
      expect(api.deleteBoardLink).toHaveBeenCalledWith('ln');
      expect(document.querySelectorAll('svg.links line')).toHaveLength(0);
      ctrl('y');
      await settle();
      expect(api.restoreBoardItems).toHaveBeenCalledWith('b1', [], [{ id: 'ln', from_item_id: 'a', to_item_id: 'b', label: null, direction: 'none' }]);
      expect(document.querySelectorAll('svg.links line')).toHaveLength(1);
    });

    it('a failed undo shows the error and keeps the step so it can be tried again', async () => {
      await open();
      item('a').focus();
      await settle();
      key(item('a'), 'Delete');
      await settle();
      button('Yes, delete').click();
      await settle();
      api.restoreBoardItems.mockRejectedValueOnce(new Error('The entry is gone'));
      undoBtn().click();
      await settle();
      expect(document.querySelector('[role=alert]')!.textContent).toContain('The entry is gone');
      expect(item('a')).toBeNull();
      expect(undoBtn().disabled).toBe(false);
      undoBtn().click();
      await settle();
      expect(item('a')).toBeTruthy();
    });

    it('a new change after an undo drops what could be redone', async () => {
      await open();
      item('a').focus();
      await settle();
      key(item('a'), 'ArrowRight');
      ctrl('z');
      await settle();
      expect(redoBtn().disabled).toBe(false);
      key(item('a'), 'ArrowDown');
      expect(redoBtn().disabled).toBe(true);
    });

    it('the stack is cleared when a board is opened', async () => {
      await open();
      item('a').focus();
      await settle();
      key(item('a'), 'ArrowRight');
      expect(undoBtn().disabled).toBe(false);
      (document.querySelector('.boards button') as HTMLButtonElement).click();
      await settle();
      expect(undoBtn().disabled).toBe(true);
    });

    it('a form edit is its own undo step', async () => {
      await open();
      item('a').focus();
      await settle();
      const x = field('X');
      x.value = '55';
      x.dispatchEvent(new Event('change', { bubbles: true }));
      flushSync();
      expect(item('a').style.left).toBe('55px');
      ctrl('z');
      await settle();
      expect(item('a').style.left).toBe('0px');
    });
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
    expect(document.body.textContent).toContain('Alpha — Beta');
    [...document.querySelectorAll('.list button')].find((b) => b.textContent!.startsWith('Disconnect'))!.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await settle();
    expect(api.deleteBoardLink).toHaveBeenCalledWith('ln');
    expect(document.body.textContent).toContain('Nothing is connected yet');
  });

  it('Delete asks for confirmation, then removes the item and its connectors', async () => {
    detail.links = [{ id: 'l', board_id: 'b1', from_item_id: 'a', to_item_id: 'b', label: null, direction: 'none' }];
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

describe('pinned items and layering on the page', () => {
  const live = () => document.querySelector('[aria-live=polite]')!.textContent;
  const ctrlA = () => { document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'a', ctrlKey: true, bubbles: true, cancelable: true })); flushSync(); };
  const bracket = (t: Element, code: 'BracketLeft' | 'BracketRight', shiftKey = false) => {
    t.dispatchEvent(new KeyboardEvent('keydown', { key: shiftKey ? (code === 'BracketRight' ? '}' : '{') : code === 'BracketRight' ? ']' : '[', code, ctrlKey: true, shiftKey, bubbles: true, cancelable: true }));
    flushSync();
  };
  const pinA = () => { detail.items = [mk('a', { text: 'Alpha', pinned: true }), mk('b', { text: 'Beta', x: 400 })]; };

  it('Ctrl+Shift+] brings the selection to the front through reorderBoardItems and one undo restores the old order', async () => {
    detail.items = [mk('a', { text: 'Alpha', z: 0 }), mk('b', { text: 'Beta', x: 400, z: 1 })];
    api.reorderBoardItems.mockResolvedValueOnce([{ id: 'b', z: 0 }, { id: 'a', z: 1 }]);
    await open();
    item('a').focus();
    await settle();
    bracket(item('a'), 'BracketRight', true);
    await settle();
    expect(api.reorderBoardItems).toHaveBeenCalledWith('b1', ['a'], 'front');
    expect(item('a').style.zIndex).toBe('2');
    expect(item('b').style.zIndex).toBe('1');
    key(item('a'), 'z', { ctrlKey: true });
    await vi.advanceTimersByTimeAsync(600);
    expect(item('a').style.zIndex).toBe('1');
    expect(api.updateBoardItem).toHaveBeenCalledWith('a', { z: 0 });
    expect(api.updateBoardItem).toHaveBeenCalledWith('b', { z: 1 });
  });

  it('Ctrl+] and Ctrl+[ move the selection one step; Ctrl+Shift+[ sends it to the back', async () => {
    await open();
    item('b').focus();
    await settle();
    bracket(item('b'), 'BracketLeft');
    bracket(item('b'), 'BracketRight');
    bracket(item('b'), 'BracketLeft', true);
    await settle();
    expect(api.reorderBoardItems.mock.calls.map((c) => [c[1], c[2]])).toEqual([[['b'], 'backward'], [['b'], 'forward'], [['b'], 'back']]);
  });

  it('a reorder that changes nothing says so and leaves nothing to undo', async () => {
    await open();
    item('a').focus();
    await settle();
    bracket(item('a'), 'BracketRight', true);
    await settle();
    expect(live()).toContain('already');
    key(item('a'), 'z', { ctrlKey: true });
    await settle();
    expect(live()).toBe('Nothing to undo.');
  });

  it('the Bring to front button uses the same reorder command', async () => {
    await open();
    item('a').focus();
    await settle();
    button('Bring to front').click();
    await settle();
    expect(api.reorderBoardItems).toHaveBeenCalledWith('b1', ['a'], 'front');
    expect(api.updateBoardItem).not.toHaveBeenCalled();
  });

  it('arrow keys on a mixed selection move only the unpinned items and say what was left', async () => {
    pinA();
    await open();
    ctrlA();
    item('b').focus();
    await settle();
    key(item('b'), 'ArrowRight');
    expect(item('a').style.left).toBe('0px');
    expect(item('b').style.left).toBe('410px');
    expect(live()).toContain('1 pinned item was left in place');
    await vi.advanceTimersByTimeAsync(500);
    expect(api.moveBoardItems).toHaveBeenCalledWith('b1', [{ id: 'b', x: 410, y: 0 }]);
  });

  it('arrow keys on a pinned item alone change nothing and say why', async () => {
    pinA();
    await open();
    item('a').focus();
    await settle();
    key(item('a'), 'ArrowRight');
    await vi.advanceTimersByTimeAsync(500);
    expect(item('a').style.left).toBe('0px');
    expect(api.moveBoardItems).not.toHaveBeenCalled();
    expect(live()).toContain('pinned');
  });

  it('Delete on a mixed selection asks only about the unpinned items', async () => {
    pinA();
    await open();
    ctrlA();
    key(item('b'), 'Delete');
    await settle();
    expect(document.querySelector('.inspector [role=alert]')!.textContent).toContain('Delete this note');
    expect(live()).toContain('1 pinned item was left out');
    button('Yes, delete').click();
    await settle();
    expect(api.deleteBoardItem).toHaveBeenCalledWith('b');
    expect(item('a')).toBeTruthy();
  });

  it('Delete on pinned items alone asks nothing and calls nothing', async () => {
    pinA();
    await open();
    item('a').focus();
    await settle();
    key(item('a'), 'Delete');
    await settle();
    expect(document.querySelector('.inspector [role=alert]')).toBeNull();
    expect(live()).toBe("Pinned items can't be deleted. Unpin them first.");
    expect(api.deleteBoardItem).not.toHaveBeenCalled();
    expect(api.deleteBoardItems).not.toHaveBeenCalled();
  });

  it('pins the selected item from the panel: shown at once, saved once, and one undo step', async () => {
    await open();
    item('a').focus();
    await settle();
    field('Pin in place').click();
    flushSync();
    expect(item('a').classList.contains('pinned')).toBe(true);
    expect(item('a').getAttribute('aria-label')).toContain('pinned');
    expect(live()).toBe('Pinned item.');
    await vi.advanceTimersByTimeAsync(600);
    expect(api.updateBoardItem).toHaveBeenCalledTimes(1);
    expect(api.updateBoardItem).toHaveBeenCalledWith('a', { pinned: true });
    key(item('a'), 'z', { ctrlKey: true });
    await vi.advanceTimersByTimeAsync(600);
    expect(item('a').classList.contains('pinned')).toBe(false);
    expect(api.updateBoardItem).toHaveBeenLastCalledWith('a', { pinned: false });
  });

  it('Pin all pins every selected item, and the button then offers Unpin all', async () => {
    await open();
    ctrlA();
    button('Pin all').click();
    flushSync();
    expect(item('a').classList.contains('pinned') && item('b').classList.contains('pinned')).toBe(true);
    expect(button('Unpin all')).toBeTruthy();
    await vi.advanceTimersByTimeAsync(600);
    expect(api.updateBoardItem).toHaveBeenCalledWith('a', { pinned: true });
    expect(api.updateBoardItem).toHaveBeenCalledWith('b', { pinned: true });
  });

  it('a pinned item still takes layer commands from the panel, but its position fields and delete are locked', async () => {
    pinA();
    await open();
    item('a').focus();
    await settle();
    expect(field('X').disabled).toBe(true);
    expect(button('Delete note').disabled).toBe(true);
    button('Send to back').click();
    await settle();
    expect(api.reorderBoardItems).toHaveBeenCalledWith('b1', ['a'], 'back');
  });

  describe('pin changes reach the server before the moves and deletes that depend on them', () => {
    const unpin = () => { field('Pin in place').click(); flushSync(); };
    const order = (a: { mock: { invocationCallOrder: number[] } }, b: { mock: { invocationCallOrder: number[] } }) => a.mock.invocationCallOrder[0] < b.mock.invocationCallOrder[0];

    it('an unpin followed at once by a move is saved before the move', async () => {
      pinA();
      await open();
      item('a').focus();
      await settle();
      unpin();
      key(item('a'), 'ArrowRight');
      expect(item('a').style.left).toBe('10px');
      await vi.advanceTimersByTimeAsync(1000);
      expect(api.updateBoardItem).toHaveBeenCalledWith('a', { pinned: false });
      expect(api.moveBoardItems).toHaveBeenCalledWith('b1', [{ id: 'a', x: 10, y: 0 }]);
      expect(order(api.updateBoardItem, api.moveBoardItems)).toBe(true);
    });

    it('an unpin followed at once by a delete is saved before the delete', async () => {
      pinA();
      await open();
      item('a').focus();
      await settle();
      unpin();
      button('Delete note').click();
      flushSync();
      button('Yes, delete').click();
      await settle();
      expect(api.updateBoardItem).toHaveBeenCalledWith('a', { pinned: false });
      expect(api.deleteBoardItem).toHaveBeenCalledWith('a');
      expect(order(api.updateBoardItem, api.deleteBoardItem)).toBe(true);
    });

    it('a move the server skipped because the item is pinned there is put back and reported', async () => {
      await open();
      item('a').focus();
      await settle();
      detail.items = [mk('a', { text: 'Alpha', pinned: true }), mk('b', { text: 'Beta', x: 400 })]; // pinned on the server, unpinned here
      api.moveBoardItems.mockResolvedValueOnce(['a']);
      key(item('a'), 'ArrowRight');
      await vi.advanceTimersByTimeAsync(500);
      await settle();
      expect(item('a').style.left).toBe('0px');
      expect(item('a').classList.contains('pinned')).toBe(true);
      expect(document.querySelector('[role=alert]')!.textContent).toContain('pinned');
    });

    it('redoing a delete that the server only partly did is finished, not left as a step that can never succeed', async () => {
      await open();
      ctrlA();
      key(item('a'), 'Delete');
      await settle();
      button('Yes, delete').click();
      await settle();
      key(document.body, 'z', { ctrlKey: true });
      await settle();
      api.deleteBoardItems.mockResolvedValueOnce(['a']);
      key(document.body, 'z', { ctrlKey: true, shiftKey: true });
      await settle();
      const redo = [...document.querySelectorAll('button')].find((b) => b.textContent!.trim() === 'Redo')!;
      expect(redo.disabled).toBe(true);
    });
  });
});
