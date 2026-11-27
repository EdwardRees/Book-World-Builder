// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import type { BoardItem, BoardLink } from '$lib/types';
import { reactive } from '$lib/testing/reactive.svelte';
import type { Box } from '$lib/boardResize';
import BoardCanvas from './BoardCanvas.svelte';

const item = (id: string, over: Partial<BoardItem> = {}): BoardItem => ({
  id, board_id: 'b', kind: 'note', x: 0, y: 0, width: 100, height: 50, z: 0, text: id, color: 'yellow', entry_id: null, entry_name: null,
  entry_type: null, entry_slug: null, entry_summary: null, asset_id: null, asset_alt: null, asset_width: null, asset_height: null, ...over
});
const items: BoardItem[] = [
  item('a', { x: 0, y: 0, text: 'Alpha' }),
  item('b', { x: 300, y: 0, text: 'Beta' }),
  item('c', { x: 0, y: 200, kind: 'entry', entry_id: 'e1', entry_name: 'Aria', entry_type: 'character', entry_slug: 'aria', entry_summary: 'A queen', color: null }),
  item('d', { x: 300, y: 200, kind: 'image', asset_id: 'as', asset_alt: 'A map', text: null, z: 2 })
];
const links: BoardLink[] = [{ id: 'l1', board_id: 'b', from_item_id: 'a', to_item_id: 'b', label: 'rivals' }];

vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

function setup(over: Record<string, unknown> = {}) {
  const calls = { select: [] as (string | null)[], move: [] as [string, number, number, boolean][], del: [] as string[] };
  const props = reactive({
    items, links, selectedId: null as string | null, imageUrls: { as: 'data:image/png;base64,AAAA' }, view: { zoom: 1, cx: 0, cy: 0 },
    onselect: (id: string | null) => { calls.select.push(id); props.selectedId = id; },
    onmove: (id: string, x: number, y: number, commit: boolean) => { calls.move.push([id, x, y, commit]); props.items = props.items.map((i) => (i.id === id ? { ...i, x, y } : i)); },
    ondelete: (id: string) => calls.del.push(id),
    ...over
  });
  app = mount(BoardCanvas, { target: document.body, props });
  flushSync();
  return { calls, props };
}
const el = (id: string) => document.querySelector<HTMLElement>(`[data-item="${id}"]`)!;
const key = (target: Element, k: string, init: KeyboardEventInit = {}) => {
  const ev = new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(ev);
  flushSync();
  return ev;
};
const pointer = (target: Element, type: string, x: number, y: number) => {
  target.dispatchEvent(new MouseEvent(type, { bubbles: true, clientX: x, clientY: y, button: 0 }));
  flushSync();
};

describe('BoardCanvas', () => {
  it('renders every item kind with an accessible label and decorative connectors', () => {
    setup();
    expect(el('a').getAttribute('aria-label')).toBe('Note: Alpha, 1 connection');
    expect(el('b').getAttribute('aria-label')).toBe('Note: Beta, 1 connection');
    expect(el('c').getAttribute('aria-label')).toBe('Entry card, character: Aria');
    expect(el('c').querySelector('a')!.getAttribute('href')).toBe('/wiki/aria');
    expect(el('c').textContent).toContain('A queen');
    expect(el('d').querySelector('img')!.getAttribute('alt')).toBe('A map');
    expect(el('d').getAttribute('aria-label')).toBe('Image: A map');
    expect(document.querySelector('svg.links')!.getAttribute('aria-hidden')).toBe('true');
    expect(document.querySelectorAll('svg.links line')).toHaveLength(1);
    expect(document.querySelector('.link-label')!.textContent).toBe('rivals');
    expect(document.querySelector('[role=application]')!.getAttribute('aria-label')).toContain('Tab moves between items');
    expect(el('d').style.zIndex).toBe('3');
  });

  it('has a single tab stop, on the first item in reading order until something is selected', () => {
    const { props } = setup();
    expect(items.filter((i) => el(i.id).tabIndex === 0).map((i) => i.id)).toEqual(['a']);
    props.selectedId = 'c';
    flushSync();
    expect(items.filter((i) => el(i.id).tabIndex === 0).map((i) => i.id)).toEqual(['c']);
  });

  it('Tab walks the items in reading order and then leaves the board; focus selects', () => {
    const { calls } = setup();
    el('a').focus();
    expect(calls.select).toEqual(['a']);
    const walked: string[] = [];
    for (let i = 0; i < 3; i++) {
      const ev = key(document.activeElement!, 'Tab');
      expect(ev.defaultPrevented).toBe(true);
      walked.push((document.activeElement as HTMLElement).dataset.item!);
    }
    expect(walked).toEqual(['b', 'c', 'd']);
    expect(key(document.activeElement!, 'Tab').defaultPrevented).toBe(false); // past the last item: Tab leaves
    key(document.activeElement!, 'Tab', { shiftKey: true });
    expect((document.activeElement as HTMLElement).dataset.item).toBe('c');
    expect(calls.select.at(-1)).toBe('c');
  });

  it('arrow keys move the focused item by 10, Shift by 50, and do not pan the board', () => {
    const { calls, props } = setup();
    el('a').focus();
    const viewAfterFocus = { ...props.view }; // focusing may pan an off-screen item into view (the jsdom canvas is 0x0)
    key(el('a'), 'ArrowRight');
    key(el('a'), 'ArrowDown', { shiftKey: true });
    key(el('a'), 'ArrowLeft');
    key(el('a'), 'ArrowUp', { shiftKey: true });
    expect(calls.move).toEqual([['a', 10, 0, false], ['a', 10, 50, false], ['a', 0, 50, false], ['a', 0, 0, false]]);
    expect(props.view).toEqual(viewAfterFocus);
    // The element keeps focus while its position changes.
    expect(document.activeElement).toBe(el('a'));
    expect(el('a').style.left).toBe('0px');
    key(el('b'), 'ArrowRight');
    expect(el('b').style.left).toBe('310px');
  });

  it('Delete and Backspace ask to delete, Escape deselects and returns focus to the board, Enter opens an entry card', () => {
    const { calls } = setup();
    el('b').focus();
    expect(key(el('b'), 'Delete').defaultPrevented).toBe(true);
    key(el('b'), 'Backspace');
    expect(calls.del).toEqual(['b', 'b']);
    key(el('b'), 'Escape');
    expect(calls.select.at(-1)).toBeNull();
    expect(document.activeElement).toBe(document.querySelector('[role=application]'));
    const click = vi.fn((e: Event) => e.preventDefault());
    el('c').querySelector('a')!.addEventListener('click', click);
    key(el('c'), 'Enter');
    expect(click).toHaveBeenCalledTimes(1);
    key(el('a'), 'Enter'); // a note: nothing to open
    expect(click).toHaveBeenCalledTimes(1);
  });

  it('keys typed inside a link are left alone', () => {
    const { calls } = setup();
    const a = el('c').querySelector('a')!;
    const ev = key(a, 'Delete');
    expect(ev.defaultPrevented).toBe(false);
    expect(calls.del).toEqual([]);
    key(a, 'ArrowRight');
    expect(calls.move).toEqual([]);
  });

  it('the board itself zooms with + and - and pans with arrows', () => {
    const { props } = setup();
    const board = document.querySelector<HTMLElement>('[role=application]')!;
    key(board, '+');
    expect(props.view.zoom).toBeCloseTo(1.25);
    key(board, '-');
    key(board, '-');
    expect(props.view.zoom).toBeCloseTo(0.8);
    key(board, '0');
    expect(props.view.zoom).toBe(1);
    key(board, 'ArrowRight');
    expect(props.view.cx).toBe(0); // width is 0 in jsdom, so a fractional pan is 0
    key(board, 'ArrowDown', { shiftKey: true });
    expect(Number.isFinite(props.view.cy)).toBe(true);
  });

  it('focusing an item that is off screen brings it into view', () => {
    const { props } = setup({ items: [item('far', { x: 5000, y: 3000 })], links: [] });
    // jsdom reports a 0x0 canvas, so every item counts as off screen
    el('far').focus();
    expect(props.view.cx).toBe(5050);
    expect(props.view.cy).toBe(3025);
  });

  it('dragging moves an item with the pointer (scaled by zoom) and commits on release; a click only selects', () => {
    const { calls } = setup({ view: { zoom: 2, cx: 0, cy: 0 } });
    pointer(el('a'), 'pointerdown', 100, 100);
    pointer(el('a'), 'pointermove', 102, 100); // under the threshold
    expect(calls.move).toEqual([]);
    pointer(el('a'), 'pointermove', 140, 120);
    pointer(el('a'), 'pointerup', 140, 120);
    expect(calls.select).toContain('a');
    expect(calls.move).toEqual([['a', 20, 10, false], ['a', 20, 10, true]]);
    calls.move.length = 0;
    pointer(el('b'), 'pointerdown', 10, 10);
    pointer(el('b'), 'pointerup', 10, 10);
    expect(calls.move).toEqual([]);
  });

  it('dragging the background pans, and clicking it deselects', () => {
    const { calls, props } = setup({ selectedId: 'a' });
    const board = document.querySelector<HTMLElement>('[role=application]')!;
    pointer(board, 'pointerdown', 50, 50);
    pointer(board, 'pointermove', 90, 80);
    pointer(board, 'pointerup', 90, 80);
    expect(props.view.cx).toBe(-40);
    expect(props.view.cy).toBe(-30);
    expect(calls.select).toEqual([]);
    pointer(board, 'pointerdown', 50, 50);
    pointer(board, 'pointerup', 50, 50);
    expect(calls.select).toEqual([null]);
  });

  it('does not start a drag from a link inside a card', () => {
    const { calls } = setup();
    const a = el('c').querySelector('a')!;
    pointer(a, 'pointerdown', 5, 5);
    pointer(a, 'pointermove', 80, 80);
    pointer(a, 'pointerup', 80, 80);
    expect(calls.move).toEqual([]);
  });

  describe('resizing', () => {
    const setupResize = (over: Record<string, unknown> = {}) => {
      const sizes: [string, Box, boolean, string][] = [];
      const r = setup({
        selectedId: 'a',
        onresize: (id: string, box: Box, commit: boolean, via: string) => {
          sizes.push([id, box, commit, via]);
          r.props.items = r.props.items.map((i) => (i.id === id ? { ...i, ...box } : i));
        },
        ...over
      });
      return { ...r, sizes };
    };
    const handle = (h: string) => document.querySelector<HTMLElement>(`[data-handle="${h}"]`)!;

    it('shows eight hidden-from-assistive-tech handles on the selected item only', () => {
      setupResize();
      expect(document.querySelectorAll('[data-handle]')).toHaveLength(8);
      expect(document.querySelector('.handles')!.getAttribute('aria-hidden')).toBe('true');
      expect(document.querySelector<HTMLElement>('.handles')!.style.width).toBe('100px');
    });

    it('has no handles when nothing is selected', () => {
      setup();
      expect(document.querySelectorAll('[data-handle]')).toHaveLength(0);
    });

    it('dragging the corner resizes in board units, scaled by zoom, and commits on release', () => {
      const { sizes } = setupResize({ view: { zoom: 2, cx: 0, cy: 0 } });
      pointer(handle('se'), 'pointerdown', 0, 0);
      pointer(handle('se'), 'pointermove', 40, 20);
      pointer(handle('se'), 'pointerup', 40, 20);
      expect(sizes).toEqual([
        ['a', { x: 0, y: 0, width: 120, height: 60 }, false, 'pointer'],
        ['a', { x: 0, y: 0, width: 120, height: 60 }, true, 'pointer']
      ]);
      expect(el('a').style.width).toBe('120px');
    });

    it('does not start moving the item or panning the board', () => {
      const { calls, props } = setupResize();
      const view = { ...props.view };
      pointer(handle('e'), 'pointerdown', 0, 0);
      pointer(handle('e'), 'pointermove', 30, 30);
      pointer(handle('e'), 'pointerup', 30, 30);
      expect(calls.move).toEqual([]);
      expect(props.view).toEqual(view);
    });

    it('never shrinks below the minimum size', () => {
      const { sizes } = setupResize();
      pointer(handle('se'), 'pointerdown', 0, 0);
      pointer(handle('se'), 'pointermove', -500, -500);
      expect(sizes[0][1]).toMatchObject({ width: 40, height: 40 });
    });

    it('Shift keeps the proportions, and an image keeps them by default', () => {
      const a = setupResize();
      pointer(handle('se'), 'pointerdown', 0, 0);
      handle('se').dispatchEvent(new MouseEvent('pointermove', { bubbles: true, clientX: 100, clientY: 0, shiftKey: true }));
      expect(a.sizes[0][1]).toEqual({ x: 0, y: 0, width: 200, height: 100 });
      unmount(app!); app = undefined; document.body.innerHTML = '';
      const b = setupResize({ selectedId: 'd' });
      pointer(handle('e'), 'pointerdown', 0, 0);
      pointer(handle('e'), 'pointermove', 50, 0);
      expect(b.sizes[0][1].width / b.sizes[0][1].height).toBeCloseTo(2);
      unmount(app!); app = undefined; document.body.innerHTML = '';
      const c = setupResize({ selectedId: 'd', lockImages: false });
      pointer(handle('e'), 'pointerdown', 0, 0);
      pointer(handle('e'), 'pointermove', 50, 0);
      expect(c.sizes[0][1].height).toBe(50);
    });

    it('Alt+arrow resizes the focused item (Shift for larger steps) and Alt alone does not move it', () => {
      const { sizes, calls } = setupResize();
      el('a').focus();
      const ev = key(el('a'), 'ArrowRight', { altKey: true });
      expect(ev.defaultPrevented).toBe(true);
      key(el('a'), 'ArrowDown', { altKey: true, shiftKey: true });
      key(el('a'), 'ArrowLeft', { altKey: true });
      key(el('a'), 'ArrowUp', { altKey: true });
      expect(sizes.map((s) => [s[1].width, s[1].height, s[2], s[3]])).toEqual([[110, 50, false, 'key'], [110, 100, false, 'key'], [100, 100, false, 'key'], [100, 90, false, 'key']]);
      expect(calls.move).toEqual([]);
    });

    it('Alt+arrow at the minimum size reports nothing', () => {
      const { sizes } = setupResize({ items: [item('s', { width: 40, height: 40 })], selectedId: 's' });
      el('s').focus();
      key(el('s'), 'ArrowLeft', { altKey: true });
      expect(sizes).toEqual([]);
    });
  });

  it('shows a placeholder until an image URL is available', () => {
    setup({ imageUrls: {} });
    expect(el('d').textContent).toContain('Image loading');
  });
});
