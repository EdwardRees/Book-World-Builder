<script lang="ts">
  /** An entry's tags as links to the tag's index page. */
  import type { Tag } from '$lib/types';

  let { tags, href }: { tags: Tag[]; href: (tag: Tag) => string } = $props();
</script>

{#if tags.length}
  <ul class="tags" aria-label="Tags">
    {#each tags as t (t.id)}<li><a href={href(t)}><span aria-hidden="true">#</span>{t.name}</a></li>{/each}
  </ul>
{/if}

<style>
  .tags { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 0.35rem; }
  a { display: inline-block; padding: 0.1rem 0.6rem; border: 1px solid var(--border); border-radius: 999px; background: var(--surface); color: var(--fg); text-decoration: none; font-size: 0.85rem; }
  a:hover { background: var(--hover); }
</style>
