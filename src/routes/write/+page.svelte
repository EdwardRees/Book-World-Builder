<script lang="ts">
  import Outline from '$lib/components/Outline.svelte';
  import Editor from '$lib/components/Editor.svelte';
  import ChapterHeader from '$lib/components/ChapterHeader.svelte';
  import ChapterBreakdown from '$lib/components/ChapterBreakdown.svelte';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { resetFindBar } from '$lib/findBarState.svelte';
  import { onDestroy } from 'svelte';

  // leaving the page closes the Find bar (a chapter change only remounts the editor and keeps it)
  onDestroy(resetFindBar);
</script>

<Outline />
<main>
  {#if manuscript.current}
    {#key manuscript.version}
      <ChapterHeader chapter={manuscript.current} />
      <ChapterBreakdown chapter={manuscript.current} />
      <Editor find content={manuscript.current.content}
              onchange={(json) => manuscript.queueSave(manuscript.current!.id, json)} />
    {/key}
  {:else}
    <p class="empty">Loading…</p>
  {/if}
</main>

<style>
  main { flex: 1; display: flex; flex-direction: column; min-width: 0; }
  .empty { padding: 2rem; color: var(--muted); }
</style>
