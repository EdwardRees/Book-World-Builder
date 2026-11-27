<script lang="ts">
  /** "Appears in chapters" with the first appearance called out. Chapters open through `onopen` (or `href`). */
  import { chapterRefLabel, groupByBook } from '$lib/world';
  import type { Appearance } from '$lib/types';

  let {
    appearances,
    first = null,
    onopen,
    href
  }: {
    appearances: Appearance[];
    first?: Appearance | null;
    /** Open a chapter (the app navigates to the editor). Ignored when `href` is given. */
    onopen?: (chapterId: string) => void;
    href?: (chapterId: string) => string;
  } = $props();
  const groups = $derived(groupByBook(appearances));
</script>

{#snippet chapter(a: Appearance)}
  {#if href}<a href={href(a.chapter_id)}>{chapterRefLabel(a)}</a>
  {:else if onopen}<button type="button" class="link" onclick={() => onopen(a.chapter_id)}>{chapterRefLabel(a)}</button>
  {:else}{chapterRefLabel(a)}{/if}
{/snippet}

<section aria-labelledby="appears-h">
  <h2 id="appears-h">Appears in chapters</h2>
  {#if appearances.length === 0}
    <p class="empty">Not mentioned in the manuscript yet. Mentions update when you save a chapter.</p>
  {:else}
    {#if first}<p class="first"><strong>First appearance:</strong> {@render chapter(first)}{#if groups.length > 1} <span class="count">in {first.book_title}</span>{/if}</p>{/if}
    {#each groups as g (g.book_id)}
      {#if groups.length > 1}<h3 class="book-h">{g.book_title}</h3>{/if}
      <ul>
        {#each g.items as a (a.chapter_id)}
          <li>{@render chapter(a)} <span class="count">{a.mention_count} {a.mention_count === 1 ? 'mention' : 'mentions'}</span></li>
        {/each}
      </ul>
    {/each}
  {/if}
</section>

<style>
  h2 { font-size: 1.05rem; margin: 0 0 0.4rem; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.2rem; }
  .book-h { margin: 0.6rem 0 0.2rem; font-size: 0.9rem; color: var(--muted); font-weight: 600; }
  .first { margin: 0 0 0.5rem; }
  .count { color: var(--muted); font-size: 0.8rem; margin-left: 0.5rem; }
  .empty { color: var(--muted); font-size: 0.9rem; margin: 0; }
  a, .link { color: var(--accent); }
  .link { background: none; border: none; padding: 0; text-decoration: underline; cursor: pointer; font: inherit; text-align: left; }
</style>
