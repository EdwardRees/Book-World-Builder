<script lang="ts">
  import { onMount } from 'svelte';
  import {
    PATH_STYLE, arrowDelta, clampView, iconPath, pathMidpoint, panBy, polygonCentroid, safeColor, screenToNormalized,
    svgPoints, toMapSpace, translatePoints, unitsPerPixel, viewBox, zoomAt
  } from '$lib/maps';
  import type { ItemKind, Tool, View } from '$lib/maps';
  import type { MapPath, MapPin, MapPoint, MapRegion } from '$lib/types';

  let {
    aspect,
    imageUrl,
    imageAlt,
    pins,
    regions,
    paths,
    selected,
    tool,
    draft,
    view = $bindable(),
    onselect,
    onclickmap,
    onpoints,
    ontoolkey
  }: {
    aspect: number;
    imageUrl: string | null;
    imageAlt: string;
    pins: MapPin[];
    regions: MapRegion[];
    paths: MapPath[];
    selected: { kind: ItemKind; id: string } | null;
    tool: Tool;
    /** Points of the region/path being drawn. */
    draft: MapPoint[];
    view: View;
    onselect: (sel: { kind: ItemKind; id: string } | null) => void;
    /** A click on empty map in pin/region/path mode (normalized position). */
    onclickmap: (p: MapPoint) => void;
    /** An item moved (mouse drag or arrow keys). `commit` is true when the gesture ended. */
    onpoints: (kind: ItemKind, id: string, points: MapPoint[], commit: boolean) => void;
    /** Enter/Escape while a drawing tool is active. */
    ontoolkey: (key: 'Enter' | 'Escape') => void;
  } = $props();

  let svg: SVGSVGElement | undefined = $state();
  let w = $state(800);
  let h = $state(600);

  const box = $derived(viewBox(view, aspect));
  const upp = $derived(unitsPerPixel({ width: w, height: h }, box)); // map units per screen pixel
  const px = (n: number) => n * upp;

  const pointsOf = (kind: ItemKind, id: string): MapPoint[] | null => {
    if (kind === 'pin') { const p = pins.find((x) => x.id === id); return p ? [[p.x, p.y]] : null; }
    if (kind === 'region') return regions.find((x) => x.id === id)?.points ?? null;
    return paths.find((x) => x.id === id)?.points ?? null;
  };

  const rect = () => svg!.getBoundingClientRect();
  const norm = (ev: { clientX: number; clientY: number }) => screenToNormalized(rect(), box, aspect, ev.clientX, ev.clientY);

  // ---- wheel zoom (needs a non-passive listener to stop the page scrolling) ----
  onMount(() => {
    const el = svg!;
    const onWheel = (ev: WheelEvent) => {
      ev.preventDefault();
      const a = norm(ev);
      view = zoomAt(view, aspect, ev.deltaY < 0 ? 1.2 : 1 / 1.2, toMapSpace(a, aspect));
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  });

  // ---- pointer: pan the background, drag items, or place points ----
  type Gesture =
    | { type: 'pan'; x: number; y: number; start: View; moved: boolean }
    | { type: 'item'; kind: ItemKind; id: string; start: MapPoint; orig: MapPoint[]; x: number; y: number; moved: boolean };
  let gesture: Gesture | null = null;
  const THRESHOLD = 4;

  function downBackground(ev: PointerEvent) {
    if (ev.button !== 0) return;
    svg!.setPointerCapture(ev.pointerId);
    gesture = { type: 'pan', x: ev.clientX, y: ev.clientY, start: view, moved: false };
  }
  function downItem(ev: PointerEvent, kind: ItemKind, id: string) {
    if (ev.button !== 0 || tool !== 'select') return; // drawing tools: clicks fall through to place points
    ev.stopPropagation();
    const orig = pointsOf(kind, id);
    if (!orig) return;
    svg!.setPointerCapture(ev.pointerId);
    onselect({ kind, id });
    gesture = { type: 'item', kind, id, start: norm(ev), orig, x: ev.clientX, y: ev.clientY, moved: false };
  }
  function move(ev: PointerEvent) {
    const g = gesture;
    if (!g) return;
    if (!g.moved && Math.hypot(ev.clientX - g.x, ev.clientY - g.y) < THRESHOLD) return;
    g.moved = true;
    if (g.type === 'pan') {
      const u = upp;
      view = clampView({ ...g.start, cx: g.start.cx - (ev.clientX - g.x) * u, cy: g.start.cy - (ev.clientY - g.y) * u }, aspect);
    } else {
      const p = norm(ev);
      onpoints(g.kind, g.id, translatePoints(g.orig, p[0] - g.start[0], p[1] - g.start[1]), false);
    }
  }
  function up(ev: PointerEvent) {
    const g = gesture;
    gesture = null;
    if (!g) return;
    if (g.type === 'item') {
      if (g.moved) {
        const p = norm(ev);
        onpoints(g.kind, g.id, translatePoints(g.orig, p[0] - g.start[0], p[1] - g.start[1]), true);
      }
      return;
    }
    if (g.moved) return; // it was a pan
    if (tool === 'select') onselect(null);
    else onclickmap(norm(ev));
  }

  // ---- keyboard ----
  function itemKey(ev: KeyboardEvent, kind: ItemKind, id: string) {
    if (ev.key === 'Enter' || ev.key === ' ') {
      if (tool !== 'select') return;
      ev.preventDefault(); ev.stopPropagation();
      onselect({ kind, id });
      return;
    }
    const isSel = selected?.kind === kind && selected.id === id;
    const d = arrowDelta(ev.key, ev.shiftKey, view.zoom);
    if (!d || !isSel || tool !== 'select') return; // not selected: arrows pan the map instead
    const orig = pointsOf(kind, id);
    if (!orig) return;
    ev.preventDefault(); ev.stopPropagation();
    onpoints(kind, id, translatePoints(orig, d[0], d[1]), false);
  }
  function canvasKey(ev: KeyboardEvent) {
    if (ev.target !== svg) return;
    if (ev.key === '+' || ev.key === '=') { ev.preventDefault(); view = zoomAt(view, aspect, 1.25); }
    else if (ev.key === '-' || ev.key === '_') { ev.preventDefault(); view = zoomAt(view, aspect, 1 / 1.25); }
    else if (ev.key === '0') { ev.preventDefault(); view = { zoom: 1, cx: aspect / 2, cy: 0.5 }; }
    else if (ev.key === 'Enter' || ev.key === 'Escape') {
      if (tool !== 'select') { ev.preventDefault(); ontoolkey(ev.key); }
    } else {
      const d = arrowDelta(ev.key, ev.shiftKey);
      if (d) { ev.preventDefault(); view = panBy(view, aspect, Math.sign(d[0]) * (ev.shiftKey ? 0.4 : 0.1), Math.sign(d[1]) * (ev.shiftKey ? 0.4 : 0.1)); }
    }
  }

  const isSel = (k: ItemKind, id: string) => selected?.kind === k && selected.id === id;
  const pinLabel = (p: MapPin) => `${p.label}, pin${isSel('pin', p.id) ? ', selected' : ''}`;
  const regionLabel = (r: MapRegion) => `${r.label}, region${isSel('region', r.id) ? ', selected' : ''}`;
  const pathLabel = (p: MapPath) => `${p.label || 'Unnamed'}, ${p.kind}${isSel('path', p.id) ? ', selected' : ''}`;
  const dash = (d: string) => (d ? d : undefined);
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
<svg bind:this={svg} bind:clientWidth={w} bind:clientHeight={h} class="canvas" class:drawing={tool !== 'select'}
     viewBox="{box.x} {box.y} {box.w} {box.h}" preserveAspectRatio="xMidYMid meet" role="application" tabindex="0"
     aria-label="Map canvas. Plus and minus zoom, arrow keys pan, Enter on an item selects it."
     aria-roledescription="map"
     onpointerdown={downBackground} onpointermove={move} onpointerup={up} onpointercancel={() => (gesture = null)}
     onkeydown={canvasKey}>
  {#if imageUrl}
    <image href={imageUrl} x="0" y="0" width={aspect} height="1" preserveAspectRatio="none">
      <title>{imageAlt}</title>
    </image>
  {:else}
    <rect x="0" y="0" width={aspect} height="1" class="blank" />
    {#each [0.25, 0.5, 0.75] as g (g)}
      <line x1={g * aspect} y1="0" x2={g * aspect} y2="1" class="grid" />
      <line x1="0" y1={g} x2={aspect} y2={g} class="grid" />
    {/each}
  {/if}
  <rect x="0" y="0" width={aspect} height="1" class="frame" />

  {#each regions as r (r.id)}
    {@const c = polygonCentroid(r.points)}
    {@const col = safeColor(r.fill)}
    <g class="item region" class:selected={isSel('region', r.id)} tabindex="0" role="button" aria-label={regionLabel(r)}
       aria-pressed={isSel('region', r.id)} onpointerdown={(e) => downItem(e, 'region', r.id)} onkeydown={(e) => itemKey(e, 'region', r.id)}>
      <polygon points={svgPoints(r.points, aspect)} class="shape" style="--c: {col}" vector-effect="non-scaling-stroke" />
      <text x={c[0] * aspect} y={c[1]} class="label" text-anchor="middle" style="font-size: {px(13)}px; stroke-width: {px(4)}px">{r.label}</text>
    </g>
  {/each}

  {#each paths as p (p.id)}
    {@const st = PATH_STYLE[p.kind]}
    {@const m = pathMidpoint(p.points)}
    {@const col = safeColor(p.style, 'var(--fg)')}
    <g class="item path" class:selected={isSel('path', p.id)} tabindex="0" role="button" aria-label={pathLabel(p)}
       aria-pressed={isSel('path', p.id)} onpointerdown={(e) => downItem(e, 'path', p.id)} onkeydown={(e) => itemKey(e, 'path', p.id)}>
      <polyline points={svgPoints(p.points, aspect)} class="hit" vector-effect="non-scaling-stroke" />
      <polyline points={svgPoints(p.points, aspect)} class="halo-line" vector-effect="non-scaling-stroke"
                style="stroke-width: {st.width + 3}px" stroke-linecap={st.cap} stroke-dasharray={dash(st.dash)} />
      <polyline points={svgPoints(p.points, aspect)} class="line" vector-effect="non-scaling-stroke"
                style="--c: {col}; stroke-width: {st.width}px" stroke-linecap={st.cap} stroke-dasharray={dash(st.dash)} />
      {#if p.label}
        <text x={m[0] * aspect} y={m[1] - px(6)} class="label" text-anchor="middle" style="font-size: {px(12)}px; stroke-width: {px(4)}px">{p.label}</text>
      {/if}
    </g>
  {/each}

  {#each pins as p (p.id)}
    <g class="item pin" class:selected={isSel('pin', p.id)} tabindex="0" role="button" aria-label={pinLabel(p)}
       aria-pressed={isSel('pin', p.id)} transform="translate({p.x * aspect} {p.y}) scale({upp})"
       onpointerdown={(e) => downItem(e, 'pin', p.id)} onkeydown={(e) => itemKey(e, 'pin', p.id)}>
      <circle r="15" class="hit" />
      <path d={iconPath(p.icon)} class="shape" fill-rule="evenodd" />
      <text x="13" y="4" class="label" style="font-size: 13px; stroke-width: 4px">{p.label}</text>
    </g>
  {/each}

  {#if selected}
    {@const pts = selected.kind === 'pin' ? null : pointsOf(selected.kind, selected.id)}
    {#if pts}
      {#each pts as q, i (i)}
        <rect x={q[0] * aspect - px(4)} y={q[1] - px(4)} width={px(8)} height={px(8)} class="vertex" />
      {/each}
    {/if}
  {/if}

  {#if draft.length}
    <polyline points={svgPoints(draft, aspect)} class="draft" vector-effect="non-scaling-stroke" />
    {#each draft as q, i (i)}
      <circle cx={q[0] * aspect} cy={q[1]} r={px(5)} class="draft-pt" />
    {/each}
  {/if}
</svg>

<style>
  .canvas { width: 100%; height: 100%; display: block; background: var(--surface); touch-action: none; cursor: grab; user-select: none; }
  .canvas.drawing { cursor: crosshair; }
  .canvas:focus-visible { outline: 3px solid var(--accent); outline-offset: -3px; }
  .blank { fill: var(--bg); }
  .grid { stroke: var(--divider); stroke-width: 1px; vector-effect: non-scaling-stroke; }
  .frame { fill: none; stroke: var(--divider); stroke-width: 1px; vector-effect: non-scaling-stroke; pointer-events: none; }
  .item { cursor: pointer; }
  .item:focus-visible { outline: none; }
  .hit { fill: transparent; stroke: transparent; stroke-width: 14px; pointer-events: stroke; }
  .pin .hit { pointer-events: all; stroke: none; }
  .shape { fill: color-mix(in srgb, var(--c, var(--accent)) 28%, transparent); stroke: var(--c, var(--accent)); stroke-width: 2px; stroke-linejoin: round; }
  .pin .shape { fill: var(--accent); stroke: var(--bg); stroke-width: 2px; }
  .pin.selected .shape, .pin:focus-visible .shape { stroke: var(--fg); stroke-width: 3.5px; }
  .region.selected .shape, .region:focus-visible .shape { stroke: var(--fg); stroke-width: 3.5px; stroke-dasharray: 6 3; }
  .halo-line { fill: none; stroke: var(--bg); opacity: 0.85; stroke-linejoin: round; pointer-events: none; }
  .line { fill: none; stroke: var(--c, var(--fg)); stroke-linejoin: round; pointer-events: none; }
  .path.selected .line, .path:focus-visible .line { stroke: var(--accent); }
  .path.selected .halo-line, .path:focus-visible .halo-line { stroke: var(--fg); opacity: 1; }
  .label { fill: var(--fg); font-weight: 600; paint-order: stroke; stroke: var(--bg); stroke-linejoin: round; pointer-events: none; }
  .vertex { fill: var(--bg); stroke: var(--fg); stroke-width: 1.5px; vector-effect: non-scaling-stroke; pointer-events: none; }
  .draft { fill: none; stroke: var(--accent); stroke-width: 2px; stroke-dasharray: 5 4; pointer-events: none; }
  .draft-pt { fill: var(--accent); stroke: var(--bg); stroke-width: 1.5px; vector-effect: non-scaling-stroke; pointer-events: none; }
</style>
