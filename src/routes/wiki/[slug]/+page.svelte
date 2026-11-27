<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import EntryPage from '$lib/wiki/EntryPage.svelte';
  import { wikiHref } from '$lib/wiki';
  import { loadWikiPage, resolveBodyImage } from '$lib/wikiData';
  import { bookStatesView, riskReason } from '$lib/bookStatesView';
  import type { BookStatesSectionData, WikiPageData } from '$lib/wiki/page';
  import type { BookState, RevealPoint, Tag } from '$lib/types';

  const slug = $derived(page.params.slug ?? '');
  const worldId = $derived(manuscript.book?.world_id ?? null);

  let entry = $state<WikiPageData | null>(null);
  let slugs = $state<Record<string, string>>({});
  let missing = $state(false);
  let error = $state<string | null>(null);

  // "In each book": hidden by default when the entry's reveal chapter is in the active book or later, and only
  // books up to the active book unless the reader asks for the rest.
  let states = $state<BookState[]>([]);
  let reveal = $state<RevealPoint | null>(null);
  let notesChoice = $state<boolean | null>(null); // null = the safe default
  let includeLater = $state(false);
  const activeOrder = $derived(manuscript.books.find((b) => b.book_id === manuscript.book?.book_id)?.series_order ?? null);
  const baseView = $derived(bookStatesView({ states, reveal, activeOrder, showNotes: true, includeLater }));
  const showNotes = $derived(notesChoice ?? baseView.defaultShowNotes);
  const statesView = $derived(bookStatesView({ states, reveal, activeOrder, showNotes, includeLater }));
  const bookStates = $derived<BookStatesSectionData | null>(
    states.length === 0
      ? null
      : {
          items: statesView.items,
          showNotes,
          includeLater,
          hiddenNow: statesView.hiddenNow,
          laterCount: statesView.laterCount,
          reason: riskReason(reveal, statesView),
          ontogglenotes: (on) => (notesChoice = on),
          ontogglelater: (on) => (includeLater = on)
        }
  );

  $effect(() => {
    const s = slug;
    const w = worldId;
    if (!w) return;
    let live = true;
    entry = null;
    missing = false;
    error = null;
    (async () => {
      try {
        const hit = await data.resolveSlug(w, s);
        if (!live) return;
        if (!hit) { missing = true; return; }
        if (hit.redirected) {
          // an old address: carry on at the entry's current one
          await goto(wikiHref(hit.slug), { replaceState: true });
          return;
        }
        const loaded = await loadWikiPage(hit.entry_id);
        if (!live) return;
        const [bs, rp] = await Promise.all([data.listEntryBookStates(loaded.id), data.entryRevealPoint(loaded.id)]);
        if (!live) return;
        slugs = Object.fromEntries(Object.values(loaded.entries).map((e) => [e.id, e.slug]));
        states = bs;
        reveal = rp;
        notesChoice = null;
        includeLater = false;
        entry = loaded;
      } catch (e) {
        if (live) error = String(e);
      }
    })();
    return () => { live = false; };
  });

  const href = (id: string, s?: string) => {
    const target = s ?? slugs[id];
    return target ? wikiHref(target) : `/world?entry=${encodeURIComponent(id)}`;
  };
  const atlasHref = (mapId: string, itemId?: string) =>
    `/atlas?map=${encodeURIComponent(mapId)}${itemId ? `&item=${encodeURIComponent(itemId)}` : ''}`;
  const tagHref = (t: Tag) => `/wiki?tag=${encodeURIComponent(t.name)}`;

  async function openChapter(id: string) {
    await manuscript.open(id);
    await goto('/write');
  }
</script>

<svelte:head><title>{entry ? `${entry.name} · Wiki` : 'Wiki'}</title></svelte:head>

{#if error}
  <p class="err" role="alert">{error}</p>
{:else if missing}
  <section aria-labelledby="nf">
    <h1 id="nf">No entry here</h1>
    <p>There is no entry at “{slug}”, and it was never renamed from that.</p>
    <p><a href="/wiki?q={encodeURIComponent(slug.replace(/-/g, ' '))}">Search the wiki for it</a> or <a href="/wiki">go to the wiki home</a>.</p>
  </section>
{:else if entry}
  <EntryPage page={entry} {href} {tagHref} editHref={`/world?entry=${encodeURIComponent(entry.id)}`}
             onopenchapter={openChapter} resolveImage={resolveBodyImage}
             familyHref={`/family?entry=${encodeURIComponent(entry.id)}`} {atlasHref} {bookStates} />
{:else}
  <p class="muted" role="status">Loading…</p>
{/if}

<style>
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); }
  .muted { color: var(--muted); }
  a { color: var(--accent); }
</style>
