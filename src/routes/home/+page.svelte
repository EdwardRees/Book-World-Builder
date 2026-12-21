<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { goto } from '$app/navigation';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { data } from '$lib/data';
  import { movedOrder } from '$lib/books';
  import { shelfItems } from '$lib/bookshelf';
  import { assetUrl, forgetAsset, pickAndImport } from '$lib/assets';
  import { settings } from '$lib/stores/settings.svelte';
  import { web } from '$lib/stores/web.svelte';
  import BookShelf from '$lib/components/BookShelf.svelte';
  import BookManager from '$lib/components/BookManager.svelte';

  // Counts change as you write, so reload them whenever this screen opens. Nothing refreshes the shelf by itself:
  // every action below that changes books or worlds reloads it.
  onMount(async () => {
    try {
      await manuscript.flush();
      await manuscript.refreshBooks();
      await manuscript.refreshShelf();
    } catch (e) {
      manuscript.error = String(e);
    }
  });

  const items = $derived(shelfItems(manuscript.shelf));
  const allBooks = $derived(manuscript.shelf.flatMap((w) => w.books));
  const findBook = (bookId: string) => allBooks.find((b) => b.book_id === bookId);
  /** Reloads the shelf, and the active world's list too when `worldId` is the active world. */
  async function refresh(worldId?: string) {
    if (!worldId || worldId === manuscript.book?.world_id) await manuscript.refreshBooks();
    await manuscript.refreshShelf();
  }

  // Covers: display URL and alt text per book, loaded through the adapter when the book list changes.
  type CoverView = { assetId: string; url: string | null; alt: string };
  let covers = $state<Record<string, CoverView>>({});
  $effect(() => {
    const wanted = allBooks.filter((b) => b.cover_asset_id).map((b) => [b.book_id, b.cover_asset_id as string] as const);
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

  /** Imports into the book's own world, so the image goes (and later moves) with that world. */
  async function pickCover(bookId: string): Promise<CoverView | null> {
    const worldId = findBook(bookId)?.world_id;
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
    const book = findBook(bookId);
    const old = book?.cover_asset_id;
    await data.setBookCover(bookId, assetId, alt);
    await refresh(book?.world_id);
    if (old && old !== assetId) await dropIfUnused(old);
  }
  async function clearCover(bookId: string) {
    const book = findBook(bookId);
    const old = book?.cover_asset_id;
    await data.setBookCover(bookId, null);
    await refresh(book?.world_id);
    await dropIfUnused(old);
  }

  async function open(bookId: string) {
    await manuscript.switchBook(bookId);
    await manuscript.refreshShelf();
    await goto('/write');
  }
  /** A new book is standalone: a world of its own. It becomes the active book. */
  async function create(title: string, subtitle: string | null, author: string | null) {
    const b = await manuscript.createStandalone(title, subtitle, author);
    await manuscript.switchBook(b.book_id);
    await manuscript.refreshShelf();
  }
  /** "Add book to this series": a new book in that series' world, made active like any new book. */
  async function addToSeries(worldId: string, title: string) {
    const b = await data.createBook(worldId, title);
    await manuscript.switchBook(b.book_id);
    await refresh(worldId);
  }
  /** Names a series ("Start new series with this book", or a rename). Only the name and the shelf change. */
  async function nameSeries(worldId: string, name: string) {
    await data.nameSeries(worldId, name);
    await manuscript.refreshShelf();
  }
  /** Saves pending edits, then takes the safety backup (so it holds them); when it fails nothing is deleted and the
   *  error shows. Resolves to the backup's file name (desktop) for the status message. When the world went too, its
   *  image files are cleaned up last; that step never fails the delete. */
  async function remove(bookId: string) {
    await manuscript.flush();
    const backup = await data.safetyBackup();
    const report = await manuscript.deleteBook(bookId);
    await manuscript.refreshShelf();
    try {
      if (report?.impact?.world_deleted) await data.purgeOrphanAssets();
    } catch (e) {
      console.warn('Could not remove unused image files', e);
    }
    return backup;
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
  /** Reorders within the book's own series (any world, not only the active one). */
  async function move(worldId: string, bookId: string, dir: -1 | 1) {
    const series = items.find((it) => it.kind === 'series' && it.worldId === worldId);
    const ids = series?.kind === 'series' ? series.books.map((b) => b.book_id) : [];
    const next = movedOrder(ids, ids.indexOf(bookId), dir);
    if (!next) return;
    await data.reorderBooks(worldId, next);
    await refresh(worldId);
  }
</script>

<main>
  <div class="top">
    <h1>{manuscript.book || (settings.loaded && manuscript.ready) ? 'Your books' : 'Loading…'}</h1>
    {#if settings.loaded}
      <div role="radiogroup" aria-label="View" class="view">
        <label><input type="radio" name="home-view" value="shelf" checked={view === 'shelf'} onchange={() => chooseView('shelf')} /> Shelf</label>
        <label><input type="radio" name="home-view" value="manage" checked={view === 'manage'} onchange={() => chooseView('manage')} onclick={() => { if (forceManage) void chooseView('manage'); }} /> Manage</label>
      </div>
    {/if}
  </div>
  <p class="lead">Your series and standalone books. The books of a series share one world of characters and places; a standalone book has its own. The active book is the one Write, Read, Import, Export and Progress work on, and the World page shows its world; open a book to make it active. Use Manage to reorder, edit, add covers or delete.</p>
  {#if !settings.loaded || (!manuscript.book && !manuscript.ready)}
    <!-- the saved view or the active book is not known yet; show neither rather than flash the default -->
  {:else if view === 'manage' || !manuscript.book}
    <!-- no book yet (init has settled and found none): Manage can create or open one, so there is no dead end -->
    <BookManager
      {items}
      activeId={manuscript.book?.book_id ?? null}
      onopen={open}
      oncreate={create}
      onupdate={(id, u) => manuscript.updateAnyBook(id, u)}
      onmove={move}
      ondelete={remove}
      onimpact={(id) => data.bookDeleteImpact(id)}
      {covers}
      onpickcover={pickCover}
      onsetcover={setCover}
      onclearcover={clearCover}
      isWeb={web.active} />
  {:else}
    <BookShelf
      {items}
      activeId={manuscript.book?.book_id ?? null}
      {covers}
      onopen={open}
      oncreate={startCreate}
      onaddtoseries={addToSeries}
      onnameseries={nameSeries}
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
