<script lang="ts">
  import { page } from '$app/state';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import EntryDetail from '$lib/components/EntryDetail.svelte';
  import AmbiguousReview from '$lib/components/AmbiguousReview.svelte';
  import { ENTRY_TYPES, groupEntries } from '$lib/world';
  import type { AmbiguousReviewItem, EntrySummary, EntryType } from '$lib/types';

  let entries = $state<EntrySummary[]>([]);
  let review = $state<AmbiguousReviewItem[]>([]);
  let filter = $state<EntryType | 'all'>('all');
  let search = $state('');
  let selectedId = $state<string | null>(null);
  let view = $state<'entries' | 'review'>('entries');
  let error = $state<string | null>(null);

  let creating = $state(false);
  let newName = $state('');
  let newType = $state<EntryType>('character');

  const groups = $derived(groupEntries(entries, filter, search));
  const worldId = $derived(manuscript.book?.world_id ?? null);

  async function refresh() {
    if (!worldId) return;
    try {
      entries = await data.listEntries(worldId);
      review = await data.ambiguousReviewList(worldId);
    } catch (e) {
      error = String(e);
    }
  }

  // Load once the book (and so the world id) is known.
  $effect(() => {
    if (worldId) void refresh();
  });

  // Deep link from the reading view: /world?entry=<id>
  $effect(() => {
    const id = page.url.searchParams.get('entry');
    if (id) select(id);
  });

  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (!worldId || !newName.trim()) return;
    try {
      const created = await data.createEntry(worldId, newType, newName);
      newName = '';
      creating = false;
      await refresh();
      select(created.id);
    } catch (err) {
      error = String(err);
    }
  }

  function select(id: string) {
    selectedId = id;
    view = 'entries';
  }

  async function showReview() {
    await refresh();
    view = 'review';
  }
</script>

<aside aria-label="Entries">
  <div class="head">
    <h2>World</h2>
    <button type="button" onclick={() => (creating = !creating)} aria-expanded={creating}>New entry</button>
  </div>

  {#if creating}
    <form class="new" onsubmit={create}>
      <label>Name <input bind:value={newName} required /></label>
      <label>Type
        <select bind:value={newType}>{#each ENTRY_TYPES as t}<option value={t.type}>{t.label}</option>{/each}</select>
      </label>
      <button type="submit">Create</button>
    </form>
  {/if}

  <div class="filters">
    <label>Show
      <select bind:value={filter}>
        <option value="all">All types</option>
        {#each ENTRY_TYPES as t}<option value={t.type}>{t.plural}</option>{/each}
      </select>
    </label>
    <label>Search <input type="search" bind:value={search} /></label>
  </div>

  <button type="button" class="review-btn" aria-pressed={view === 'review'} onclick={showReview}>
    Ambiguous aliases{review.length ? ` (${review.length})` : ''}
  </button>

  {#if error}<div class="err" role="alert">{error}</div>{/if}

  {#each groups as g (g.type)}
    <section aria-labelledby="g-{g.type}">
      <h3 id="g-{g.type}">{g.label}</h3>
      <ul>
        {#each g.entries as e (e.id)}
          <li>
            <button type="button" class:active={selectedId === e.id && view === 'entries'}
                    aria-current={selectedId === e.id && view === 'entries' ? 'true' : undefined}
                    onclick={() => select(e.id)}>
              {e.name}
              {#if e.collision_count}<span class="flag" title="Shares an alias with another entry" aria-label="shares an alias with another entry">⚠</span>{/if}
            </button>
          </li>
        {/each}
      </ul>
    </section>
  {:else}
    <p class="empty">{entries.length ? 'No entries match.' : 'No entries yet. Create one with “New entry”.'}</p>
  {/each}
</aside>

<main>
  {#if view === 'review'}
    <AmbiguousReview items={review} onopenentry={select} />
  {:else if selectedId}
    {#key selectedId}
      <EntryDetail entryId={selectedId} allEntries={entries} onchanged={refresh}
                   ondeleted={() => { selectedId = null; void refresh(); }} />
    {/key}
  {:else}
    <p class="empty pad">Select an entry, or create a new one.</p>
  {/if}
</main>

<style>
  aside { width: 18rem; flex: none; border-right: 1px solid var(--border); background: var(--surface); overflow: auto; padding: 0.75rem; display: flex; flex-direction: column; gap: 0.6rem; }
  main { flex: 1; min-width: 0; overflow: auto; }
  .head { display: flex; justify-content: space-between; align-items: center; }
  h2 { margin: 0; font-size: 1rem; }
  h3 { margin: 0.5rem 0 0.2rem; font-size: 0.8rem; text-transform: uppercase; letter-spacing: 0.05em; color: var(--muted); }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  input, select { background: var(--bg); border: 1px solid var(--border); border-radius: 4px; padding: 0.3rem 0.4rem; color: var(--fg); }
  button { background: var(--bg); border: 1px solid var(--border); border-radius: 4px; padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover { background: var(--hover); }
  .new, .filters { display: flex; flex-direction: column; gap: 0.5rem; }
  .review-btn[aria-pressed='true'] { background: var(--accent-soft); border-color: var(--accent); }
  ul { list-style: none; margin: 0; padding: 0; }
  li button { width: 100%; text-align: left; border-color: transparent; background: none; }
  li button:hover { background: var(--hover); }
  li button.active { background: var(--accent-soft); border-color: var(--accent); }
  .flag { color: var(--accent); margin-left: 0.3rem; }
  .empty { color: var(--muted); font-size: 0.9rem; }
  .pad { padding: 1.5rem; }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.6rem; border-radius: 4px; font-size: 0.85rem; }
</style>
