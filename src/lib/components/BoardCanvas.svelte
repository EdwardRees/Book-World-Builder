<script lang="ts">
  import { onMount } from 'svelte';
  import {
    arrowDelta, itemLabel, itemRect, linkEndpoints, nudge, panByFraction, panByPixels, readingOrder, safeColor,
    viewTransform, visibleRect, zoomAt
  } from '$lib/boards';
  import type { View } from '$lib/boards';
  import { wikiHref } from '$lib/wiki';
  import { HANDLES, HANDLE_LABEL, createResizeDrag, keyResize, sameBox } from '$lib/boardResize';
  import type { Box } from '$lib/boardResize';
  import type { BoardItem, BoardLink } from '$lib/types';

  let {
    items,
    links,
    selectedId,
    imageUrls,
    view = $bindable(),
    lockImages = true,
    onselect,
    onmove,
    onresize,
    ondelete
  }: {
    items: BoardItem[];
    links: BoardLink[];
    selectedId: string | null;
    /** Display URLs of image assets, by asset id (loaded by the page). */
    imageUrls: Record<string, string>;
    view: View;
    /** Images keep their proportions when resized (Shift locks any item while dragging). */
    lockImages?: boolean;
    onselect: (id: string | null) => void;
    /** An item moved (drag or arrow keys); `commit` is true when a drag ended. */
    onmove: (id: string, x: number, y: number, commit: boolean) => void;
    /** An item was resized with a handle (`via` pointer; `commit` on release) or Alt+arrow (`via` key). */
    onresize?: (id: string, box: Box, commit: boolean, via: 'pointer' | 'key') => void;
    /** The Delete key was pressed on an item (the page asks for confirmation). */
    ondelete: (id: string) => void;
  } = $props();

  let viewport: HTMLDivElement | undefined = $state();
  let w = $state(800);
  let h = $state(600);
  const size = $derived({ width: w, height: h });

  const order = $derived(readingOrder(items)); // Tab order; the DOM keeps its own stable order so focus survives moves
  const byId = $derived(new Map(items.map((i) => [i.id, i])));
  // Roving tab stop: the selected item, otherwise the first in reading order.
  const stop = $derived(selectedId && byId.has(selectedId) ? selectedId : (order[0]?.id ?? null));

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

  // ---- pointer: pan the background or drag an item ----
  type Gesture =
    | { type: 'pan'; x: number; y: number; start: View; moved: boolean }
    | { type: 'item'; id: string; x: number; y: number; ox: number; oy: number; moved: boolean; last: [number, number] };
  let gesture: Gesture | null = null;
  const THRESHOLD = 4;

  const interactive = (t: EventTarget | null) => t instanceof Element && !!t.closest('a, button, input, textarea, select');

  function downBackground(ev: PointerEvent) {
    if (ev.button !== 0 || ev.target !== viewport) return;
    viewport!.setPointerCapture?.(ev.pointerId);
    gesture = { type: 'pan', x: ev.clientX, y: ev.clientY, start: view, moved: false };
  }
  function downItem(ev: PointerEvent, it: BoardItem) {
    if (ev.button !== 0 || interactive(ev.target)) return;
    ev.stopPropagation();
    viewport!.setPointerCapture?.(ev.pointerId);
    onselect(it.id);
    gesture = { type: 'item', id: it.id, x: ev.clientX, y: ev.clientY, ox: it.x, oy: it.y, moved: false, last: [it.x, it.y] };
  }
  function itemPos(g: Extract<Gesture, { type: 'item' }>, ev: PointerEvent): [number, number] {
    return nudge(g.ox, g.oy, (ev.clientX - g.x) / view.zoom, (ev.clientY - g.y) / view.zoom);
  }
  function move(ev: PointerEvent) {
    const g = gesture;
    if (!g) return;
    if (!g.moved && Math.hypot(ev.clientX - g.x, ev.clientY - g.y) < THRESHOLD) return;
    g.moved = true;
    if (g.type === 'pan') view = panByPixels(g.start, ev.clientX - g.x, ev.clientY - g.y);
    else {
      g.last = itemPos(g, ev);
      onmove(g.id, g.last[0], g.last[1], false);
    }
  }
  function up(ev: PointerEvent) {
    const g = gesture;
    gesture = null;
    if (!g) return;
    if (g.type === 'item') {
      if (g.moved) onmove(g.id, ...itemPos(g, ev), true);
    } else if (!g.moved) onselect(null);
  }

  // ---- resize handles (shown on the selected item) ----
  const resizing = createResizeDrag({
    box: (id) => { const i = byId.get(id); return i ? { x: i.x, y: i.y, width: i.width, height: i.height } : null; },
    zoom: () => view.zoom,
    lock: (id) => lockImages && byId.get(id)?.kind === 'image',
    resize: (id, box, _ev, commit) => onresize?.(id, box, commit, 'pointer')
  });
  const handled = $derived(selectedId ? (byId.get(selectedId) ?? null) : null);

  // ---- keyboard ----
  function focusItem(id: string) {
    viewport?.querySelector<HTMLElement>(`[data-item="${id}"]`)?.focus();
  }

  function itemKey(ev: KeyboardEvent, it: BoardItem) {
    if (ev.target !== ev.currentTarget) return; // keys inside a link or field are theirs
    if (ev.altKey && !ev.ctrlKey && !ev.metaKey) {
      const cur: Box = { x: it.x, y: it.y, width: it.width, height: it.height };
      const next = keyResize(ev.key, ev.shiftKey, cur, { lockAspect: lockImages && it.kind === 'image' });
      if (next) {
        ev.preventDefault(); ev.stopPropagation();
        if (!sameBox(cur, next)) onresize?.(it.id, next, false, 'key');
        return;
      }
    }
    if (ev.key === 'Tab' && !ev.ctrlKey && !ev.altKey && !ev.metaKey) {
      const i = order.findIndex((x) => x.id === it.id);
      const next = order[i + (ev.shiftKey ? -1 : 1)];
      if (next) { ev.preventDefault(); focusItem(next.id); }
      return; // at either end Tab leaves the board
    }
    const d = arrowDelta(ev.key, ev.shiftKey);
    if (d) {
      ev.preventDefault(); ev.stopPropagation();
      const [x, y] = nudge(it.x, it.y, d[0], d[1]);
      onmove(it.id, x, y, false);
    } else if (ev.key === 'Delete' || ev.key === 'Backspace') {
      ev.preventDefault();
      ondelete(it.id);
    } else if (ev.key === 'Enter' && it.kind === 'entry') {
      ev.preventDefault();
      (ev.currentTarget as HTMLElement).querySelector<HTMLAnchorElement>('a')?.click();
    } else if (ev.key === 'Escape') {
      ev.preventDefault();
      onselect(null);
      viewport?.focus();
    }
  }

  /** Focus selects, and pans the view to an item that is off screen. */
  function focused(it: BoardItem) {
    if (selectedId !== it.id) onselect(it.id);
    const v = visibleRect(view, size);
    const inside = it.x >= v.x && it.y >= v.y && it.x + it.width <= v.x + v.w && it.y + it.height <= v.y + v.h;
    if (!inside) view = { ...view, cx: it.x + it.width / 2, cy: it.y + it.height / 2 };
  }

  function canvasKey(ev: KeyboardEvent) {
    if (ev.target !== viewport) return;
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
<div bind:this={viewport} bind:clientWidth={w} bind:clientHeight={h} class="viewport" role="application" tabindex="0"
     aria-roledescription="board"
     aria-label="Board canvas. Plus and minus zoom, arrow keys pan. Tab moves between items; arrow keys move the selected item, Alt plus arrow keys resize it, Shift for larger steps; Delete removes it."
     onpointerdown={downBackground} onpointermove={move} onpointerup={up} onpointercancel={() => (gesture = null)}
     onkeydown={canvasKey}>
  <div class="world" style="transform: {viewTransform(view, size)}">
    <svg class="links" aria-hidden="true" width="1" height="1">
      {#each lines as { l, x1, y1, x2, y2 } (l.id)}
        <line {x1} {y1} {x2} {y2} class="link" vector-effect="non-scaling-stroke" />
        {#if l.label}
          <text x={(x1 + x2) / 2} y={(y1 + y2) / 2 - 4 / view.zoom} class="link-label" text-anchor="middle" style="font-size: {12 / view.zoom}px; stroke-width: {3 / view.zoom}px">{l.label}</text>
        {/if}
      {/each}
    </svg>
    {#each items as it (it.id)}
      {@const sel = it.id === selectedId}
      <div class="item {it.kind}" class:selected={sel} data-item={it.id} role="group" aria-roledescription="board item"
           aria-label={itemLabel(it, links, sel)} tabindex={it.id === stop ? 0 : -1}
           style="left: {it.x}px; top: {it.y}px; width: {it.width}px; height: {it.height}px; z-index: {it.z + 1}; --fill: {safeColor(it.color)}"
           onpointerdown={(e) => downItem(e, it)} onfocus={() => focused(it)} onkeydown={(e) => itemKey(e, it)}>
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
    {#if handled && onresize}
      <!-- Resize handles are a pointer convenience: the keyboard alternative is Alt+arrow on the item, the size fields are in the panel. -->
      <div class="handles" aria-hidden="true"
           style="left: {handled.x}px; top: {handled.y}px; width: {handled.width}px; height: {handled.height}px; --hs: {12 / view.zoom}px">
        {#each HANDLES as hd (hd)}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <span class="handle {hd}" data-handle={hd} title="Resize from the {HANDLE_LABEL[hd]}"
                onpointerdown={(e) => resizing.down(e, handled.id, hd)} onpointermove={resizing.move}
                onpointerup={resizing.up} onpointercancel={resizing.cancel}></span>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .viewport { position: relative; width: 100%; height: 100%; overflow: hidden; background-color: var(--surface); background-image: radial-gradient(var(--divider) 1px, transparent 1px); background-size: 24px 24px; touch-action: none; cursor: grab; user-select: none; }
  .viewport:focus-visible { outline: 3px solid var(--accent); outline-offset: -3px; }
  .world { position: absolute; left: 0; top: 0; width: 0; height: 0; transform-origin: 0 0; }
  .links { position: absolute; left: 0; top: 0; overflow: visible; pointer-events: none; z-index: 0; }
  .link { stroke: var(--fg); stroke-width: 2px; opacity: 0.7; }
  .link-label { fill: var(--fg); paint-order: stroke; stroke: var(--surface); stroke-linejoin: round; }
  .item { position: absolute; box-sizing: border-box; overflow: hidden; padding: 0.5rem; border-radius: calc(var(--radius) * 1.5); background: var(--fill, #fff); color: #1b1b1b; border: 1px solid rgb(0 0 0 / 0.25); box-shadow: 0 2px 6px rgb(0 0 0 / 0.2); cursor: move; font-size: 14px; line-height: 1.35; }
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
