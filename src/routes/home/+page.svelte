<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { goto } from '$app/navigation';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { data } from '$lib/data';
  import { movedOrder } from '$lib/books';
  import { assetUrl, forgetAsset, pickAndImport } from '$lib/assets';
  import { settings } from '$lib/stores/settings.svelte';
  import BookShelf from '$lib/components/BookShelf.svelte';
  import BookManager from '$lib/components/BookManager.svelte';

  // Counts change as you write, so reload them whenever this screen opens.
  onMount(async () => {
    try {
      await manuscript.flush();
      await manuscript.refreshBooks();
    } catch (e) {
      manuscript.error = String(e);
    }
  });

  // Covers: display URL and alt text per book, loaded through the adapter when the book list changes.
  type CoverView = { assetId: string; url: string | null; alt: string };
  let covers = $state<Record<string, CoverView>>({});
  $effect(() => {
    const wanted = manuscript.books.filter((b) => b.cover_asset_id).map((b) => [b.book_id, b.cover_asset_id as string] as const);
    let live = true;
    (async () => {
      const next: Record<string, CoverView> = {};
      for (const [bookId, assetId] of wanted) {
        try {
          const [asset, url] = await Promise.all([data.getAsset(assetId), assetUrl(assetId).catch(() => null)]);
          next[bookId] = { assetId, url, alt: asset.alt_text };
        } catch {
          /* a missing image simply shows no cover */
        }
      }
      if (live) covers = next;
    })();
    return () => { live = false; };
  });

  async function pickCover(): Promise<CoverView | null> {
    const worldId = manuscript.book?.world_id;
    if (!worldId) return null;
    const asset = await pickAndImport(worldId);
    return asset ? { assetId: asset.id, url: await assetUrl(asset.id).catch(() => null), alt: asset.alt_text } : null;
  }
  /** Removes an image that nothing uses any more (the same tidy-up as replacing a profile image); a refusal is fine. */
  async function dropIfUnused(assetId: string | null | undefined) {
    if (!assetId) return;
    try { await data.deleteAsset(assetId, false); forgetAsset(assetId); } catch { /* keep it */ }
  }
  async function setCover(bookId: string, assetId: string, alt: string) {
    const old = manuscript.books.find((b) => b.book_id === bookId)?.cover_asset_id;
    await data.setBookCover(bookId, assetId, alt);
    await manuscript.refreshBooks();
    if (old && old !== assetId) await dropIfUnused(old);
  }
  async function clearCover(bookId: string) {
    const old = manuscript.books.find((b) => b.book_id === bookId)?.cover_asset_id;
    await data.setBookCover(bookId, null);
    await manuscript.refreshBooks();
    await dropIfUnused(old);
  }

  async function open(bookId: string) {
    await manuscript.switchBook(bookId);
    await goto('/write');
  }
  async function create(title: string, subtitle: string | null, author: string | null) {
    const b = await manuscript.createBook(title, subtitle, author);
    if (b) await manuscript.switchBook(b.book_id);
  }
  // The shelf's "+" shows Manage for this visit only; it does not change the remembered launch view.
  let forceManage = $state(false);
  const view = $derived(forceManage ? 'manage' : settings.homeView);
  function chooseView(v: 'shelf' | 'manage') {
    forceManage = false;
    return settings.setHomeView(v);
  }
  /** The shelf's "+" opens the Manage view, where the Add a book form lives, and puts the cursor in its title. */
  async function startCreate() {
    forceManage = true;
    await tick();
    document.getElementById('new-book-title')?.focus();
  }
  async function move(bookId: string, dir: -1 | 1) {
    const ids = manuscript.books.map((b) => b.book_id);
    const next = movedOrder(ids, ids.indexOf(bookId), dir);
    if (next) await manuscript.reorderBooks(next);
  }
</script>

<main>
  <div class="top">
    <h1>{manuscript.book || (settings.loaded && manuscript.ready) ? 'Your world' : 'Loading…'}</h1>
    {#if settings.loaded}
      <div role="radiogroup" aria-label="View" class="view">
        <label><input type="radio" name="home-view" value="shelf" checked={view === 'shelf'} onchange={() => chooseView('shelf')} /> Shelf</label>
        <label><input type="radio" name="home-view" value="manage" checked={view === 'manage'} onchange={() => chooseView('manage')} onclick={() => { if (forceManage) void chooseView('manage'); }} /> Manage</label>
      </div>
    {/if}
  </div>
  <p class="lead">The books of this world, in story order. The active book is the one Write, Read, Import, Export and Progress work on; open one to make it active. Use Manage to reorder, edit, add covers or delete.</p>
  {#if !settings.loaded || (!manuscript.book && !manuscript.ready)}
    <!-- the saved view or the active book is not known yet; show neither rather than flash the default -->
  {:else if view === 'manage' || !manuscript.book}
    <!-- no book yet (init has settled and found none): Manage can create or open one, so there is no dead end -->
    <BookManager
      books={manuscript.books}
      activeId={manuscript.book?.book_id ?? null}
      onopen={open}
      oncreate={create}
      onupdate={(id, u) => manuscript.updateAnyBook(id, u)}
      onmove={move}
      ondelete={async (id) => void (await manuscript.deleteBook(id))}
      onimpact={(id) => data.bookDeleteImpact(id)}
      {covers}
      onpickcover={pickCover}
      onsetcover={setCover}
      onclearcover={clearCover} />
  {:else}
    <BookShelf
      books={manuscript.books}
      activeId={manuscript.book?.book_id ?? null}
      {covers}
      onopen={open}
      oncreate={startCreate}
      worldHref="/world" />
  {/if}
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem; max-width: 70rem; }
  .top { display: flex; align-items: baseline; justify-content: space-between; gap: 1rem; flex-wrap: wrap; }
  h1 { margin-top: 0; }
  .view { display: flex; gap: 1rem; }
  .lead { color: var(--muted); max-width: 45rem; }
</style>
