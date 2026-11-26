<script lang="ts">
  /** A list of entries for index pages: name, type, summary and tags. */
  import { typeLabel } from '$lib/world';
  import TagList from './TagList.svelte';
  import type { IndexEntry, Tag } from '$lib/types';

  let {
    entries,
    href,
    tagHref,
    showTags = true,
    showUpdated = false
  }: {
    entries: IndexEntry[];
    href: (id: string, slug: string) => string;
    tagHref: (tag: Tag) => string;
    showTags?: boolean;
    showUpdated?: boolean;
  } = $props();

  const when = (iso: string) => {
    const d = new Date(iso);
    return isNaN(d.getTime()) ? '' : d.toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
  };
</script>

<ul class="list">
  {#each entries as e (e.id)}
    <li>
      <div class="head">
        <a class="name" href={href(e.id, e.slug)}>{e.name}</a>
        <span class="type">{typeLabel(e.type)}{e.subtype ? ` · ${e.subtype}` : ''}</span>
        {#if showUpdated}<span class="type">edited {when(e.updated_at)}</span>{/if}
      </div>
      {#if e.summary}<p class="summary">{e.summary}</p>{/if}
      {#if showTags && e.tags.length}<TagList tags={e.tags} href={tagHref} />{/if}
    </li>
  {/each}
</ul>

<style>
  .list { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.8rem; }
  .head { display: flex; gap: 0.6rem; align-items: baseline; flex-wrap: wrap; }
  .name { font-weight: 600; color: var(--accent); }
  .type { font-size: 0.8rem; color: var(--muted); }
  .summary { margin: 0.15rem 0 0.3rem; color: var(--fg); font-size: 0.92rem; }
</style>
