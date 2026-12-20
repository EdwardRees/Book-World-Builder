<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { save } from '$lib/dialogs';
  import { ensureExt, savedWhere } from '$lib/files';
  import { data } from '$lib/data';
  import { thumbUrl } from '$lib/assets';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import EntryPicker from '$lib/components/EntryPicker.svelte';
  import PanZoomCanvas from '$lib/components/PanZoomCanvas.svelte';
  import { sliderAsOf, spanText, isMultiBook } from '$lib/graph';
  import { wikiHref } from '$lib/wiki';
  import {
    CARD_H, CARD_W, baseFamilyLayout, buildOutline, exportFileName, familyCountsText, initials, lifeSpan, linkKindLabel, parentsText, partnershipText,
    routeFamily, siblingDash, standaloneSvg, truncate
  } from '$lib/family';
  import { cssVariable, serializeSvg, svgToPngBase64 } from '$lib/familyExport';
  import { MAX_COORD, clamp, visibleRect } from '$lib/boards';
  import type { Size, View } from '$lib/boards';
  import { createLayoutSaver, createNodeDrag, fitRect, keyMove, moveSentence, positionMap } from '$lib/viewLayout';
  import type { Pos } from '$lib/viewLayout';
  import type { OutlineItem } from '$lib/family';
  import type { EntrySummary, FamilyGraph, WorldChapter } from '$lib/types';

  const worldId = $derived(manuscript.book?.world_id ?? null);
  const entryParam = $derived(page.url.searchParams.get('entry'));

  let characters = $state<EntrySummary[]>([]);
  let chapters = $state<WorldChapter[]>([]);
  let ancestors = $state(2);
  let descendants = $state(2);
  let spouseFamilies = $state(false);
  let wholeFamily = $state(false);
  let slider = $state(0);
  let view = $state<'tree' | 'list'>('tree');
  let graph = $state<FamilyGraph | null>(null);
  let images = $state<Record<string, string>>({});
  let error = $state<string | null>(null);
  let loading = $state(false);
  let status = $state<string | null>(null);
  let exporting = $state(false);
  let announce = $state('');
  let canvas: ReturnType<typeof PanZoomCanvas> | undefined = $state();
  let stage = $state<View>({ zoom: 1, cx: 0, cy: 0 });

  // Manual offsets (per entry, so a person keeps their place whichever tree they appear in), applied on top of dagre.
  let offsets = $state.raw(new Map<string, Pos>());
  let offsetsWorld: string | null = null;

  const asOf = $derived(sliderAsOf(chapters, slider));
  const focusId = $derived(entryParam && characters.some((c) => c.id === entryParam) ? entryParam : null);
  const base = $derived(graph ? baseFamilyLayout(graph) : null); // dagre: only when the tree itself changes
  const layout = $derived(graph ? routeFamily(base, offsets) : null); // cheap: runs on every move
  const outline = $derived(graph ? buildOutline(graph) : []);
  const chapterById = $derived(new Map(chapters.map((c) => [c.id, c])));
  const multiBook = $derived(isMultiBook(chapters));
  const focusName = $derived(graph?.nodes.find((n) => n.id === graph?.focus_id)?.name ?? '');
  // Cards in reading order of the COMPUTED layout (top to bottom, left to right) so Tab walks the tree sensibly and
  // the DOM order, which keeps keyboard focus, does not change while a card is being moved.
  const people = $derived([...(layout?.people ?? [])].sort((a, b) => a.by - b.by || a.bx - b.bx));
  const partnerById = $derived(new Map((graph?.partnerships ?? []).map((p) => [p.id, p])));
  const personById = $derived(new Map((layout?.people ?? []).map((p) => [p.id, p])));

  $effect(() => {
    if (!worldId) return;
    let live = true;
    Promise.all([data.listEntries(worldId, 'character'), data.listWorldChapters(worldId)]).then(
      ([c, ch]) => { if (live) { characters = c; chapters = ch; } },
      (e) => { if (live) error = String(e); }
    );
    return () => { live = false; };
  });

  // Saved offsets for the world (an offset of exactly zero is the computed position, so it is not kept).
  $effect(() => {
    const w = worldId;
    if (!w) return;
    let live = true;
    data.listViewLayout(w, 'family').then(
      (rows) => {
        if (!live) return;
        const m = positionMap(rows);
        for (const [k, v] of m) if (!v.x && !v.y) m.delete(k);
        offsets = m;
        offsetsWorld = w;
      },
      // offsets that cannot be read just mean the computed layout
      (e) => { if (live) { error = String(e); offsetsWorld = w; } }
    );
    return () => { live = false; };
  });

  const saveFailed = (e: unknown) => { error = `Positions could not be saved (they will be retried): ${e}`; };
  const saver = createLayoutSaver(async (positions) => { if (offsetsWorld) await data.saveViewLayout(offsetsWorld, 'family', positions); }, 400, saveFailed);
  async function flushSave() {
    try { await saver.flush(); } catch (e) { saveFailed(e); }
  }
  onMount(() => {
    window.addEventListener('beforeunload', flushSave);
    window.addEventListener('blur', flushSave);
    return () => { window.removeEventListener('beforeunload', flushSave); window.removeEventListener('blur', flushSave); };
  });
  onDestroy(() => { void flushSave(); });

  // The tree itself: reloaded when the focus or any control changes.
  $effect(() => {
    const id = focusId, up = ancestors, down = descendants, sp = spouseFamilies, whole = wholeFamily, at = asOf.id;
    if (!id) { graph = null; return; }
    let live = true;
    loading = true;
    data.getFamilyGraph(id, clampGen(up), clampGen(down), sp, whole, at).then(
      (g) => { if (live) { graph = g; error = null; } },
      (e) => { if (live) { error = String(e); graph = null; } }
    ).finally(() => { if (live) loading = false; });
    return () => { live = false; };
  });

  // Profile images (display URLs), fetched once per asset.
  $effect(() => {
    for (const n of graph?.nodes ?? []) {
      const a = n.profile_asset_id;
      if (!a || images[a]) continue;
      thumbUrl(a).then((u) => (images = { ...images, [a]: u }), () => {});
    }
  });

  const clampGen = (n: number) => Math.max(0, Math.min(12, Math.round(Number.isFinite(n) ? n : 0)));
  const setGen = (which: 'up' | 'down', raw: string) => {
    const v = clampGen(Number(raw));
    if (which === 'up') ancestors = v; else descendants = v;
  };

  function refocus(id: string) {
    void goto(`/family?entry=${encodeURIComponent(id)}`, { replaceState: true, keepFocus: true, noScroll: true });
  }
  const openPerson = (slug: string) => goto(wikiHref(slug));

  // ---- moving a card: pointer drag and arrow keys both set an offset from the computed position ----
  /** Puts the card at (x, y): the offset is that minus where the automatic layout put it. */
  function placePerson(id: string, x: number, y: number) {
    const p = personById.get(id);
    if (!p) return;
    // the stored offset has the same limits as a position (Rust rejects the whole save otherwise)
    const dx = clamp(x - p.bx, -MAX_COORD, MAX_COORD), dy = clamp(y - p.by, -MAX_COORD, MAX_COORD);
    const next = new Map(offsets);
    if (dx || dy) next.set(id, { x: dx, y: dy }); else next.delete(id);
    offsets = next;
    saver.set(id, dx, dy); // a zero offset is saved too, so it replaces an older one
  }
  const nameOf = (id: string) => graph?.nodes.find((n) => n.id === id)?.name ?? 'Person';

  const drag = createNodeDrag({
    pos: (id) => { const p = personById.get(id); return p ? { x: p.x, y: p.y } : null; },
    zoom: () => stage.zoom,
    move: (id, x, y, commit) => {
      placePerson(id, x, y);
      if (commit) { announce = moveSentence(nameOf(id), x, y); void flushSave(); }
    },
    click: (id) => { const n = graph?.nodes.find((x) => x.id === id); if (n) void openPerson(n.slug); }
  });

  function personKey(ev: KeyboardEvent, id: string, slug: string) {
    if (ev.target !== ev.currentTarget) return;
    if (ev.key === 'Enter') { ev.preventDefault(); void openPerson(slug); return; }
    if (ev.key === 'f' || ev.key === 'F') { ev.preventDefault(); refocus(id); return; }
    if (ev.key === 'Escape') { ev.preventDefault(); canvas?.focusStage(); return; }
    const p = personById.get(id);
    const to = p && keyMove(ev.key, ev.shiftKey, p);
    if (to) {
      ev.preventDefault(); ev.stopPropagation();
      placePerson(id, to.x, to.y);
      announce = moveSentence(nameOf(id), to.x, to.y);
    }
  }
  /** A click with no pointer behind it (a screen reader's activate) opens the page; a real click is handled by the drag. */
  function personClick(ev: MouseEvent, slug: string) {
    if (ev.detail === 0) void openPerson(slug);
  }
  /** Focus pans the stage to a card that is off screen. */
  function focused(id: string) {
    const p = personById.get(id), size = canvas?.stageSize();
    if (!p || !size) return;
    const v = visibleRect(stage, size);
    if (p.x < v.x || p.y < v.y || p.x + p.w > v.x + v.w || p.y + p.h > v.y + v.h) stage = { ...stage, cx: p.x + p.w / 2, cy: p.y + p.h / 2 };
  }

  async function resetLayout() {
    const count = offsets.size;
    if (!count || !offsetsWorld) return;
    saver.cancel();
    offsets = new Map();
    try {
      await data.resetViewLayout(offsetsWorld, 'family');
      error = null;
      announce = `Layout reset. ${count} moved ${count === 1 ? 'card' : 'cards'} back in place.`;
    } catch (e) {
      error = `The saved positions could not be cleared: ${e}`;
    }
  }

  // The whole tree whenever a different tree is shown.
  const fitTree = (size: Size): View =>
    layout ? fitRect({ x: layout.x, y: layout.y, w: layout.width, h: layout.height }, size, 8, 1) : { zoom: 1, cx: 0, cy: 0 };
  let fittedFor: unknown = null;
  $effect(() => {
    const b = base;
    if (canvas && b && b !== fittedFor) { fittedFor = b; void tick().then(() => canvas?.fitAll()); }
  });

  const rowSpan = (s: string | null, e: string | null) => spanText(s, e, chapterById, multiBook);
  const partnerWhen = (id: string) => {
    const p = partnerById.get(id);
    return p && (p.start_chapter_id || p.end_chapter_id) ? rowSpan(p.start_chapter_id, p.end_chapter_id) : '';
  };

  // ---- export ----
  async function exportTree(format: 'svg' | 'png') {
    const svg = canvas?.svgElement();
    if (!svg || !layout || !graph) return;
    exporting = true;
    error = null;
    status = null;
    try {
      let dest = await save({
        defaultPath: exportFileName(focusName, format),
        filters: [{ name: format === 'svg' ? 'SVG image' : 'PNG image', extensions: [format] }]
      });
      if (!dest) return;
      dest = ensureExt(dest, format);
      // the whole drawing as arranged (moved cards included), whatever part is on screen now
      const svgText = standaloneSvg(serializeSvg(svg), { x: layout.x, y: layout.y, width: layout.width, height: layout.height }, {
        title: `Family tree of ${focusName}`,
        description: `Family tree centred on ${focusName}: ${graph.nodes.length} people, ${graph.links.length} parent links, ${graph.partnerships.length} partnerships. ${asOf.label}.${capNote}`,
        background: cssVariable('--bg') ?? '#ffffff',
        resolve: cssVariable
      });
      const bytes = format === 'svg'
        ? await data.exportFamilyImage(dest, 'svg', svgText)
        : await data.exportFamilyImage(dest, 'png', await svgToPngBase64(svgText, layout.width, layout.height));
      status = `Saved ${format.toUpperCase()} (${Math.max(1, Math.round(bytes / 1024))} KB) ${savedWhere(dest)}`;
    } catch (e) {
      error = String(e instanceof Error ? e.message : e);
    } finally {
      exporting = false;
    }
  }

  const capNote = $derived(graph?.truncated_from ? ` Showing the nearest ${graph.nodes.length} of ${graph.truncated_from} people.` : '');
  const sentence = $derived(
    graph
      ? `${familyCountsText(graph)}. ${asOf.label}.${capNote}`
      : ''
  );
  const nodeLabel = (n: { name: string; born: string | null; died: string | null }, isFocus: boolean, moved: boolean) =>
    `${n.name}${lifeSpan(n) ? ', ' + lifeSpan(n) : ''}${isFocus ? '. Centre of this tree' : ''}${moved ? ', moved from its computed place' : ''}. Press Enter to open the wiki page, F to centre the tree on them, arrow keys to move the card`;
</script>

<svelte:head><title>Family tree</title></svelte:head>

<main>
  <h2>Family tree</h2>

  <div class="controls">
    <EntryPicker label="Show the family of" entries={characters} value={focusId}
                 onchange={(id) => { if (id) refocus(id); }} placeholder="Choose a character…" />

    <div class="num">
      <label for="gen-up">Generations of ancestors</label>
      <input id="gen-up" type="number" min="0" max="12" step="1" value={ancestors} onchange={(e) => setGen('up', e.currentTarget.value)} />
    </div>
    <div class="num">
      <label for="gen-down">Generations of descendants</label>
      <input id="gen-down" type="number" min="0" max="12" step="1" value={descendants} onchange={(e) => setGen('down', e.currentTarget.value)} />
    </div>
    <label class="chk"><input type="checkbox" bind:checked={spouseFamilies} /> Include spouses’ families</label>
    <label class="chk"><input type="checkbox" bind:checked={wholeFamily} /> Whole family</label>

    <div class="slider">
      <label for="asof">Story point</label>
      <input id="asof" type="range" min="0" max={chapters.length} step="1" bind:value={slider}
             disabled={chapters.length === 0} aria-valuetext={asOf.label} />
      <div class="current" aria-live="polite" aria-atomic="true">{asOf.label}</div>
      <button type="button" onclick={() => (slider = 0)} disabled={slider === 0}>Whole story</button>
    </div>

    <div class="tabs" role="group" aria-label="View">
      <button type="button" aria-pressed={view === 'tree'} onclick={() => (view = 'tree')}>Tree</button>
      <button type="button" aria-pressed={view === 'list'} onclick={() => (view = 'list')}>List</button>
    </div>
  </div>

  {#if error}<div class="err" role="alert">{error}</div>{/if}
  {#if status}<p class="ok" role="status">{status}</p>{/if}

  {#if !focusId}
    <p class="empty">
      {#if characters.length === 0}There are no characters yet. Create some in <a href="/world">World</a>, then record who their parents and partners are in the Family section of each character.
      {:else}Choose a character to see their family tree.{/if}
    </p>
  {:else if graph && layout}
    <p class="summary" role="status">{loading ? 'Loading…' : sentence}</p>
    <div class="sr moves" role="status" aria-live="polite" aria-atomic="true">{announce}</div>
    {#if graph.links.length === 0 && graph.partnerships.length === 0 && graph.sibling_links.length === 0}
      <p class="empty">{focusName} has no recorded parents, children or partners{asOf.id ? ' at this point in the story' : ''}. Add them in the Family section of the character in <a href="/world?entry={encodeURIComponent(graph.focus_id)}">World</a>.</p>
    {/if}

    {#if view === 'tree'}
      <ul class="legend" aria-label="Legend">
        <li><svg width="44" height="14" viewBox="0 0 44 14" aria-hidden="true"><path d="M2 7H42" style="stroke: var(--muted); stroke-width: 2" /></svg> biological child</li>
        <li><svg width="44" height="14" viewBox="0 0 44 14" aria-hidden="true"><path d="M2 7H42" style="stroke: var(--muted); stroke-width: 2; stroke-dasharray: 6 4" /></svg> adoptive, step, foster or guardian child (named on the line)</li>
        <li><svg width="44" height="14" viewBox="0 0 44 14" aria-hidden="true"><path d="M2 4H42M2 10H42" style="stroke: var(--muted); stroke-width: 1.6" /></svg> marriage</li>
        <li><svg width="44" height="14" viewBox="0 0 44 14" aria-hidden="true"><path d="M2 7H42" style="stroke: var(--muted); stroke-width: 1.6" /></svg> partnership</li>
        <li><svg width="44" height="14" viewBox="0 0 44 14" aria-hidden="true"><path d="M2 7H42" style="stroke: var(--muted); stroke-width: 1.6; stroke-dasharray: 2 4" /></svg> betrothal</li>
        <li><svg width="44" height="14" viewBox="0 0 44 14" aria-hidden="true"><path d="M2 7H42" style="stroke: var(--muted); stroke-width: 1.6" /><path d="M18 13L26 1" style="stroke: var(--fg); stroke-width: 2.5" /></svg> ended (slash on the line)</li>
        <li><svg width="44" height="14" viewBox="0 0 44 14" aria-hidden="true"><path d="M2 13V3H42V13" fill="none" style="stroke: var(--muted); stroke-width: 1.6" /></svg> siblings (half-siblings dashed, step-siblings dotted)</li>
      </ul>
      <p class="hint">
        Tab to a person, then press Enter to open their wiki page, F to centre the tree on them, or the arrow keys to move their card (Shift for larger steps; Esc leaves the card).
        Drag a card to move it; the lines follow. Drag the background to pan; the mouse wheel, pinch, the buttons or + and − zoom.
        Moved cards are remembered; Reset layout puts them all back. The List view has the same family as nested lists.
      </p>
      <PanZoomCanvas bind:this={canvas} bind:view={stage} fit={fitTree}
                     label="Family tree of {focusName}. Tab moves between people; arrow keys move the focused card, Shift for larger steps; Enter opens their page. With the canvas focused, arrow keys pan and plus, minus and 0 zoom. The List view has the same information as nested lists.">
        {#snippet actions()}
          <button type="button" onclick={resetLayout} disabled={offsets.size === 0}>Reset layout{offsets.size ? ` (${offsets.size})` : ''}</button>
          <button type="button" onclick={() => exportTree('svg')} disabled={exporting}>Export SVG…</button>
          <button type="button" onclick={() => exportTree('png')} disabled={exporting}>Export PNG…</button>
        {/snippet}
          <defs>
            {#each people as p, i (p.id)}
              <clipPath id="clip-{i}"><circle cx={p.x + 12 + 20} cy={p.y + CARD_H / 2} r="20" /></clipPath>
            {/each}
          </defs>

          {#each layout.partnerLines as l (l.ids.join())}
            {@const a = graph.nodes.find((n) => n.id === l.aId)}
            {@const b = graph.nodes.find((n) => n.id === l.bId)}
            <g>
              <title>{a?.name} and {b?.name}: {partnershipText({ kind: l.kind, end_chapter_id: l.ended ? 'x' : null, end_reason: l.endReason })}{l.ids.length > 1 ? ` (${l.ids.length} partnerships between them)` : ''}</title>
              <path d={l.d} fill="none"
                    style="stroke: var(--muted); stroke-width: 1.8; {l.kind === 'betrothal' ? 'stroke-dasharray: 2 4' : ''}" />
              {#if l.ended}
                <path d="M{l.junction.x - 6} {l.junction.y + 9}L{l.junction.x + 6} {l.junction.y - 9}" fill="none"
                      style="stroke: var(--fg); stroke-width: 2.6; stroke-linecap: round" />
              {/if}
            </g>
          {/each}

          {#each layout.siblingLines as s (s.id)}
            {@const a = graph.nodes.find((n) => n.id === s.aId)}
            {@const b = graph.nodes.find((n) => n.id === s.bId)}
            <g>
              <title>{a?.name} and {b?.name}: {s.kind === 'full' ? 'siblings' : `${s.kind}-siblings`}</title>
              <path d={s.d} fill="none" stroke-dasharray={siblingDash(s.kind) ?? undefined} style="stroke: var(--muted); stroke-width: 1.8" />
            </g>
          {/each}

          {#each layout.parentEdges as e (e.ids.join())}
            {@const child = graph.nodes.find((n) => n.id === e.childId)}
            <g>
              <title>{e.parentIds.map((id) => graph?.nodes.find((n) => n.id === id)?.name).join(' and ')} → {child?.name}: {linkKindLabel(e.kind)}</title>
              <path d={e.d} fill="none" style="stroke: var(--muted); stroke-width: 1.8; {e.dashed ? 'stroke-dasharray: 6 4' : ''}" />
              {#if e.label}
                <text x={e.label.x} y={e.label.y}
                      style="fill: var(--muted); font: 600 11px var(--font-ui); paint-order: stroke; stroke: var(--bg); stroke-width: 3px; stroke-linejoin: round">{linkKindLabel(e.kind)}</text>
              {/if}
            </g>
          {/each}

          {#each people as p, i (p.id)}
            {@const isFocus = p.id === graph.focus_id}
            {@const img = p.node.profile_asset_id ? images[p.node.profile_asset_id] : undefined}
            {@const span = lifeSpan(p.node)}
            <g class="person" data-person={p.id} tabindex="0" role="link" aria-label={nodeLabel(p.node, isFocus, offsets.has(p.id))}
               onpointerdown={(ev) => drag.down(ev, p.id)} onpointermove={drag.move} onpointerup={drag.up} onpointercancel={drag.cancel}
               onclick={(ev) => personClick(ev, p.node.slug)} onfocus={() => focused(p.id)}
               onkeydown={(ev) => personKey(ev, p.id, p.node.slug)}>
              <rect x={p.x} y={p.y} width={CARD_W} height={CARD_H} rx="10" class="card"
                    style="fill: {isFocus ? 'var(--accent-soft)' : 'var(--surface)'}; stroke: {isFocus ? 'var(--accent)' : 'var(--divider)'}; stroke-width: {isFocus ? 3 : 1.5}" />
              {#if img}
                <image href={img} x={p.x + 12} y={p.y + CARD_H / 2 - 20} width="40" height="40" preserveAspectRatio="xMidYMid slice" clip-path="url(#clip-{i})" />
                <circle cx={p.x + 32} cy={p.y + CARD_H / 2} r="20" fill="none" style="stroke: var(--divider); stroke-width: 1" />
              {:else}
                <circle cx={p.x + 32} cy={p.y + CARD_H / 2} r="20" style="fill: var(--bg); stroke: var(--accent); stroke-width: 1.5" />
                <text x={p.x + 32} y={p.y + CARD_H / 2 + 5} text-anchor="middle" style="fill: var(--fg); font: 700 14px var(--font-ui)">{initials(p.node.name)}</text>
              {/if}
              <text x={p.x + 60} y={p.y + (span ? 28 : 36)} style="fill: var(--fg); font: {isFocus ? 800 : 600} 13px var(--font-ui)">{truncate(p.node.name, 16)}</text>
              {#if span}
                <text x={p.x + 60} y={p.y + 46} style="fill: var(--muted); font: 400 11px var(--font-ui)">{truncate(span, 20)}</text>
              {/if}
              <title>{p.node.name}{span ? ` (${span})` : ''}</title>
            </g>
          {/each}
      </PanZoomCanvas>
    {:else}
      {#snippet outlineList(items: OutlineItem[], label: string)}
        <ul class="outline" aria-label={label}>
          {#each items as it (it.node.id + (it.reference ? ':ref' : ''))}
            <li id={it.reference ? undefined : `person-${it.node.id}`}>
              <div class="who">
                <a class="name" href={wikiHref(it.node.slug)}>{it.node.name}</a>
                {#if it.node.id === graph?.focus_id}<strong class="badge">centre of this tree</strong>{/if}
                {#if lifeSpan(it.node)}<span class="muted">{lifeSpan(it.node)}</span>{/if}
                {#if it.kindUnder}<span class="kind" class:dashed={it.kindUnder !== 'biological'}>{linkKindLabel(it.kindUnder)} child</span>{/if}
                <button type="button" class="link" aria-label="Centre the tree on {it.node.name}" onclick={() => refocus(it.node.id)}>Centre tree here</button>
              </div>
              {#if it.reference}
                <p class="detail muted">Also a child of another person in this list; described in full <a href="#person-{it.node.id}">under their other parent</a>.</p>
              {:else}
                {#if it.parents.length || it.partners.length || it.siblings.length}
                  <dl class="detail">
                    {#if it.parents.length}<div><dt>Parents</dt><dd>{parentsText(it.parents)}</dd></div>{/if}
                    {#if it.partners.length}
                      <div><dt>Partners</dt>
                        <dd>
                          {#each it.partners as p, i}{i ? '; ' : ''}<a href={wikiHref(p.node.slug)}>{p.node.name}</a> ({p.text})
                          {/each}
                        </dd></div>
                    {/if}
                    {#if it.siblings.length}
                      <div><dt>Siblings</dt>
                        <dd>
                          {#each it.siblings as sb, i}{i ? '; ' : ''}<a href={wikiHref(sb.node.slug)}>{sb.node.name}</a> ({sb.text})
                          {/each}
                        </dd></div>
                    {/if}
                  </dl>
                {/if}
                {#if it.children.length}{@render outlineList(it.children, `Children of ${it.node.name}`)}{/if}
              {/if}
            </li>
          {/each}
        </ul>
      {/snippet}
      <h3 class="sr">The family of {focusName} as nested lists</h3>
      {@render outlineList(outline, `Family of ${focusName}`)}
      {#if graph.partnerships.length}
        <h3>Partnerships</h3>
        <ul class="plain" aria-label="Partnerships">
          {#each graph.partnerships as p (p.id)}
            {@const a = graph.nodes.find((n) => n.id === p.entry_a_id)}
            {@const b = graph.nodes.find((n) => n.id === p.entry_b_id)}
            <li>{a?.name} and {b?.name}: {partnershipText(p)}{partnerWhen(p.id) ? `. ${partnerWhen(p.id)}` : ''}</li>
          {/each}
        </ul>
      {/if}
    {/if}
  {/if}
</main>

<style>
  main { flex: 1; min-width: 0; overflow: auto; padding: 1rem 1.25rem 2rem; }
  h2 { margin: 0 0 0.75rem; font-size: 1.1rem; }
  h3 { font-size: 1rem; margin: 1.2rem 0 0.4rem; }
  .controls { display: flex; flex-wrap: wrap; gap: 1rem 1.5rem; align-items: flex-end; }
  .num { display: flex; flex-direction: column; gap: 0.2rem; }
  .num label, .slider label { font-size: 0.8rem; color: var(--muted); }
  .num input { width: 5rem; background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.4rem; }
  .slider { display: flex; flex-direction: column; gap: 0.25rem; min-width: 16rem; flex: 1; max-width: 30rem; }
  .slider input { width: 100%; accent-color: var(--accent); }
  .current { font-weight: 600; min-height: 1.4em; }
  .chk { display: flex; gap: 0.35rem; align-items: center; font-size: 0.9rem; padding-bottom: 0.35rem; }
  .tabs { display: flex; gap: 0.25rem; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.5; cursor: not-allowed; }
  .tabs button[aria-pressed='true'] { background: var(--accent-soft); border-color: var(--accent); }
  .summary, .hint, .empty { color: var(--muted); font-size: 0.85rem; }
  .empty a, .link { color: var(--accent); }
  .ok { color: var(--fg); font-size: 0.9rem; }
  .legend { list-style: none; display: flex; flex-wrap: wrap; gap: 0.25rem 1.2rem; padding: 0; margin: 0.4rem 0; font-size: 0.82rem; }
  .legend li { display: flex; align-items: center; gap: 0.4rem; }
  .person { cursor: grab; }
  .person:focus-visible { outline: none; }
  .person:focus-visible .card { stroke: var(--fg) !important; stroke-width: 4 !important; }
  .person:hover .card { stroke: var(--accent) !important; }
  .outline { list-style: none; margin: 0; padding-left: 0; display: grid; gap: 0.6rem; }
  .outline .outline { padding-left: 1.4rem; margin-top: 0.5rem; border-left: 2px solid var(--divider); }
  .who { display: flex; flex-wrap: wrap; gap: 0.2rem 0.7rem; align-items: baseline; }
  .name { font-weight: 600; color: var(--accent); }
  .muted { color: var(--muted); font-size: 0.85rem; }
  .badge { font-size: 0.75rem; padding: 0.05rem 0.5rem; border-radius: 999px; border: 1px solid var(--accent); background: var(--accent-soft); }
  .kind { font-size: 0.8rem; color: var(--muted); border-bottom: 1px solid var(--muted); }
  .kind.dashed { border-bottom-style: dashed; }
  .link { background: none; border: none; padding: 0; text-decoration: underline; font-size: 0.8rem; }
  .detail { margin: 0.2rem 0 0; font-size: 0.88rem; }
  dl.detail { display: grid; gap: 0.15rem; }
  dl.detail > div { display: flex; gap: 0.5rem; }
  dt { color: var(--muted); min-width: 4.5rem; }
  dd { margin: 0; }
  dd a { color: var(--accent); }
  .plain { list-style: disc; padding-left: 1.3rem; font-size: 0.9rem; }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.75rem; border-radius: var(--radius); margin: 0.5rem 0; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
</style>
