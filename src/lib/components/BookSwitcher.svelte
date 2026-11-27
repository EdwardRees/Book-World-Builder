<script lang="ts">
  /** Header control for the active book. With one book it is just the title; with several, a labelled select. */
  import type { BookSummary } from '$lib/types';

  let {
    books,
    activeId,
    fallbackTitle = 'WorldForge',
    onselect
  }: {
    books: BookSummary[];
    activeId: string | null;
    fallbackTitle?: string;
    onselect: (bookId: string) => void;
  } = $props();

  const active = $derived(books.find((b) => b.book_id === activeId) ?? null);
</script>

{#if books.length > 1}
  <label class="switcher">
    <span class="visually-hidden">Active book</span>
    <select value={activeId ?? ''} onchange={(e) => onselect(e.currentTarget.value)} title="Switch the active book">
      {#each books as b (b.book_id)}<option value={b.book_id}>{b.series_order}. {b.title}</option>{/each}
    </select>
  </label>
{:else}
  <strong>{active?.title ?? fallbackTitle}</strong>
{/if}

<style>
  .switcher select { font-weight: 600; max-width: 18rem; }
  .visually-hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
