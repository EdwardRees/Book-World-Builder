<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { page } from '$app/state';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import EntryDetail from '$lib/components/EntryDetail.svelte';
  import AmbiguousReview from '$lib/components/AmbiguousReview.svelte';
  import { ENTRY_TYPES, canReorder, dropInList, groupEntries, moveInList } from '$lib/world';
  import { allTemplates, templateFor, templatesForType } from '$lib/templates';
  import type { AmbiguousReviewItem, EntrySummary, EntryType, TemplateRecord } from '$lib/types';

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
  /** '' = the default for the type; otherwise a template ref ('builtin:...' or an author template id). */
  let newTemplate = $state('');
  let custom = $state<TemplateRecord[]>([]);

  const groups = $derived(groupEntries(entries, filter, search));
  const reorderOk = $derived(canReorder(filter, search));
  const showFilterNote = $derived(!reorderOk && groups.some((g) => g.entries.length > 1));

  let dragId = $state<string | null>(null);
  let dragType = $state<EntryType | null>(null);
  let overId = $state<string | null>(null);
  let announcement = $state('');
  let announceTimer: ReturnType<typeof setTimeout> | undefined;

  function announce(text: string) {
    announcement = '';
    clearTimeout(announceTimer);
    announceTimer = setTimeout(() => (announcement = text), 50);
  }

  let busy = false;

  function failure(err: unknown): string {
    const msg = String(err);
    return msg.includes('reorder list must contain every entry') ? 'The list changed. It has been refreshed — try again.' : msg;
  }

  /** Replaces one type's entries with the returned ones, keeping any the backend did not return. */
  function mergeType(type: EntryType, updated: EntrySummary[]) {
    const returned = new Set(updated.map((e) => e.id));
    entries = [...entries.filter((e) => e.type !== type || !returned.has(e.id)), ...updated];
  }

  /** Saves a new order for one type; the backend returns that type's entries, which replace the old ones. */
  async function applyOrder(type: EntryType, ids: string[], movedId?: string) {
    const wid = worldId;
    if (!wid || busy) return;
    busy = true;
    try {
      const updated = await data.reorderEntries(wid, type, ids);
      if (worldId !== wid) return;
      error = null;
      mergeType(type, updated);
      if (movedId) {
        const moved = updated.find((e) => e.id === movedId);
        const pos = updated.findIndex((e) => e.id === movedId) + 1;
        if (moved) announce(`${moved.name} moved to position ${pos} of ${updated.length}`);
        await refocus(movedId);
      }
    } catch (err) {
      error = failure(err);
      await refresh();
    } finally {
      busy = false;
    }
  }

  async function refocus(id: string) {
    await tick();
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-entry="${id}"]`)?.focus());
  }

  function key(e: KeyboardEvent, g: { type: EntryType; entries: EntrySummary[] }, id: string) {
    if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return;
    e.preventDefault();
    if (!reorderOk) return;
    const next = moveInList(g.entries.map((x) => x.id), id, e.key === 'ArrowUp' ? -1 : 1);
    if (next) void applyOrder(g.type, next, id);
  }

  function drop(g: { type: EntryType; entries: EntrySummary[] }, targetId: string) {
    const from = dragId;
    const same = dragType === g.type;
    dragId = dragType = overId = null;
    if (!reorderOk || !from || !same) return;
    const next = dropInList(g.entries.map((x) => x.id), from, targetId);
    if (next) void applyOrder(g.type, next);
  }

  async function sortAlpha(type: EntryType, label: string) {
    const wid = worldId;
    if (!wid || busy || !reorderOk) return;
    busy = true;
    try {
      const updated = await data.clearEntryOrder(wid, type);
      if (worldId !== wid) return;
      error = null;
      mergeType(type, updated);
      announce(`${label} sorted A to Z`);
      await tick();
      requestAnimationFrame(() => document.getElementById(`g-${type}`)?.focus());
    } catch (err) {
      error = failure(err);
      await refresh();
    } finally {
      busy = false;
    }
  }

  const worldId = $derived(manuscript.book?.world_id ?? null);
  const newOptions = $derived(templatesForType(newType, custom));

  async function refresh() {
    if (!worldId) return;
    try {
      entries = await data.listEntries(worldId);
      review = await data.ambiguousReviewList(worldId);
      custom = await data.listTemplates(worldId);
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

  // Deep link from the world audit: /world?review=ambiguous opens the ambiguous-alias review.
  $effect(() => {
    if (page.url.searchParams.get('review') === 'ambiguous' && worldId) untrack(() => void showReview());
  });

  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (!worldId || !newName.trim()) return;
    try {
      let created = await data.createEntry(worldId, newType, newName);
      // A starter also sets the subtype it is made for (e.g. City -> city) and is remembered on the entry.
      const tpl = newTemplate ? allTemplates(custom).find((t) => t.id === newTemplate) : null;
      if (tpl) created = await data.updateEntry(created.id, { template_ref: tpl.id, subtype: tpl.subtype ?? null });
      newTemplate = '';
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
        <select bind:value={newType} onchange={() => (newTemplate = '')}>{#each ENTRY_TYPES as t}<option value={t.type}>{t.label}</option>{/each}</select>
      </label>
      <label>Starter template
        <select bind:value={newTemplate}>
          <option value="">Default{templateFor(newType) ? ` (${templateFor(newType)?.name})` : ' (none)'}</option>
          {#each newOptions as t (t.id)}<option value={t.id}>{t.name}{t.builtin ? '' : ' (yours)'}</option>{/each}
        </select>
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

  <a class="tpl-link" href="/world/templates">Manage templates</a>

  <button type="button" class="review-btn" aria-pressed={view === 'review'} onclick={showReview}>
    Ambiguous aliases{review.length ? ` (${review.length})` : ''}
  </button>

  {#if error}<div class="err" role="alert">{error}</div>{/if}

  {#each groups as g (g.type)}
    <section aria-labelledby="g-{g.type}">
      <div class="ghead">
        <h3 id="g-{g.type}" tabindex="-1">{g.label}</h3>
        {#if g.entries.some((e) => e.sort_order != null)}
          <button type="button" class="sort" aria-label="Sort {g.label} A to Z" disabled={!reorderOk} onclick={() => sortAlpha(g.type, g.label)}>Sort A–Z</button>
        {/if}
      </div>
      <ul>
        {#each g.entries as e (e.id)}
          <li class:over={overId === e.id} draggable={reorderOk}
              ondragstart={(ev) => {
                if (!reorderOk) return;
                dragId = e.id; dragType = g.type;
                if (ev.dataTransfer) { ev.dataTransfer.setData('text/plain', e.id); ev.dataTransfer.effectAllowed = 'move'; }
              }}
              ondragover={(ev) => { if (reorderOk && dragId && dragType === g.type) { ev.preventDefault(); overId = e.id; } }}
              ondragleave={() => (overId = null)}
              ondrop={(ev) => { ev.preventDefault(); drop(g, e.id); }}
              ondragend={() => (dragId = dragType = overId = null)}>
            <button type="button" data-entry={e.id} aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown"
                    onkeydown={(ev) => key(ev, g, e.id)} class:active={selectedId === e.id && view === 'entries'}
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
  {#if showFilterNote}
    <p class="tip">Clear the filter and search to reorder.</p>
  {:else if groups.some((g) => g.entries.length > 1)}
    <p class="tip">Drag to reorder, or focus an entry and press Alt+↑ / Alt+↓.</p>
  {/if}
  <div class="sr-only" role="status" aria-live="polite">{announcement}</div>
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
  aside { width: 18rem; flex: none; border-right: 1px solid var(--divider); background: var(--surface); overflow: auto; padding: 0.75rem; display: flex; flex-direction: column; gap: 0.6rem; }
  main { flex: 1; min-width: 0; overflow: auto; }
  .head { display: flex; justify-content: space-between; align-items: center; }
  h2 { margin: 0; font-size: 1rem; }
  h3:focus { outline: none; }
  h3 { margin: 0.5rem 0 0.2rem; font-size: 0.8rem; text-transform: uppercase; letter-spacing: 0.05em; color: var(--muted); }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  input, select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.4rem; color: var(--fg); }
  button { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover { background: var(--hover); }
  .new, .filters { display: flex; flex-direction: column; gap: 0.5rem; }
  .review-btn[aria-pressed='true'] { background: var(--accent-soft); border-color: var(--accent); }
  ul { list-style: none; margin: 0; padding: 0; }
  li button { width: 100%; text-align: left; border-color: transparent; background: none; }
  li button:hover { background: var(--hover); }
  li button.active { background: var(--accent-soft); border-color: var(--accent); }
  .flag { color: var(--accent); margin-left: 0.3rem; }
  .ghead { display: flex; justify-content: space-between; align-items: center; }
  .sort { font-size: 0.75rem; padding: 0.1rem 0.5rem; }
  li.over { box-shadow: 0 -2px 0 var(--accent); }
  .tip { font-size: 0.7rem; color: var(--muted); margin: 0; }
  .sr-only { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
  .tpl-link { font-size: 0.85rem; color: var(--accent); }
  .empty { color: var(--muted); font-size: 0.9rem; }
  .pad { padding: 1.5rem; }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.6rem; border-radius: var(--radius); font-size: 0.85rem; }
</style>
