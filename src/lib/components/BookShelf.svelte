<script lang="ts">
  /**
   * The books of a world as a shelf: each is a book standing on a shelf line, with its cover (or a generated one)
   * and its counts under it. A "+" book adds another; the World book sits bottom-right. Props and callbacks only.
   */
  import { formatEdited, plural } from '$lib/books';
  import { spineColors } from '$lib/bookshelf';
  import type { BookSummary } from '$lib/types';

  type CoverView = { assetId: string; url: string | null; alt: string };

  let {
    books,
    activeId,
    covers = {},
    onopen,
    oncreate,
    worldHref
  }: {
    books: BookSummary[];
    activeId: string | null;
    covers?: Record<string, CoverView>;
    /** Make the book active and go and work in it. */
    onopen: (bookId: string) => void;
    oncreate: () => void;
    worldHref: string;
  } = $props();

  // Cover urls that failed to load fall back to the generated cover; keyed by url so a new cover is tried afresh.
  let failed = $state<Record<string, boolean>>({});

  const sorted = $derived([...books].sort((a, b) => a.series_order - b.series_order));

  function describe(b: BookSummary): string {
    return [b.title, b.subtitle, b.author ? `by ${b.author}` : null, `Last edited ${formatEdited(b.last_edited)}`].filter(Boolean).join('. ');
  }
</script>

<div class="shelf">
  <ul class="books">
    {#each sorted as b (b.book_id)}
      {@const isActive = b.book_id === activeId}
      {@const cover = covers[b.book_id]}
      {@const colors = spineColors(b.book_id)}
      <li>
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
      </li>
    {/each}
    <li>
      <button type="button" class="book add" aria-label="Add a book" onclick={() => oncreate()}>
        <span class="face plus" aria-hidden="true">+</span>
        <span class="meta" aria-hidden="true"><span class="t">Add a book</span></span>
      </button>
    </li>
  </ul>
  <div class="world-row">
    <a class="book world" href={worldHref} aria-label="Open the world: entries, wiki and bible">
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

  .book {
    display: flex; flex-direction: column; align-items: stretch; gap: 0.4rem; width: 8rem; padding: 0.25rem; text-align: left;
    background: transparent; color: var(--fg); border: 1px solid transparent; border-radius: calc(var(--radius) * 1.5); font: inherit; cursor: pointer; text-decoration: none;
  }
  .book:hover { background: var(--hover); }
  .book:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .book.active { border-color: var(--accent); background: var(--accent-soft); }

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
</style>
