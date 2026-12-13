<script lang="ts">
  import { manuscript, chapterLabel } from '$lib/stores/manuscript.svelte';
  import MissingAltWarnings from '$lib/components/MissingAltWarnings.svelte';

  let dragId = $state<string | null>(null);
  let overId = $state<string | null>(null);

  async function drop(targetId: string) {
    if (!dragId || dragId === targetId) return;
    const ids = manuscript.chapters.map((c) => c.id).filter((id) => id !== dragId);
    ids.splice(ids.indexOf(targetId), 0, dragId);
    dragId = overId = null;
    await manuscript.reorder(ids);
  }

  function key(e: KeyboardEvent, id: string) {
    if (e.altKey && e.key === 'ArrowUp') { e.preventDefault(); void manuscript.move(id, -1).then(() => refocus(id)); }
    else if (e.altKey && e.key === 'ArrowDown') { e.preventDefault(); void manuscript.move(id, 1).then(() => refocus(id)); }
  }
  async function refocus(id: string) {
    await Promise.resolve();
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-ch="${id}"]`)?.focus());
  }
</script>

<aside aria-label="Outline">
  <div class="head">
    <h2>Outline</h2>
    <span class="total">{manuscript.totalWords.toLocaleString()} words</span>
  </div>
  <ol>
    {#each manuscript.chapters as c (c.id)}
      <li class:over={overId === c.id} class:active={manuscript.current?.id === c.id}
          draggable="true"
          ondragstart={() => (dragId = c.id)}
          ondragover={(e) => { e.preventDefault(); overId = c.id; }}
          ondragleave={() => (overId = null)}
          ondrop={() => drop(c.id)}
          ondragend={() => (dragId = overId = null)}>
        <button data-ch={c.id} onclick={() => manuscript.open(c.id)} onkeydown={(e) => key(e, c.id)} disabled={manuscript.replacing}
                aria-current={manuscript.current?.id === c.id ? 'true' : undefined}
                aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown">
          <span class="t">{chapterLabel(c)}</span>
          <span class="m">{c.word_count.toLocaleString()} · {c.status}</span>
        </button>
      </li>
    {/each}
  </ol>
  <div class="actions">
    <button onclick={() => manuscript.addChapter('chapter')}>+ Chapter</button>
    <button onclick={() => manuscript.addChapter('introduction')}>+ Intro</button>
    <button onclick={() => manuscript.addChapter('epilogue')}>+ Epilogue</button>
  </div>
  <MissingAltWarnings />
  <p class="tip">Drag to reorder, or focus a chapter and press Alt+↑ / Alt+↓.</p>
</aside>

<style>
  aside { width: 18rem; border-right: 1px solid var(--divider); background: var(--surface); display: flex; flex-direction: column; overflow: auto; }
  .head { display: flex; justify-content: space-between; align-items: baseline; padding: 0.75rem 1rem 0.25rem; }
  h2 { margin: 0; font-size: 0.85rem; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); }
  .total { font-size: 0.8rem; color: var(--muted); }
  ol { list-style: none; margin: 0; padding: 0.25rem 0.5rem; flex: 1; }
  li { border-radius: calc(var(--radius) * 1.5); border: 1px solid transparent; }
  li.over { border-top-color: var(--accent); }
  li.active { background: var(--accent-soft); }
  li button { width: 100%; text-align: left; background: none; border: 0; padding: 0.5rem; cursor: pointer; display: flex; flex-direction: column; border-radius: calc(var(--radius) * 1.5); }
  li button:hover { background: var(--hover); }
  .t { font-size: 0.9rem; }
  .m { font-size: 0.75rem; color: var(--muted); }
  .actions { display: flex; gap: 0.35rem; padding: 0.5rem; flex-wrap: wrap; }
  .actions button { flex: 1; border: 1px solid var(--border); background: var(--bg); border-radius: var(--radius); padding: 0.3rem; cursor: pointer; }
  .tip { font-size: 0.7rem; color: var(--muted); padding: 0 1rem 1rem; margin: 0; }
</style>
