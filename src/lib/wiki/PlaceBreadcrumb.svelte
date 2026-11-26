<script lang="ts">
  /** Continent › Region › City: every container is a link, the place itself is the current item. */
  import type { PlaceRef } from '$lib/types';

  let { trail, href }: { trail: PlaceRef[]; href: (id: string, slug?: string) => string } = $props();
</script>

{#if trail.length > 1}
  <nav aria-label="Where this place is">
    <ol>
      {#each trail as p, i (p.id)}
        <li>
          {#if i < trail.length - 1}<a href={href(p.id, p.slug)}>{p.name}</a><span class="sep" aria-hidden="true">›</span>
          {:else}<span aria-current="page">{p.name}</span>{/if}
        </li>
      {/each}
    </ol>
  </nav>
{/if}

<style>
  ol { display: flex; flex-wrap: wrap; gap: 0.25rem; list-style: none; margin: 0; padding: 0; font-size: 0.92rem; }
  li { display: flex; gap: 0.25rem; align-items: baseline; }
  a { color: var(--accent); }
  .sep { color: var(--muted); }
  [aria-current] { color: var(--muted); }
</style>
