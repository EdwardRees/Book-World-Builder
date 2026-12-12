<script lang="ts">
  // A pannable, zoomable SVG stage shared by the relationship graph and the family tree. The children are drawn in
  // world coordinates; the view (zoom and the world point in the middle) comes from `$lib/boards`, the same maths the
  // boards use. Mouse wheel and pinch zoom, dragging the background pans, and the buttons and keys (+ - 0, arrows) do
  // the same without a pointer. Dragging nodes is up to the page (see `createNodeDrag` in `$lib/viewLayout`).
  import { onMount } from 'svelte';
  import type { Snippet } from 'svelte';
  import { arrowDelta, panByFraction, panByPixels, screenToBoard, visibleRect, zoomAt } from '$lib/boards';
  import type { Size, View } from '$lib/boards';

  let {
    view = $bindable(),
    label,
    fit,
    actions,
    onbackground,
    children
  }: {
    view: View;
    /** Spoken name and instructions of the stage. */
    label: string;
    /** The view that shows the whole drawing for a stage of the given size. */
    fit: (size: Size) => View;
    /** Extra toolbar buttons from the page (Reset layout and so on). */
    actions?: Snippet;
    /** Called when the background is clicked (pressed and released without panning). */
    onbackground?: () => void;
    children: Snippet;
  } = $props();

  let viewport: HTMLDivElement | undefined = $state();
  let w = $state(0);
  let h = $state(0);
  // jsdom and a not-yet-laid-out stage report 0: use a sensible size so the maths stays finite.
  const size = $derived<Size>({ width: w > 0 ? w : 800, height: h > 0 ? h : 520 });
  const box = $derived(visibleRect(view, size));
  const percent = $derived(Math.round(view.zoom * 100));

  /** Client (screen) coordinates to world coordinates. */
  export function toWorld(clientX: number, clientY: number): [number, number] {
    const r = viewport?.getBoundingClientRect();
    return screenToBoard(view, size, clientX - (r?.left ?? 0), clientY - (r?.top ?? 0));
  }
  export function fitAll() { view = fit(size); }
  export function stageSize(): Size { return size; }
  /** The drawing, for exporting it as an image. */
  export function svgElement(): SVGSVGElement | null { return viewport?.querySelector('svg') ?? null; }

  const zoomBy = (f: number) => { view = zoomAt(view, size, f); };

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

  // ---- pointer: drag the background to pan, two fingers to pinch ----
  const pointers = new Map<number, { x: number; y: number }>();
  let pan: { x: number; y: number; start: View } | null = null;
  let lastDist = 0;
  let panned = false;
  let multi = false;
  const THRESHOLD = 3;

  function down(ev: PointerEvent) {
    if (ev.button !== 0) return;
    viewport!.setPointerCapture?.(ev.pointerId);
    pointers.set(ev.pointerId, { x: ev.clientX, y: ev.clientY });
    if (pointers.size === 1) { panned = false; multi = false; }
    if (pointers.size === 2) {
      multi = true;
      const [a, b] = [...pointers.values()];
      lastDist = Math.hypot(a.x - b.x, a.y - b.y);
      pan = null;
    } else if (pointers.size === 1) {
      pan = { x: ev.clientX, y: ev.clientY, start: view };
    }
  }
  function move(ev: PointerEvent) {
    if (!pointers.has(ev.pointerId)) return;
    pointers.set(ev.pointerId, { x: ev.clientX, y: ev.clientY });
    if (pointers.size === 2) {
      const [a, b] = [...pointers.values()];
      const d = Math.hypot(a.x - b.x, a.y - b.y);
      if (lastDist > 0 && d > 0) {
        const r = viewport!.getBoundingClientRect();
        view = zoomAt(view, size, d / lastDist, (a.x + b.x) / 2 - r.left, (a.y + b.y) / 2 - r.top);
      }
      lastDist = d;
    } else if (pan && Math.hypot(ev.clientX - pan.x, ev.clientY - pan.y) >= THRESHOLD) {
      panned = true;
      view = panByPixels(pan.start, ev.clientX - pan.x, ev.clientY - pan.y);
    }
  }
  function up(ev: PointerEvent) {
    const click = ev.type === 'pointerup' && !!pan && !panned && !multi && pointers.size === 1 && pointers.has(ev.pointerId);
    pointers.delete(ev.pointerId);
    pan = null;
    lastDist = 0;
    if (click) onbackground?.();
  }

  // ---- keyboard (when the stage itself has focus; keys on a node belong to the node) ----
  function key(ev: KeyboardEvent) {
    if (ev.target !== viewport || ev.ctrlKey || ev.metaKey || ev.altKey) return;
    if (ev.key === '+' || ev.key === '=') { ev.preventDefault(); zoomBy(1.25); }
    else if (ev.key === '-' || ev.key === '_') { ev.preventDefault(); zoomBy(1 / 1.25); }
    else if (ev.key === '0') { ev.preventDefault(); view = { zoom: 1, cx: view.cx, cy: view.cy }; }
    else {
      const d = arrowDelta(ev.key, ev.shiftKey);
      if (d) {
        ev.preventDefault();
        const f = ev.shiftKey ? 0.4 : 0.1;
        view = panByFraction(view, size, Math.sign(d[0]) * f, Math.sign(d[1]) * f);
      }
    }
  }

  /** Esc on a node hands focus back to the stage. */
  export function focusStage() { viewport?.focus(); }
</script>

<div class="toolbar" role="group" aria-label="Zoom and layout">
  <button type="button" onclick={() => zoomBy(1 / 1.25)} aria-label="Zoom out">−</button>
  <button type="button" onclick={() => (view = { zoom: 1, cx: view.cx, cy: view.cy })} aria-label="Reset zoom to 100 percent, now {percent} percent">{percent}%</button>
  <button type="button" onclick={() => zoomBy(1.25)} aria-label="Zoom in">+</button>
  <button type="button" onclick={fitAll}>Fit to view</button>
  {@render actions?.()}
</div>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
<div bind:this={viewport} bind:clientWidth={w} bind:clientHeight={h} class="viewport" role="application" tabindex="0"
     aria-roledescription="canvas" aria-label={label}
     onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up} onkeydown={key}>
  <svg viewBox="{box.x} {box.y} {box.w} {box.h}" width="100%" height="100%" preserveAspectRatio="xMidYMid meet">
    {@render children()}
  </svg>
</div>

<style>
  .toolbar { display: flex; flex-wrap: wrap; gap: 0.25rem; margin: 0.5rem 0; align-items: center; }
  .toolbar button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); min-width: 2rem; }
  .toolbar button:hover:not(:disabled) { background: var(--hover); }
  .toolbar :global(button:disabled) { opacity: 0.5; cursor: not-allowed; }
  .viewport { position: relative; width: 100%; height: 70vh; min-height: 320px; overflow: hidden; background: var(--surface); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); touch-action: none; cursor: grab; user-select: none; }
  .viewport:focus-visible { outline: 3px solid var(--accent); outline-offset: -3px; }
  svg { display: block; width: 100%; height: 100%; }
</style>
