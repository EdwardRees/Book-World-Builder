// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import type { BoardItem, BoardLink } from '$lib/types';
import { reactive } from '$lib/testing/reactive.svelte';
import type { Box } from '$lib/boardResize';
import BoardCanvas from './BoardCanvas.svelte';

const item = (id: string, over: Partial<BoardItem> = {}): BoardItem => ({
  id, board_id: 'b', kind: 'note', x: 0, y: 0, width: 100, height: 50, z: 0, pinned: false, text: id, color: 'yellow', entry_id: null, entry_name: null,
  entry_type: null, entry_slug: null, entry_summary: null, asset_id: null, asset_alt: null, asset_width: null, asset_height: null, ...over
});
const items: BoardItem[] = [
  item('a', { x: 0, y: 0, text: 'Alpha' }),
  item('b', { x: 300, y: 0, text: 'Beta' }),
  item('c', { x: 0, y: 200, kind: 'entry', entry_id: 'e1', entry_name: 'Aria', entry_type: 'character', entry_slug: 'aria', entry_summary: 'A queen', color: null }),
  item('d', { x: 300, y: 200, kind: 'image', asset_id: 'as', asset_alt: 'A map', text: null, z: 2 })
];
const links: BoardLink[] = [{ id: 'l1', board_id: 'b', from_item_id: 'a', to_item_id: 'b', label: 'rivals', direction: 'none' }];

vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

function setup(over: Record<string, unknown> = {}) {
  // `select` logs every selection the canvas asks for; `move` and `del` log one entry per item (the batches are in `moveBatches`).
  const calls = { select: [] as string[][], move: [] as [string, number, number, boolean][], moveBatches: [] as { id: string; x: number; y: number }[][], del: [] as string[], delBatches: [] as string[][] };
  const props = reactive({
    items, links, selectedIds: [] as string[], imageUrls: { as: 'data:image/png;base64,AAAA' }, view: { zoom: 1, cx: 0, cy: 0 },
    onselectset: (ids: string[]) => { calls.select.push(ids); props.selectedIds = ids; },
    onmove: (list: { id: string; x: number; y: number }[], commit: boolean) => {
      calls.moveBatches.push(list);
      for (const m of list) calls.move.push([m.id, m.x, m.y, commit]);
      props.items = props.items.map((i) => { const m = list.find((x) => x.id === i.id); return m ? { ...i, x: m.x, y: m.y } : i; });
    },
    ondelete: (ids: string[]) => { calls.delBatches.push(ids); calls.del.push(...ids); },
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

  it('draws an arrowhead at the end the direction names, none for a plain line, decoratively', () => {
    setup({ links: [{ ...links[0], direction: 'forward' }] });
    expect(document.querySelectorAll('svg.links polygon')).toHaveLength(1);
    expect(document.querySelector('svg.links')!.getAttribute('aria-hidden')).toBe('true');
    // The head's tip is on the edge of the target item (b starts at x = 300, the line leaves a at x = 100).
    expect(document.querySelector('svg.links polygon')!.getAttribute('points')!.startsWith('300,25')).toBe(true);
    unmount(app!); app = undefined; document.body.innerHTML = '';
    setup({ links: [{ ...links[0], direction: 'both' }] });
    expect(document.querySelectorAll('svg.links polygon')).toHaveLength(2);
    unmount(app!); app = undefined; document.body.innerHTML = '';
    setup();
    expect(document.querySelectorAll('svg.links polygon')).toHaveLength(0);
  });

  it('has a single tab stop, on the first item in reading order until something is selected', () => {
    const { props } = setup();
    expect(items.filter((i) => el(i.id).tabIndex === 0).map((i) => i.id)).toEqual(['a']);
    props.selectedIds = ['c'];
    flushSync();
    expect(items.filter((i) => el(i.id).tabIndex === 0).map((i) => i.id)).toEqual(['c']);
  });

  it('Tab walks the items in reading order and then leaves the board; focus selects', () => {
    const { calls } = setup();
    el('a').focus();
    expect(calls.select).toEqual([['a']]);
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
    expect(calls.select.at(-1)).toEqual(['c']);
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
    expect(calls.select.at(-1)).toEqual([]);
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
    expect(calls.select).toContainEqual(['a']);
    expect(calls.move).toEqual([['a', 20, 10, false], ['a', 20, 10, true]]);
    calls.move.length = 0;
    pointer(el('b'), 'pointerdown', 10, 10);
    pointer(el('b'), 'pointerup', 10, 10);
    expect(calls.move).toEqual([]);
  });

  it('dragging the background pans, and clicking it deselects', () => {
    const { calls, props } = setup({ selectedIds: ['a'] });
    const board = document.querySelector<HTMLElement>('[role=application]')!;
    pointer(board, 'pointerdown', 50, 50);
    pointer(board, 'pointermove', 90, 80);
    pointer(board, 'pointerup', 90, 80);
    expect(props.view.cx).toBe(-40);
    expect(props.view.cy).toBe(-30);
    expect(calls.select).toEqual([]);
    pointer(board, 'pointerdown', 50, 50);
    pointer(board, 'pointerup', 50, 50);
    expect(calls.select).toEqual([[]]);
  });

  it('does not start a drag from a link inside a card', () => {
    const { calls } = setup();
    const a = el('c').querySelector('a')!;
    pointer(a, 'pointerdown', 5, 5);
    pointer(a, 'pointermove', 80, 80);
    pointer(a, 'pointerup', 80, 80);
    expect(calls.move).toEqual([]);
  });

  describe('multi-select', () => {
    const board = () => document.querySelector<HTMLElement>('[role=application]')!;
    const press = (target: Element, type: string, x: number, y: number, init: MouseEventInit = {}) => {
      target.dispatchEvent(new MouseEvent(type, { bubbles: true, clientX: x, clientY: y, button: 0, ...init }));
      flushSync();
    };

    it('Shift-click and Ctrl-click add to the selection, and on a selected item remove it', () => {
      const { calls } = setup({ selectedIds: ['a'] });
      press(el('b'), 'pointerdown', 0, 0, { shiftKey: true });
      press(el('b'), 'pointerup', 0, 0, { shiftKey: true });
      expect(calls.select.at(-1)).toEqual(['a', 'b']);
      press(el('c'), 'pointerdown', 0, 0, { ctrlKey: true });
      press(el('c'), 'pointerup', 0, 0, { ctrlKey: true });
      expect(calls.select.at(-1)).toEqual(['a', 'b', 'c']);
      press(el('a'), 'pointerdown', 0, 0, { metaKey: true });
      press(el('a'), 'pointerup', 0, 0, { metaKey: true });
      expect(calls.select.at(-1)).toEqual(['b', 'c']);
      expect(el('a').classList.contains('selected')).toBe(false);
      expect(el('b').classList.contains('selected')).toBe(true);
      expect(calls.move).toEqual([]);
    });

    it('removing an item from the group with Cmd/Shift-click survives the focus the press causes', () => {
      const { calls, props } = setup({ selectedIds: ['a', 'b'] });
      press(el('a'), 'pointerdown', 0, 0, { metaKey: true });
      el('a').focus(); // a real browser focuses the pressed element between pointerdown and pointerup
      press(el('a'), 'pointerup', 0, 0, { metaKey: true });
      expect(props.selectedIds).toEqual(['b']);
      expect(calls.select).toEqual([['b']]);
      // Once the press is over, focusing an unselected item selects it again (keyboard use).
      el('c').focus();
      expect(props.selectedIds).toEqual(['c']);
    });

    it('a plain press on an unselected item keeps what the press selected when the browser then focuses it', () => {
      const { props } = setup({ selectedIds: ['a', 'b'] });
      press(el('c'), 'pointerdown', 0, 0);
      el('c').focus();
      press(el('c'), 'pointerup', 0, 0);
      expect(props.selectedIds).toEqual(['c']);
    });

    it('a Shift+drag rectangle replaces the selection, and Ctrl/Cmd as well keeps it', () => {
      const { calls, props } = setup({ selectedIds: ['d'] });
      press(board(), 'pointerdown', -10, -10, { shiftKey: true });
      press(board(), 'pointermove', 150, 100, { shiftKey: true });
      expect(props.selectedIds).toEqual(['a']);
      press(board(), 'pointerup', 150, 100, { shiftKey: true });
      calls.select.length = 0;
      press(board(), 'pointerdown', -10, -10, { shiftKey: true, metaKey: true });
      press(board(), 'pointermove', 500, 100, { shiftKey: true, metaKey: true });
      expect(props.selectedIds).toEqual(['a', 'b']);
      press(board(), 'pointerup', 500, 100, { shiftKey: true, metaKey: true });
    });

    it('in "drag selects" mode a Shift+drag adds to the selection', () => {
      const { props } = setup({ selectedIds: ['d'], dragSelects: true });
      press(board(), 'pointerdown', -10, -10, { shiftKey: true });
      press(board(), 'pointermove', 150, 100, { shiftKey: true });
      expect(props.selectedIds).toEqual(['d', 'a']);
    });

    it('a plain click on a member of the group narrows the selection to that item', () => {
      const { calls } = setup({ selectedIds: ['a', 'b'] });
      press(el('a'), 'pointerdown', 100, 100);
      press(el('a'), 'pointerup', 100, 100);
      expect(calls.select).toEqual([['a']]);
      expect(calls.move).toEqual([]);
    });

    it('dragging one of several selected items moves them all by the same amount', () => {
      const { calls } = setup({ selectedIds: ['a', 'b'], view: { zoom: 2, cx: 0, cy: 0 } });
      press(el('a'), 'pointerdown', 100, 100);
      press(el('a'), 'pointermove', 140, 120);
      press(el('a'), 'pointerup', 140, 120);
      expect(calls.select).toEqual([]); // pressing a selected item keeps the group
      expect(calls.moveBatches.at(-1)).toEqual([{ id: 'a', x: 20, y: 10 }, { id: 'b', x: 320, y: 10 }]);
      expect(calls.move.at(-1)).toEqual(['b', 320, 10, true]);
      expect(el('b').style.left).toBe('320px');
    });

    it('a drag on an unselected item selects and moves only that item', () => {
      const { calls } = setup({ selectedIds: ['a', 'b'] });
      press(el('c'), 'pointerdown', 0, 0);
      press(el('c'), 'pointermove', 10, 0);
      expect(calls.select.at(-1)).toEqual(['c']);
      expect(calls.moveBatches.at(-1)).toEqual([{ id: 'c', x: 10, y: 200 }]);
    });

    it('Shift+drag on empty canvas draws a rectangle that selects what it touches, and Ctrl keeps the earlier selection', () => {
      const { calls } = setup();
      press(board(), 'pointerdown', -10, -10, { shiftKey: true });
      press(board(), 'pointermove', 150, 100, { shiftKey: true });
      expect(calls.select.at(-1)).toEqual(['a']);
      expect(document.querySelector('.marquee')).toBeTruthy();
      press(board(), 'pointermove', 500, 100, { shiftKey: true });
      expect(calls.select.at(-1)).toEqual(['a', 'b']);
      press(board(), 'pointerup', 500, 100, { shiftKey: true });
      expect(document.querySelector('.marquee')).toBeNull();
      expect(document.querySelector('.world')!.getAttribute('style')).toContain('translate(');

      unmount(app!); app = undefined; document.body.innerHTML = '';
      const more = setup({ selectedIds: ['d'] });
      press(board(), 'pointerdown', -10, -10, { shiftKey: true, ctrlKey: true });
      press(board(), 'pointermove', 150, 100, { shiftKey: true, ctrlKey: true });
      expect(more.calls.select.at(-1)).toEqual(['d', 'a']);
    });

    it('shrinking the rectangle drops items again, and the view does not pan', () => {
      const { calls, props } = setup();
      const view = { ...props.view };
      press(board(), 'pointerdown', -10, -10, { shiftKey: true });
      press(board(), 'pointermove', 500, 300, { shiftKey: true });
      expect(calls.select.at(-1)).toEqual(['a', 'b', 'c', 'd']);
      press(board(), 'pointermove', 150, 100, { shiftKey: true });
      expect(calls.select.at(-1)).toEqual(['a']);
      press(board(), 'pointerup', 150, 100, { shiftKey: true });
      expect(props.view).toEqual(view);
    });

    it('with "drag selects" on, a plain drag on empty canvas selects instead of panning', () => {
      const { calls, props } = setup({ dragSelects: true });
      const view = { ...props.view };
      press(board(), 'pointerdown', -10, -10);
      press(board(), 'pointermove', 150, 100);
      press(board(), 'pointerup', 150, 100);
      expect(calls.select.at(-1)).toEqual(['a']);
      expect(props.view).toEqual(view);
    });

    it('a Shift-click on empty canvas keeps the selection, a plain click clears it', () => {
      const { calls } = setup({ selectedIds: ['a'] });
      press(board(), 'pointerdown', 700, 700, { shiftKey: true });
      press(board(), 'pointerup', 700, 700, { shiftKey: true });
      expect(calls.select).toEqual([]);
      press(board(), 'pointerdown', 700, 700);
      press(board(), 'pointerup', 700, 700);
      expect(calls.select).toEqual([[]]);
    });

    it('Ctrl/Cmd+A selects every item from an item or from the canvas', () => {
      const { calls } = setup();
      el('a').focus();
      const ev = key(el('a'), 'a', { ctrlKey: true });
      expect(ev.defaultPrevented).toBe(true);
      expect(calls.select.at(-1)).toEqual(['a', 'b', 'c', 'd']);
      calls.select.length = 0;
      key(board(), 'A', { metaKey: true });
      expect(calls.select.at(-1)).toEqual(['a', 'b', 'c', 'd']);
    });

    it('Escape on the canvas clears the selection and keeps focus there', () => {
      const { calls } = setup({ selectedIds: ['a', 'b'] });
      board().focus();
      key(board(), 'Escape');
      expect(calls.select.at(-1)).toEqual([]);
    });

    it('arrow keys move every selected item when the focused one is in the selection', () => {
      const { calls } = setup({ selectedIds: ['a', 'b'] });
      el('a').focus();
      key(el('a'), 'ArrowRight', { shiftKey: true });
      expect(calls.moveBatches.at(-1)).toEqual([{ id: 'a', x: 50, y: 0 }, { id: 'b', x: 350, y: 0 }]);
      expect(calls.select).toEqual([]); // focusing a member does not collapse the group
      key(el('a'), 'ArrowDown');
      expect(calls.moveBatches.at(-1)).toEqual([{ id: 'a', x: 50, y: 10 }, { id: 'b', x: 350, y: 10 }]);
    });

    it('an arrow key on an item outside the selection moves only that item', () => {
      const { calls } = setup({ selectedIds: ['a', 'b'] });
      el('c').focus();
      key(el('c'), 'ArrowRight');
      expect(calls.moveBatches.at(-1)).toEqual([{ id: 'c', x: 10, y: 200 }]);
    });

    it('Delete asks for the whole selection when the focused item is part of it', () => {
      const { calls } = setup({ selectedIds: ['a', 'b'] });
      el('a').focus();
      key(el('a'), 'Delete');
      expect(calls.delBatches).toEqual([['a', 'b']]);
      key(el('c'), 'Delete');
      expect(calls.delBatches.at(-1)).toEqual(['c']);
    });

    it('Shift+Space starts extending: Tab moves the focus without changing the selection, Space adds or removes', () => {
      const { calls, props } = setup();
      el('a').focus();
      expect(calls.select).toEqual([['a']]);
      const ev = key(el('a'), ' ', { shiftKey: true });
      expect(ev.defaultPrevented).toBe(true);
      expect(props.selectedIds).toEqual(['a']); // the focused item stays selected
      key(el('a'), 'Tab');
      expect(document.activeElement).toBe(el('b'));
      expect(props.selectedIds).toEqual(['a']); // focus alone did not replace it
      key(el('b'), ' ');
      expect(props.selectedIds).toEqual(['a', 'b']);
      key(el('b'), 'Tab');
      key(el('c'), ' ');
      expect(props.selectedIds).toEqual(['a', 'b', 'c']);
      key(el('c'), ' '); // again removes it
      expect(props.selectedIds).toEqual(['a', 'b']);
      expect(el('b').getAttribute('aria-label')).toContain('selected');
    });

    it('Escape ends extending: the next focus selects again', () => {
      const { props } = setup();
      el('a').focus();
      key(el('a'), ' ', { shiftKey: true });
      key(el('a'), 'Escape');
      expect(props.selectedIds).toEqual([]);
      el('b').focus();
      expect(props.selectedIds).toEqual(['b']);
    });

    it('a plain Space does nothing outside extend mode', () => {
      const { calls } = setup();
      el('a').focus();
      calls.select.length = 0;
      expect(key(el('a'), ' ').defaultPrevented).toBe(false);
      expect(calls.select).toEqual([]);
    });

    it('shows no resize handles for a group', () => {
      setup({ selectedIds: ['a', 'b'], onresize: () => {} });
      expect(document.querySelectorAll('[data-handle]')).toHaveLength(0);
    });

    it('has one tab stop, on the first selected item', () => {
      setup({ selectedIds: ['c', 'b'] });
      expect(items.filter((i) => el(i.id).tabIndex === 0).map((i) => i.id)).toEqual(['c']);
    });
  });

  describe('snapping', () => {
    const guidesOn = { grid: false, gridSize: 20, guides: true };
    const gridOn = { grid: true, gridSize: 50, guides: false };
    const hit = (target: Element, type: string, x: number, y: number, init: MouseEventInit = {}) => {
      target.dispatchEvent(new MouseEvent(type, { bubbles: true, clientX: x, clientY: y, button: 0, ...init }));
      flushSync();
    };

    it('a dragged item snaps to another item\'s edges and shows guides while dragging', () => {
      const { calls } = setup({ snap: guidesOn });
      hit(el('a'), 'pointerdown', 0, 0);
      hit(el('a'), 'pointermove', 297, 195); // left edge 3 from b's, top 5 from c's
      expect(calls.moveBatches.at(-1)).toEqual([{ id: 'a', x: 300, y: 200 }]);
      expect(document.querySelectorAll('svg.guides line').length).toBeGreaterThan(0);
      expect(document.querySelector('svg.guides')!.getAttribute('aria-hidden')).toBe('true');
      hit(el('a'), 'pointerup', 297, 195);
      expect(calls.moveBatches.at(-1)).toEqual([{ id: 'a', x: 300, y: 200 }]);
      expect(document.querySelector('svg.guides')).toBeNull();
    });

    it('holding Alt drags freely', () => {
      const { calls } = setup({ snap: guidesOn });
      hit(el('a'), 'pointerdown', 0, 0);
      hit(el('a'), 'pointermove', 297, 195, { altKey: true });
      expect(calls.moveBatches.at(-1)).toEqual([{ id: 'a', x: 297, y: 195 }]);
      expect(document.querySelector('svg.guides')).toBeNull();
    });

    it('the threshold shrinks as you zoom in, so snapping stays a few screen pixels', () => {
      const { calls } = setup({ snap: guidesOn, view: { zoom: 4, cx: 0, cy: 0 } });
      hit(el('a'), 'pointerdown', 0, 0);
      hit(el('a'), 'pointermove', 4 * 297, 4 * 195); // 3 and 5 units away = 12 and 20 pixels: too far at 4x
      expect(calls.moveBatches.at(-1)).toEqual([{ id: 'a', x: 297, y: 195 }]);
    });

    it('snaps to the grid, and a group snaps as one box', () => {
      const { calls } = setup({ snap: gridOn, selectedIds: ['a', 'b'] });
      hit(el('a'), 'pointerdown', 0, 0);
      hit(el('a'), 'pointermove', 23, 61);
      expect(calls.moveBatches.at(-1)).toEqual([{ id: 'a', x: 0, y: 50 }, { id: 'b', x: 300, y: 50 }]);
    });

    it('nothing snaps with snapping off, and arrow keys never snap', () => {
      const { calls } = setup();
      hit(el('a'), 'pointerdown', 0, 0);
      hit(el('a'), 'pointermove', 297, 195);
      expect(calls.moveBatches.at(-1)).toEqual([{ id: 'a', x: 297, y: 195 }]);
      hit(el('a'), 'pointerup', 297, 195);
      unmount(app!); app = undefined; document.body.innerHTML = '';
      const on = setup({ snap: gridOn });
      el('a').focus();
      key(el('a'), 'ArrowRight');
      expect(on.calls.moveBatches.at(-1)).toEqual([{ id: 'a', x: 10, y: 0 }]);
    });

    it('a resize handle snaps the dragged edge, and Alt turns it off', () => {
      const sizes: Box[] = [];
      setup({ selectedIds: ['a'], snap: guidesOn, onresize: (_id: string, b: Box) => sizes.push(b) });
      const h = document.querySelector<HTMLElement>('[data-handle="e"]')!;
      hit(h, 'pointerdown', 0, 0);
      hit(h, 'pointermove', 197, 0); // right edge 297 -> b's left edge 300
      expect(sizes.at(-1)).toEqual({ x: 0, y: 0, width: 300, height: 50 });
      hit(h, 'pointermove', 197, 0, { altKey: true });
      expect(sizes.at(-1)!.width).toBe(297);
      hit(h, 'pointerup', 197, 0, { altKey: true });
      expect(document.querySelector('svg.guides')).toBeNull();
    });
  });

  describe('resizing', () => {
    const setupResize = (over: Record<string, unknown> = {}) => {
      const sizes: [string, Box, boolean, string][] = [];
      const r = setup({
        selectedIds: ['a'],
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
      const b = setupResize({ selectedIds: ['d'] });
      pointer(handle('e'), 'pointerdown', 0, 0);
      pointer(handle('e'), 'pointermove', 50, 0);
      expect(b.sizes[0][1].width / b.sizes[0][1].height).toBeCloseTo(2);
      unmount(app!); app = undefined; document.body.innerHTML = '';
      const c = setupResize({ selectedIds: ['d'], lockImages: false });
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
      const { sizes } = setupResize({ items: [item('s', { width: 40, height: 40 })], selectedIds: ['s'] });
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

describe('BoardCanvas pinned items', () => {
  const pinnedItems = [{ ...items[0], pinned: true }, ...items.slice(1)];

  it('names a pinned item as pinned and marks it for styling', () => {
    setup({ items: pinnedItems });
    expect(el('a').getAttribute('aria-label')).toBe('Note: Alpha, 1 connection, pinned');
    expect(el('a').classList.contains('pinned')).toBe(true);
    expect(el('b').classList.contains('pinned')).toBe(false);
  });

  it('shows resize handles for an unpinned item but none for a pinned one', () => {
    setup({ items: pinnedItems, selectedIds: ['b'], onresize: () => {} });
    expect(document.querySelector('.handles')).not.toBeNull();
    unmount(app!); app = undefined; document.body.innerHTML = '';
    setup({ items: pinnedItems, selectedIds: ['a'], onresize: () => {} });
    expect(document.querySelector('.handles')).toBeNull();
  });

  it('a pinned item cannot be dragged', () => {
    const { calls } = setup({ items: pinnedItems });
    pointer(el('a'), 'pointerdown', 10, 10);
    pointer(el('a'), 'pointermove', 60, 40);
    pointer(el('a'), 'pointerup', 60, 40);
    expect(calls.select).toContainEqual(['a']); // still selectable
    expect(calls.move).toEqual([]);
  });

  it('dragging an unpinned item of a mixed selection moves only the unpinned items', () => {
    const { calls } = setup({ items: pinnedItems, selectedIds: ['a', 'b'] });
    pointer(el('b'), 'pointerdown', 310, 10);
    pointer(el('b'), 'pointermove', 350, 30);
    expect(calls.moveBatches.at(-1)).toEqual([{ id: 'b', x: 340, y: 20 }]);
  });

  it('arrow keys do not move a pinned item, and move only the unpinned members of a group', () => {
    const { calls } = setup({ items: pinnedItems });
    el('a').focus();
    key(el('a'), 'ArrowRight');
    expect(calls.move).toEqual([]);
    unmount(app!); app = undefined; document.body.innerHTML = '';
    const mixed = setup({ items: pinnedItems, selectedIds: ['a', 'b'] });
    el('b').focus();
    key(el('b'), 'ArrowRight');
    expect(mixed.calls.moveBatches.at(-1)).toEqual([{ id: 'b', x: 310, y: 0 }]);
  });

  it('Alt+arrow does not resize a pinned item', () => {
    const resized: string[] = [];
    setup({ items: pinnedItems, onresize: (id: string) => resized.push(id) });
    el('a').focus();
    key(el('a'), 'ArrowRight', { altKey: true });
    expect(resized).toEqual([]);
    el('b').focus();
    key(el('b'), 'ArrowRight', { altKey: true });
    expect(resized).toEqual(['b']);
  });
});
