<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { goto } from '$app/navigation';
  import { data } from '$lib/data';
  import { thumbUrl } from '$lib/assets';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import PanZoomCanvas from '$lib/components/PanZoomCanvas.svelte';
  import {
    NODE_COLOR_VAR, NODE_SHAPE, edgeGeometry, edgeSentence, edgeText, filterGraph, layoutInput, makeSimulation, bestLayout, seedNewNodes, focusSets, layoutSize,
    nodeRadius, parallelIndex, presentTypes, shapePath, sliderAsOf, spanText, isMultiBook
  } from '$lib/graph';
  import { visibleRect } from '$lib/boards';
  import type { Size, View } from '$lib/boards';
  import { createLayoutSaver, createNodeDrag, fitRect, keyMove, moveSentence, pointsBounds, positionMap } from '$lib/viewLayout';
  import type { Pos } from '$lib/viewLayout';
  import { ENTRY_TYPES, typeLabel } from '$lib/world';
  import type { Simulation } from 'd3-force';
  import type { LayoutLink, LayoutNode } from '$lib/graph';
  import type { EdgeSource, EntryType, Graph, WorldChapter } from '$lib/types';

  const worldId = $derived(manuscript.book?.world_id ?? null);

  let chapters = $state<WorldChapter[]>([]);
  let slider = $state(0);
  let raw = $state<Graph>({ nodes: [], edges: [] });
  let loaded = $state(false);
  let error = $state<string | null>(null);
  let view = $state<'graph' | 'list'>('graph');
  let hiddenTypes = $state<EntryType[]>([]);
  let sources = $state<EdgeSource[]>(['relationship', 'membership']);
  let announce = $state('');
  let groupByType = $state(true);
  let focusId = $state<string | null>(null);
  let hoverId = $state<string | null>(null);
  /** The edge under the pointer; only edges that are showing their label have the label in the page at all. */
  let hoverEdge = $state<string | null>(null);
  /** The entry that has keyboard focus. Kept apart from `hoverId` so the pointer leaving one never clears the other. */
  let kbdId = $state<string | null>(null);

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
  const focus = $derived(focusSets(graph, focusId));
  const focusEdges = $derived(focus ? graph.edges.filter((e) => focus.edges.has(e.id)) : []);
  $effect(() => { if (focusId !== null && !focus) { focusId = null; announce = 'Focus cleared'; } });

  // Portrait display URLs (small copies, not the original files), fetched once per asset id and kept across filter/slider
  // changes. They start only once the graph has been laid out, so the shapes appear first and portraits fill in after.
  // A failure just leaves the plain shape.
  let portraits = $state<Record<string, string>>({});
  const requested = new Set<string>();
  $effect(() => {
    if (!simNodes.length) return;
    for (const n of raw.nodes) {
      const a = n.profile_asset_id;
      if (!a || requested.has(a)) continue;
      requested.add(a);
      thumbUrl(a).then((u) => { portraits[a] = u; }, () => {});
    }
  });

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

  // ---- pinned positions: a dragged or keyboard-moved node stays where it was put, and is saved ----
  let pins = $state.raw(new Map<string, Pos>());
  let pinsLoaded = $state(false);
  let pinsWorld: string | null = null;
  // Memory-only undo for "Release pins". Anything else that changes the saved layout bumps the epoch and drops it.
  let undoRelease = $state<{ world: string; pins: Map<string, Pos> } | null>(null);
  let layoutEpoch = 0;
  let releaseBtn: HTMLButtonElement | undefined = $state();
  let undoBtn: HTMLButtonElement | undefined = $state();
  $effect(() => {
    const w = worldId;
    if (!w) return;
    let live = true;
    pinsLoaded = false;
    layoutEpoch++; undoRelease = null; // a different world's layout: nothing to undo
    data.listViewLayout(w, 'graph').then(
      (rows) => { if (live) { pins = positionMap(rows); pinsWorld = w; pinsLoaded = true; } },
      // positions that cannot be read just mean the automatic layout
      (e) => { if (live) { error = String(e); pinsWorld = w; pinsLoaded = true; } }
    );
    return () => { live = false; };
  });

  const saveFailed = (e: unknown) => { error = `Positions could not be saved (they will be retried): ${e}`; };
  const saver = createLayoutSaver(async (positions) => { if (pinsWorld) await data.saveViewLayout(pinsWorld, 'graph', positions); }, 400, saveFailed);
  async function flushSave() {
    try { await saver.flush(); } catch (e) { saveFailed(e); }
  }
  onMount(() => {
    window.addEventListener('beforeunload', flushSave);
    window.addEventListener('blur', flushSave);
    return () => { window.removeEventListener('beforeunload', flushSave); window.removeEventListener('blur', flushSave); };
  });

  // ---- layout: settled synchronously; the simulation only wakes briefly while a node is moved ----
  let simNodes = $state.raw<LayoutNode[]>([]);
  let simLinks: LayoutLink[] = [];
  let sim: Simulation<LayoutNode, LayoutLink> | null = null;
  // Snapshots, not the simulation's own (mutated) objects: a derived value that is the same object does not update
  // what depends on it, so edges would not follow a moving node.
  const pos = $derived(new Map(simNodes.map((n) => [n.id, { x: n.x, y: n.y }])));
  const radius = $derived(new Map(graph.nodes.map((n) => [n.id, nodeRadius(n.degree)])));
  let fitted = false; // false: the next layout is fitted to the view (first show, and every fresh layout)
  let lastKey = '';
  let lastGroup: boolean | null = null;

  function stopSim() { sim?.stop(); sim = null; }
  onDestroy(() => { stopSim(); void flushSave(); });

  /** Builds the simulation for `g`. `fresh` ignores where nodes are now (used to restore the automatic layout). */
  function buildLayout(g: Graph, fresh: boolean) {
    stopSim();
    const { width, height } = layoutSize(g.nodes.length);
    const types = new Map(g.nodes.map((n) => [n.id, n.type] as const));
    const opts = { types, groupByType };
    // Start from previous positions so a slider move doesn't reshuffle the picture.
    const before = fresh ? new Map<string, LayoutNode>() : new Map(simNodes.map((n) => [n.id, n]));
    let input: { nodes: LayoutNode[]; links: LayoutLink[] };
    if (!g.nodes.some((n) => before.has(n.id))) {
      input = bestLayout(g, width, height, pins, opts); // settled, with the fewest crossings of a few tries
      fitted = false; // a new arrangement: show all of it
      sim = makeSimulation(input.nodes, input.links, width, height, opts).alpha(0); // already at rest: a later nudge must not reshuffle it
    } else {
      input = layoutInput(g, pins);
      for (const n of input.nodes) {
        const b = before.get(n.id);
        if (b && !pins.has(n.id)) { n.x = b.x; n.y = b.y; }
      }
      // New nodes start beside a neighbour that is already on the canvas (or near the centre), not stacked at the corner.
      seedNewNodes(input.nodes, input.links, new Set(input.nodes.filter((n) => before.has(n.id) || pins.has(n.id)).map((n) => n.id)));
      const s = makeSimulation(input.nodes, input.links, width, height, opts);
      if (input.nodes.some((n) => !before.has(n.id))) {
        const ticks = Math.ceil(Math.log(s.alphaMin()) / Math.log(1 - s.alphaDecay()));
        for (let i = 0; i < ticks; i++) s.tick();
      }
      sim = s.alpha(0); // at rest, so a later nudge reheats from 0.2 and does not shift the others
    }
    simNodes = input.nodes;
    simLinks = input.links;
  }

  $effect(() => {
    // Re-layout only when the set of nodes/edges (or the grouping) changes, and once positions are known.
    const g = graph, grouped = groupByType;
    if (!pinsLoaded) return;
    const key = g.nodes.map((n) => n.id).join(',') + '|' + g.edges.map((e) => e.id).join(',') + '|' + grouped;
    if (key === lastKey) return;
    const regroup = lastGroup !== null && lastGroup !== grouped;
    lastKey = key;
    lastGroup = grouped;
    untrack(() => buildLayout(g, regroup));
  });

  /** A short wake-up so neighbours make room: it stops itself after SETTLE_TICKS, not when alpha has fully decayed (about 230 ticks, each one redrawing the graph). */
  const SETTLE_TICKS = 40;
  function reheat(alpha = 0.1) {
    const s = sim;
    if (!s) return;
    let ticks = 0;
    s.on('tick', () => {
      simNodes = [...simNodes];
      if (++ticks >= SETTLE_TICKS) { s.stop(); s.on('tick', null); }
    }).alpha(Math.max(s.alpha(), alpha)).restart();
  }

  // ---- moving: pointer drag and arrow keys end in the same place ----
  let canvas: ReturnType<typeof PanZoomCanvas> | undefined = $state();
  let stage = $state<View>({ zoom: 1, cx: 450, cy: 300 });
  const nodeAt = (id: string) => simNodes.find((n) => n.id === id);

  /** Moves a node and pins it. `settle: false` (mid-drag) moves only that node; the others make room once it is dropped. */
  function pinNode(id: string, x: number, y: number, settle = true) {
    const n = nodeAt(id);
    if (!n) return;
    layoutEpoch++; undoRelease = null;
    n.x = x; n.y = y; n.fx = x; n.fy = y; // fx/fy: the simulation leaves it where it was dropped
    pins = new Map(pins).set(id, { x, y });
    simNodes = [...simNodes];
    saver.set(id, x, y);
    if (settle) reheat();
  }

  // Pointer moves can arrive faster than the screen redraws; apply only the latest one per frame.
  let dragFrame = 0;
  let dragLatest: { id: string; x: number; y: number } | null = null;
  const dropDragFrame = () => { if (dragFrame) cancelAnimationFrame(dragFrame); dragFrame = 0; dragLatest = null; };
  onDestroy(dropDragFrame);

  const drag = createNodeDrag({
    pos: (id) => { const n = nodeAt(id); return n ? { x: n.x, y: n.y } : null; },
    zoom: () => stage.zoom,
    move: (id, x, y, commit) => {
      if (!commit) {
        dragLatest = { id, x, y };
        if (!dragFrame) dragFrame = requestAnimationFrame(() => {
          dragFrame = 0;
          const d = dragLatest;
          dragLatest = null;
          if (d) pinNode(d.id, d.x, d.y, false);
        });
        return;
      }
      dropDragFrame();
      pinNode(id, x, y);
      announce = moveSentence(nodeById.get(id)?.name ?? 'Entry', x, y);
      void flushSave();
    },
    click: (id) => setFocus(focusId === id ? null : id)
  });

  function setFocus(id: string | null) {
    focusId = id;
    const n = id === null ? null : nodeById.get(id);
    if (n) {
      const count = graph.edges.filter((e) => e.from === id || e.to === id).length;
      announce = `Focused on ${n.name}; ${count} ${count === 1 ? 'connection' : 'connections'} shown`;
    } else announce = 'Focus cleared';
  }

  const openEntry = (id: string) => goto(`/world?entry=${id}`);
  function nodeKey(ev: KeyboardEvent, id: string) {
    if (ev.target !== ev.currentTarget) return;
    if (ev.key === 'Enter') { ev.preventDefault(); void openEntry(id); return; }
    if (ev.key === ' ') { ev.preventDefault(); setFocus(focusId === id ? null : id); return; }
    if (ev.key === 'Escape') {
      ev.preventDefault();
      if (focusId !== null) setFocus(null); else canvas?.focusStage();
      return;
    }
    const n = nodeAt(id);
    const to = n && keyMove(ev.key, ev.shiftKey, n);
    if (to) {
      ev.preventDefault(); ev.stopPropagation();
      pinNode(id, to.x, to.y);
      announce = moveSentence(nodeById.get(id)?.name ?? 'Entry', to.x, to.y);
    }
  }
  /** Focus pans the stage to a node that is off screen. */
  function focused(id: string) {
    const n = nodeAt(id), size = canvas?.stageSize();
    if (!n || !size) return;
    const v = visibleRect(stage, size);
    if (n.x < v.x || n.y < v.y || n.x > v.x + v.w || n.y > v.y + v.h) stage = { ...stage, cx: n.x, cy: n.y };
  }

  // ---- reset ----
  async function releasePins() {
    const count = pins.size;
    if (!count || !pinsWorld) return;
    const world = pinsWorld, old = pins, epoch = ++layoutEpoch;
    undoRelease = null;
    saver.cancel();
    pins = new Map();
    buildLayout(graph, true); // the automatic layout again
    try {
      await data.resetViewLayout(world, 'graph');
      error = null;
      announce = `Released ${count} pinned ${count === 1 ? 'entry' : 'entries'}. Automatic layout restored.`;
      // Only when the rows really were cleared, and nothing else has touched the layout meanwhile.
      if (epoch === layoutEpoch && pinsWorld === world) {
        undoRelease = { world, pins: old };
        announce += ' Press Undo release or Ctrl+Z to restore them.';
        await tick();
        // the Release button is disabled now; keep keyboard focus on something live
        if (undoBtn && (document.activeElement === releaseBtn || document.activeElement === document.body)) undoBtn.focus();
      }
    } catch (e) {
      error = `The saved positions could not be cleared: ${e}`;
    }
  }

  async function undoReleasePins() {
    const u = undoRelease;
    if (!u || u.world !== pinsWorld) return;
    layoutEpoch++; undoRelease = null;
    pins = new Map(u.pins);
    buildLayout(graph, false); // pinned entries go back where they were; the rest stay put
    const count = u.pins.size;
    announce = `Restored ${count} pinned ${count === 1 ? 'entry' : 'entries'}`;
    const ae = document.activeElement;
    const lostFocus = !ae || ae === document.body || ae === undoBtn;
    await tick();
    if (lostFocus) releaseBtn?.focus(); // the Undo button has just gone
    // Saved directly, in batches the backend accepts: the shared saver gives up on an oversized batch.
    saver.cancel();
    const positions = [...u.pins].map(([node_key, p]) => ({ node_key, x: p.x, y: p.y }));
    try {
      for (let i = 0; i < positions.length; i += 500) await data.saveViewLayout(u.world, 'graph', positions.slice(i, i + 500));
    } catch (e) {
      error = `The restored positions could not be saved: ${e}`;
    }
  }

  const NON_TEXT_INPUT = new Set(['range', 'checkbox', 'radio', 'button', 'submit', 'reset', 'color', 'file', 'image']);
  function onWindowKey(ev: KeyboardEvent) {
    if (!undoRelease || ev.defaultPrevented || ev.altKey || ev.shiftKey || !(ev.ctrlKey || ev.metaKey) || (ev.code !== 'KeyZ' && ev.key.toLowerCase() !== 'z')) return;
    const t = ev.target;
    if (t instanceof HTMLElement && (t.isContentEditable || t.tagName === 'TEXTAREA' ||
        (t instanceof HTMLInputElement && !NON_TEXT_INPUT.has(t.type)))) return;
    ev.preventDefault();
    void undoReleasePins();
  }

  // The whole graph on first show, and on the Fit button.
  const fitGraph = (size: Size): View =>
    fitRect(pointsBounds(simNodes.map((n) => ({ x: n.x, y: n.y })), 44), size, 24, 1.5);
  $effect(() => {
    if (canvas && simNodes.length && !fitted) { fitted = true; void tick().then(() => canvas?.fitAll()); }
  });

  const toggle = <T,>(list: T[], v: T) => (list.includes(v) ? list.filter((x) => x !== v) : [...list, v]);
  const rowSpan = (s: string | null, e: string | null) => spanText(s, e, chapterById, multiBook);
</script>

<svelte:window onkeydown={onWindowKey} />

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

    <fieldset>
      <legend>Layout</legend>
      <label class="chk"><input type="checkbox" bind:checked={groupByType} /> Group by type</label>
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
  <div class="sr moves" role="status" aria-live="polite" aria-atomic="true">{announce}</div>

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
      <li><span aria-hidden="true">→</span> one-way &nbsp; <span aria-hidden="true">—</span> mutual &nbsp; dashed = membership &nbsp; dot = pinned in place</li>
    </ul>
    <p class="hint">
      Tab to an entry; Space or click focuses it and shows its connections; Enter or double-click opens it; the arrow keys move it (Shift for larger steps; Esc clears the focus, or leaves the entry when nothing is focused).
      Drag an entry to pin it where you drop it; drag the background to pan; the mouse wheel, pinch, the buttons or + and − zoom.
      The List view shows the same connections as a table.
    </p>
    <PanZoomCanvas bind:this={canvas} bind:view={stage} fit={fitGraph} onbackground={() => { if (focusId !== null) setFocus(null); }}
                   label="Connection graph. Tab moves between entries; arrow keys move the focused entry, Shift for larger steps; Space or click focuses an entry and shows its connections; Enter or double-click opens it. With the canvas focused, arrow keys pan and plus, minus and 0 zoom. The List view has the same information as a table.">
      {#snippet actions()}
        <button type="button" bind:this={releaseBtn} onclick={releasePins} disabled={pins.size === 0}>Release pins{pins.size ? ` (${pins.size})` : ''}</button>
        {#if undoRelease}
          <button type="button" bind:this={undoBtn} onclick={undoReleasePins} aria-label="Undo release">Undo</button>
        {/if}
      {/snippet}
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
          {@const hot = !!focus?.edges.has(e.id)}
          {@const showLabel = hot || hoverEdge === e.id || (!focus && ((hoverId !== null && (e.from === hoverId || e.to === hoverId)) || (kbdId !== null && (e.from === kbdId || e.to === kbdId))))}
          <!-- svelte-ignore a11y_no_static_element_interactions -- hover only reveals the label sooner; the <title>, the focus bar and the List view carry the same text -->
          <g class="edge" class:membership={e.source === 'membership'} class:hot class:dim={!!focus && !hot}
             class:showlabel={showLabel}
             onpointerenter={() => (hoverEdge = e.id)} onpointerleave={() => { if (hoverEdge === e.id) hoverEdge = null; }}>
            <title>{edgeSentence(e, nodeById)}</title>
            <path d={geo.path} fill="none" marker-end={e.directional ? 'url(#arrow)' : undefined} />
            {#if showLabel}<text x={geo.labelX} y={geo.labelY} text-anchor="middle" class="elabel">{edgeText(e)}</text>{/if}
          </g>
        {/if}
      {/each}
      {#each graph.nodes as n (n.id)}
        {@const p = pos.get(n.id)}
        {#if p}
          {@const r = radius.get(n.id) ?? 12}
          {@const pinned = pins.has(n.id)}
          <g class="node" class:dim={!!focus && !focus.nodes.has(n.id)} data-node={n.id} transform="translate({p.x},{p.y})" tabindex="0" role="link"
             aria-label="{n.name}, {typeLabel(n.type)}, {n.degree} {n.degree === 1 ? 'connection' : 'connections'}{focusId === n.id ? ', focused' : ''}{pinned ? ', pinned in place' : ''}. Press Space to focus its connections, Enter to open the entry, arrow keys to move it"
             onpointerdown={(ev) => drag.down(ev, n.id)} onpointermove={drag.move} onpointerup={drag.up} onpointercancel={drag.cancel}
             ondblclick={() => void openEntry(n.id)}
             onpointerenter={() => (hoverId = n.id)} onpointerleave={() => (hoverId = null)} onblur={() => { if (kbdId === n.id) kbdId = null; }}
             onfocus={() => { kbdId = n.id; focused(n.id); }} onkeydown={(ev) => nodeKey(ev, n.id)}>
            <path d={shapePath(NODE_SHAPE[n.type], r)} class="shape" class:open={NODE_SHAPE[n.type] === 'ring'}
                  style="--c: var({NODE_COLOR_VAR[n.type]})" />
            {#if n.profile_asset_id && portraits[n.profile_asset_id]}
              {@const ext = r * 1.2}
              <clipPath id="clip-{n.id}"><path d={shapePath(NODE_SHAPE[n.type], r)} /></clipPath>
              <image href={portraits[n.profile_asset_id]} x={-ext} y={-ext} width={ext * 2} height={ext * 2}
                     preserveAspectRatio="xMidYMid slice" clip-path="url(#clip-{n.id})" pointer-events="none" aria-hidden="true" />
              <path d={shapePath(NODE_SHAPE[n.type], r)} class="shape outline" class:open={NODE_SHAPE[n.type] === 'ring'} style="--c: var({NODE_COLOR_VAR[n.type]})" />
            {/if}
            {#if pinned}<circle class="pin" cx={r * 0.75} cy={-r * 0.75} r="4" aria-hidden="true" />{/if}
            <text y={r + 14} text-anchor="middle" class="nlabel">{n.name}</text>
          </g>
        {/if}
      {/each}
    </PanZoomCanvas>
    {#if focus && focusId}
      <div class="focusbar" role="region" aria-label="Focused entry">
        <span>Focused: <strong>{nodeById.get(focusId)?.name}</strong></span>
        <button type="button" onclick={() => void openEntry(focusId!)}>Open entry</button>
        <button type="button" onclick={() => setFocus(null)}>Clear focus</button>
        <ul>
          {#each focusEdges as e (e.id)}<li>{edgeSentence(e, nodeById)}</li>{/each}
        </ul>
      </div>
    {/if}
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
  .shape { fill: color-mix(in srgb, var(--c) 30%, var(--bg)); stroke: var(--c); stroke-width: 2.5; }
  .shape.outline { fill: none; pointer-events: none; }
  .shape.open { fill: var(--bg); stroke-dasharray: 3 2; }
  .shape.outline.open { fill: none; }
  .pin { fill: var(--fg); stroke: var(--surface); stroke-width: 1.5; pointer-events: none; }
  .node { cursor: grab; }
  .node:focus-visible { outline: none; }
  .node:focus-visible .shape { stroke: var(--fg); stroke-width: 4; }
  .nlabel { fill: var(--fg); font-size: 13px; font-weight: 600; paint-order: stroke; stroke: var(--surface); stroke-width: 4px; stroke-linejoin: round; user-select: none; }
  .edge path { stroke: var(--muted); stroke-width: 1.6; }
  .edge.membership path { stroke-dasharray: 6 4; }
  .node, .edge { transition: opacity 0.15s; }
  .node.dim { opacity: 0.15; }
  .node.dim:hover, .node.dim:focus-visible { opacity: 1; }
  .edge.dim { opacity: 0.1; }
  .edge.dim:hover { opacity: 1; }
  .edge.hot path { stroke-width: 2.6; }
  .focusbar { display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem 0.75rem; padding: 0.4rem 0.75rem; margin: 0.5rem 0; border: 1px solid var(--accent); background: var(--accent-soft); border-radius: var(--radius); font-size: 0.9rem; }
  .focusbar ul { flex-basis: 100%; margin: 0; padding-left: 1.2rem; max-height: 10rem; overflow: auto; }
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
