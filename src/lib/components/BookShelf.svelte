<script lang="ts">
  /**
   * Every book as a shelf: each is a book standing on a shelf line, with its cover (or a generated one) and its counts
   * under it. A series is a labelled group of its books in story order, with a slot to add a book to it; standalone
   * books stand on their own, followed by the "+" book. A book's "More actions" button opens a small menu (built from
   * `bookActions`). The World book sits bottom-right. Props and callbacks only.
   */
  import { tick } from 'svelte';
  import { formatEdited, plural } from '$lib/books';
  import { seriesDisplayName, spineColors, type ShelfItem } from '$lib/bookshelf';
  import type { BookSummary } from '$lib/types';

  type CoverView = { assetId: string; url: string | null; alt: string };

  let {
    items,
    activeId,
    covers = {},
    onopen,
    oncreate,
    onaddtoseries,
    onnameseries,
    onjoinseries,
    onleaveseries,
    worldHref
  }: {
    items: ShelfItem[];
    activeId: string | null;
    covers?: Record<string, CoverView>;
    /** Make the book active and go and work in it. */
    onopen: (bookId: string) => void;
    /** The "+" book: start a new standalone book. */
    oncreate: () => void;
    /** "Add book to this series": a new book with this title in the series' world. */
    onaddtoseries?: (worldId: string, title: string) => Promise<void>;
    /** Names a world as a series (starting a series with a standalone book, or renaming one). */
    onnameseries?: (worldId: string, name: string) => Promise<void>;
    /** "Join a series…" for a book alone in its world (standalone, or a named series of one); the page opens the dialog. */
    onjoinseries?: (bookId: string) => void;
    /** "Leave series…" for a book of a world with 2+ books; the page opens the dialog. */
    onleaveseries?: (bookId: string) => void;
    worldHref: string;
  } = $props();

  /** Whose world the World book opens: the active book's series, or the active standalone book. */
  const worldOf = $derived.by(() => {
    for (const it of items) {
      if (it.kind === 'series' && it.books.some((b) => b.book_id === activeId)) return seriesDisplayName(it.name);
      if (it.kind === 'book' && it.book.book_id === activeId) return it.book.title;
    }
    return null;
  });

  // Cover urls that failed to load fall back to the generated cover; keyed by url so a new cover is tried afresh.
  let failed = $state<Record<string, boolean>>({});

  /** What the shelf shows, in `shelfItems` order: each series, and runs of standalone books. The "+" ends the last run. */
  type Run = { kind: 'series'; worldId: string; name: string; books: BookSummary[] } | { kind: 'books'; key: string; items: { worldId: string; book: BookSummary }[]; add: boolean };
  const runs = $derived.by(() => {
    const out: Run[] = [];
    for (const it of items) {
      if (it.kind === 'series') out.push({ kind: 'series', worldId: it.worldId, name: it.name, books: it.books });
      else {
        const last = out.at(-1);
        if (last?.kind === 'books') last.items.push({ worldId: it.worldId, book: it.book });
        else out.push({ kind: 'books', key: `run-${it.book.book_id}`, items: [{ worldId: it.worldId, book: it.book }], add: false });
      }
    }
    const last = out.at(-1);
    if (last?.kind === 'books') last.add = true;
    else out.push({ kind: 'books', key: 'run-add', items: [], add: true });
    return out;
  });

  /**
   * The book menu. Each entry is one line: a book alone in its world can start a series or join one; a book sharing
   * its world with others can leave it.
   */
  type Action = { id: string; label: string; run: () => void };
  function bookActions(worldId: string, book: BookSummary, inSeries: boolean, alone: boolean): Action[] {
    const acts: Action[] = [];
    if (!inSeries && onnameseries) acts.push({ id: 'start-series', label: 'Start new series with this book', run: () => startNaming(worldId, book.book_id, '') });
    if (alone && onjoinseries) acts.push({ id: 'join-series', label: 'Join a series…', run: () => onjoinseries(book.book_id) });
    if (!alone && onleaveseries) acts.push({ id: 'leave-series', label: 'Leave series…', run: () => onleaveseries(book.book_id) });
    return acts;
  }
  /** How many books each world holds: only a book alone in its world can join a series, only one with company can leave. */
  const worldSize = $derived(items.reduce((m, it) => m.set(it.worldId, (m.get(it.worldId) ?? 0) + (it.kind === 'series' ? it.books.length : 1)), new Map<string, number>()));

  let menuFor = $state<string | null>(null);
  let naming = $state<{ worldId: string; bookId: string | null; name: string } | null>(null);
  let adding = $state<{ worldId: string; title: string } | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  // Announcements for screen readers (the same pattern as the World page): cleared first so a repeat is read again.
  let announcement = $state('');
  let announceTimer: ReturnType<typeof setTimeout> | undefined;
  function announce(text: string) {
    announcement = '';
    clearTimeout(announceTimer);
    announceTimer = setTimeout(() => (announcement = text), 50);
  }

  const focus = async (selector: string) => { await tick(); document.querySelector<HTMLElement>(selector)?.focus(); };
  const trigger = (bookId: string) => `[data-book="${bookId}"] [data-act="menu"]`;

  async function toggleMenu(bookId: string) {
    if (menuFor === bookId) return closeMenu();
    menuFor = bookId;
    await focus(`[data-book="${bookId}"] [role="menu"] button`);
  }
  async function closeMenu() {
    const id = menuFor;
    menuFor = null;
    if (id) await focus(trigger(id));
  }
  function menuKeys(e: KeyboardEvent) {
    const buttons = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>('button')];
    const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === 'Escape') { e.preventDefault(); void closeMenu(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); buttons[(i + 1) % buttons.length]?.focus(); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); buttons[(i - 1 + buttons.length) % buttons.length]?.focus(); }
    else if (e.key === 'Home') { e.preventDefault(); buttons[0]?.focus(); }
    else if (e.key === 'End') { e.preventDefault(); buttons.at(-1)?.focus(); }
  }
  function choose(a: Action) {
    menuFor = null;
    a.run();
  }

  async function startNaming(worldId: string, bookId: string | null, name: string) {
    adding = null;
    error = null;
    naming = { worldId, bookId, name };
    await focus('form.name-series input');
  }
  async function stopNaming() {
    const back = naming?.bookId ? trigger(naming.bookId) : naming ? `[data-world="${naming.worldId}"] [data-act="rename-series"]` : null;
    naming = null;
    if (back) await focus(back);
  }
  async function startAdding(worldId: string) {
    naming = null;
    error = null;
    adding = { worldId, title: '' };
    await focus('form.add-to-series input');
  }
  async function stopAdding() {
    const w = adding?.worldId;
    adding = null;
    if (w) await focus(`[data-world="${w}"] [data-act="add-to-series"]`);
  }

  async function guard(fn: () => Promise<void>) {
    error = null;
    busy = true;
    try { await fn(); } catch (e) { error = String(e); } finally { busy = false; }
  }
  const saveName = (e: SubmitEvent) => {
    e.preventDefault();
    const n = naming;
    if (!n || !onnameseries) return;
    const name = n.name.trim();
    return guard(async () => {
      await onnameseries(n.worldId, name);
      naming = null;
      announce(n.bookId ? `Started the series “${name}”.` : `Renamed the series to “${name}”.`);
      await focus(n.bookId ? `[data-book="${n.bookId}"] button.book` : `[data-world="${n.worldId}"] [data-act="rename-series"]`);
    });
  };
  const saveAdd = (e: SubmitEvent) => {
    e.preventDefault();
    const a = adding;
    if (!a || !onaddtoseries) return;
    const title = a.title.trim();
    return guard(async () => {
      await onaddtoseries(a.worldId, title);
      adding = null;
      announce(`Added “${title}” to the series.`);
      await focus(`[data-world="${a.worldId}"] [data-act="add-to-series"]`);
    });
  };

  function describe(b: BookSummary): string {
    return [b.title, b.subtitle, b.author ? `by ${b.author}` : null, `Last edited ${formatEdited(b.last_edited)}`].filter(Boolean).join('. ');
  }
</script>

{#snippet bookSlot(worldId: string, b: BookSummary, inSeries: boolean)}
  {@const isActive = b.book_id === activeId}
  {@const cover = covers[b.book_id]}
  {@const colors = spineColors(b.book_id)}
  {@const acts = bookActions(worldId, b, inSeries, worldSize.get(worldId) === 1)}
  <li data-book={b.book_id}>
    <button
      type="button"
      class="book"
      class:active={isActive}
      aria-label={`${b.title}, ${plural(b.chapter_count, 'chapter')}, ${plural(b.word_count, 'word')}${isActive ? ', active book' : ''}`}
      title={describe(b)}
      onclick={() => onopen(b.book_id)}
    >
      {#if cover?.url && !failed[cover.url]}
        <img class="face" src={cover.url} alt={cover.alt} onerror={() => (failed[cover.url!] = true)} />
      {:else}
        <span class="face generated" style:background={colors.bg} style:color={colors.fg} aria-hidden="true">
          <span class="gen-title">{b.title}</span>
        </span>
      {/if}
      <span class="meta">
        <span class="t">{b.title}</span>
        <span class="n">{plural(b.chapter_count, 'chapter')}, {plural(b.word_count, 'word')}</span>
        {#if isActive}<span class="badge">Active</span>{/if}
      </span>
    </button>
    {#if acts.length}
      <button type="button" class="more" data-act="menu" aria-haspopup="menu" aria-expanded={menuFor === b.book_id}
              aria-label={`More actions for ${b.title}`} title="More actions" onclick={() => toggleMenu(b.book_id)}>⋯</button>
      {#if menuFor === b.book_id}
        <!-- svelte-ignore a11y_interactive_supports_focus -->
        <div class="menu" role="menu" tabindex="-1" aria-label={`Actions for ${b.title}`} onkeydown={menuKeys}
             onfocusout={(e) => { if (!(e.currentTarget as HTMLElement).parentElement?.contains(e.relatedTarget as Node | null)) menuFor = null; }}>
          {#each acts as a (a.id)}
            <button type="button" role="menuitem" data-menu={a.id} onclick={() => choose(a)}>{a.label}</button>
          {/each}
        </div>
      {/if}
    {/if}
  </li>
{/snippet}

{#snippet nameForm(worldId: string)}
  {#if naming?.worldId === worldId}
    <!-- Escape cancels; Cancel is the pointer and Tab alternative. -->
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <form class="inline name-series" onsubmit={saveName} onkeydown={(e) => e.key === 'Escape' && stopNaming()}>
      <label>Series name <input bind:value={naming.name} required maxlength="80" /></label>
      <button type="submit" class="primary" disabled={busy || naming.name.trim() === ''}>{naming.bookId ? 'Start series' : 'Save name'}</button>
      <button type="button" onclick={() => stopNaming()}>Cancel</button>
    </form>
  {/if}
{/snippet}

<div class="shelf">
  <p class="visually-hidden" role="status" aria-live="polite">{announcement}</p>
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  {#each runs as run (run.kind === 'series' ? run.worldId : run.key)}
    {#if run.kind === 'series'}
      <section class="series" data-shelf-group="series" data-world={run.worldId} aria-labelledby={`series-h-${run.worldId}`}>
        <div class="series-top">
          <h2 id={`series-h-${run.worldId}`} class="series-h">{seriesDisplayName(run.name)}</h2>
          {#if onnameseries}
            <button type="button" class="link" data-act="rename-series" onclick={() => startNaming(run.worldId, null, seriesDisplayName(run.name) === 'Untitled series' ? '' : run.name)}>
              Rename<span class="visually-hidden"> series {seriesDisplayName(run.name)}</span></button>
          {/if}
        </div>
        {@render nameForm(run.worldId)}
        <ul class="books">
          {#each run.books as b (b.book_id)}{@render bookSlot(run.worldId, b, true)}{/each}
          {#if onaddtoseries}
            <li>
              <button type="button" class="book add-series" data-act="add-to-series" aria-label={`Add book to this series, ${seriesDisplayName(run.name)}`} onclick={() => startAdding(run.worldId)}>
                <span class="face plus" aria-hidden="true">+</span>
                <span class="meta" aria-hidden="true"><span class="t">Add book to this series</span></span>
              </button>
            </li>
          {/if}
        </ul>
        {#if adding?.worldId === run.worldId}
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
          <form class="inline add-to-series" onsubmit={saveAdd} onkeydown={(e) => e.key === 'Escape' && stopAdding()}>
            <label>Title of the new book <input bind:value={adding.title} required maxlength="300" /></label>
            <button type="submit" class="primary" disabled={busy || adding.title.trim() === ''}>Add book</button>
            <button type="button" onclick={() => stopAdding()}>Cancel</button>
          </form>
        {/if}
      </section>
    {:else}
      <div class="standalone" data-shelf-group="books">
        {#each run.items as it (it.book.book_id)}{@render nameForm(it.worldId)}{/each}
        <ul class="books">
          {#each run.items as it (it.book.book_id)}{@render bookSlot(it.worldId, it.book, false)}{/each}
          {#if run.add}
            <li>
              <button type="button" class="book add" aria-label="Add a book" onclick={() => oncreate()}>
                <span class="face plus" aria-hidden="true">+</span>
                <span class="meta" aria-hidden="true"><span class="t">Add a book</span></span>
              </button>
            </li>
          {/if}
        </ul>
      </div>
    {/if}
  {/each}
  <div class="world-row">
    <a class="book world" href={worldHref} aria-label={`Open the world${worldOf ? ` of ${worldOf}` : ''}: entries, wiki and bible`}>
      <span class="face generated-world">World</span>
    </a>
  </div>
</div>

<style>
  .shelf { display: flex; flex-direction: column; gap: 0.5rem; }
  .books { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; column-gap: 1.25rem; }
  .books li { position: relative; padding: 0.5rem 0 0.9rem; }
  /* The shelf line under each wrapped row: every book draws its stretch of it, bridging the gaps. */
  .books li::after, .world-row::after {
    content: ''; position: absolute; left: -0.65rem; right: -0.65rem; bottom: 0; height: 6px;
    background: var(--divider); border-top: 1px solid var(--border); border-radius: 0 0 2px 2px;
  }
  .world-row { position: relative; display: flex; justify-content: flex-end; padding: 0.5rem 0 0.9rem; }
  .world-row::after { left: 0; right: 0; }

  /* A series: its name over its own stretch of shelf, set off by a thin rule down the left like a bookend. */
  .series { border-left: 3px solid var(--border); padding-left: 0.9rem; margin: 0.25rem 0; }
  .series-top { display: flex; align-items: baseline; gap: 0.75rem; flex-wrap: wrap; }
  .series-h { margin: 0; font-family: var(--font-prose); font-size: 1.05rem; font-weight: 600; letter-spacing: 0.02em; overflow-wrap: anywhere; }
  .link { background: none; border: none; padding: 0; color: var(--muted); font: inherit; font-size: 0.8rem; text-decoration: underline; cursor: pointer; }
  .link:hover { color: var(--fg); }

  .book {
    display: flex; flex-direction: column; align-items: stretch; gap: 0.4rem; width: 8rem; padding: 0.25rem; text-align: left;
    background: transparent; color: var(--fg); border: 1px solid transparent; border-radius: calc(var(--radius) * 1.5); font: inherit; cursor: pointer; text-decoration: none;
  }
  .book:hover { background: var(--hover); }
  .book:focus-visible, .more:focus-visible, .menu button:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .book.active { border-color: var(--accent); background: var(--accent-soft); }

  .more {
    position: absolute; top: 0.85rem; right: 0.6rem; width: 1.6rem; height: 1.6rem; padding: 0; line-height: 1;
    border-radius: 999px; border: 1px solid var(--border); background: var(--surface); color: var(--fg); cursor: pointer; font-size: 1rem;
  }
  .menu {
    position: absolute; z-index: 5; top: 2.6rem; right: 0.25rem; min-width: 14rem; display: flex; flex-direction: column; padding: 0.25rem;
    background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); box-shadow: 0 4px 14px rgb(0 0 0 / 0.18);
  }
  .menu button { text-align: left; background: transparent; border: none; padding: 0.4rem 0.6rem; border-radius: var(--radius); color: var(--fg); font: inherit; font-size: 0.9rem; cursor: pointer; }
  .menu button:hover { background: var(--hover); }

  .inline { display: flex; align-items: end; gap: 0.5rem; flex-wrap: wrap; margin: 0.4rem 0; }
  .inline label { display: grid; gap: 0.15rem; font-size: 0.9rem; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 0.75rem; border-radius: var(--radius); }

  .face { display: flex; align-items: center; justify-content: center; width: 100%; aspect-ratio: 2 / 3; border-radius: 2px 6px 6px 2px; box-sizing: border-box; overflow: hidden; border: 1px solid var(--divider); object-fit: cover; }
  .generated { padding: 0.6rem; text-align: center; font-family: var(--font-prose); font-weight: 600; border-left: 5px solid rgb(0 0 0 / 0.3); }
  .gen-title { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 6; line-clamp: 6; overflow: hidden; overflow-wrap: anywhere; min-width: 0; max-width: 100%; }
  .plus { font-size: 2.5rem; color: var(--muted); border: 2px dashed var(--border); background: transparent; }
  .generated-world { font-family: var(--font-prose); font-weight: 600; font-size: 1.1rem; color: var(--fg); background: var(--surface); border: 2px solid var(--border); border-left-width: 5px; }

  .meta { display: flex; flex-direction: column; gap: 0.1rem; min-width: 0; font-size: 0.85rem; }
  .t { font-weight: 600; overflow-wrap: anywhere; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  .n { color: var(--muted); font-size: 0.75rem; overflow-wrap: anywhere; }
  .badge { align-self: flex-start; font-size: 0.7rem; font-weight: 600; background: var(--accent); color: var(--bg); border-radius: 999px; padding: 0.05rem 0.5rem; }
  .world { width: 6rem; }
  .world .face { aspect-ratio: 2 / 3; }
  .visually-hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
