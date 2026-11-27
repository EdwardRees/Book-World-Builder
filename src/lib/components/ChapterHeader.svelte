<script lang="ts">
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { data } from '$lib/data';
  import type { Chapter, ChapterStatus, Revision } from '$lib/types';

  let { chapter }: { chapter: Chapter } = $props();
  let showRevs = $state(false);
  let revs = $state<Revision[]>([]);

  async function openRevs() {
    await manuscript.flush();
    revs = await data.listRevisions(chapter.id);
    showRevs = !showRevs;
  }
  async function snapshot() {
    await manuscript.flush();
    await data.createManualRevision(chapter.id);
    revs = await data.listRevisions(chapter.id);
  }
  async function restore(id: string) {
    if (confirm('Restore this version? Your current text is saved as a revision first.')) {
      await manuscript.restore(id);
    }
  }
  async function del() {
    if (confirm(`Delete "${chapter.title || 'this chapter'}"? This cannot be undone.`)) await manuscript.remove(chapter.id);
  }
</script>

<div class="bar">
  {#if chapter.kind === 'chapter'}
    <label class="num">Chapter
      <input value={chapter.number_label ?? ''} size="3" onchange={(e) => manuscript.updateMeta(chapter.id, { number_label: e.currentTarget.value || null })} />
    </label>
  {/if}
  <input class="title" value={chapter.title} placeholder="Title" aria-label="Chapter title"
         onchange={(e) => manuscript.updateMeta(chapter.id, { title: e.currentTarget.value })} />
  <select value={chapter.status} aria-label="Status"
          onchange={(e) => manuscript.updateMeta(chapter.id, { status: e.currentTarget.value as ChapterStatus })}>
    <option value="draft">Draft</option><option value="revising">Revising</option><option value="final">Final</option>
  </select>
  <button onclick={openRevs}>History</button>
  <button onclick={del} class="danger">Delete</button>
</div>
{#if showRevs}
  <div class="revs">
    <button onclick={snapshot}>Save snapshot now</button>
    {#if revs.length === 0}<p>No earlier versions yet.</p>{/if}
    <ul>
      {#each revs as r (r.id)}
        <li>{new Date(r.created_at).toLocaleString()} · {r.word_count} words · {r.reason}
          <button onclick={() => restore(r.id)}>Restore</button></li>
      {/each}
    </ul>
  </div>
{/if}

<style>
  .bar { display: flex; gap: 0.5rem; align-items: center; padding: 0.5rem 1rem; border-bottom: 1px solid var(--divider); }
  .title { flex: 1; font-size: 1.15rem; font-family: var(--font-prose); background: none; border: 1px solid transparent; padding: 0.25rem 0.4rem; border-radius: var(--radius); }
  .title:hover, .title:focus { border-color: var(--border); }
  .num { display: flex; gap: 0.3rem; align-items: center; font-size: 0.85rem; color: var(--muted); }
  .num input { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.2rem; }
  select, .bar button { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.25rem 0.5rem; cursor: pointer; }
  .danger { color: #b3261e; }
  .revs { padding: 0.5rem 1rem; border-bottom: 1px solid var(--divider); background: var(--surface); max-height: 12rem; overflow: auto; font-size: 0.85rem; }
  .revs ul { list-style: none; padding: 0; margin: 0.5rem 0 0; } .revs li { padding: 0.2rem 0; }
</style>
