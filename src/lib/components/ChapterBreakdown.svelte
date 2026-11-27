<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import Editor from '$lib/components/Editor.svelte';
  import EntryPicker from '$lib/components/EntryPicker.svelte';
  import type { Chapter, ChapterEntryMention, EntrySummary } from '$lib/types';

  let { chapter }: { chapter: Chapter } = $props();

  const uid = $props.id();
  let open = $state(false);
  let characters = $state<EntrySummary[]>([]);
  let places = $state<EntrySummary[]>([]);
  let present = $state<ChapterEntryMention[]>([]);

  onMount(() => {
    try { open = localStorage.getItem('breakdownOpen') === '1'; } catch {}
  });
  onDestroy(() => void manuscript.flushBreakdown());

  function toggle() {
    open = !open;
    try { localStorage.setItem('breakdownOpen', open ? '1' : '0'); } catch {}
  }

  // Entry lists and the mentions index are only fetched while the panel is open.
  $effect(() => {
    const worldId = manuscript.book?.world_id;
    if (!open || !worldId) return;
    Promise.all([data.listEntries(worldId, 'character'), data.listEntries(worldId, 'place')]).then(
      ([c, p]) => { characters = c; places = p; },
      (e) => (manuscript.error = String(e))
    );
  });
  $effect(() => {
    const id = chapter.id;
    // Re-read after saves: word count changes whenever the index was rebuilt.
    void manuscript.chapters.find((c) => c.id === id)?.word_count;
    if (!open) return;
    data.chapterCharacters(id).then(
      (p) => { if (id === chapter.id) present = p.filter((x) => x.type === 'character'); },
      (e) => (manuscript.error = String(e))
    );
  });

  const words = $derived(manuscript.chapters.find((c) => c.id === chapter.id)?.word_count ?? chapter.word_count);
  const queue = (patch: Parameters<typeof manuscript.queueBreakdown>[1]) => manuscript.queueBreakdown(chapter.id, patch);
</script>

<section class="bd" aria-label="Chapter breakdown">
  <button type="button" class="head" aria-expanded={open} aria-controls="{uid}-body" onclick={toggle}>
    <span aria-hidden="true">{open ? '▾' : '▸'}</span> Breakdown
  </button>
  {#if open}
    <div id="{uid}-body" class="body">
      <div class="grid">
        <label class="wide">Summary
          <textarea rows="3" value={chapter.summary_text ?? ''}
                    oninput={(e) => queue({ summary: e.currentTarget.value })}></textarea>
        </label>
        <EntryPicker label="POV character" entries={characters} value={chapter.pov_entry_id}
                     onchange={(id) => queue({ pov_entry_id: id })} />
        <EntryPicker label="Location" entries={places} value={chapter.location_entry_id}
                     onchange={(id) => queue({ location_entry_id: id })} />
        <label>Timeline note
          <input type="text" value={chapter.timeline_note ?? ''} placeholder="e.g. Three days after the storm"
                 oninput={(e) => queue({ timeline_note: e.currentTarget.value })} />
        </label>
        <div class="computed">
          <span class="lbl">Word count</span>
          <span>{words.toLocaleString()}</span>
        </div>
        <div class="computed wide">
          <span class="lbl">Characters present</span>
          {#if present.length === 0}
            <span class="muted">None found yet.</span>
          {:else}
            <ul>
              {#each present as p (p.entry_id)}
                <li><a href={`/world?entry=${encodeURIComponent(p.entry_id)}`}>{p.name}</a> <span class="muted">×{p.mention_count}</span></li>
              {/each}
            </ul>
          {/if}
        </div>
      </div>
      <div class="notes">
        <span class="lbl">Notes</span>
        <Editor compact label="Chapter notes" content={chapter.notes} tabIndent={false}
                onchange={(json) => queue({ notes: json })} />
      </div>
    </div>
  {/if}
</section>

<style>
  .bd { border-bottom: 1px solid var(--divider); background: var(--surface); }
  .head { display: block; width: 100%; text-align: left; background: none; border: 0; padding: 0.4rem 1rem; cursor: pointer; font-size: 0.85rem; color: var(--muted); }
  .head:hover { background: var(--hover); }
  .body { max-height: 45vh; overflow: auto; padding: 0.25rem 1rem 0.75rem; }
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(14rem, 1fr)); gap: 0.6rem 1rem; align-items: start; }
  .wide { grid-column: 1 / -1; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  textarea, input[type='text'] { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.4rem; color: var(--fg); font: inherit; resize: vertical; }
  .computed { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.9rem; }
  .lbl { font-size: 0.8rem; color: var(--muted); }
  .muted { color: var(--muted); }
  ul { list-style: none; display: flex; flex-wrap: wrap; gap: 0.2rem 1rem; margin: 0; padding: 0; }
  a { color: var(--accent); }
  .notes { margin-top: 0.75rem; display: flex; flex-direction: column; }
</style>
