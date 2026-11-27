<script lang="ts">
  /** Add and remove an entry's tags. Suggests the world's existing tags; names match ignoring case. */
  import { onMount } from 'svelte';
  import { data } from '$lib/data';
  import type { Tag } from '$lib/types';

  let { entryId, worldId, onchanged }: { entryId: string; worldId: string; onchanged?: () => void } = $props();

  const uid = $props.id();
  let tags = $state<Tag[]>([]);
  let known = $state<Tag[]>([]);
  let draft = $state('');
  let error = $state<string | null>(null);
  let status = $state('');

  const suggestions = $derived(known.filter((k) => !tags.some((t) => t.id === k.id)));

  async function load() {
    try {
      [tags, known] = await Promise.all([data.entryTags(entryId), data.listTags(worldId)]);
    } catch (e) {
      error = String(e);
    }
  }
  onMount(load);

  async function add(e: SubmitEvent) {
    e.preventDefault();
    if (!draft.trim()) return;
    error = null;
    try {
      tags = await data.addEntryTag(entryId, draft);
      status = `Added tag ${draft.trim().replace(/^#/, '')}.`;
      draft = '';
      known = await data.listTags(worldId);
      onchanged?.();
    } catch (err) {
      error = String(err);
    }
  }

  async function remove(t: Tag) {
    error = null;
    try {
      tags = await data.removeEntryTag(entryId, t.id);
      status = `Removed tag ${t.name}.`;
      known = await data.listTags(worldId);
      onchanged?.();
    } catch (err) {
      error = String(err);
    }
  }
</script>

<section aria-labelledby="{uid}-h">
  <h3 id="{uid}-h">Tags</h3>
  {#if tags.length}
    <ul class="tags">
      {#each tags as t (t.id)}
        <li><span class="chip"><span aria-hidden="true">#</span>{t.name}
          <button type="button" aria-label="Remove tag {t.name}" onclick={() => remove(t)}><span aria-hidden="true">×</span></button></span></li>
      {/each}
    </ul>
  {/if}
  <form class="add" onsubmit={add}>
    <label>Add a tag
      <input list="{uid}-known" bind:value={draft} placeholder="e.g. main cast" autocomplete="off" maxlength="50" />
    </label>
    <datalist id="{uid}-known">{#each suggestions as k (k.id)}<option value={k.name}></option>{/each}</datalist>
    <button type="submit">Add tag</button>
  </form>
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  <p class="sr" role="status">{status}</p>
</section>

<style>
  h3 { margin: 0.5rem 0 0.25rem; font-size: 1rem; }
  .tags { list-style: none; margin: 0 0 0.5rem; padding: 0; display: flex; flex-wrap: wrap; gap: 0.35rem; }
  .chip { display: inline-flex; align-items: center; gap: 0.25rem; padding: 0.1rem 0.2rem 0.1rem 0.6rem; border: 1px solid var(--divider); border-radius: 999px; background: var(--surface); font-size: 0.85rem; }
  .chip button { border: none; background: none; cursor: pointer; padding: 0 0.35rem; border-radius: 999px; color: var(--fg); }
  .chip button:hover { background: var(--hover); }
  .add { display: flex; gap: 0.5rem; align-items: end; flex-wrap: wrap; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  input { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); min-width: 12rem; }
  button[type='submit'] { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.6rem; border-radius: var(--radius); font-size: 0.85rem; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; margin: 0; }
</style>
