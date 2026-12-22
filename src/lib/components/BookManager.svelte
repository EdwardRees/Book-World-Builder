<script lang="ts">
  /**
   * Every book as cards, grouped like the shelf: each series in its own labelled list in story order, then the
   * standalone books. Create (a standalone book), rename, reorder within a series (buttons, no dragging needed) and
   * delete with a confirmation that says what will be lost. Props and callbacks only; the page wires them to the store.
   */
  import { tick } from 'svelte';
  import { formatEdited, plural } from '$lib/books';
  import { seriesDisplayName, type ShelfItem } from '$lib/bookshelf';
  import type { BookSummary, DeleteImpact } from '$lib/types';
  import BackupNote from './BackupNote.svelte';

  let {
    items,
    activeId,
    oncreate,
    onupdate,
    onmove,
    ondelete,
    onimpact,
    onopen,
    covers = {},
    onpickcover,
    onsetcover,
    onclearcover,
    onjoinseries,
    onleaveseries,
    isWeb = false
  }: {
    items: ShelfItem[];
    activeId: string | null;
    /** Creates a standalone book (a new world of its own). */
    oncreate: (title: string, subtitle: string | null, author: string | null) => Promise<void>;
    onupdate: (bookId: string, update: { title: string; subtitle: string | null; author: string | null }) => Promise<void>;
    /** Moves a book one place within its series (`worldId`). */
    onmove: (worldId: string, bookId: string, dir: -1 | 1) => Promise<void>;
    /** Deletes the book (the page takes the safety backup first; a rejection keeps the book and shows the error).
     *  May resolve to the safety backup's file name, which the status then names. */
    ondelete: (bookId: string) => Promise<string | null | void>;
    onimpact: (bookId: string) => Promise<DeleteImpact>;
    /** Make the book active and go and work in it. */
    onopen: (bookId: string) => void;
    /** Each book's cover as the host loaded it (display URL and alt text); books without one are absent. */
    covers?: Record<string, CoverView>;
    /** Choose an image (the host opens the file dialog and imports it); null when cancelled. Hides the cover buttons when missing. */
    onpickcover?: (bookId: string) => Promise<CoverView | null>;
    /** Make `assetId` the cover with this alt text (required). */
    onsetcover?: (bookId: string, assetId: string, alt: string) => Promise<void>;
    onclearcover?: (bookId: string) => Promise<void>;
    /** "Join a series…" for a book alone in its world (standalone, or a named series of one); the page opens the dialog. */
    onjoinseries?: (bookId: string) => void;
    /** "Leave series…" for a book of a world with 2+ books; the page opens the dialog. */
    onleaveseries?: (bookId: string) => void;
    /** The in-browser build: no safety backup is taken, so the delete confirmation links to the Backup page instead. */
    isWeb?: boolean;
  } = $props();

  type CoverView = { assetId: string; url: string | null; alt: string };

  /** The lists shown: each series on its own, then every standalone book together. */
  type Group = { key: string; worldId: string | null; label: string; books: BookSummary[] };
  const groups = $derived.by(() => {
    const out: Group[] = [];
    const standalone: BookSummary[] = [];
    for (const it of items) {
      if (it.kind === 'series') out.push({ key: it.worldId, worldId: it.worldId, label: seriesDisplayName(it.name), books: it.books });
      else standalone.push(it.book);
    }
    if (standalone.length) out.push({ key: 'standalone', worldId: null, label: 'Standalone books', books: standalone });
    return out;
  });

  /** How many books each world holds: only a book alone in its world can join a series. */
  const worldSize = $derived(items.reduce((m, it) => m.set(it.worldId, (m.get(it.worldId) ?? 0) + (it.kind === 'series' ? it.books.length : 1)), new Map<string, number>()));

  // cover form (one book at a time)
  let coverFor = $state<string | null>(null);
  let cover = $state<CoverView | null>(null);
  let coverIsNew = $state(false);

  let error = $state<string | null>(null);
  let status = $state('');
  let busy = $state(false);

  // create form
  let newTitle = $state('');
  let newSubtitle = $state('');
  let newAuthor = $state('');
  let titleInput: HTMLInputElement | undefined = $state();

  // rename form
  let editingId = $state<string | null>(null);
  let editTitle = $state('');
  let editSubtitle = $state('');
  let editAuthor = $state('');

  // delete confirmation
  let deleting = $state<{ id: string; impact: DeleteImpact } | null>(null);

  const blank = (s: string) => (s.trim() === '' ? null : s.trim());

  async function guard(fn: () => Promise<void>) {
    error = null;
    busy = true;
    try {
      await fn();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  const create = (e: SubmitEvent) => {
    e.preventDefault();
    return guard(async () => {
      const title = newTitle.trim();
      await oncreate(title, blank(newSubtitle), blank(newAuthor));
      newTitle = newSubtitle = newAuthor = '';
      status = `Added “${title}” as a new standalone book.`;
      titleInput?.focus();
    });
  };

  async function startEdit(b: BookSummary) {
    deleting = null;
    coverFor = null;
    editingId = b.book_id;
    editTitle = b.title;
    editSubtitle = b.subtitle ?? '';
    editAuthor = b.author ?? '';
    await tick();
    document.getElementById(`edit-title-${b.book_id}`)?.focus();
  }
  async function stopEdit(bookId: string) {
    editingId = null;
    await tick();
    document.querySelector<HTMLElement>(`[data-book="${bookId}"] [data-act="rename"]`)?.focus();
  }
  const saveEdit = (e: SubmitEvent, bookId: string) => {
    e.preventDefault();
    return guard(async () => {
      await onupdate(bookId, { title: editTitle.trim(), subtitle: blank(editSubtitle), author: blank(editAuthor) });
      status = `Saved “${editTitle.trim()}”.`;
      await stopEdit(bookId);
    });
  };

  const move = (b: BookSummary, i: number, count: number, dir: -1 | 1) =>
    guard(async () => {
      await onmove(b.world_id, b.book_id, dir);
      status = `Moved “${b.title}” to position ${i + 1 + dir} of ${count}.`;
      await tick();
      const li = document.querySelector(`[data-book="${b.book_id}"]`);
      const want = li?.querySelector<HTMLButtonElement>(`[data-act="${dir < 0 ? 'up' : 'down'}"]`);
      (want && !want.disabled ? want : li?.querySelector<HTMLButtonElement>('[data-act="up"]:not(:disabled), [data-act="down"]:not(:disabled)'))?.focus();
    });

  async function startCover(b: BookSummary) {
    deleting = null;
    editingId = null;
    coverFor = b.book_id;
    cover = covers[b.book_id] ? { ...covers[b.book_id] } : null;
    coverIsNew = false;
    await tick();
    document.querySelector<HTMLElement>(`[data-book="${b.book_id}"] [data-act="choose-cover"]`)?.focus();
  }
  async function stopCover(bookId: string) {
    coverFor = null;
    cover = null;
    await tick();
    document.querySelector<HTMLElement>(`[data-book="${bookId}"] [data-act="cover"]`)?.focus();
  }
  const chooseCover = (b: BookSummary) =>
    guard(async () => {
      const picked = await onpickcover?.(b.book_id);
      if (picked) { cover = { ...picked }; coverIsNew = true; }
      await tick();
      document.getElementById(`cover-alt-${b.book_id}`)?.focus();
    });
  const saveCover = (e: SubmitEvent, b: BookSummary) => {
    e.preventDefault();
    return guard(async () => {
      if (!cover || !cover.alt.trim()) return;
      await onsetcover?.(b.book_id, cover.assetId, cover.alt.trim());
      status = `Saved the cover of “${b.title}”.`;
      await stopCover(b.book_id);
    });
  };
  const removeCover = (b: BookSummary) =>
    guard(async () => {
      await onclearcover?.(b.book_id);
      status = `Removed the cover of “${b.title}”.`;
      await stopCover(b.book_id);
    });

  async function askDelete(b: BookSummary) {
    editingId = null;
    coverFor = null;
    await guard(async () => {
      deleting = { id: b.book_id, impact: await onimpact(b.book_id) };
    });
    await tick();
    document.getElementById(`cancel-delete-${b.book_id}`)?.focus();
  }
  const confirmDelete = (b: BookSummary) =>
    guard(async () => {
      const worldGone = deleting?.impact.world_deleted;
      const backup = await ondelete(b.book_id);
      deleting = null;
      status = worldGone ? `Deleted “${b.title}” and its world.` : `Deleted “${b.title}”.`;
      if (backup) status += ` A safety backup was saved first as ${backup} (listed on the Backup page).`;
      document.getElementById('new-book-title')?.focus();
    });
  async function cancelDelete(bookId: string) {
    deleting = null;
    await tick();
    document.querySelector<HTMLElement>(`[data-book="${bookId}"] [data-act="delete"]`)?.focus();
  }
</script>

<section aria-labelledby="books-h">
  <h2 id="books-h">Books</h2>
  <p class="muted">A series lists its books in story order; they share one world (entries, the wiki, maps, the timeline and boards). A standalone book has a world of its own.</p>
  <p class="visually-hidden" role="status" aria-live="polite">{status}</p>
  {#if error}<p class="err" role="alert">{error}</p>{/if}

  {#snippet card(b: BookSummary, i: number, list: BookSummary[], numbered: boolean)}
    {@const isActive = b.book_id === activeId}
      <li data-book={b.book_id} class:active={isActive}>
        <h4 id={`book-h-${b.book_id}`}>
          {#if numbered}<span class="num">{i + 1}.</span>{' '}{/if}{b.title}
          {#if isActive}<span class="badge">Active</span>{/if}
        </h4>
        {#if covers[b.book_id]?.url}<img class="cover" src={covers[b.book_id].url} alt={covers[b.book_id].alt} />{/if}
        {#if b.subtitle}<p class="sub">{b.subtitle}</p>{/if}
        {#if b.author}<p class="by">by {b.author}</p>{/if}
        <dl class="stats">
          <div><dt>Chapters</dt><dd>{b.chapter_count.toLocaleString()}</dd></div>
          <div><dt>Words</dt><dd>{b.word_count.toLocaleString()}</dd></div>
          <div><dt>Last edited</dt><dd>{formatEdited(b.last_edited)}</dd></div>
        </dl>

        {#if editingId === b.book_id}
          <!-- Escape cancels the rename; the Cancel button is the pointer and Tab alternative. -->
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
          <form class="edit" onsubmit={(e) => saveEdit(e, b.book_id)} onkeydown={(e) => e.key === 'Escape' && stopEdit(b.book_id)}>
            <label>Title <input id={`edit-title-${b.book_id}`} bind:value={editTitle} required maxlength="300" /></label>
            <label>Subtitle <input bind:value={editSubtitle} maxlength="300" /></label>
            <label>Author <input bind:value={editAuthor} maxlength="300" /></label>
            <div class="row">
              <button type="submit" class="primary" disabled={busy || editTitle.trim() === ''}>Save</button>
              <button type="button" onclick={() => stopEdit(b.book_id)}>Cancel</button>
            </div>
          </form>
        {:else if coverFor === b.book_id}
          <!-- Escape cancels; Cancel is the pointer and Tab alternative. -->
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
          <form class="edit cover-form" aria-label="Cover image of {b.title}" onsubmit={(e) => saveCover(e, b)} onkeydown={(e) => e.key === 'Escape' && stopCover(b.book_id)}>
            {#if cover?.url}<img class="cover" src={cover.url} alt={cover.alt || 'Cover preview'} />{:else if !cover}<p class="muted">No cover yet. The cover is used by the EPUB export and shown here.</p>{/if}
            <div class="row">
              <button type="button" data-act="choose-cover" disabled={busy} onclick={() => chooseCover(b)}>{cover ? 'Choose another image…' : 'Choose image…'}</button>
              {#if covers[b.book_id] && !coverIsNew}<button type="button" class="danger" data-act="remove-cover" disabled={busy} onclick={() => removeCover(b)}>Remove cover</button>{/if}
            </div>
            {#if cover}
              <label>Describe the cover for screen readers (required)
                <input id={`cover-alt-${b.book_id}`} bind:value={cover.alt} maxlength="1000" required aria-describedby={`cover-hint-${b.book_id}`} />
              </label>
              <p id={`cover-hint-${b.book_id}`} class="muted">Used as the cover's alt text in the EPUB. It is saved on the image, so other places that use this image share it.</p>
            {/if}
            <div class="row">
              <button type="submit" class="primary" data-act="save-cover" disabled={busy || !cover || cover.alt.trim() === ''}>Save cover</button>
              <button type="button" onclick={() => stopCover(b.book_id)}>Cancel</button>
            </div>
          </form>
        {:else if deleting?.id === b.book_id}
          <div class="confirm" role="group" aria-labelledby={`del-h-${b.book_id}`}>
            <p id={`del-h-${b.book_id}`}><strong>Delete “{b.title}”?</strong></p>
            {#if deleting.impact.world_deleted}
              <p>
                This is the only book in its world, so this <strong>deletes the whole world</strong>, not only the book:
                {plural(deleting.impact.chapter_count, 'chapter')} ({plural(deleting.impact.word_count, 'word')}) with their
                revision history, and all {plural(deleting.impact.entry_count, 'entry', 'entries')} of the world (characters,
                places and the rest) with its maps, images, timeline and boards.
              </p>
              <BackupNote {isWeb} />
            {:else}
              <p>
                This permanently deletes {plural(deleting.impact.chapter_count, 'chapter')}
                ({plural(deleting.impact.word_count, 'word')}), their revision history and their mentions.
                {#if deleting.impact.cleared_references > 0}
                  {plural(deleting.impact.cleared_references, 'relationship, membership, timeline or reveal link')}
                  to these chapters will lose their chapter setting (the entries and links themselves are kept).
                {/if}
                The world's entries, maps and images are shared with the other books of the series and are kept.
              </p>
              <BackupNote {isWeb} />
            {/if}
            <div class="row">
              <button type="button" class="danger" disabled={busy} onclick={() => confirmDelete(b)}>{deleting.impact.world_deleted ? 'Delete book and world' : 'Delete book'}</button>
              <button type="button" id={`cancel-delete-${b.book_id}`} onclick={() => cancelDelete(b.book_id)}>Cancel</button>
            </div>
          </div>
        {:else}
          <div class="row actions">
            <button type="button" class="primary" data-act="open" onclick={() => onopen(b.book_id)}>
              {isActive ? 'Continue writing' : 'Open'}<span class="visually-hidden"> {b.title}</span></button>
            <button type="button" data-act="rename" onclick={() => startEdit(b)}>Rename<span class="visually-hidden"> {b.title}</span></button>
            {#if onpickcover}<button type="button" data-act="cover" onclick={() => startCover(b)}>Cover<span class="visually-hidden"> of {b.title}</span></button>{/if}
            {#if numbered}
            <button type="button" data-act="up" disabled={busy || i === 0} onclick={() => move(b, i, list.length, -1)}>Move up<span class="visually-hidden"> {b.title}</span></button>
            <button type="button" data-act="down" disabled={busy || i === list.length - 1} onclick={() => move(b, i, list.length, 1)}>Move down<span class="visually-hidden"> {b.title}</span></button>
            {/if}
            {#if onjoinseries && worldSize.get(b.world_id) === 1}<button type="button" data-act="join" onclick={() => onjoinseries(b.book_id)}>Join a series…<span class="visually-hidden"> {b.title}</span></button>{/if}
            {#if onleaveseries && (worldSize.get(b.world_id) ?? 0) >= 2}<button type="button" data-act="leave" disabled={busy} onclick={() => onleaveseries(b.book_id)}>Leave series…<span class="visually-hidden"> {b.title}</span></button>{/if}
            <button type="button" class="danger" data-act="delete" disabled={busy} onclick={() => askDelete(b)}>Delete<span class="visually-hidden"> {b.title}</span></button>
          </div>
        {/if}
      </li>
  {/snippet}

  {#each groups as g (g.key)}
    <section class="group" data-manage-group={g.worldId ? 'series' : 'standalone'} aria-labelledby={`group-h-${g.key}`}>
      <h3 id={`group-h-${g.key}`}>{g.label}</h3>
      {#if g.worldId}
        <ol class="books" aria-label={`${g.label}, in story order`}>
          {#each g.books as b, i (b.book_id)}{@render card(b, i, g.books, true)}{/each}
        </ol>
      {:else}
        <ul class="books" aria-label="Standalone books">
          {#each g.books as b, i (b.book_id)}{@render card(b, i, g.books, false)}{/each}
        </ul>
      {/if}
    </section>
  {/each}

  <form class="create" onsubmit={create} aria-labelledby="new-h">
    <h3 id="new-h">Add a book</h3>
    <p class="muted">A new book starts standalone, with a world of its own. To add a book to a series, use “Add book to this series” on the Shelf.</p>
    <label>Title <input id="new-book-title" bind:this={titleInput} bind:value={newTitle} required maxlength="300" /></label>
    <label>Subtitle (optional) <input bind:value={newSubtitle} maxlength="300" /></label>
    <label>Author (optional) <input bind:value={newAuthor} maxlength="300" /></label>
    <div class="row"><button type="submit" class="primary" disabled={busy || newTitle.trim() === ''}>Add book</button></div>
  </form>
</section>

<style>
  .books { list-style: none; margin: 1rem 0; padding: 0; display: grid; gap: 0.75rem; grid-template-columns: repeat(auto-fill, minmax(20rem, 1fr)); }
  li { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 2); padding: calc(0.75rem * var(--density)) calc(1rem * var(--density)); background: var(--surface); }
  li.active { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
  .group { margin-top: 1.25rem; }
  .group > h3 { margin: 0; font-size: 1.15rem; font-family: var(--font-prose); }
  h4 { margin: 0 0 0.25rem; font-size: 1.1rem; }
  .num { color: var(--muted); }
  .badge { font-size: 0.7rem; background: var(--accent-soft); border-radius: 999px; padding: 0.1rem 0.5rem; margin-left: 0.4rem; vertical-align: middle; }
  .sub { margin: 0; font-style: italic; }
  .cover { display: block; max-width: 7rem; max-height: 10.5rem; width: auto; height: auto; border: 1px solid var(--divider); border-radius: var(--radius); margin: 0.4rem 0; }
  .by, .muted { margin: 0.2rem 0; color: var(--muted); font-size: 0.9rem; }
  .stats { display: flex; gap: 1.25rem; margin: 0.6rem 0; flex-wrap: wrap; }
  .stats dt { font-size: 0.75rem; color: var(--muted); }
  .stats dd { margin: 0; font-weight: 600; }
  .row { display: flex; gap: 0.5rem; flex-wrap: wrap; margin-top: 0.5rem; }
  form label { display: grid; gap: 0.15rem; margin: 0.4rem 0; font-size: 0.9rem; }
  .create { max-width: 28rem; margin-top: 1.5rem; }
  .confirm { border: 1px solid #b3261e; border-radius: calc(var(--radius) * 1.5); padding: 0.5rem 0.75rem; margin-top: 0.5rem; }
  .confirm :global(p) { margin: 0.3rem 0; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 0.75rem; border-radius: var(--radius); }
  .danger { color: #b3261e; }
  .visually-hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
