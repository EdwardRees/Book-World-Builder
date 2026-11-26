<script lang="ts">
  /** "What links here": entries whose text links to this one. */
  import { typeLabel } from '$lib/world';
  import type { Backlink } from '$lib/types';

  let { backlinks, href }: { backlinks: Backlink[]; href: (id: string, slug: string) => string } = $props();
</script>

<section aria-labelledby="backlinks-h">
  <h2 id="backlinks-h">What links here</h2>
  {#if backlinks.length === 0}
    <p class="empty">No other entry links here yet. Type <code>[[</code> in an entry's wiki text to link to this one.</p>
  {:else}
    <ul>
      {#each backlinks as b (b.source_id)}
        <li>
          <a href={href(b.source_id, b.source_slug)}>{b.source_name}</a>
          <span class="type">{typeLabel(b.source_type)}</span>
          {#if b.texts.some((t) => t.toLowerCase() !== b.source_name.toLowerCase()) }
            <span class="via">as {b.texts.map((t) => `“${t}”`).join(', ')}</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  h2 { font-size: 1.05rem; margin: 0 0 0.4rem; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.25rem; }
  a { color: var(--accent); }
  .type, .via { font-size: 0.8rem; color: var(--muted); margin-left: 0.4rem; }
  .empty { color: var(--muted); font-size: 0.9rem; margin: 0; }
</style>
