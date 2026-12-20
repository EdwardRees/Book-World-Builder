// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { Graph, NodePosition } from '$lib/types';

let saved: NodePosition[];
const api = vi.hoisted(() => ({
  listWorldChapters: vi.fn(async () => []),
  getGraph: vi.fn(),
  listViewLayout: vi.fn(),
  saveViewLayout: vi.fn(async () => {}),
  resetViewLayout: vi.fn(async () => 1)
}));
const goto = vi.hoisted(() => vi.fn(async () => {}));
vi.mock('$lib/data', () => ({ data: api }));
const assets = vi.hoisted(() => ({ thumbUrl: vi.fn() }));
vi.mock('$lib/assets', () => assets);
vi.mock('$app/navigation', () => ({ goto }));
vi.mock('$lib/stores/manuscript.svelte', async () => {
  const { SvelteMap } = await import('svelte/reactivity'); // reactive, so a test can switch the world
  const m = new SvelteMap([['world', 'w']]);
  return { manuscript: { get book() { return { world_id: m.get('world') }; } }, setWorld: (w: string) => m.set('world', w) };
});
vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
import Page from './+page.svelte';

const graph: Graph = {
  nodes: [
    { id: 'a', name: 'Mira', type: 'character', degree: 1 },
    { id: 'b', name: 'Tobias', type: 'character', degree: 2 },
    { id: 'c', name: 'Harbor', type: 'place', degree: 1 }
  ],
  edges: [
    { id: 'e1', source: 'relationship', from: 'a', to: 'b', kind: 'ally', label: null, directional: false, start_chapter_id: null, end_chapter_id: null },
    { id: 'e2', source: 'relationship', from: 'b', to: 'c', kind: 'visits', label: null, directional: true, start_chapter_id: null, end_chapter_id: null }
  ]
};

let app: ReturnType<typeof mount> | undefined;
beforeEach(() => {
  vi.useFakeTimers();
  saved = [];
  for (const f of Object.values(api)) f.mockClear();
  goto.mockClear();
  api.getGraph.mockImplementation(async () => structuredClone(graph));
  api.listViewLayout.mockImplementation(async () => structuredClone(saved));
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; vi.useRealTimers(); });

const settle = async () => { for (let i = 0; i < 8; i++) { await vi.advanceTimersByTimeAsync(0); await tick(); } flushSync(); };
const node = (id: string) => document.querySelector<SVGGElement>(`[data-node="${id}"]`)!;
const at = (id: string): [number, number] => {
  const m = node(id).getAttribute('transform')!.match(/translate\(([-\d.e]+),([-\d.e]+)\)/)!;
  return [Number(m[1]), Number(m[2])];
};
const key = (t: Element, k: string, init: KeyboardEventInit = {}) => { t.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...init })); flushSync(); };
const pointer = (t: Element, type: string, x: number, y: number) => { t.dispatchEvent(new MouseEvent(type, { clientX: x, clientY: y, button: 0, bubbles: true, cancelable: true })); flushSync(); };
const button = (text: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim().startsWith(text))!;
const live = () => document.querySelector('.moves')!.textContent;

async function open() {
  app = mount(Page, { target: document.body });
  await settle();
}

describe('graph page: moving nodes', () => {
  it('draws the nodes and lets the saved pins decide where pinned ones go', async () => {
    saved = [{ node_key: 'a', x: 123, y: 234 }];
    await open();
    expect(at('a')).toEqual([123, 234]);
    expect(node('a').getAttribute('aria-label')).toContain('pinned in place');
    expect(node('b').getAttribute('aria-label')).not.toContain('pinned');
    expect(api.listViewLayout).toHaveBeenCalledWith('w', 'graph');
  });

  it('arrow keys move the focused node, Shift moves it further, and the move is announced', async () => {
    await open();
    const [x0, y0] = at('a');
    node('a').focus();
    key(node('a'), 'ArrowRight');
    expect(at('a')).toEqual([x0 + 10, y0]);
    key(node('a'), 'ArrowDown', { shiftKey: true });
    key(node('a'), 'ArrowLeft', { shiftKey: true });
    key(node('a'), 'ArrowUp');
    expect(at('a')).toEqual([x0 - 40, y0 + 40]);
    expect(live()).toBe(`Mira moved to ${Math.round(x0 - 40)}, ${Math.round(y0 + 40)}`);
    expect(node('a').getAttribute('aria-label')).toContain('pinned in place');
  });

  it('a moved edge follows the node', async () => {
    await open();
    const before = document.querySelector('.edge path')!.getAttribute('d');
    key(node('a'), 'ArrowRight', { shiftKey: true });
    expect(document.querySelector('.edge path')!.getAttribute('d')).not.toBe(before);
  });

  it('batches the saves into one call after a pause', async () => {
    await open();
    const [x0, y0] = at('a');
    key(node('a'), 'ArrowRight');
    key(node('a'), 'ArrowRight');
    expect(api.saveViewLayout).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(500);
    expect(api.saveViewLayout).toHaveBeenCalledTimes(1);
    expect(api.saveViewLayout).toHaveBeenCalledWith('w', 'graph', [{ node_key: 'a', x: x0 + 20, y: y0 }]);
  });

  it('flushes a pending save when the page is left', async () => {
    await open();
    const [x0, y0] = at('b');
    key(node('b'), 'ArrowLeft', { shiftKey: true });
    unmount(app!); app = undefined;
    await settle();
    expect(api.saveViewLayout).toHaveBeenCalledWith('w', 'graph', [{ node_key: 'b', x: x0 - 50, y: y0 }]);
  });

  it('dragging with the pointer pins the node where it is dropped and saves at once', async () => {
    await open();
    const [x0, y0] = at('a');
    const view0 = document.querySelector('[aria-label^="Connection graph"] svg')!.getAttribute('viewBox');
    expect(view0).toBeTruthy();
    const others0 = { b: at('b'), c: at('c') };
    pointer(node('a'), 'pointerdown', 100, 100);
    pointer(node('a'), 'pointermove', 160, 130);
    expect(at('a')).toEqual([x0, y0]); // moves are applied once per frame, not once per event
    await vi.advanceTimersByTimeAsync(20);
    const [x1, y1] = at('a');
    expect({ b: at('b'), c: at('c') }).toEqual(others0); // only the dragged entry moves while dragging
    expect(document.querySelector('[aria-label^="Connection graph"] svg')!.getAttribute('viewBox')).toBe(view0); // the stage did not pan too
    expect(x1).toBeGreaterThan(x0);
    expect(y1).toBeGreaterThan(y0);
    expect(api.saveViewLayout).not.toHaveBeenCalled(); // not while still dragging
    pointer(node('a'), 'pointerup', 160, 130);
    await settle();
    expect(api.saveViewLayout).toHaveBeenCalledTimes(1);
    expect(api.saveViewLayout).toHaveBeenCalledWith('w', 'graph', [{ node_key: 'a', x: x1, y: y1 }]);
    expect(goto).not.toHaveBeenCalled(); // a drag is not a click
    expect(node('a').getAttribute('aria-label')).toContain('pinned in place');
    expect(live()).toContain('Mira moved to');
  });

  const click = (id: string) => { pointer(node(id), 'pointerdown', 10, 10); pointer(node(id), 'pointerup', 10, 10); };
  const bar = () => document.querySelector('.focusbar');
  const dimmed = () => [...document.querySelectorAll('.dim')];

  it('a click without movement focuses the entry; Enter, double-click and Open entry open it', async () => {
    await open();
    click('a');
    expect(goto).not.toHaveBeenCalled();
    expect(bar()).not.toBeNull();
    key(node('b'), 'Enter');
    expect(goto).toHaveBeenCalledWith('/world?entry=b');
    goto.mockClear();
    node('a').dispatchEvent(new MouseEvent('dblclick', { bubbles: true, cancelable: true }));
    expect(goto).toHaveBeenCalledWith('/world?entry=a');
    goto.mockClear();
    button('Open entry').click();
    expect(goto).toHaveBeenCalledWith('/world?entry=a');
    expect(api.saveViewLayout).not.toHaveBeenCalled();
  });

  it('focus shows the connections in a bar and dims what is not adjacent', async () => {
    await open();
    expect(bar()).toBeNull();
    expect(dimmed()).toHaveLength(0);
    click('a');
    expect(bar()!.getAttribute('role')).toBe('region');
    expect(bar()!.getAttribute('aria-label')).toBe('Focused entry');
    expect(bar()!.textContent).toContain('Focused: Mira');
    expect(bar()!.querySelector('li')!.textContent).toBe('Mira — Tobias: ally');
    expect(bar()!.querySelectorAll('li')).toHaveLength(1);
    expect(node('a').classList.contains('dim')).toBe(false);
    expect(node('b').classList.contains('dim')).toBe(false);
    expect(node('c').classList.contains('dim')).toBe(true);
    expect(live()).toBe('Focused on Mira; 1 connection shown');
  });

  it('dimmed nodes stay tabbable', async () => {
    await open();
    click('a');
    expect(node('c').getAttribute('tabindex')).toBe('0');
  });

  it('edge labels show only for the focused entry, and every edge keeps its title', async () => {
    await open();
    const edges = () => [...document.querySelectorAll('.edge')];
    expect(edges().some((x) => x.classList.contains('hot') || x.classList.contains('showlabel'))).toBe(false); // labels hidden
    click('a');
    const [e1, e2] = edges();
    expect(e1.classList.contains('hot')).toBe(true);
    expect(e1.classList.contains('showlabel')).toBe(true);
    expect(e2.classList.contains('showlabel')).toBe(false);
    expect(e1.classList.contains('dim')).toBe(false);
    expect(e2.classList.contains('hot')).toBe(false);
    expect(e2.classList.contains('dim')).toBe(true);
    expect(edges().every((x) => x.querySelector('title'))).toBe(true);
    expect(document.querySelectorAll('.elabel')).toHaveLength(1); // only a showing label is in the page; the <title> carries every edge for assistive tech
    expect(e1.querySelector('.elabel')!.textContent).toBe('ally');
    expect(e2.querySelector('.elabel')).toBeNull();
  });

  it('clicking the focused entry again, or Clear focus, clears it', async () => {
    await open();
    click('a');
    click('a');
    expect(bar()).toBeNull();
    expect(live()).toBe('Focus cleared');
    click('a');
    button('Clear focus').click();
    flushSync();
    expect(bar()).toBeNull();
    expect(dimmed()).toHaveLength(0);
  });

  it('clicking the background clears focus', async () => {
    await open();
    click('a');
    const vp = document.querySelector('.viewport')!;
    pointer(vp, 'pointerdown', 300, 300);
    pointer(vp, 'pointerup', 300, 300);
    expect(bar()).toBeNull();
    expect(dimmed()).toHaveLength(0);
  });

  it('Space focuses and does not open; Enter opens', async () => {
    await open();
    key(node('a'), ' ');
    expect(bar()).not.toBeNull();
    expect(goto).not.toHaveBeenCalled();
    key(node('a'), 'Enter');
    expect(goto).toHaveBeenCalledWith('/world?entry=a');
  });

  it('hiding the focused entry\'s type clears focus', async () => {
    await open();
    click('c');
    expect(bar()).not.toBeNull();
    const places = [...document.querySelectorAll<HTMLInputElement>('fieldset input')].find((i) => i.parentElement!.textContent!.includes('Places'))!;
    places.click();
    await settle();
    expect(bar()).toBeNull();
    expect(dimmed()).toHaveLength(0);
    expect(live()).toBe('Focus cleared');
    places.click(); // shown again: focus must not come back on its own
    await settle();
    expect(bar()).toBeNull();
    expect(dimmed()).toHaveLength(0);
  });

  it('the focus bar sits after the canvas, so focusing never shifts it', async () => {
    await open();
    click('a');
    const canvas = document.querySelector('[role=application]')!;
    expect(canvas.compareDocumentPosition(bar()!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it('a drag neither focuses nor opens', async () => {
    await open();
    pointer(node('a'), 'pointerdown', 100, 100);
    pointer(node('a'), 'pointermove', 160, 130);
    pointer(node('a'), 'pointerup', 160, 130);
    expect(bar()).toBeNull();
    expect(goto).not.toHaveBeenCalled();
  });

  it('Esc on a node while something is focused clears the focus; with no focus it returns to the canvas', async () => {
    await open();
    click('a');
    node('b').focus();
    key(node('b'), 'Escape');
    expect(bar()).toBeNull();
    expect(live()).toBe('Focus cleared');
    expect(document.activeElement).toBe(node('b'));
    key(node('b'), 'Escape');
    expect(document.activeElement).toBe(document.querySelector('[role=application]'));
  });

  it('names the focused entry as focused for screen readers', async () => {
    await open();
    expect(node('a').getAttribute('aria-label')).not.toContain('focused');
    click('a');
    expect(node('a').getAttribute('aria-label')).toMatch(/1 connection, focused/);
    expect(node('b').getAttribute('aria-label')).not.toContain('focused');
  });

  it('Esc leaves the node for the canvas', async () => {
    await open();
    node('a').focus();
    key(node('a'), 'Escape');
    expect(document.activeElement).toBe(document.querySelector('[role=application]'));
  });

  it('release pins restores the automatic layout and deletes the saved rows', async () => {
    await open();
    const auto = at('a');
    expect(button('Release pins').hasAttribute('disabled')).toBe(true);
    key(node('a'), 'ArrowRight', { shiftKey: true });
    key(node('a'), 'ArrowDown', { shiftKey: true });
    await vi.advanceTimersByTimeAsync(500);
    expect(at('a')).not.toEqual(auto);
    expect(button('Release pins').textContent).toContain('(1)');
    button('Release pins').click();
    await settle();
    expect(api.resetViewLayout).toHaveBeenCalledWith('w', 'graph');
    expect(at('a')).toEqual(auto);
    expect(button('Release pins').hasAttribute('disabled')).toBe(true);
    expect(node('a').getAttribute('aria-label')).not.toContain('pinned');
    expect(live()).toBe('Released 1 pinned entry. Automatic layout restored. Press Undo release or Ctrl+Z to restore them.');
  });

  it('a move still waiting to be saved is dropped by release pins instead of coming back', async () => {
    await open();
    key(node('a'), 'ArrowRight');
    button('Release pins').click();
    await settle();
    await vi.advanceTimersByTimeAsync(1000);
    expect(api.saveViewLayout).not.toHaveBeenCalled();
  });

  describe('undo release', () => {
    const undoBtn = () => document.querySelector<HTMLButtonElement>('button[aria-label="Undo release"]');
    const ctrlZ = (t: Element | Window = document.body, init: KeyboardEventInit = {}) => {
      const ev = new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true, cancelable: true, ...init });
      t.dispatchEvent(ev); flushSync();
      return ev;
    };
    async function pinAndRelease() {
      saved = [{ node_key: 'a', x: 123, y: 234 }, { node_key: 'b', x: 50, y: 60 }];
      await open();
      button('Release pins').click();
      await settle();
    }

    it('offers Undo after a release; clicking it restores, saves, announces and focuses Release pins', async () => {
      await pinAndRelease();
      expect(undoBtn()).not.toBeNull();
      expect(button('Release pins').hasAttribute('disabled')).toBe(true);
      api.saveViewLayout.mockClear();
      undoBtn()!.click();
      await settle();
      expect(at('a')).toEqual([123, 234]);
      expect(at('b')).toEqual([50, 60]);
      expect(button('Release pins').textContent).toContain('(2)');
      expect(api.saveViewLayout).toHaveBeenCalledWith('w', 'graph', expect.arrayContaining([
        { node_key: 'a', x: 123, y: 234 }, { node_key: 'b', x: 50, y: 60 }]));
      expect(live()).toBe('Restored 2 pinned entries');
      expect(undoBtn()).toBeNull();
      expect(document.activeElement).toBe(button('Release pins'));
    });

    it('announces the singular', async () => {
      saved = [{ node_key: 'a', x: 123, y: 234 }];
      await open();
      button('Release pins').click();
      await settle();
      undoBtn()!.click();
      await settle();
      expect(live()).toBe('Restored 1 pinned entry');
    });

    it('Ctrl+Z and Cmd+Z do the same, and only once', async () => {
      await pinAndRelease();
      expect(ctrlZ().defaultPrevented).toBe(true);
      await settle();
      expect(at('a')).toEqual([123, 234]);
      api.saveViewLayout.mockClear();
      expect(ctrlZ().defaultPrevented).toBe(false); // nothing left to undo
      await settle();
      expect(api.saveViewLayout).not.toHaveBeenCalled();
      button('Release pins').click();
      await settle();
      ctrlZ(document.body, { ctrlKey: false, metaKey: true });
      await settle();
      expect(at('b')).toEqual([50, 60]);
    });

    it('survives release, undo, release again', async () => {
      await pinAndRelease();
      undoBtn()!.click(); await settle();
      button('Release pins').click(); await settle();
      expect(undoBtn()).not.toBeNull();
      undoBtn()!.click(); await settle();
      expect(button('Release pins').textContent).toContain('(2)');
    });

    it('moves focus to Undo after a keyboard release, and leaves other focus alone on Ctrl+Z', async () => {
      saved = [{ node_key: 'a', x: 123, y: 234 }];
      await open();
      button('Release pins').focus();
      button('Release pins').click();
      await settle();
      expect(document.activeElement).toBe(undoBtn());
      const box = document.querySelector<HTMLInputElement>('input[type=checkbox]')!;
      box.focus();
      ctrlZ(box); // a checkbox is not a text field
      await settle();
      expect(button('Release pins').textContent).toContain('(1)');
      expect(document.activeElement).toBe(box);
    });

    it('saves more than 500 restored pins in chunks of at most 500, and reports a failed chunk honestly', async () => {
      saved = Array.from({ length: 501 }, (_, i) => ({ node_key: `n${i}`, x: i, y: i }));
      await open();
      button('Release pins').click();
      await settle();
      api.saveViewLayout.mockClear();
      undoBtn()!.click();
      await settle();
      const calls = api.saveViewLayout.mock.calls as unknown as [string, string, unknown[]][];
      expect(calls.map((c) => c[2].length)).toEqual([500, 1]);
      expect(document.querySelector('[role=alert]')).toBeNull();

      button('Release pins').click();
      await settle();
      api.saveViewLayout.mockRejectedValueOnce(new Error('too big'));
      undoBtn()!.click();
      await settle();
      const msg = document.querySelector('[role=alert]')!.textContent!;
      expect(msg).toContain('The restored positions could not be saved: Error: too big');
      expect(msg).not.toContain('retried');
      expect(button('Release pins').textContent).toContain('(501)');
    });

    it('is not triggered from a text field', async () => {
      await pinAndRelease();
      const input = document.createElement('input');
      document.body.append(input);
      ctrlZ(input);
      await settle();
      expect(undoBtn()).not.toBeNull();
      expect(button('Release pins').hasAttribute('disabled')).toBe(true);
    });

    it('is dropped by a later move', async () => {
      await pinAndRelease();
      key(node('c'), 'ArrowRight');
      expect(undoBtn()).toBeNull();
      expect(ctrlZ().defaultPrevented).toBe(false);
    });

    it('is not offered when clearing the saved rows failed', async () => {
      saved = [{ node_key: 'a', x: 123, y: 234 }];
      api.resetViewLayout.mockRejectedValueOnce(new Error('locked'));
      await open();
      button('Release pins').click();
      await settle();
      expect(undoBtn()).toBeNull();
      expect(ctrlZ().defaultPrevented).toBe(false);
    });

    it('is dropped when the world changes', async () => {
      await pinAndRelease();
      const store = (await import('$lib/stores/manuscript.svelte')) as unknown as { setWorld: (w: string) => void };
      store.setWorld('w2');
      await settle();
      expect(undoBtn()).toBeNull();
      expect(ctrlZ().defaultPrevented).toBe(false);
      store.setWorld('w');
    });
  });

  it('reports a failed save and retries it', async () => {
    api.saveViewLayout.mockRejectedValueOnce(new Error('disk full'));
    await open();
    const [x0, y0] = at('a');
    key(node('a'), 'ArrowRight');
    await vi.advanceTimersByTimeAsync(500);
    await settle();
    expect(document.querySelector('[role=alert]')!.textContent).toContain('disk full');
    key(node('a'), 'ArrowRight');
    await vi.advanceTimersByTimeAsync(500);
    expect(api.saveViewLayout).toHaveBeenLastCalledWith('w', 'graph', [{ node_key: 'a', x: x0 + 20, y: y0 }]);
  });
});

describe('graph page: zoom and the list alternative', () => {
  it('zoom buttons and keys change the zoom', async () => {
    await open();
    const zoomText = () => document.querySelector<HTMLButtonElement>('button[aria-label^="Reset zoom"]')!.textContent;
    const z0 = Number.parseInt(zoomText()!);
    button('+').click();
    flushSync();
    expect(Number.parseInt(zoomText()!)).toBeGreaterThan(z0);
    const stage = document.querySelector<HTMLElement>('[role=application]')!;
    key(stage, '0');
    expect(zoomText()).toBe('100%');
    key(stage, '-');
    expect(Number.parseInt(zoomText()!)).toBeLessThan(100);
  });

  it('the list view still shows the connections and nodes can be opened from it', async () => {
    await open();
    button('List').click();
    flushSync();
    expect(document.querySelector('table')!.textContent).toContain('Mira');
    expect(document.querySelector('[data-node]')).toBeNull();
    [...document.querySelectorAll('table button')].find((b) => b.textContent === 'Mira')!.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(goto).toHaveBeenCalledWith('/world?entry=a');
  });
});

describe('graph page: group by type', () => {
  const mixed: Graph = {
    nodes: [
      { id: 'a', name: 'Mira', type: 'character', degree: 1 },
      { id: 'b', name: 'Harbor', type: 'place', degree: 1 }
    ],
    edges: graph.edges
  };
  const box = () => [...document.querySelectorAll('fieldset')].find((f) => f.querySelector('legend')?.textContent === 'Layout')!.querySelector('input')!;

  it('is on by default; unticking re-lays out but keeps a pinned node where it was', async () => {
    api.getGraph.mockImplementation(async () => structuredClone(mixed));
    saved = [{ node_key: 'a', x: 123, y: 234 }];
    await open();
    expect(box().checked).toBe(true);
    const b0 = at('b');
    box().click();
    await settle();
    expect(box().checked).toBe(false);
    expect(at('a')).toEqual([123, 234]);
    expect(at('b')).not.toEqual(b0);
  });

  it('moving one node leaves the rest of a fresh layout nearly where it was', async () => {
    const types = ['character', 'place', 'item'] as const;
    const ids = 'abcdefghij'.split('');
    const ring: Graph = {
      nodes: ids.map((id, i) => ({ id, name: `Node ${id}`, type: types[i % 3], degree: 2 })),
      edges: ids.map((id, i) => ({ ...graph.edges[0], id: `e${i}`, from: id, to: ids[(i + 1) % ids.length] }))
        .concat([{ ...graph.edges[0], id: 'x1', from: 'a', to: 'f' }, { ...graph.edges[0], id: 'x2', from: 'c', to: 'h' }])
    };
    api.getGraph.mockImplementation(async () => structuredClone(ring));
    await open();
    const others = ids.filter((id) => id !== 'a');
    const before = others.map(at);
    key(node('a'), 'ArrowRight');
    await vi.advanceTimersByTimeAsync(3000);
    flushSync();
    const drift = others.map(at).map((p, i) => Math.hypot(p[0] - before[i][0], p[1] - before[i][1]));
    expect(Math.max(...drift)).toBeLessThan(25);
  });

  it('a fresh layout (toggling the grouping) refits the view to the new extent', async () => {
    api.getGraph.mockImplementation(async () => structuredClone(mixed));
    await open();
    const box0 = document.querySelector<SVGSVGElement>('.viewport svg')!;
    const fitted = box0.getAttribute('viewBox');
    document.querySelector<HTMLButtonElement>('[aria-label="Zoom in"]')!.click();
    flushSync();
    expect(box0.getAttribute('viewBox')).not.toBe(fitted); // zoomed away from the fit
    box().click();
    await settle();
    const after = box0.getAttribute('viewBox');
    button('Fit to view').click();
    flushSync();
    expect(after).toBe(box0.getAttribute('viewBox')); // already fitted: Fit changes nothing
  });

  it('removing nodes with a filter keeps the centre where it was, so a later nudge moves nothing else', async () => {
    const types = ['character', 'place', 'item', 'event'] as const;
    const ids = Array.from({ length: 40 }, (_, i) => `n${i}`);
    const big: Graph = {
      nodes: ids.map((id, i) => ({ id, name: `Node ${i}`, type: types[Math.floor(i / 10)], degree: 2 })),
      edges: ids.map((id, i) => ({ ...graph.edges[0], id: `e${i}`, from: id, to: ids[(i + 1) % ids.length] }))
    };
    api.getGraph.mockImplementation(async () => structuredClone(big));
    await open();
    const events = [...document.querySelectorAll<HTMLInputElement>('fieldset input')].find((i) => i.parentElement!.textContent!.includes('Events'))!;
    events.click();
    await settle();
    const rest = ids.slice(11, 29); // still shown and not next to the removed ones
    expect(node(rest[0])).toBeTruthy();
    const before = rest.map(at);
    key(node('n0'), 'ArrowRight');
    await vi.advanceTimersByTimeAsync(3000);
    flushSync();
    const drift = rest.map(at).map((p, i) => Math.hypot(p[0] - before[i][0], p[1] - before[i][1]));
    expect(Math.max(...drift)).toBeLessThan(25);
  });
});

describe('graph page: hover and keyboard focus are separate', () => {
  const edges = () => [...document.querySelectorAll('.edge')];
  const enter = (id: string) => { node(id).dispatchEvent(new Event('pointerenter')); flushSync(); };
  const leave = (id: string) => { node(id).dispatchEvent(new Event('pointerleave')); flushSync(); };
  it('hovering and leaving another entry keeps the keyboard-focused entry\'s edge labels', async () => {
    await open();
    node('a').focus();
    flushSync();
    expect(edges()[0].classList.contains('showlabel')).toBe(true); // a-b
    enter('c');
    leave('c');
    expect(edges()[0].classList.contains('showlabel')).toBe(true);
  });
  it('tabbing to an entry keeps a hovered entry\'s labels, and both show', async () => {
    await open();
    enter('c'); // edge e2 (b-c)
    expect(edges()[1].classList.contains('showlabel')).toBe(true);
    node('a').focus(); // edge e1 (a-b)
    flushSync();
    expect(edges()[0].classList.contains('showlabel')).toBe(true);
    expect(edges()[1].classList.contains('showlabel')).toBe(true);
  });
});

describe('graph page: edge labels and settling', () => {
  it('draws no edge labels until an edge or an entry is hovered', async () => {
    await open();
    expect(document.querySelectorAll('.elabel')).toHaveLength(0);
    const [e1] = [...document.querySelectorAll('.edge')];
    e1.dispatchEvent(new Event('pointerenter')); flushSync();
    expect(e1.querySelector('.elabel')).not.toBeNull();
    e1.dispatchEvent(new Event('pointerleave')); flushSync();
    expect(document.querySelectorAll('.elabel')).toHaveLength(0);
  });

  it('after a drop the neighbours settle for a bounded number of ticks, then everything is still', async () => {
    await open();
    pointer(node('a'), 'pointerdown', 100, 100);
    pointer(node('a'), 'pointermove', 160, 130);
    pointer(node('a'), 'pointerup', 160, 130);
    await settle();
    await vi.advanceTimersByTimeAsync(2000); // far longer than 40 ticks of d3's 16 ms timer
    const rest = [at('a'), at('b'), at('c')];
    await vi.advanceTimersByTimeAsync(2000);
    expect([at('a'), at('b'), at('c')]).toEqual(rest);
  });
});

describe('graph page: portraits', () => {
  const withPortrait = (ids: Record<string, string>): Graph => ({
    ...graph,
    nodes: graph.nodes.map((n) => (ids[n.id] ? { ...n, profile_asset_id: ids[n.id] } : n))
  });
  beforeEach(() => { assets.thumbUrl.mockReset(); });

  it('clips a portrait to the node shape, keeps the outline on top, and leaves other nodes plain', async () => {
    assets.thumbUrl.mockImplementation(async (id: string) => `data:image/png;base64,${id}`);
    api.getGraph.mockImplementation(async () => structuredClone(withPortrait({ a: 'pa', c: 'pc' })));
    await open();
    expect(node('a').querySelectorAll('image')).toHaveLength(1);
    expect(node('b').querySelector('image')).toBeNull();
    expect(node('b').querySelectorAll('path.shape')).toHaveLength(1);
    const img = node('a').querySelector('image')!;
    expect(img.getAttribute('href')).toBe('data:image/png;base64,pa');
    expect(img.getAttribute('preserveAspectRatio')).toBe('xMidYMid slice');
    const clipId = img.getAttribute('clip-path')!.match(/url\(#(.+)\)/)![1];
    expect(clipId).toBe('clip-a');
    expect(document.getElementById('clip-c')).not.toBeNull();
    expect(node('a').querySelector('clipPath#clip-a path')).not.toBeNull();
    const last = [...node('a').children].filter((c) => c.matches('path.shape')).pop()!;
    expect(last.classList.contains('outline')).toBe(true);
    expect(node('a').getAttribute('aria-label')).not.toContain('portrait');
  });

  it('draws no image when the portrait fails to load, and shows no error', async () => {
    assets.thumbUrl.mockRejectedValue(new Error('missing'));
    api.getGraph.mockImplementation(async () => structuredClone(withPortrait({ a: 'gone' })));
    await open();
    expect(document.querySelector('image')).toBeNull();
    expect(node('a').querySelectorAll('path.shape')).toHaveLength(1);
    expect(document.querySelector('[role="alert"]')).toBeNull();
  });

  it('dims a portrait node that is outside the focus', async () => {
    assets.thumbUrl.mockResolvedValue('data:image/png;base64,x');
    api.getGraph.mockImplementation(async () => structuredClone(withPortrait({ c: 'pc' })));
    await open();
    key(node('a'), ' ');
    expect(node('c').classList.contains('dim')).toBe(true);
    expect(node('c').querySelector('image')).not.toBeNull();
  });

  it('fetches each asset once, and none for nodes without one', async () => {
    assets.thumbUrl.mockResolvedValue('data:image/png;base64,x');
    api.getGraph.mockImplementation(async () => structuredClone(withPortrait({ a: 'pa', b: 'pa' })));
    await open();
    expect(assets.thumbUrl).toHaveBeenCalledTimes(1);
  });
});
