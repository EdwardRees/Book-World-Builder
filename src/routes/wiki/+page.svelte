<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import EntryList from '$lib/wiki/EntryList.svelte';
  import PlaceTree from '$lib/wiki/PlaceTree.svelte';
  import { azGroups, wikiHref } from '$lib/wiki';
  import { snippetParts } from '$lib/wiki/snippet';
  import { ENTRY_TYPES, chapterRefLabel, typeLabel } from '$lib/world';
  import type {
    ChapterHit, EntryHit, EntryType, FactHit, FoundEntry, IndexEntry, PlaceTreeNode, Tag
  } from '$lib/types';

  /*
   * URL scheme (all on /wiki, so no entry slug can ever collide with a view):
   *   /wiki                    recently edited
   *   /wiki?view=az            A-Z
   *   /wiki?view=type          grouped by type   (&type=place: just that type)
   *   /wiki?view=tags          all tags          (&tag=main cast: entries with that tag)
   *   /wiki?view=places        the place hierarchy as a collapsible tree
   *   /wiki?q=mira             search            (&scope=entries|manuscript|facts, &aliases=0 to match text only)
   */
  const params = $derived(page.url.searchParams);
  const q = $derived((params.get('q') ?? '').trim());
  const scope = $derived((params.get('scope') === 'entries' ? 'entries' : params.get('scope') === 'manuscript' ? 'manuscript' : params.get('scope') === 'facts' ? 'facts' : 'all'));
  const expand = $derived(params.get('aliases') !== '0');
  const tagName = $derived(params.get('tag'));
  const typeParam = $derived(ENTRY_TYPES.some((t) => t.type === params.get('type')) ? (params.get('type') as EntryType) : null);
  const view = $derived(
    q ? 'search' : tagName ? 'tag' : params.get('view') === 'tags' ? 'tags' : typeParam || params.get('view') === 'type' ? 'type'
      : params.get('view') === 'az' ? 'az' : params.get('view') === 'places' ? 'places' : 'recent'
  );
  const worldId = $derived(manuscript.book?.world_id ?? null);

  let entries = $state<IndexEntry[]>([]);
  let tags = $state<Tag[]>([]);
  let places = $state<PlaceTreeNode[]>([]);
  let entryHits = $state<EntryHit[]>([]);
  let chapterHits = $state<ChapterHit[]>([]);
  let factHits = $state<FactHit[]>([]);
  let foundEntries = $state<FoundEntry[]>([]);
  let loading = $state(false);
  let error = $state<string | null>(null);

  $effect(() => {
    const w = worldId;
    const v = view, qq = q, sc = scope, ex = expand, tn = tagName, ty = typeParam;
    if (!w) return;
    let live = true;
    loading = true;
    error = null;
    (async () => {
      try {
        if (v === 'search') {
          const [r, f, fx] = await Promise.all([
            sc === 'manuscript' || sc === 'facts' ? Promise.resolve(null) : data.search(w, qq, 'entries', 40),
            sc === 'entries' || sc === 'facts' ? Promise.resolve(null) : data.findInManuscript(w, qq, ex, 200),
            sc === 'all' || sc === 'facts' ? data.search(w, qq, 'facts', 40) : Promise.resolve(null)
          ]);
          if (!live) return;
          factHits = fx?.facts ?? [];
          entryHits = r?.entries ?? [];
          chapterHits = f?.chapters ?? [];
          foundEntries = f?.entries ?? [];
        } else if (v === 'tags' || v === 'tag') {
          const all = await data.listTags(w);
          if (!live) return;
          tags = all;
          const tag = tn ? all.find((t) => t.name.toLowerCase() === tn.toLowerCase()) : null;
          entries = tn ? (tag ? await data.wikiIndex(w, { tagId: tag.id, sort: 'name' }) : []) : [];
        } else if (v === 'places') {
          const t = await data.placeTree(w);
          if (live) places = t;
        } else if (v === 'recent') {
          entries = await data.wikiIndex(w, { sort: 'recent', limit: 25 });
        } else {
          entries = await data.wikiIndex(w, { type: ty, sort: 'name' });
        }
      } catch (e) {
        if (live) error = String(e);
      } finally {
        if (live) loading = false;
      }
    })();
    return () => { live = false; };
  });

  const href = (id: string, slug: string) => wikiHref(slug);
  const tagHref = (t: Tag) => `/wiki?tag=${encodeURIComponent(t.name)}`;
  const az = $derived(azGroups(entries));
  const byType = $derived(
    ENTRY_TYPES.map((t) => ({ ...t, entries: entries.filter((e) => e.type === t.type) })).filter((g) => g.entries.length)
  );
  const tagMissing = $derived(view === 'tag' && !loading && !tags.some((t) => t.name.toLowerCase() === (tagName ?? '').toLowerCase()));

  function searchUrl(over: Record<string, string | null>) {
    const u = new URLSearchParams(params);
    for (const [k, v] of Object.entries(over)) { if (v === null) u.delete(k); else u.set(k, v); }
    return `/wiki?${u.toString()}`;
  }

  async function openChapter(id: string) {
    await manuscript.open(id);
    await goto('/write');
  }

  const views = [
    { id: 'recent', label: 'Recently edited', url: '/wiki' },
    { id: 'az', label: 'A–Z', url: '/wiki?view=az' },
    { id: 'type', label: 'By type', url: '/wiki?view=type' },
    { id: 'places', label: 'Places', url: '/wiki?view=places' },
    { id: 'tags', label: 'By tag', url: '/wiki?view=tags' }
  ];
  const activeView = $derived(view === 'tag' ? 'tags' : view);
</script>

<svelte:head><title>{q ? `Search: ${q} · Wiki` : 'Wiki'}</title></svelte:head>

<h1>{q ? `Search results for “${q}”` : 'Wiki'}</h1>

{#if !q}
  <nav class="views" aria-label="Wiki views">
    {#each views as v}
      <a href={v.url} aria-current={activeView === v.id ? 'page' : undefined}>{v.label}</a>
    {/each}
  </nav>
{/if}

{#if error}<p class="err" role="alert">{error}</p>{/if}
{#if loading}<p class="muted" role="status">Loading…</p>{/if}

{#if view === 'search'}
  <div class="scopes" role="group" aria-label="What to search">
    <a href={searchUrl({ scope: null })} aria-current={scope === 'all' ? 'true' : undefined}>Everything</a>
    <a href={searchUrl({ scope: 'entries' })} aria-current={scope === 'entries' ? 'true' : undefined}>Entries</a>
    <a href={searchUrl({ scope: 'manuscript' })} aria-current={scope === 'manuscript' ? 'true' : undefined}>Manuscript</a>
    <a href={searchUrl({ scope: 'facts' })} aria-current={scope === 'facts' ? 'true' : undefined}>Facts</a>
    {#if scope === 'all' || scope === 'manuscript'}
      <button type="button" class="opt" aria-pressed={expand} onclick={() => goto(searchUrl({ aliases: expand ? '0' : null }))}>
        Include other names of a matching entry
      </button>
    {/if}
  </div>

  {#if scope === 'all' || scope === 'entries'}
    <section aria-labelledby="r-entries">
      <h2 id="r-entries">Entries <span class="count">{entryHits.length}</span></h2>
      {#if entryHits.length === 0 && !loading}<p class="muted">No entries match.</p>{/if}
      <ul class="hits">
        {#each entryHits as h (h.id)}
          <li>
            <a class="name" href={wikiHref(h.slug)}>{h.name}</a> <span class="type">{typeLabel(h.type)}</span>
            <p class="snip">{#each snippetParts(h.snippet) as p}{#if p.hit}<mark>{p.text}</mark>{:else}{p.text}{/if}{/each}</p>
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  {#if scope === 'all' || scope === 'facts'}
    <section aria-labelledby="r-facts">
      <h2 id="r-facts">Story facts <span class="count">{factHits.length}</span></h2>
      <p class="muted">Secrets, lies and rumours from the Story lens. These are for you only and are never published.</p>
      {#if factHits.length === 0 && !loading}<p class="muted">No facts match.</p>{/if}
      <ul class="hits">
        {#each factHits as h (h.id)}
          <li data-fact={h.id}>
            <a class="name" href={`/lens?mode=fact&fact=${encodeURIComponent(h.id)}`}
               aria-label={`Who knows this fact in the Story lens: ${snippetParts(h.snippet).map((p) => p.text).join('')}`}>Who knows this?</a>
            {#if !h.is_true}<span class="type">lie or rumour</span>{/if}
            {#if h.about_entry_name}<span class="type">about {h.about_entry_name}</span>{/if}
            <p class="snip">{#each snippetParts(h.snippet) as p}{#if p.hit}<mark>{p.text}</mark>{:else}{p.text}{/if}{/each}</p>
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  {#if scope === 'all' || scope === 'manuscript'}
    <section aria-labelledby="r-chapters">
      <h2 id="r-chapters">In the manuscript <span class="count">{chapterHits.length}</span></h2>
      {#each foundEntries as f (f.entry_id)}
        <p class="found">
          {#if expand}“{q}” is {f.matched.toLowerCase() === f.name.toLowerCase() ? 'the name of' : 'a name for'}
            <a href={wikiHref(f.slug)}>{f.name}</a>,
            so chapters using any of its names are included: {f.terms.join(', ')}.{/if}
        </p>
      {/each}
      {#if chapterHits.length === 0 && !loading}<p class="muted">No chapters match.</p>{/if}
      <ul class="hits">
        {#each chapterHits as c (c.chapter_id)}
          <li>
            <button type="button" class="linkbtn" onclick={() => openChapter(c.chapter_id)}>{chapterRefLabel(c)}</button>
            {#if c.via_entries.length}
              <span class="type">{c.via_entries.map((v) => `${v.name} ×${v.mention_count}`).join(', ')}</span>
            {/if}
            {#if c.snippet}<p class="snip">{#each snippetParts(c.snippet) as p}{#if p.hit}<mark>{p.text}</mark>{:else}{p.text}{/if}{/each}</p>{/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}
{:else if view === 'recent'}
  {#if entries.length === 0 && !loading}
    <p class="muted">Nothing here yet. Create entries in <a href="/world">World</a>.</p>
  {:else}
    <EntryList {entries} {href} {tagHref} showUpdated />
  {/if}
{:else if view === 'az'}
  {#if az.length}
    <nav class="letters" aria-label="Jump to letter">
      {#each az as g}<a href="#letter-{g.letter === '#' ? 'other' : g.letter}">{g.letter}</a>{/each}
    </nav>
  {/if}
  {#each az as g (g.letter)}
    <section aria-labelledby="letter-{g.letter === '#' ? 'other' : g.letter}">
      <h2 id="letter-{g.letter === '#' ? 'other' : g.letter}">{g.letter}</h2>
      <EntryList entries={g.entries} {href} {tagHref} showTags={false} />
    </section>
  {:else}
    {#if !loading}<p class="muted">No entries yet.</p>{/if}
  {/each}
{:else if view === 'type'}
  <nav class="views" aria-label="Entry types">
    <a href="/wiki?view=type" aria-current={!typeParam ? 'page' : undefined}>All types</a>
    {#each ENTRY_TYPES as t}<a href="/wiki?type={t.type}" aria-current={typeParam === t.type ? 'page' : undefined}>{t.plural}</a>{/each}
  </nav>
  {#each byType as g (g.type)}
    <section aria-labelledby="type-{g.type}">
      <h2 id="type-{g.type}">{g.plural} <span class="count">{g.entries.length}</span></h2>
      <EntryList entries={g.entries} {href} {tagHref} showTags={false} />
    </section>
  {:else}
    {#if !loading}<p class="muted">No entries of this type yet.</p>{/if}
  {/each}
{:else if view === 'places'}
  <PlaceTree nodes={places} {href} label="All places, nested by what they are inside" />
{:else if view === 'tags'}
  {#if tags.length === 0 && !loading}
    <p class="muted">No tags yet. Add tags to an entry in <a href="/world">World</a>.</p>
  {:else}
    <ul class="tagcloud" aria-label="All tags">
      {#each tags as t (t.id)}
        <li><a href={tagHref(t)}><span aria-hidden="true">#</span>{t.name} <span class="count">{t.count}</span></a></li>
      {/each}
    </ul>
  {/if}
{:else if view === 'tag'}
  <p><a href="/wiki?view=tags">← All tags</a></p>
  {#if tagMissing}
    <p class="muted">There is no tag called “{tagName}”.</p>
  {:else}
    <h2>Tagged #{tagName} <span class="count">{entries.length}</span></h2>
    {#if entries.length === 0 && !loading}<p class="muted">No entries have this tag.</p>{/if}
    <EntryList {entries} {href} {tagHref} />
  {/if}
{/if}

<style>
  h1 { margin: 0 0 1rem; font-size: 1.7rem; }
  h2 { margin: 1.5rem 0 0.5rem; font-size: 1.15rem; }
  .views, .scopes, .letters { display: flex; flex-wrap: wrap; gap: 0.4rem; margin-bottom: 1rem; }
  .views a, .scopes a, .letters a { padding: 0.25rem 0.7rem; border: 1px solid var(--border); border-radius: 999px; color: var(--fg); text-decoration: none; font-size: 0.9rem; background: var(--surface); }
  .views a:hover, .scopes a:hover, .letters a:hover { background: var(--hover); }
  .views a[aria-current], .scopes a[aria-current] { background: var(--accent-soft); border-color: var(--accent); font-weight: 600; }
  .opt { padding: 0.25rem 0.7rem; border: 1px solid var(--border); border-radius: 999px; background: var(--surface); color: var(--fg); cursor: pointer; font-size: 0.9rem; }
  .opt[aria-pressed='true'] { background: var(--accent-soft); border-color: var(--accent); font-weight: 600; }
  .letters a { padding: 0.15rem 0.5rem; border-radius: var(--radius); }
  .hits { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.9rem; }
  .name { font-weight: 600; color: var(--accent); }
  .type, .count { font-size: 0.8rem; color: var(--muted); margin-left: 0.3rem; }
  .snip { margin: 0.15rem 0 0; font-size: 0.92rem; overflow-wrap: anywhere; }
  mark { background: var(--accent-soft); color: inherit; font-weight: 700; text-decoration: underline; padding: 0 0.1em; border-radius: 2px; }
  .found { margin: 0 0 0.6rem; font-size: 0.9rem; color: var(--muted); }
  .found a, .muted a, p a { color: var(--accent); }
  .linkbtn { background: none; border: none; padding: 0; color: var(--accent); text-decoration: underline; cursor: pointer; font: inherit; font-weight: 600; text-align: left; }
  .tagcloud { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 0.5rem; }
  .tagcloud a { display: inline-block; padding: 0.2rem 0.75rem; border: 1px solid var(--border); border-radius: 999px; background: var(--surface); color: var(--fg); text-decoration: none; }
  .tagcloud a:hover { background: var(--hover); }
  .muted { color: var(--muted); }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); }
</style>
