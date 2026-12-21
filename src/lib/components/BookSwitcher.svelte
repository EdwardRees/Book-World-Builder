<script lang="ts">
  /**
   * Header control for the active book. It lists the books of every world: a series' books grouped under the
   * series name in story order, standalone books on their own. With one book in all it is just the title.
   */
  import { seriesDisplayName, shelfItems } from '$lib/bookshelf';
  import type { ShelfWorld } from '$lib/types';

  let {
    shelf,
    activeId,
    fallbackTitle = 'InkAlly',
    onselect
  }: {
    shelf: ShelfWorld[];
    activeId: string | null;
    fallbackTitle?: string;
    onselect: (bookId: string) => void;
  } = $props();

  const items = $derived(shelfItems(shelf));
  const all = $derived(shelf.flatMap((w) => w.books));
  const active = $derived(all.find((b) => b.book_id === activeId) ?? null);
  const inOrder = <T extends { series_order: number }>(books: T[]) => [...books].sort((a, b) => a.series_order - b.series_order);
</script>

{#if all.length > 1}
  <label class="switcher">
    <span class="visually-hidden">Active book</span>
    <select value={activeId ?? ''} onchange={(e) => onselect(e.currentTarget.value)} title="Switch the active book">
      {#each items as item (item.kind === 'series' ? item.worldId : item.book.book_id)}
        {#if item.kind === 'series'}
          <optgroup label={seriesDisplayName(item.name)}>
            {#each inOrder(item.books) as b (b.book_id)}<option value={b.book_id}>{b.series_order}. {b.title}</option>{/each}
          </optgroup>
        {:else}
          <option value={item.book.book_id}>{item.book.title}</option>
        {/if}
      {/each}
    </select>
  </label>
{:else}
  <strong>{active?.title ?? fallbackTitle}</strong>
{/if}

<style>
  .switcher select { font-weight: 600; max-width: 18rem; }
  .visually-hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
