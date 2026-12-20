<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { data } from '$lib/data';
  import { settings } from '$lib/stores/settings.svelte';
  import PageStrip from '$lib/components/PageStrip.svelte';
  import { bodyCss, fitZoom, parseReadMode, readerGeometry, READ_ZOOMS, type ReadMode } from '$lib/readerPages';
  import { manuscript, chapterLabel } from '$lib/stores/manuscript.svelte';
  import ReadView from '$lib/components/ReadView.svelte';
  import CharacterPanel from '$lib/components/CharacterPanel.svelte';
  import { Matcher } from '$lib/mentions';
  import type { MentionConfig } from '$lib/editor/extensions/mentions';
  import { typeLabel } from '$lib/world';
  import type { BookLayoutSettings, ChapterEntryMention, WorldAlias } from '$lib/types';

  let ready = $state(false);
  let aliases = $state.raw<WorldAlias[]>([]);
  let present = $state<ChapterEntryMention[]>([]);
  let highlight = $state(true);
  let filterId = $state('');
  let selectedId = $state<string | null>(null);
  let trigger: HTMLElement | null = null;
  let error = $state<string | null>(null);

  let layout = $state.raw<BookLayoutSettings | null>(null);
  let layoutError = $state<string | null>(null);
  let page = $state(0);
  let zoomChoice = $state<string>('fit');
  let pages = $state(1);
  let areaH = $state(0);
  let pagesEl: HTMLDivElement | undefined = $state();
  // Fallback chrome until measured: .pages padding 16, strip gap 8, nav row ~31, viewport border 2, scrollbar (measured).
  let chromeH = $state(57);

  const bookId = $derived(manuscript.book?.book_id ?? null);
  const mode = $derived<ReadMode>(parseReadMode(settings.readMode));
  const reference = $derived(mode === 'reference');
  const geometry = $derived(layout ? readerGeometry(layout) : null);
  // Everything in the area that is not the page: fitting only the page keeps the area from scrolling vertically.
  const zoom = $derived(zoomChoice === 'fit' ? (geometry ? fitZoom(areaH - chromeH, geometry) : 100) : Number(zoomChoice));
  const onLastPage = $derived(!!geometry && pages > 1 && page >= pages - 1);

  /** The platform's horizontal scrollbar height: 0 for overlay scrollbars (macOS), ~15-17px for classic ones. */
  function scrollbarThickness(): number {
    const probe = document.createElement('div');
    probe.style.cssText = 'position:absolute;visibility:hidden;width:50px;height:50px;overflow:scroll;';
    document.body.appendChild(probe);
    const t = probe.offsetHeight - probe.clientHeight;
    probe.remove();
    return Math.max(0, t);
  }

  /** Measures the non-page chrome: the area's padding, the strip's gap and nav row, the viewport border and a scrollbar. */
  function measureChrome() {
    const ps = pagesEl?.querySelector<HTMLElement>('.ps');
    const vp = ps?.querySelector<HTMLElement>('[role="region"]');
    if (!pagesEl || !ps || !vp) return;
    const cs = getComputedStyle(pagesEl);
    const pad = (parseFloat(cs.paddingTop) || 0) + (parseFloat(cs.paddingBottom) || 0);
    const next = pad + Math.max(0, ps.offsetHeight - vp.offsetHeight) + 2 + scrollbarThickness();
    if (next !== chromeH) chromeH = next;
  }
  $effect(() => {
    void geometry; void ready; void manuscript.version; void pagesEl;
    tick().then(measureChrome);
  });

  const worldId = $derived(manuscript.book?.world_id ?? null);
  const index = $derived(manuscript.chapters.findIndex((c) => c.id === manuscript.current?.id));
  const hasNext = $derived(index >= 0 && index < manuscript.chapters.length - 1);
  const characters = $derived(present.filter((p) => p.type === 'character'));
  const others = $derived(present.filter((p) => p.type !== 'character'));

  // The matcher is built once per alias set, never per paragraph.
  const matcher = $derived(new Matcher(aliases.map((a) => ({
    entryId: a.entry_id, alias: a.alias, caseSensitive: a.case_sensitive, ambiguous: a.ambiguous
  }))));
  const entryInfo = $derived(new Map(aliases.map((a) => [a.entry_id, { name: a.name, type: a.type }])));
  const mentions: MentionConfig = $derived({
    matcher, entries: entryInfo, enabled: reference && highlight, filterEntryId: reference ? filterId || null : null
  });

  onMount(async () => {
    // Make sure edits from the write view are saved (and the mentions index is fresh) before reading.
    await manuscript.flush();
    ready = true;
  });

  $effect(() => {
    const id = bookId;
    layout = null;
    layoutError = null;
    if (!id) return;
    data.getBookLayout(id).then(
      (l) => { if (bookId === id) layout = l.settings; },
      (e) => { if (bookId === id) layoutError = String(e); }
    );
  });

  // A new chapter starts on its first page.
  $effect.pre(() => { void manuscript.version; page = 0; pages = 1; });

  $effect(() => {
    if (!worldId) return;
    data.listWorldAliases(worldId).then((a) => (aliases = a), (e) => (error = String(e)));
  });

  $effect(() => {
    const id = manuscript.current?.id;
    if (!ready || !id) return;
    data.chapterCharacters(id).then(
      (p) => {
        if (manuscript.current?.id !== id) return;
        present = p;
        if (filterId && !p.some((x) => x.entry_id === filterId)) filterId = '';
      },
      (e) => (error = String(e))
    );
  });

  function openEntry(id: string, from: HTMLElement | null) {
    selectedId = id;
    trigger = from;
  }
  $effect(() => { if (!reference && selectedId) { selectedId = null; trigger = null; } });
  async function closePanel() {
    selectedId = null;
    await tick();
    if (trigger?.isConnected) trigger.focus();
    trigger = null;
  }
  async function go(delta: number) {
    const next = manuscript.chapters[index + delta];
    if (next) await manuscript.open(next.id);
  }
  async function openChapter(id: string) {
    if (id !== manuscript.current?.id) await manuscript.open(id);
  }
</script>

<main>
  <div class="bar">
    <button type="button" onclick={() => go(-1)} disabled={index <= 0}>Previous</button>
    <label class="pick">Chapter
      <select value={manuscript.current?.id ?? ''} onchange={(e) => openChapter(e.currentTarget.value)}>
        {#each manuscript.chapters as c (c.id)}<option value={c.id}>{chapterLabel(c)}</option>{/each}
      </select>
    </label>
    <button type="button" onclick={() => go(1)} disabled={!hasNext}>Next</button>
    {#if geometry && onLastPage && hasNext}
      <button type="button" class="next-chapter" onclick={() => go(1)}>Next chapter</button>
    {/if}
    <span class="sep"></span>
    <div class="modes" role="radiogroup" aria-label="Read as">
      <label><input type="radio" name="read-mode" value="book" checked={!reference} onchange={() => settings.setReadMode('book')} /> Book view</label>
      <label><input type="radio" name="read-mode" value="reference" checked={reference} onchange={() => settings.setReadMode('reference')} /> Reference view</label>
    </div>
    <label class="pick">Zoom
      <select bind:value={zoomChoice} disabled={!geometry}>
        <option value="fit">Fit</option>
        {#each READ_ZOOMS as z (z)}<option value={String(z)}>{z}%</option>{/each}
      </select>
    </label>
    {#if reference}
    <span class="sep"></span>
    <label class="check"><input type="checkbox" bind:checked={highlight} /> Highlight names</label>
    <label class="pick">Only
      <select bind:value={filterId} disabled={!highlight || present.length === 0}>
        <option value="">All names</option>
        {#each present as p (p.entry_id)}<option value={p.entry_id}>{p.name} ({typeLabel(p.type)})</option>{/each}
      </select>
    </label>
    {/if}
    {#if reference && highlight}
      <span class="legend" aria-label="Highlight key">
        <span class="mention" data-type="character">Character</span>
        <span class="mention" data-type="place">Place</span>
        <span class="mention" data-type="faction">Faction/family</span>
        <span class="mention" data-type="item">Other</span>
        <span class="mention-ambiguous">Ambiguous</span>
      </span>
    {/if}
  </div>
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  {#if layoutError}<p class="err" role="alert">The book layout could not be loaded, so the chapter is shown as a plain column. {layoutError}</p>{/if}
  {#if manuscript.current && ready && geometry && layout}
    <div class="pages" bind:clientHeight={areaH} bind:this={pagesEl}>
      {#key manuscript.version}
        <PageStrip {geometry} {zoom} label="Chapter pages" bind:page bind:pages>
          <ReadView paged bodyStyle={bodyCss(layout)} heading={chapterLabel(manuscript.current)} content={manuscript.current.content} {mentions}
                    onmention={(id, el) => openEntry(id, el)} />
        </PageStrip>
      {/key}
    </div>
  {:else if manuscript.current && ready && layoutError}
    <div class="scroll">
      {#key manuscript.version}
        <h1>{chapterLabel(manuscript.current)}</h1>
        <ReadView content={manuscript.current.content} {mentions}
                  onmention={(id, el) => openEntry(id, el)} />
      {/key}
    </div>
  {:else}
    <div class="scroll"><p class="empty">Loading…</p></div>
  {/if}
</main>

{#if reference}
<aside aria-label="Characters and details">
  <section aria-labelledby="present-h">
    <h2 id="present-h">Characters in this chapter</h2>
    {#if characters.length === 0}<p class="muted">None found yet.</p>{/if}
    <ul>
      {#each characters as p (p.entry_id)}
        <li><button type="button" class:on={selectedId === p.entry_id} onclick={(e) => openEntry(p.entry_id, e.currentTarget)}>
          {p.name} <span class="muted">×{p.mention_count}</span></button></li>
      {/each}
    </ul>
    {#if others.length}
      <h3>Other names</h3>
      <ul>
        {#each others as p (p.entry_id)}
          <li><button type="button" class:on={selectedId === p.entry_id} onclick={(e) => openEntry(p.entry_id, e.currentTarget)}>
            {p.name} <span class="muted">{typeLabel(p.type)} ×{p.mention_count}</span></button></li>
        {/each}
      </ul>
    {/if}
  </section>
  {#if selectedId}
    <hr />
    {#key selectedId}
      <CharacterPanel entryId={selectedId} currentChapterId={manuscript.current?.id ?? null}
                      onclose={closePanel} onopenchapter={openChapter} />
    {/key}
  {/if}
</aside>
{/if}

<style>
  main { flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .bar { display: flex; flex-wrap: wrap; gap: 0.5rem 0.75rem; align-items: center; padding: 0.5rem 1rem; border-bottom: 1px solid var(--divider); }
  .bar button { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.25rem 0.6rem; cursor: pointer; }
  .bar button:disabled { opacity: 0.5; cursor: default; }
  .pick, .check { display: flex; gap: 0.4rem; align-items: center; font-size: 0.85rem; color: var(--muted); }
  .bar select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.25rem; max-width: 16rem; }
  .sep { width: 1px; height: 1.4rem; background: var(--divider); }
  .legend { display: flex; gap: 0.6rem; font-size: 0.8rem; margin-left: auto; }
  .scroll { flex: 1; overflow: auto; }
  .pages { flex: 1; min-height: 0; overflow: auto; padding: 0.5rem 1rem; }
  .modes { display: flex; gap: 0.75rem; font-size: 0.85rem; color: var(--muted); }
  .modes label { display: flex; gap: 0.3rem; align-items: center; }
  h1 { max-width: 42rem; margin: 1.5rem auto 0; padding: 0 1rem; font-family: var(--font-prose); font-size: 1.6rem; }
  .empty, .muted { color: var(--muted); } .empty { padding: 2rem; }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 1rem; margin: 0; }
  aside { width: 22rem; flex: none; border-left: 1px solid var(--divider); background: var(--surface); overflow: auto; padding: 0.75rem 1rem; }
  aside h2 { margin: 0 0 0.4rem; font-size: 0.85rem; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); }
  aside h3 { margin: 0.8rem 0 0.2rem; font-size: 0.75rem; color: var(--muted); }
  aside ul { list-style: none; margin: 0; padding: 0; }
  aside li button { width: 100%; text-align: left; background: none; border: 1px solid transparent; border-radius: var(--radius); padding: 0.25rem 0.4rem; cursor: pointer; }
  aside li button:hover { background: var(--hover); } aside li button.on { background: var(--accent-soft); border-color: var(--accent); }
  hr { border: 0; border-top: 1px solid var(--divider); margin: 1rem 0; }

  /* Legend swatches reuse the highlight styles (the editor's are scoped to its own container). */
  .legend .mention, .legend .mention-ambiguous { padding: 0 0.2rem; }
  .legend .mention { text-decoration-line: underline; text-decoration-thickness: 2px; text-underline-offset: 0.2em; }
  .legend .mention[data-type='character'] { text-decoration-style: solid; text-decoration-color: var(--m-character); }
  .legend .mention[data-type='place'] { text-decoration-style: dotted; text-decoration-color: var(--m-place); }
  .legend .mention[data-type='faction'] { text-decoration-style: dashed; text-decoration-color: var(--m-group); }
  .legend .mention[data-type='item'] { text-decoration-style: double; text-decoration-color: var(--m-thing); }
  .legend .mention-ambiguous { outline: 1px dashed var(--m-ambiguous); outline-offset: 1px; }
</style>
