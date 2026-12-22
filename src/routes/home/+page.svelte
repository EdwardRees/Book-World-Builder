<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { goto } from '$app/navigation';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { data } from '$lib/data';
  import { movedOrder } from '$lib/books';
  import { seriesDisplayName, shelfItems } from '$lib/bookshelf';
  import { joinTargets } from '$lib/joinReview';
  import type { JoinChoice } from '$lib/types';
  import { assetUrl, forgetAsset, pickAndImport } from '$lib/assets';
  import { settings } from '$lib/stores/settings.svelte';
  import { web } from '$lib/stores/web.svelte';
  import BookShelf from '$lib/components/BookShelf.svelte';
  import BookManager from '$lib/components/BookManager.svelte';
  import JoinSeriesDialog from '$lib/components/JoinSeriesDialog.svelte';
  import LeaveSeriesDialog from '$lib/components/LeaveSeriesDialog.svelte';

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
  // Announcements for screen readers (cleared first so a repeat is read again), for results shown after a dialog closes.
  let announcement = $state('');
  let announceTimer: ReturnType<typeof setTimeout> | undefined;
  function announce(text: string) {
    announcement = '';
    clearTimeout(announceTimer);
    announceTimer = setTimeout(() => (announcement = text), 50);
  }

  /** "Join a series…": the book being joined and the control focus goes back to when the dialog closes. */
  let joining = $state<{ bookId: string; back: string } | null>(null);
  const joinWorld = $derived(joining ? manuscript.shelf.find((w) => w.books.some((b) => b.book_id === joining!.bookId)) : undefined);
  const targets = $derived(joining ? joinTargets(manuscript.shelf, joining.bookId) : []);
  /** Closes the join or leave dialog and focuses the first of `selectors` still on the page (the book may have moved). */
  async function endDialog(...selectors: string[]) {
    joining = null;
    leaving = null;
    await tick();
    for (const sel of selectors) {
      const el = document.querySelector<HTMLElement>(sel);
      if (el) { el.focus(); return; }
    }
  }
  /** Where focus goes after a join or leave committed: the control it was opened from, else the book itself. */
  const afterMove = (m: { bookId: string; back: string }) => [m.back, `[data-book="${m.bookId}"] button.book`, `[data-book="${m.bookId}"] [data-act="open"]`];
  /** Saves pending edits, checks the join with a dry run (so a refusal leaves no backup behind), takes the safety
   *  backup (so it holds the edits), then joins; a rejection at any step is shown by the dialog and nothing is joined.
   *  The book stays active; the store follows it into its new world. */
  async function join(targetWorldId: string, choices: JoinChoice[], newSeriesName: string | null) {
    const j = joining;
    if (!j) return;
    const title = findBook(j.bookId)?.title ?? '';
    const other = targets.find((t) => t.worldId === targetWorldId)?.title;
    await manuscript.flush();
    await data.checkJoin(j.bookId, targetWorldId, choices, newSeriesName);
    const backup = await data.safetyBackup();
    const world = await manuscript.joinSeries(j.bookId, targetWorldId, choices, newSeriesName);
    const series = seriesDisplayName(world.name);
    let msg = other !== undefined ? `“${title}” and “${other}” are now the series “${series}”.` : `“${title}” joined the series “${series}”.`;
    if (backup) msg += ` A safety backup was saved first as ${backup} (listed on the Backup page).`;
    announce(msg);
    await endDialog(...afterMove(j));
  }

  /** "Leave series…": the book leaving, its title and series (read when the dialog opens, as they change when the book
   *  leaves) and the control focus goes back to when the dialog closes. */
  let leaving = $state<{ bookId: string; title: string; series: string; back: string } | null>(null);
  function startLeave(bookId: string, back: string) {
    const world = manuscript.shelf.find((w) => w.books.some((b) => b.book_id === bookId));
    leaving = { bookId, title: findBook(bookId)?.title ?? '', series: seriesDisplayName(world?.name ?? ''), back };
  }
  /** Saves pending edits, takes the safety backup (so it holds them), then leaves; a rejection is shown by the dialog
   *  and nothing changes. The book stays active; the store follows it into its new world. */
  async function leave() {
    const l = leaving;
    if (!l) return;
    await manuscript.flush();
    const backup = await data.safetyBackup();
    await manuscript.leaveSeries(l.bookId);
    let msg = `“${l.title}” left the series “${l.series}” and is now a standalone book.`;
    if (backup) msg += ` A safety backup was saved first as ${backup} (listed on the Backup page).`;
    announce(msg);
    await endDialog(...afterMove(l));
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
      onjoinseries={(id) => (joining = { bookId: id, back: `[data-book="${id}"] [data-act="join"]` })}
      onleaveseries={(id) => startLeave(id, `[data-book="${id}"] [data-act="leave"]`)}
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
      onjoinseries={(id) => (joining = { bookId: id, back: `[data-book="${id}"] [data-act="menu"]` })}
      onleaveseries={(id) => startLeave(id, `[data-book="${id}"] [data-act="menu"]`)}
      worldHref="/world" />
  {/if}
  {#if joining}
    {@const bookId = joining.bookId}
    {@const back = joining.back}
    <JoinSeriesDialog
      bookTitle={findBook(bookId)?.title ?? ''}
      {targets}
      seriesOfOneName={joinWorld?.is_series && joinWorld.books.length === 1 ? seriesDisplayName(joinWorld.name) : null}
      isWeb={web.active}
      onpreview={(target) => data.previewJoin(bookId, target)}
      onconfirm={join}
      oncancel={() => endDialog(back)} />
  {/if}
  {#if leaving}
    {@const back = leaving.back}
    <LeaveSeriesDialog
      bookTitle={leaving.title}
      seriesName={leaving.series}
      isWeb={web.active}
      onconfirm={leave}
      oncancel={() => endDialog(back)} />
  {/if}
  <p class="visually-hidden" role="status" aria-live="polite" data-home-status>{announcement}</p>
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem; max-width: 70rem; }
  .top { display: flex; align-items: baseline; justify-content: space-between; gap: 1rem; flex-wrap: wrap; }
  h1 { margin-top: 0; }
  .view { display: flex; gap: 1rem; }
  .lead { color: var(--muted); max-width: 45rem; }
  .visually-hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
