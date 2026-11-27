<script lang="ts">
  import { onDestroy } from 'svelte';
  import { goto } from '$app/navigation';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import {
    NODE_COLOR_VAR, NODE_SHAPE, edgeGeometry, edgeSentence, edgeText, filterGraph, layoutInput, makeSimulation,
    nodeRadius, parallelIndex, presentTypes, shapePath, sliderAsOf, spanText, isMultiBook
  } from '$lib/graph';
  import { ENTRY_TYPES, typeLabel } from '$lib/world';
  import type { Simulation } from 'd3-force';
  import type { LayoutLink, LayoutNode } from '$lib/graph';
  import type { EdgeSource, EntryType, Graph, WorldChapter } from '$lib/types';

  const W = 900, H = 600;
  const worldId = $derived(manuscript.book?.world_id ?? null);

  let chapters = $state<WorldChapter[]>([]);
  let slider = $state(0);
  let raw = $state<Graph>({ nodes: [], edges: [] });
  let loaded = $state(false);
  let error = $state<string | null>(null);
  let view = $state<'graph' | 'list'>('graph');
  let hiddenTypes = $state<EntryType[]>([]);
  let sources = $state<EdgeSource[]>(['relationship', 'membership']);

  const asOf = $derived(sliderAsOf(chapters, slider));
  const present = $derived(presentTypes(raw, ENTRY_TYPES.map((t) => t.type)));
  const graph = $derived(filterGraph(raw, {
    types: new Set(ENTRY_TYPES.map((t) => t.type).filter((t) => !hiddenTypes.includes(t))),
    sources: new Set(sources)
  }));
  const nodeById = $derived(new Map(graph.nodes.map((n) => [n.id, n])));
  const chapterById = $derived(new Map(chapters.map((c) => [c.id, c])));
  const multiBook = $derived(isMultiBook(chapters));
  const parallel = $derived(parallelIndex(graph.edges));

  // ---- data ----
  $effect(() => {
    if (!worldId) return;
    data.listWorldChapters(worldId).then((c) => (chapters = c), (e) => (error = String(e)));
  });
  $effect(() => {
    const w = worldId, at = asOf.id;
    if (!w) return;
    data.getGraph(w, at).then(
      (g) => { raw = g; loaded = true; error = null; },
      (e) => (error = String(e))
    );
  });

  // ---- layout: settled synchronously; the simulation only wakes briefly while a node is dragged ----
  let simNodes = $state.raw<LayoutNode[]>([]);
  let simLinks: LayoutLink[] = [];
  let sim: Simulation<LayoutNode, LayoutLink> | null = null;
  const pos = $derived(new Map(simNodes.map((n) => [n.id, n])));
  const radius = $derived(new Map(graph.nodes.map((n) => [n.id, nodeRadius(n.degree)])));
  let lastKey = '';

  function stopSim() { sim?.stop(); sim = null; }
  onDestroy(stopSim);

  $effect(() => {
    // Re-layout only when the set of nodes/edges changes (not on unrelated state).
    const g = graph;
    const key = g.nodes.map((n) => n.id).join(',') + '|' + g.edges.map((e) => e.id).join(',');
    if (key === lastKey) return;
    lastKey = key;
    stopSim();
    const input = layoutInput(g);
    // Start from previous positions so a slider move doesn't reshuffle the picture.
    const before = new Map(simNodes.map((n) => [n.id, n]));
    for (const n of input.nodes) { const b = before.get(n.id); if (b) { n.x = b.x; n.y = b.y; } }
    const s = makeSimulation(input.nodes, input.links, W, H);
    const fresh = input.nodes.some((n) => !before.has(n.id));
    if (fresh) {
      const ticks = Math.ceil(Math.log(s.alphaMin()) / Math.log(1 - s.alphaDecay()));
      for (let i = 0; i < ticks; i++) s.tick();
    }
    simNodes = input.nodes;
    simLinks = input.links;
    sim = s;
  });

  // ---- mouse dragging (optional; every node is also reachable and openable by keyboard) ----
  let svg: SVGSVGElement | undefined = $state();
  let drag: { id: string; moved: boolean; startX: number; startY: number } | null = null;

  function toSvg(ev: PointerEvent) {
    const pt = svg!.createSVGPoint();
    pt.x = ev.clientX; pt.y = ev.clientY;
    const p = pt.matrixTransform(svg!.getScreenCTM()!.inverse());
    return { x: p.x, y: p.y };
  }
  function down(ev: PointerEvent, id: string) {
    if (ev.button !== 0) return;
    (ev.currentTarget as Element).setPointerCapture(ev.pointerId);
    drag = { id, moved: false, startX: ev.clientX, startY: ev.clientY };
  }
  function move(ev: PointerEvent) {
    if (!drag || !sim) return;
    if (!drag.moved && Math.hypot(ev.clientX - drag.startX, ev.clientY - drag.startY) < 4) return;
    drag.moved = true;
    const n = simNodes.find((x) => x.id === drag!.id);
    if (!n) return;
    const p = toSvg(ev);
    n.fx = p.x; n.fy = p.y;
    // Short, self-stopping nudge so neighbours make room; d3's timer ends when alpha decays.
    sim.on('tick', () => (simNodes = [...simNodes])).alpha(0.25).restart();
  }
  function up(id: string) {
    const d = drag;
    drag = null;
    if (d && !d.moved) void openEntry(id);
    // a dragged node stays where it was dropped
  }
  const openEntry = (id: string) => goto(`/world?entry=${id}`);
  function nodeKey(ev: KeyboardEvent, id: string) {
    if (ev.key === 'Enter' || ev.key === ' ') { ev.preventDefault(); void openEntry(id); }
  }

  const toggle = <T,>(list: T[], v: T) => (list.includes(v) ? list.filter((x) => x !== v) : [...list, v]);
  const rowSpan = (s: string | null, e: string | null) => spanText(s, e, chapterById, multiBook);
</script>

<main>
  <h2>Connections</h2>

  <div class="controls">
    <div class="slider">
      <label for="asof">Story point</label>
      <input id="asof" type="range" min="0" max={chapters.length} step="1" bind:value={slider}
             disabled={chapters.length === 0} aria-valuetext={asOf.label} />
      <div class="current" aria-live="polite" aria-atomic="true">{asOf.label}</div>
      <button type="button" onclick={() => (slider = 0)} disabled={slider === 0}>Whole story</button>
    </div>

    <fieldset>
      <legend>Show</legend>
      {#each ENTRY_TYPES.filter((t) => present.includes(t.type) || hiddenTypes.includes(t.type)) as t (t.type)}
        <label class="chk"><input type="checkbox" checked={!hiddenTypes.includes(t.type)}
               onchange={() => (hiddenTypes = toggle(hiddenTypes, t.type))} /> {t.plural}</label>
      {/each}
    </fieldset>

    <fieldset>
      <legend>Connections</legend>
      <label class="chk"><input type="checkbox" checked={sources.includes('relationship')}
             onchange={() => (sources = toggle(sources, 'relationship'))} /> Relationships</label>
      <label class="chk"><input type="checkbox" checked={sources.includes('membership')}
             onchange={() => (sources = toggle(sources, 'membership'))} /> Memberships</label>
    </fieldset>

    <div class="tabs" role="group" aria-label="View">
      <button type="button" aria-pressed={view === 'graph'} onclick={() => (view = 'graph')}>Graph</button>
      <button type="button" aria-pressed={view === 'list'} onclick={() => (view = 'list')}>List</button>
    </div>
  </div>

  {#if error}<div class="err" role="alert">{error}</div>{/if}

  <p class="summary" role="status">
    {graph.nodes.length} {graph.nodes.length === 1 ? 'entry' : 'entries'}, {graph.edges.length}
    {graph.edges.length === 1 ? 'connection' : 'connections'}. {asOf.label}.
  </p>

  {#if loaded && graph.edges.length === 0}
    <p class="empty">No connections to show. Add relationships and group memberships on an entry in the World view{raw.edges.length ? ', or relax the filters' : ''}.</p>
  {:else if view === 'graph'}
    <ul class="legend" aria-label="Legend">
      {#each present as t (t)}
        <li>
          <svg width="22" height="22" viewBox="-12 -12 24 24" aria-hidden="true">
            <path d={shapePath(NODE_SHAPE[t], 9)} class="shape" style="--c: var({NODE_COLOR_VAR[t]})" />
          </svg>
          {typeLabel(t)}
        </li>
      {/each}
      <li><span aria-hidden="true">→</span> one-way &nbsp; <span aria-hidden="true">—</span> mutual &nbsp; dashed = membership</li>
    </ul>
    <p class="hint">Click or press Enter on an entry to open it. Drag to rearrange (optional). The List view shows the same connections as a table.</p>
    <svg bind:this={svg} viewBox="0 0 {W} {H}" role="group" aria-label="Connection graph. The List view has the same information as a table.">
      <defs>
        <marker id="arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto">
          <path d="M0,0L10,5L0,10Z" class="arrowhead" />
        </marker>
      </defs>
      {#each graph.edges as e (e.id)}
        {@const a = pos.get(e.from)}
        {@const b = pos.get(e.to)}
        {#if a && b}
          {@const p = parallel.get(e.id)}
          {@const geo = edgeGeometry(a, b, radius.get(e.from) ?? 12, radius.get(e.to) ?? 12, p?.index, p?.count)}
          <g class="edge" class:membership={e.source === 'membership'}>
            <title>{edgeSentence(e, nodeById)}</title>
            <path d={geo.path} fill="none" marker-end={e.directional ? 'url(#arrow)' : undefined} />
            <text x={geo.labelX} y={geo.labelY} text-anchor="middle" class="elabel">{edgeText(e)}</text>
          </g>
        {/if}
      {/each}
      {#each graph.nodes as n (n.id)}
        {@const p = pos.get(n.id)}
        {#if p}
          {@const r = radius.get(n.id) ?? 12}
          <g class="node" transform="translate({p.x},{p.y})" tabindex="0" role="link"
             aria-label="{n.name}, {typeLabel(n.type)}, {n.degree} {n.degree === 1 ? 'connection' : 'connections'}. Open entry"
             onpointerdown={(ev) => down(ev, n.id)} onpointermove={move} onpointerup={() => up(n.id)}
             onkeydown={(ev) => nodeKey(ev, n.id)}>
            <path d={shapePath(NODE_SHAPE[n.type], r)} class="shape" class:open={NODE_SHAPE[n.type] === 'ring'}
                  style="--c: var({NODE_COLOR_VAR[n.type]})" />
            <text y={r + 14} text-anchor="middle" class="nlabel">{n.name}</text>
          </g>
        {/if}
      {/each}
    </svg>
  {:else}
    <table>
      <caption class="sr">Connections {asOf.label.toLowerCase()}</caption>
      <thead>
        <tr><th scope="col">From</th><th scope="col">Connection</th><th scope="col">To</th><th scope="col">Type</th><th scope="col">When</th></tr>
      </thead>
      <tbody>
        {#each graph.edges as e (e.id)}
          <tr>
            <th scope="row"><button type="button" class="link" onclick={() => openEntry(e.from)}>{nodeById.get(e.from)?.name}</button></th>
            <td>{e.directional ? '→' : '↔'} {edgeText(e)}{e.label && e.label !== e.kind ? ` (${e.kind.replace(/_/g, ' ')})` : ''}</td>
            <td><button type="button" class="link" onclick={() => openEntry(e.to)}>{nodeById.get(e.to)?.name}</button></td>
            <td>{e.source === 'membership' ? 'Membership' : 'Relationship'}</td>
            <td>{rowSpan(e.start_chapter_id, e.end_chapter_id)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</main>

<style>
  main { flex: 1; min-width: 0; overflow: auto; padding: 1rem 1.25rem 2rem; }
  h2 { margin: 0 0 0.75rem; font-size: 1.1rem; }
  .controls { display: flex; flex-wrap: wrap; gap: 1rem 1.5rem; align-items: flex-start; }
  .slider { display: flex; flex-direction: column; gap: 0.25rem; min-width: 18rem; flex: 1; max-width: 32rem; }
  .slider label { font-size: 0.8rem; color: var(--muted); }
  .slider input { width: 100%; accent-color: var(--accent); }
  .current { font-weight: 600; min-height: 1.4em; }
  fieldset { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); display: flex; flex-direction: column; gap: calc(0.15rem * var(--density)); padding: calc(0.4rem * var(--density)) calc(0.7rem * var(--density)); }
  legend { font-size: 0.8rem; color: var(--muted); padding: 0 0.3rem; }
  .chk { display: flex; gap: 0.35rem; align-items: center; font-size: 0.9rem; }
  .tabs { display: flex; gap: 0.25rem; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.5; cursor: not-allowed; }
  .tabs button[aria-pressed='true'] { background: var(--accent-soft); border-color: var(--accent); }
  .summary, .hint, .empty { color: var(--muted); font-size: 0.85rem; }
  .legend { list-style: none; display: flex; flex-wrap: wrap; gap: 0.25rem 1rem; padding: 0; margin: 0.5rem 0; font-size: 0.85rem; }
  .legend li { display: flex; align-items: center; gap: 0.3rem; }
  svg { width: 100%; max-height: 70vh; background: var(--surface); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); touch-action: none; }
  .shape { fill: color-mix(in srgb, var(--c) 30%, var(--bg)); stroke: var(--c); stroke-width: 2.5; }
  .shape.open { fill: var(--bg); stroke-dasharray: 3 2; }
  .node { cursor: grab; }
  .node:focus-visible { outline: none; }
  .node:focus-visible .shape { stroke: var(--fg); stroke-width: 4; }
  .nlabel { fill: var(--fg); font-size: 13px; font-weight: 600; paint-order: stroke; stroke: var(--surface); stroke-width: 4px; stroke-linejoin: round; user-select: none; }
  .edge path { stroke: var(--muted); stroke-width: 1.6; }
  .edge.membership path { stroke-dasharray: 6 4; }
  .elabel { fill: var(--muted); font-size: 11px; paint-order: stroke; stroke: var(--surface); stroke-width: 3px; stroke-linejoin: round; pointer-events: none; }
  .arrowhead { fill: var(--muted); }
  table { border-collapse: collapse; width: 100%; margin-top: 0.5rem; }
  th, td { text-align: left; padding: 0.4rem 0.6rem; border-bottom: 1px solid var(--divider); font-size: 0.9rem; font-weight: normal; }
  thead th { font-weight: 600; color: var(--muted); font-size: 0.8rem; }
  tbody th { font-weight: 600; }
  .link { background: none; border: none; padding: 0; color: var(--accent); text-decoration: underline; text-align: left; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.75rem; border-radius: var(--radius); margin: 0.5rem 0; }
</style>
