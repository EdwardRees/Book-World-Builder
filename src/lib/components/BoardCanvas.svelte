<script lang="ts">
  import { onMount } from 'svelte';
  import {
    arrowDelta, arrowheads, directionOf, itemLabel, itemRect, linkEndpoints, nudge, panByFraction, panByPixels, readingOrder, safeColor,
    screenToBoard, viewTransform, visibleRect, zoomAt
  } from '$lib/boards';
  import type { View } from '$lib/boards';
  import { wikiHref } from '$lib/wiki';
  import { HANDLES, HANDLE_LABEL, createResizeDrag, keyResize, sameBox } from '$lib/boardResize';
  import type { Box } from '$lib/boardResize';
  import { allIds, idsInRect, marqueeSelection, pressSelection, rectFromPoints, sameIds } from '$lib/boardSelection';
  import { createNodeDrag } from '$lib/viewLayout';
  import { SNAP_PIXELS, isSnapping, snapMove, snapResize } from '$lib/boardSnap';
  import type { Guide, SnapSettings } from '$lib/boardSnap';
  import { boundsOf } from '$lib/boards';
  import type { BoardItem, BoardLink } from '$lib/types';

  const NO_SNAP: SnapSettings = { grid: false, gridSize: 20, guides: false };

  let {
    items,
    links,
    selectedIds,
    imageUrls,
    view = $bindable(),
    lockImages = true,
    dragSelects = false,
    snap = NO_SNAP,
    onselectset,
    onmove,
    onresize,
    onpinned,
    ondelete
  }: {
    items: BoardItem[];
    links: BoardLink[];
    selectedIds: string[];
    /** Display URLs of image assets, by asset id (loaded by the page). */
    imageUrls: Record<string, string>;
    view: View;
    /** Images keep their proportions when resized (Shift locks any item while dragging). */
    lockImages?: boolean;
    /** Dragging empty canvas draws a selection rectangle instead of panning (Shift+drag always does). */
    dragSelects?: boolean;
    /** Grid and alignment-guide snapping for pointer drags and resizes (holding Alt turns it off; arrow keys never snap). */
    snap?: SnapSettings;
    /** The selection changed: a click, the rectangle, Select all, Escape (an empty list). */
    onselectset: (ids: string[]) => void;
    /** Items moved together (drag or arrow keys; `commit` is true when a drag ended). */
    onmove: (moves: { id: string; x: number; y: number }[], commit: boolean, via: 'pointer' | 'key') => void;
    /** An item was resized with a handle (`via` pointer; `commit` on release) or Alt+arrow (`via` key). */
    onresize?: (id: string, box: Box, commit: boolean, via: 'pointer' | 'key') => void;
    /** A keyboard move or resize was asked for pinned items, which stay where they are (nothing is sent to `onmove`/`onresize` for them). */
    onpinned?: (ids: string[], what: 'move' | 'resize') => void;
    /** The Delete key was pressed (the page asks for confirmation); the ids are the whole selection when the item is in it. */
    ondelete: (ids: string[]) => void;
  } = $props();

  let viewport: HTMLDivElement | undefined = $state();
  let w = $state(800);
  let h = $state(600);
  const size = $derived({ width: w, height: h });

  const order = $derived(readingOrder(items)); // Tab order; the DOM keeps its own stable order so focus survives moves
  const byId = $derived(new Map(items.map((i) => [i.id, i])));
  const chosen = $derived(new Set(selectedIds));
  // Roving tab stop: the first selected item, otherwise the first in reading order.
  const stop = $derived(selectedIds.find((id) => byId.has(id)) ?? order[0]?.id ?? null);

  const lines = $derived(
    links.flatMap((l) => {
      const a = byId.get(l.from_item_id), b = byId.get(l.to_item_id);
      return a && b ? [{ l, ...linkEndpoints(itemRect(a), itemRect(b)) }] : [];
    })
  );

  onMount(() => {
    const el = viewport!;
    const onWheel = (ev: WheelEvent) => {
      ev.preventDefault();
      const r = el.getBoundingClientRect();
      view = zoomAt(view, size, ev.deltaY < 0 ? 1.15 : 1 / 1.15, ev.clientX - r.left, ev.clientY - r.top);
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  });

  // ---- pointer on the background: pan, or draw the selection rectangle ----
  type Gesture =
    | { type: 'pan'; x: number; y: number; start: View; moved: boolean }
    | { type: 'marquee'; x: number; y: number; base: string[]; additive: boolean; keep: boolean; moved: boolean };
  let gesture: Gesture | null = null;
  /** The selection rectangle in canvas pixels while it is being drawn. */
  let marquee = $state<{ x: number; y: number; w: number; h: number } | null>(null);
  const THRESHOLD = 4;

  const interactive = (t: EventTarget | null) => t instanceof Element && !!t.closest('a, button, input, textarea, select');
  const additiveKey = (ev: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean }) => ev.shiftKey || ev.ctrlKey || ev.metaKey;
  const local = (ev: { clientX: number; clientY: number }): [number, number] => {
    const r = viewport!.getBoundingClientRect();
    return [ev.clientX - r.left, ev.clientY - r.top];
  };

  function downBackground(ev: PointerEvent) {
    if (ev.button !== 0 || ev.target !== viewport) return;
    extending = false;
    viewport!.setPointerCapture?.(ev.pointerId);
    // A rectangle started with Shift replaces the selection (Ctrl/Cmd as well adds to it); in "drag selects" mode any
    // modifier adds. A bare click with a modifier on empty canvas keeps the selection instead of clearing it.
    if (dragSelects || ev.shiftKey) gesture = { type: 'marquee', x: ev.clientX, y: ev.clientY, base: selectedIds, additive: dragSelects ? additiveKey(ev) : ev.ctrlKey || ev.metaKey, keep: additiveKey(ev), moved: false };
    else gesture = { type: 'pan', x: ev.clientX, y: ev.clientY, start: view, moved: false };
  }
  function move(ev: PointerEvent) {
    const g = gesture;
    if (!g) return;
    if (!g.moved && Math.hypot(ev.clientX - g.x, ev.clientY - g.y) < THRESHOLD) return;
    g.moved = true;
    if (g.type === 'pan') { view = panByPixels(g.start, ev.clientX - g.x, ev.clientY - g.y); return; }
    const [bx, by] = local({ clientX: g.x, clientY: g.y }), [cx, cy] = local(ev);
    marquee = { x: Math.min(bx, cx), y: Math.min(by, cy), w: Math.abs(bx - cx), h: Math.abs(by - cy) };
    const [ax, ay] = screenToBoard(view, size, bx, by), [px, py] = screenToBoard(view, size, cx, cy);
    const next = marqueeSelection(g.base, idsInRect(items, rectFromPoints(ax, ay, px, py)), g.additive);
    if (!sameIds(next, selectedIds)) onselectset(next);
  }
  function up() {
    const g = gesture;
    gesture = null;
    marquee = null;
    if (g && !g.moved && !(g.type === 'marquee' && g.keep) && selectedIds.length) onselectset([]); // a click on empty canvas deselects
  }

  // ---- pointer on an item: drag it (and the rest of the selection with it) ----
  /** The item a pointer is pressed on: focus caused by the press must not change the selection the press just made. */
  let pressedId: string | null = null;
  let dragIds: string[] = [];
  let origins = new Map<string, { x: number; y: number }>();
  let pressAdditive = false;

  /** Alignment guides to draw while something is dragged or resized. */
  let guides = $state<Guide[]>([]);
  /** Alt was held at the last pointer move: snapping is off for it. */
  let altHeld = false;
  const rectOf = (i: BoardItem): Box => ({ x: i.x, y: i.y, width: i.width, height: i.height });
  const othersOf = (ids: string[]): Box[] => items.filter((i) => !ids.includes(i.id)).map(rectOf);

  const drag = createNodeDrag({
    pos: (id) => { const i = byId.get(id); return i ? { x: i.x, y: i.y } : null; },
    zoom: () => view.zoom,
    move: (id, x, y, commit) => {
      const o = origins.get(id);
      if (!o) return;
      let dx = x - o.x, dy = y - o.y;
      if (isSnapping(snap) && !altHeld) {
        // Snap the box around everything that is being dragged, so a group keeps its shape.
        const start = boundsOf(dragIds.flatMap((d) => { const i = byId.get(d), p = origins.get(d); return i && p ? [{ x: p.x, y: p.y, width: i.width, height: i.height }] : []; }));
        if (start) {
          const r = snapMove({ x: start.x + dx, y: start.y + dy, width: start.w, height: start.h }, othersOf(dragIds), snap, SNAP_PIXELS / view.zoom);
          dx += r.dx; dy += r.dy;
          guides = commit ? [] : r.guides;
        }
      } else guides = [];
      if (commit) guides = [];
      onmove(dragIds.flatMap((d) => {
        const p = origins.get(d);
        if (!p) return [];
        const [nx, ny] = nudge(p.x, p.y, dx, dy);
        return [{ id: d, x: nx, y: ny }];
      }), commit, 'pointer');
      if (commit) pressedId = null;
    },
    // Pressed and released without moving: a click on a member of a group narrows the selection to that item.
    click: (id) => {
      pressedId = null;
      if (!pressAdditive && selectedIds.length > 1) onselectset([id]);
    }
  });

  function downItem(ev: PointerEvent, it: BoardItem) {
    if (ev.button !== 0 || interactive(ev.target)) return;
    extending = false;
    pressAdditive = additiveKey(ev);
    const p = pressSelection(selectedIds, it.id, pressAdditive);
    if (!sameIds(p.selection, selectedIds)) onselectset(p.selection);
    pressedId = it.id; // the focus that this press causes must not change what the press just selected
    if (!p.drag.length) { ev.stopPropagation(); return; } // removed from the selection: nothing to drag
    dragIds = p.drag.filter((d) => !byId.get(d)?.pinned); // pinned items stay put, even in a group drag
    origins = new Map(dragIds.flatMap((d) => { const i = byId.get(d); return i ? [[d, { x: i.x, y: i.y }] as const] : []; }));
    drag.down(ev, it.id);
  }
  function endItemGesture(ev?: PointerEvent) {
    drag.cancel(ev);
    pressedId = null;
    guides = [];
  }
  function upItem(ev: PointerEvent) {
    drag.up(ev);
    pressedId = null; // also when nothing was being dragged (a press that only changed the selection)
  }
  function moveItem(ev: PointerEvent) {
    altHeld = ev.altKey;
    drag.move(ev);
  }

  // ---- resize handles (shown when exactly one item is selected) ----
  const resizing = createResizeDrag({
    box: (id) => { const i = byId.get(id); return i ? { x: i.x, y: i.y, width: i.width, height: i.height } : null; },
    zoom: () => view.zoom,
    lock: (id) => lockImages && byId.get(id)?.kind === 'image',
    resize: (id, box, _ev, commit) => { if (commit) guides = []; onresize?.(id, box, commit, 'pointer'); }
  }, (box, handle, id, ev) => {
    if (ev.altKey || !isSnapping(snap)) { guides = []; return box; }
    const r = snapResize(box, handle, othersOf([id]), snap, SNAP_PIXELS / view.zoom);
    guides = r.guides;
    return r.box;
  });
  const handled = $derived(selectedIds.length === 1 ? (byId.get(selectedIds[0]) ?? null) : null);
  const handledResizable = $derived(handled && !handled.pinned ? handled : null);

  // ---- keyboard ----
  /** After Shift+Space: Tab moves between items without changing the selection and Space adds or removes the focused one. */
  let extending = false;

  function focusItem(id: string) {
    viewport?.querySelector<HTMLElement>(`[data-item="${id}"]`)?.focus();
  }

  const isSelectAll = (ev: KeyboardEvent) => (ev.ctrlKey || ev.metaKey) && !ev.altKey && !ev.shiftKey && ev.key.toLowerCase() === 'a';

  function itemKey(ev: KeyboardEvent, it: BoardItem) {
    if (ev.target !== ev.currentTarget) return; // keys inside a link or field are theirs
    if (isSelectAll(ev)) { ev.preventDefault(); ev.stopPropagation(); onselectset(allIds(items)); return; }
    if (ev.altKey && !ev.ctrlKey && !ev.metaKey) {
      const cur: Box = { x: it.x, y: it.y, width: it.width, height: it.height };
      const next = keyResize(ev.key, ev.shiftKey, cur, { lockAspect: lockImages && it.kind === 'image' });
      if (next) {
        ev.preventDefault(); ev.stopPropagation();
        if (it.pinned) onpinned?.([it.id], 'resize');
        else if (!sameBox(cur, next)) onresize?.(it.id, next, false, 'key');
        return;
      }
    }
    if (ev.key === ' ' && !ev.ctrlKey && !ev.altKey && !ev.metaKey && (ev.shiftKey || extending)) {
      ev.preventDefault(); ev.stopPropagation();
      if (!extending) { extending = true; onselectset(chosen.has(it.id) ? selectedIds : [...selectedIds, it.id]); }
      else onselectset(chosen.has(it.id) ? selectedIds.filter((id) => id !== it.id) : [...selectedIds, it.id]);
      return;
    }
    if (ev.key === 'Tab' && !ev.ctrlKey && !ev.altKey && !ev.metaKey) {
      const i = order.findIndex((x) => x.id === it.id);
      const next = order[i + (ev.shiftKey ? -1 : 1)];
      if (next) { ev.preventDefault(); focusItem(next.id); }
      else extending = false;
      return; // at either end Tab leaves the board
    }
    const d = arrowDelta(ev.key, ev.shiftKey);
    if (d) {
      ev.preventDefault(); ev.stopPropagation();
      const group = chosen.has(it.id) && selectedIds.length > 1 ? selectedIds : [it.id];
      const stuck = group.filter((id) => byId.get(id)?.pinned);
      const moves = group.flatMap((id) => {
        const m = byId.get(id);
        if (!m || m.pinned) return [];
        const [x, y] = nudge(m.x, m.y, d[0], d[1]);
        return [{ id, x, y }];
      });
      if (moves.length) onmove(moves, false, 'key');
      if (stuck.length) onpinned?.(stuck, 'move');
    } else if (ev.key === 'Delete' || ev.key === 'Backspace') {
      ev.preventDefault();
      ondelete(chosen.has(it.id) && selectedIds.length > 1 ? selectedIds : [it.id]);
    } else if (ev.key === 'Enter' && it.kind === 'entry') {
      ev.preventDefault();
      (ev.currentTarget as HTMLElement).querySelector<HTMLAnchorElement>('a')?.click();
    } else if (ev.key === 'Escape') {
      ev.preventDefault();
      extending = false;
      onselectset([]);
      viewport?.focus();
    }
  }

  /** Focus selects (unless it came from a pointer press, or a multi-selection is being kept), and pans the view to an item that is off screen. */
  function focused(it: BoardItem) {
    if (!extending && pressedId !== it.id && !chosen.has(it.id)) onselectset([it.id]);
    const v = visibleRect(view, size);
    const inside = it.x >= v.x && it.y >= v.y && it.x + it.width <= v.x + v.w && it.y + it.height <= v.y + v.h;
    if (!inside) view = { ...view, cx: it.x + it.width / 2, cy: it.y + it.height / 2 };
  }

  function canvasKey(ev: KeyboardEvent) {
    if (ev.target !== viewport) return;
    if (isSelectAll(ev)) { ev.preventDefault(); ev.stopPropagation(); onselectset(allIds(items)); return; }
    if (ev.key === 'Escape') { if (selectedIds.length) { ev.preventDefault(); onselectset([]); } return; }
    if (ev.ctrlKey || ev.metaKey || ev.altKey) return;
    if (ev.key === '+' || ev.key === '=') { ev.preventDefault(); view = zoomAt(view, size, 1.25); }
    else if (ev.key === '-' || ev.key === '_') { ev.preventDefault(); view = zoomAt(view, size, 1 / 1.25); }
    else if (ev.key === '0') { ev.preventDefault(); view = { zoom: 1, cx: view.cx, cy: view.cy }; }
    else {
      const d = arrowDelta(ev.key, ev.shiftKey);
      if (d) { ev.preventDefault(); view = panByFraction(view, size, Math.sign(d[0]) * (ev.shiftKey ? 0.4 : 0.1), Math.sign(d[1]) * (ev.shiftKey ? 0.4 : 0.1)); }
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
<div bind:this={viewport} bind:clientWidth={w} bind:clientHeight={h} class="viewport" class:selecting={dragSelects} role="application" tabindex="0"
     aria-roledescription="board"
     aria-label="Board canvas. Plus and minus zoom, arrow keys pan. Tab moves between items; arrow keys move the selected items, Alt plus arrow keys resize the focused item, Shift for larger steps; Delete removes them. Control or Command plus A selects all; Shift plus Space adds the focused item to the selection. Control or Command plus a square bracket moves the selection one layer back or forward; add Shift for the very back or front. Pinned items stay where they are."
     onpointerdown={downBackground} onpointermove={move} onpointerup={up} onpointercancel={up}
     onfocusout={(e) => { if (!viewport?.contains(e.relatedTarget as Node | null)) extending = false; }}
     onkeydown={canvasKey}>
  <div class="world" style="transform: {viewTransform(view, size)}">
    <svg class="links" aria-hidden="true" width="1" height="1">
      {#each lines as { l, x1, y1, x2, y2 } (l.id)}
        <line {x1} {y1} {x2} {y2} class="link" vector-effect="non-scaling-stroke" />
        {#each arrowheads({ x1, y1, x2, y2 }, directionOf(l), 12 / view.zoom) as points (points)}
          <polygon {points} class="arrow" />
        {/each}
        {#if l.label}
          <text x={(x1 + x2) / 2} y={(y1 + y2) / 2 - 4 / view.zoom} class="link-label" text-anchor="middle" style="font-size: {12 / view.zoom}px; stroke-width: {3 / view.zoom}px">{l.label}</text>
        {/if}
      {/each}
    </svg>
    {#if guides.length}
      <svg class="guides" aria-hidden="true" width="1" height="1">
        {#each guides as g, n (n)}
          {#if g.axis === 'x'}<line x1={g.pos} y1={g.from} x2={g.pos} y2={g.to} class="guide" vector-effect="non-scaling-stroke" />
          {:else}<line x1={g.from} y1={g.pos} x2={g.to} y2={g.pos} class="guide" vector-effect="non-scaling-stroke" />{/if}
        {/each}
      </svg>
    {/if}
    {#each items as it (it.id)}
      {@const sel = chosen.has(it.id)}
      <div class="item {it.kind}" class:selected={sel} class:pinned={it.pinned} data-item={it.id} role="group" aria-roledescription="board item"
           aria-label={itemLabel(it, links, sel)} tabindex={it.id === stop ? 0 : -1}
           style="left: {it.x}px; top: {it.y}px; width: {it.width}px; height: {it.height}px; z-index: {it.z + 1}; --fill: {safeColor(it.color)}"
           onpointerdown={(e) => downItem(e, it)} onpointermove={moveItem} onpointerup={upItem} onpointercancel={endItemGesture}
           onfocus={() => focused(it)} onkeydown={(e) => itemKey(e, it)}>
        {#if it.kind === 'note'}
          <p class="text">{it.text ?? ''}</p>
        {:else if it.kind === 'entry'}
          <span class="type">{it.entry_type}</span>
          <a class="name" href={wikiHref(it.entry_slug ?? '')} tabindex="-1">{it.entry_name}</a>
          {#if it.entry_summary}<p class="summary">{it.entry_summary}</p>{/if}
          {#if it.text}<p class="text caption">{it.text}</p>{/if}
        {:else}
          {#if imageUrls[it.asset_id ?? '']}
            <img src={imageUrls[it.asset_id ?? '']} alt={it.asset_alt || it.text || ''} draggable="false" />
          {:else}
            <span class="missing">Image loading…</span>
          {/if}
          {#if it.text}<p class="text caption">{it.text}</p>{/if}
        {/if}
      </div>
    {/each}
    {#if handledResizable && onresize}
      <!-- Resize handles are a pointer convenience: the keyboard alternative is Alt+arrow on the item, the size fields are in the panel. -->
      <div class="handles" aria-hidden="true"
           style="left: {handledResizable.x}px; top: {handledResizable.y}px; width: {handledResizable.width}px; height: {handledResizable.height}px; --hs: {12 / view.zoom}px">
        {#each HANDLES as hd (hd)}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <span class="handle {hd}" data-handle={hd} title="Resize from the {HANDLE_LABEL[hd]}"
                onpointerdown={(e) => resizing.down(e, handledResizable.id, hd)} onpointermove={resizing.move}
                onpointerup={resizing.up} onpointercancel={resizing.cancel}></span>
        {/each}
      </div>
    {/if}
  </div>
  {#if marquee}
    <div class="marquee" aria-hidden="true" style="left: {marquee.x}px; top: {marquee.y}px; width: {marquee.w}px; height: {marquee.h}px"></div>
  {/if}
</div>

<style>
  .viewport { position: relative; width: 100%; height: 100%; overflow: hidden; background-color: var(--surface); background-image: radial-gradient(var(--divider) 1px, transparent 1px); background-size: 24px 24px; touch-action: none; cursor: grab; user-select: none; }
  .viewport.selecting { cursor: crosshair; }
  .viewport:focus-visible { outline: 3px solid var(--accent); outline-offset: -3px; }
  .world { position: absolute; left: 0; top: 0; width: 0; height: 0; transform-origin: 0 0; }
  .links { position: absolute; left: 0; top: 0; overflow: visible; pointer-events: none; z-index: 0; }
  .guides { position: absolute; left: 0; top: 0; overflow: visible; pointer-events: none; z-index: 999999; }
  .guide { stroke: var(--accent); stroke-width: 1px; stroke-dasharray: 4 3; }
  .link { stroke: var(--fg); stroke-width: 2px; opacity: 0.7; }
  .arrow { fill: var(--fg); opacity: 0.7; }
  .link-label { fill: var(--fg); paint-order: stroke; stroke: var(--surface); stroke-linejoin: round; }
  .item { position: absolute; box-sizing: border-box; overflow: hidden; padding: 0.5rem; border-radius: calc(var(--radius) * 1.5); background: var(--fill, #fff); color: #1b1b1b; border: 1px solid rgb(0 0 0 / 0.25); box-shadow: 0 2px 6px rgb(0 0 0 / 0.2); cursor: move; font-size: 14px; line-height: 1.35; }
  .item.pinned { cursor: default; }
  .item.pinned::after { content: '📌'; position: absolute; top: 2px; right: 4px; font-size: 12px; pointer-events: none; }
  .item.selected { outline: 3px solid var(--accent); outline-offset: 1px; }
  .handles { position: absolute; z-index: 1000000; pointer-events: none; }
  .handle { position: absolute; width: var(--hs); height: var(--hs); box-sizing: border-box; background: var(--bg); border: 2px solid var(--accent); border-radius: 2px; pointer-events: auto; touch-action: none; }
  .handle.nw { left: calc(var(--hs) / -2); top: calc(var(--hs) / -2); cursor: nwse-resize; }
  .handle.n { left: calc(50% - var(--hs) / 2); top: calc(var(--hs) / -2); cursor: ns-resize; }
  .handle.ne { right: calc(var(--hs) / -2); top: calc(var(--hs) / -2); cursor: nesw-resize; }
  .handle.e { right: calc(var(--hs) / -2); top: calc(50% - var(--hs) / 2); cursor: ew-resize; }
  .handle.se { right: calc(var(--hs) / -2); bottom: calc(var(--hs) / -2); cursor: nwse-resize; }
  .handle.s { left: calc(50% - var(--hs) / 2); bottom: calc(var(--hs) / -2); cursor: ns-resize; }
  .handle.sw { left: calc(var(--hs) / -2); bottom: calc(var(--hs) / -2); cursor: nesw-resize; }
  .handle.w { left: calc(var(--hs) / -2); top: calc(50% - var(--hs) / 2); cursor: ew-resize; }
  .marquee { position: absolute; border: 1px dashed var(--accent); background: var(--accent-soft); opacity: 0.8; pointer-events: none; z-index: 2000000; }
  .item:focus-visible { outline: 3px solid var(--fg); outline-offset: 2px; }
  .item.entry { background: var(--fill, #fff); border-left: 5px solid var(--accent); display: flex; flex-direction: column; gap: 0.15rem; }
  .item.image { padding: 0; display: flex; flex-direction: column; background: #fff; }
  .item.image img { flex: 1; min-height: 0; width: 100%; object-fit: contain; pointer-events: none; }
  .item.image .caption { padding: 0.25rem 0.5rem; margin: 0; }
  .text { margin: 0; white-space: pre-wrap; overflow-wrap: anywhere; }
  .type { font-size: 11px; text-transform: uppercase; letter-spacing: 0.04em; color: #555; }
  .name { font-weight: 700; color: #0b3d91; overflow-wrap: anywhere; }
  .summary { margin: 0; color: #333; display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; }
  .missing { color: #555; }
</style>
