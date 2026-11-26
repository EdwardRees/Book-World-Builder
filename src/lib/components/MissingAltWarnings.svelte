<script lang="ts">
  import { goto } from '$app/navigation';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { chapterRefLabel } from '$lib/world';
  import type { MissingAlt } from '$lib/types';

  let { heading = true }: { heading?: boolean } = $props();
  let items = $state<MissingAlt[]>([]);

  // Re-check whenever the book loads or a save completes.
  $effect(() => {
    const id = manuscript.book?.book_id;
    if (!id || manuscript.saveState !== 'saved') return;
    let live = true;
    data.imagesMissingAlt(id).then((r) => { if (live) items = r; }, () => {});
    return () => { live = false; };
  });

  async function open(chapterId: string) {
    await manuscript.open(chapterId);
    await goto('/write');
  }
  const label = (m: MissingAlt) =>
    chapterRefLabel({ kind: m.chapter_kind, number_label: m.chapter_number_label, title: m.chapter_title });
</script>

{#if items.length}
  <section class="warn" aria-label="Images missing alt text">
    {#if heading}<h3><span aria-hidden="true">⚠</span> Images missing alt text</h3>{/if}
    <p class="hint">Alt text is required before export. Select an image in the chapter to describe it.</p>
    <ul>
      {#each items as m (m.chapter_id + m.asset_id + m.reason)}
        <li>
          <button type="button" onclick={() => open(m.chapter_id)}>{label(m)}</button>
          <span class="what">
            {m.reason === 'missing_asset' ? 'image file no longer exists' : (m.file_name ?? 'image')}
            {m.count > 1 ? `(${m.count} times)` : ''}
          </span>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .warn { margin: 0.5rem; padding: 0.5rem 0.75rem; border-left: 3px solid var(--accent); background: var(--accent-soft); font-size: 0.8rem; }
  h3 { margin: 0 0 0.25rem; font-size: 0.85rem; }
  .hint { margin: 0 0 0.35rem; color: var(--muted); }
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: flex; flex-wrap: wrap; gap: 0.4rem; align-items: baseline; padding: 0.1rem 0; }
  button { background: none; border: 0; padding: 0; color: var(--accent); text-decoration: underline; cursor: pointer; text-align: left; font: inherit; }
  .what { color: var(--muted); }
</style>
