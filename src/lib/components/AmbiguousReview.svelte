<script lang="ts">
  import { goto } from '$app/navigation';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { chapterRefLabel } from '$lib/world';
  import type { AmbiguousReviewItem } from '$lib/types';

  let { items, onopenentry }: { items: AmbiguousReviewItem[]; onopenentry: (id: string) => void } = $props();

  async function openChapter(id: string) {
    await manuscript.open(id);
    await goto('/write');
  }
</script>

<section class="review" aria-labelledby="amb-h">
  <h2 id="amb-h">Ambiguous aliases</h2>
  <p class="hint">
    These aliases are marked ambiguous, so they are not counted for any entry. Each one occurs in your text.
    To resolve one, give the character a more specific alias or un-mark it on the entry that really owns it.
  </p>
  {#if items.length === 0}
    <p class="hint">Nothing to review.</p>
  {:else}
    <ul>
      {#each items as it (it.alias)}
        <li>
          <h3>“{it.alias}” <span class="count">{it.total_count} {it.total_count === 1 ? 'occurrence' : 'occurrences'}</span></h3>
          <p>Could be:
            {#each it.candidates as c, i (c.entry_id)}{i ? ', ' : ' '}<button type="button" class="link" onclick={() => onopenentry(c.entry_id)}>{c.name}</button>{/each}
          </p>
          <p class="where">In:
            {#each it.chapters as ch, i (ch.chapter_id)}{i ? ', ' : ' '}<button type="button" class="link" onclick={() => openChapter(ch.chapter_id)}>{chapterRefLabel(ch)}</button> ({ch.count}){/each}
          </p>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .review { padding: 1rem 1.25rem; max-width: 52rem; }
  h2 { margin: 0 0 0.5rem; font-size: 1.1rem; }
  h3 { margin: 0; font-size: 1rem; }
  .hint { color: var(--muted); font-size: 0.85rem; }
  ul { list-style: none; padding: 0; margin: 0; }
  li { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); padding: calc(0.6rem * var(--density)) calc(0.8rem * var(--density)); margin-bottom: 0.6rem; background: var(--surface); }
  p { margin: 0.3rem 0 0; font-size: 0.9rem; }
  .count { font-weight: normal; color: var(--muted); font-size: 0.8rem; }
  .link { background: none; border: none; padding: 0; color: var(--accent); text-decoration: underline; cursor: pointer; font: inherit; }
</style>
