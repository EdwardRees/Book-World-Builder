<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { save } from '@tauri-apps/plugin-dialog';
  import { data } from '$lib/data';
  import { assetUrl } from '$lib/assets';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import EntryPicker from '$lib/components/EntryPicker.svelte';
  import { sliderAsOf, spanText, isMultiBook } from '$lib/graph';
  import { wikiHref } from '$lib/wiki';
  import {
    CARD_H, CARD_W, buildOutline, exportFileName, initials, layoutFamily, lifeSpan, linkKindLabel, parentsText, partnershipText,
    standaloneSvg, truncate
  } from '$lib/family';
  import { cssVariable, serializeSvg, svgToPngBase64 } from '$lib/familyExport';
  import type { OutlineItem } from '$lib/family';
  import type { EntrySummary, FamilyGraph, WorldChapter } from '$lib/types';

  const worldId = $derived(manuscript.book?.world_id ?? null);
  const entryParam = $derived(page.url.searchParams.get('entry'));

  let characters = $state<EntrySummary[]>([]);
  let chapters = $state<WorldChapter[]>([]);
  let ancestors = $state(2);
  let descendants = $state(2);
  let spouseFamilies = $state(false);
  let slider = $state(0);
  let view = $state<'tree' | 'list'>('tree');
  let graph = $state<FamilyGraph | null>(null);
  let images = $state<Record<string, string>>({});
  let error = $state<string | null>(null);
  let loading = $state(false);
  let status = $state<string | null>(null);
  let exporting = $state(false);
  let svg: SVGSVGElement | undefined = $state();

  const asOf = $derived(sliderAsOf(chapters, slider));
  const focusId = $derived(entryParam && characters.some((c) => c.id === entryParam) ? entryParam : null);
  const layout = $derived(graph ? layoutFamily(graph) : null);
  const outline = $derived(graph ? buildOutline(graph) : []);
  const chapterById = $derived(new Map(chapters.map((c) => [c.id, c])));
  const multiBook = $derived(isMultiBook(chapters));
  const focusName = $derived(graph?.nodes.find((n) => n.id === graph?.focus_id)?.name ?? '');
  // Cards in reading order (top to bottom, left to right) so Tab walks the tree sensibly.
  const people = $derived([...(layout?.people ?? [])].sort((a, b) => a.y - b.y || a.x - b.x));
  const partnerById = $derived(new Map((graph?.partnerships ?? []).map((p) => [p.id, p])));

  $effect(() => {
    if (!worldId) return;
    let live = true;
    Promise.all([data.listEntries(worldId, 'character'), data.listWorldChapters(worldId)]).then(
      ([c, ch]) => { if (live) { characters = c; chapters = ch; } },
      (e) => { if (live) error = String(e); }
    );
    return () => { live = false; };
  });

  // The tree itself: reloaded when the focus or any control changes.
  $effect(() => {
    const id = focusId, up = ancestors, down = descendants, sp = spouseFamilies, at = asOf.id;
    if (!id) { graph = null; return; }
    let live = true;
    loading = true;
    data.getFamilyGraph(id, clampGen(up), clampGen(down), sp, at).then(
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
      assetUrl(a).then((u) => (images = { ...images, [a]: u }), () => {});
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

  function personKey(ev: KeyboardEvent, id: string, slug: string) {
    if (ev.key === 'Enter') { ev.preventDefault(); void openPerson(slug); }
    else if (ev.key === 'f' || ev.key === 'F') { ev.preventDefault(); refocus(id); }
  }

  const rowSpan = (s: string | null, e: string | null) => spanText(s, e, chapterById, multiBook);
  const partnerWhen = (id: string) => {
    const p = partnerById.get(id);
    return p && (p.start_chapter_id || p.end_chapter_id) ? rowSpan(p.start_chapter_id, p.end_chapter_id) : '';
  };

  // ---- export ----
  async function exportTree(format: 'svg' | 'png') {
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
      if (!dest.toLowerCase().endsWith(`.${format}`)) dest += `.${format}`;
      const svgText = standaloneSvg(serializeSvg(svg), { width: layout.width, height: layout.height }, {
        title: `Family tree of ${focusName}`,
        description: `Family tree centred on ${focusName}: ${graph.nodes.length} people, ${graph.links.length} parent links, ${graph.partnerships.length} partnerships. ${asOf.label}.`,
        background: cssVariable('--bg') ?? '#ffffff',
        resolve: cssVariable
      });
      const bytes = format === 'svg'
        ? await data.exportFamilyImage(dest, 'svg', svgText)
        : await data.exportFamilyImage(dest, 'png', await svgToPngBase64(svgText, layout.width, layout.height));
      status = `Saved ${format.toUpperCase()} (${Math.max(1, Math.round(bytes / 1024))} KB) to ${dest}`;
    } catch (e) {
      error = String(e instanceof Error ? e.message : e);
    } finally {
      exporting = false;
    }
  }

  const sentence = $derived(
    graph
      ? `${graph.nodes.length} ${graph.nodes.length === 1 ? 'person' : 'people'}, ${graph.links.length} parent ${graph.links.length === 1 ? 'link' : 'links'}, ${graph.partnerships.length} ${graph.partnerships.length === 1 ? 'partnership' : 'partnerships'}. ${asOf.label}.`
      : ''
  );
  const nodeLabel = (n: { name: string; born: string | null; died: string | null }, isFocus: boolean) =>
    `${n.name}${lifeSpan(n) ? ', ' + lifeSpan(n) : ''}${isFocus ? '. Centre of this tree' : ''}. Press Enter to open the wiki page, F to centre the tree on them`;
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
    {#if graph.links.length === 0 && graph.partnerships.length === 0}
      <p class="empty">{focusName} has no recorded parents, children or partners{asOf.id ? ' at this point in the story' : ''}. Add them in the Family section of the character in <a href="/world?entry={encodeURIComponent(graph.focus_id)}">World</a>.</p>
    {/if}

    {#if view === 'tree'}
      <div class="toolbar">
        <button type="button" onclick={() => exportTree('svg')} disabled={exporting}>Export SVG…</button>
        <button type="button" onclick={() => exportTree('png')} disabled={exporting}>Export PNG…</button>
      </div>
      <ul class="legend" aria-label="Legend">
        <li><svg width="44" height="14" viewBox="0 0 44 14" aria-hidden="true"><path d="M2 7H42" style="stroke: var(--muted); stroke-width: 2" /></svg> biological child</li>
        <li><svg width="44" height="14" viewBox="0 0 44 14" aria-hidden="true"><path d="M2 7H42" style="stroke: var(--muted); stroke-width: 2; stroke-dasharray: 6 4" /></svg> adoptive, step, foster or guardian child (named on the line)</li>
        <li><svg width="44" height="14" viewBox="0 0 44 14" aria-hidden="true"><path d="M2 4H42M2 10H42" style="stroke: var(--muted); stroke-width: 1.6" /></svg> marriage</li>
        <li><svg width="44" height="14" viewBox="0 0 44 14" aria-hidden="true"><path d="M2 7H42" style="stroke: var(--muted); stroke-width: 1.6" /></svg> partnership</li>
        <li><svg width="44" height="14" viewBox="0 0 44 14" aria-hidden="true"><path d="M2 7H42" style="stroke: var(--muted); stroke-width: 1.6; stroke-dasharray: 2 4" /></svg> betrothal</li>
        <li><svg width="44" height="14" viewBox="0 0 44 14" aria-hidden="true"><path d="M2 7H42" style="stroke: var(--muted); stroke-width: 1.6" /><path d="M18 13L26 1" style="stroke: var(--fg); stroke-width: 2.5" /></svg> ended (slash on the line)</li>
      </ul>
      <p class="hint">Press Enter on a person to open their wiki page, or F to centre the tree on them. The List view has the same family as nested lists.</p>
      <div class="scroller" tabindex="-1">
        <svg bind:this={svg} width={layout.width} height={layout.height} viewBox="0 0 {layout.width} {layout.height}"
             role="group" aria-label="Family tree of {focusName}. The List view has the same information as nested lists.">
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
            <g class="person" tabindex="0" role="link" aria-label={nodeLabel(p.node, isFocus)}
               onclick={() => openPerson(p.node.slug)} onkeydown={(ev) => personKey(ev, p.id, p.node.slug)}>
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
        </svg>
      </div>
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
                {#if it.parents.length || it.partners.length}
                  <dl class="detail">
                    {#if it.parents.length}<div><dt>Parents</dt><dd>{parentsText(it.parents)}</dd></div>{/if}
                    {#if it.partners.length}
                      <div><dt>Partners</dt>
                        <dd>
                          {#each it.partners as p, i}{i ? '; ' : ''}<a href={wikiHref(p.node.slug)}>{p.node.name}</a> ({p.text})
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
  .tabs, .toolbar { display: flex; gap: 0.25rem; }
  .toolbar { margin: 0.5rem 0; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.5; cursor: not-allowed; }
  .tabs button[aria-pressed='true'] { background: var(--accent-soft); border-color: var(--accent); }
  .summary, .hint, .empty { color: var(--muted); font-size: 0.85rem; }
  .empty a, .link { color: var(--accent); }
  .ok { color: var(--fg); font-size: 0.9rem; }
  .legend { list-style: none; display: flex; flex-wrap: wrap; gap: 0.25rem 1.2rem; padding: 0; margin: 0.4rem 0; font-size: 0.82rem; }
  .legend li { display: flex; align-items: center; gap: 0.4rem; }
  .scroller { overflow: auto; max-height: 72vh; border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); background: var(--bg); }
  svg { display: block; }
  .person { cursor: pointer; }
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
