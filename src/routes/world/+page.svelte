<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { page } from '$app/state';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import EntryDetail from '$lib/components/EntryDetail.svelte';
  import AmbiguousReview from '$lib/components/AmbiguousReview.svelte';
  import { ENTRY_TYPES, canReorder, dropOnEntry, dropOnGroup, groupEntries, layoutOf, moveGroupInLayout, moveInLayout, sortSlotsAlpha, type Block, type TypeSection } from '$lib/world';
  import { allTemplates, templateFor, templatesForType } from '$lib/templates';
  import type { AmbiguousReviewItem, EntryGroup, EntrySummary, EntryType, LayoutSlot, TemplateRecord } from '$lib/types';

  let entries = $state<EntrySummary[]>([]);
  let groups = $state<EntryGroup[]>([]);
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

  const sections = $derived(groupEntries(entries, filter, search, groups));
  const hasGroups = (type: EntryType) => groups.some((g) => g.type === type);
  const slotsFor = (sec: TypeSection) => layoutOf(sec, groups);
  const reorderOk = $derived(canReorder(filter, search));
  const showFilterNote = $derived(!reorderOk && sections.some((g) => g.entries.length > 1));

  let dragId = $state<string | null>(null);
  let dragType = $state<EntryType | null>(null);
  let overId = $state<string | null>(null);
  let overGroup = $state<string | null>(null);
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

  /** Saves one type's whole arrangement; the backend returns that type's entries and groups, which replace the old ones. */
  async function applyLayout(type: EntryType, slots: LayoutSlot[], movedId?: string) {
    const wid = worldId;
    if (!wid || busy) return;
    busy = true;
    try {
      const res = await data.saveEntryLayout(wid, type, slots);
      if (worldId !== wid) return;
      error = null;
      mergeType(type, res.entries);
      groups = [...groups.filter((g) => g.type !== type), ...res.groups];
      if (movedId) {
        const moved = res.entries.find((e) => e.id === movedId);
        const where = slots.find((s) => s.entry_ids.includes(movedId));
        const pos = (where?.entry_ids.indexOf(movedId) ?? 0) + 1;
        const place = where?.group_id ? `${res.groups.find((g) => g.id === where.group_id)?.name ?? 'the group'}, ` : res.groups.length ? 'Ungrouped, ' : '';
        if (moved) announce(`${moved.name} moved to ${place}position ${pos} of ${where?.entry_ids.length ?? 0}`);
        await refocus(movedId);
      }
    } catch (err) {
      error = failure(err);
      await refresh();
    } finally {
      busy = false;
    }
  }

  /** Focuses an element by id once the DOM has settled (the focused control is often replaced by the action). */
  async function focusId(id: string) {
    await tick();
    requestAnimationFrame(() => document.getElementById(id)?.focus());
  }

  async function refocus(id: string) {
    await tick();
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-entry="${id}"]`)?.focus());
  }

  function key(e: KeyboardEvent, sec: TypeSection, id: string) {
    if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return;
    e.preventDefault();
    if (!reorderOk) return;
    const next = moveInLayout(slotsFor(sec), id, e.key === 'ArrowUp' ? -1 : 1);
    if (next) void applyLayout(sec.type, next, id);
  }

  function endDrag() { dragId = dragType = overId = overGroup = null; }

  function dropOnRow(sec: TypeSection, targetId: string) {
    const from = dragId;
    const same = dragType === sec.type;
    endDrag();
    if (!reorderOk || !from || !same) return;
    const next = dropOnEntry(slotsFor(sec), from, targetId);
    if (next) void applyLayout(sec.type, next, from);
  }

  function dropOnHeader(sec: TypeSection, groupId: string | null) {
    const from = dragId;
    const same = dragType === sec.type;
    endDrag();
    if (!reorderOk || !from || !same) return;
    const next = dropOnGroup(slotsFor(sec), from, groupId);
    if (next) void applyLayout(sec.type, next, from);
  }

  function moveToGroup(sec: TypeSection, id: string, value: string) {
    if (!reorderOk) return;
    const next = dropOnGroup(slotsFor(sec), id, value || null);
    if (next) void applyLayout(sec.type, next, id);
  }

  async function moveGroup(sec: TypeSection, groupId: string, delta: -1 | 1) {
    if (!reorderOk) return;
    const next = moveGroupInLayout(slotsFor(sec), groupId, delta);
    if (!next) return;
    await applyLayout(sec.type, next);
    focusId(`${delta < 0 ? 'gup' : 'gdn'}-${groupId}`);
  }

  async function sortAlpha(sec: TypeSection) {
    const wid = worldId;
    if (!wid || busy || !reorderOk) return;
    if (hasGroups(sec.type)) {
      await applyLayout(sec.type, sortSlotsAlpha(slotsFor(sec), new Map(entries.map((e) => [e.id, e]))));
      announce(`${sec.label} sorted A to Z`);
      return;
    }
    busy = true;
    try {
      const updated = await data.clearEntryOrder(wid, sec.type);
      if (worldId !== wid) return;
      error = null;
      mergeType(sec.type, updated);
      announce(`${sec.label} sorted A to Z`);
      await tick();
      requestAnimationFrame(() => document.getElementById(`g-${sec.type}`)?.focus());
    } catch (err) {
      error = failure(err);
      await refresh();
    } finally {
      busy = false;
    }
  }

  // ---- Groups: create, rename, collapse, delete ----
  let newGroupType = $state<EntryType | null>(null);
  let groupName = $state('');
  let renamingId = $state<string | null>(null);
  let confirmDeleteId = $state<string | null>(null);

  const replaceGroup = (g: EntryGroup) => (groups = groups.map((x) => (x.id === g.id ? g : x)));

  async function guarded(fn: () => Promise<void>) {
    try { error = null; await fn(); } catch (err) { error = failure(err); await refresh(); }
  }

  const startNewGroup = (type: EntryType) => { newGroupType = newGroupType === type ? null : type; renamingId = null; groupName = ''; };
  const startRename = (g: EntryGroup) => { renamingId = g.id; newGroupType = null; groupName = g.name; };

  function submitGroupName(e: SubmitEvent) {
    e.preventDefault();
    const wid = worldId;
    const name = groupName.trim();
    if (!wid || !name) return;
    void guarded(async () => {
      if (renamingId) {
        const renamed = await data.renameEntryGroup(renamingId, name);
        replaceGroup(renamed);
        announce(`Group renamed to ${name}`);
        renamingId = null;
        void focusId(`grp-${renamed.id}`);
      } else if (newGroupType) {
        const created = await data.createEntryGroup(wid, newGroupType, name);
        groups = [...groups, created];
        announce(`Group ${name} created`);
        newGroupType = null;
        void focusId(`grp-${created.id}`);
      }
      groupName = '';
    });
  }

  function cancelGroupName(e: KeyboardEvent) {
    if (e.key === 'Escape') { renamingId = null; newGroupType = null; groupName = ''; }
  }

  function askDelete(g: EntryGroup) {
    confirmDeleteId = confirmDeleteId === g.id ? null : g.id;
    if (confirmDeleteId) void tick().then(() => document.querySelector<HTMLElement>(`[data-confirm-delete="${g.id}"]`)?.focus());
  }

  const toggleCollapsed = (g: EntryGroup) => guarded(async () => { replaceGroup(await data.setEntryGroupCollapsed(g.id, !g.collapsed)); });

  function confirmDelete(g: EntryGroup) {
    void guarded(async () => {
      await data.deleteEntryGroup(g.id);
      groups = groups.filter((x) => x.id !== g.id);
      confirmDeleteId = null;
      announce(`Group ${g.name} deleted; its entries are ungrouped`);
      await refresh();
      void focusId(`g-${g.type}`);
    });
  }

  const showMembers = (b: Block) => !b.group || !b.group.collapsed || search.trim() !== '';

  const worldId = $derived(manuscript.book?.world_id ?? null);
  const newOptions = $derived(templatesForType(newType, custom));

  /** Loads the active world's lists; an answer that arrives after a switch to another world is dropped. */
  async function refresh() {
    const wid = worldId;
    if (!wid) return;
    try {
      const [e, g, r, c] = await Promise.all([data.listEntries(wid), data.listEntryGroups(wid), data.ambiguousReviewList(wid), data.listTemplates(wid)]);
      if (worldId !== wid) return;
      entries = e;
      groups = g;
      review = r;
      custom = c;
    } catch (e) {
      if (worldId === wid) error = String(e);
    }
  }

  // Load once the book (and so the world id) is known. Another world (the header switcher works on every route):
  // the open entry, review and forms belong to the old one, so they close and its lists are cleared.
  let loadedWorld: string | null = null;
  $effect(() => {
    const w = worldId;
    if (!w) return;
    untrack(() => {
      if (loadedWorld && loadedWorld !== w) {
        selectedId = null; view = 'entries'; error = null;
        entries = []; groups = []; review = []; custom = [];
        creating = false; newName = ''; newTemplate = '';
        newGroupType = null; renamingId = null; confirmDeleteId = null; groupName = '';
        endDrag();
      }
      loadedWorld = w;
      void refresh();
    });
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
    const wid = worldId;
    if (!wid || !newName.trim()) return;
    try {
      let created = await data.createEntry(wid, newType, newName);
      // A starter also sets the subtype it is made for (e.g. City -> city) and is remembered on the entry.
      const tpl = newTemplate ? allTemplates(custom).find((t) => t.id === newTemplate) : null;
      if (tpl) created = await data.updateEntry(created.id, { template_ref: tpl.id, subtype: tpl.subtype ?? null });
      if (worldId !== wid) return;
      newTemplate = '';
      newName = '';
      creating = false;
      await refresh();
      if (worldId === wid) select(created.id);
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

  {#each sections as g (g.type)}
    <section aria-labelledby="g-{g.type}">
      <div class="ghead">
        <h3 id="g-{g.type}" tabindex="-1">{g.label}</h3>
        <span class="gactions">
          <button type="button" class="small" aria-label="New group in {g.label}" aria-expanded={newGroupType === g.type} onclick={() => startNewGroup(g.type)}>New group</button>
          {#if g.entries.some((e) => e.sort_order != null)}
            <button type="button" class="sort" aria-label="Sort {g.label} A to Z" disabled={!reorderOk} onclick={() => sortAlpha(g)}>Sort A–Z</button>
          {/if}
        </span>
      </div>
      {#if newGroupType === g.type}
        <form class="gform" onsubmit={submitGroupName}>
          <input aria-label="Group name" bind:value={groupName} maxlength="80" placeholder="e.g. Smith family" required onkeydown={cancelGroupName} />
          <button type="submit">Add</button>
        </form>
      {/if}
      {#each g.blocks as blk (blk.group?.id ?? 'ungrouped')}
        {@const grp = blk.group}
        <div data-block={grp?.id ?? 'ungrouped'}>
          {#if grp || hasGroups(g.type)}
            <div class="bhead" class:over={overGroup === (grp?.id ?? 'ungrouped')} data-group={grp?.id ?? 'ungrouped'}
                 ondragover={(ev) => { if (reorderOk && dragId && dragType === g.type) { ev.preventDefault(); overGroup = grp?.id ?? 'ungrouped'; } }}
                 ondragleave={() => (overGroup = null)}
                 ondrop={(ev) => { ev.preventDefault(); dropOnHeader(g, grp?.id ?? null); }}
                 role="presentation">
              {#if grp}
                <button type="button" class="tog" aria-expanded={showMembers(blk)} aria-label="{grp.collapsed ? 'Expand' : 'Collapse'} {grp.name}" onclick={() => toggleCollapsed(grp)}>{showMembers(blk) ? '▾' : '▸'}</button>
                {#if renamingId === grp.id}
                  <form class="gform" onsubmit={submitGroupName}>
                    <input aria-label="Group name" bind:value={groupName} maxlength="80" required onkeydown={cancelGroupName} />
                    <button type="submit">Save</button>
                  </form>
                {:else}
                  <h4 id="grp-{grp.id}" data-group-name tabindex="-1">{grp.name}</h4><span class="count">({blk.entries.length})</span>
                  <span class="gtools">
                    <button type="button" aria-label="Rename {grp.name}" onclick={() => startRename(grp)}>Rename</button>
                    <button type="button" id="gup-{grp.id}" aria-label="Move {grp.name} up" disabled={!reorderOk} onclick={() => moveGroup(g, grp.id, -1)}>↑</button>
                    <button type="button" id="gdn-{grp.id}" aria-label="Move {grp.name} down" disabled={!reorderOk} onclick={() => moveGroup(g, grp.id, 1)}>↓</button>
                    <button type="button" aria-label="Delete {grp.name} group" aria-expanded={confirmDeleteId === grp.id} onclick={() => askDelete(grp)}>Delete</button>
                  </span>
                {/if}
              {:else}
                <h4 data-group-name>Ungrouped</h4>
              {/if}
            </div>
            {#if grp && confirmDeleteId === grp.id}
              <p class="confirm" role="group" aria-label="Confirm delete {grp.name}">
                The {blk.entries.length} {blk.entries.length === 1 ? 'entry' : 'entries'} in it stay, ungrouped.
                <button type="button" data-confirm-delete={grp.id} onclick={() => confirmDelete(grp)}>Delete group</button>
                <button type="button" onclick={() => (confirmDeleteId = null)}>Keep</button>
              </p>
            {/if}
          {/if}
          {#if showMembers(blk)}
            <ul>
              {#each blk.entries as e (e.id)}
                <li class:over={overId === e.id} draggable={reorderOk}
                    ondragstart={(ev) => {
                      if (!reorderOk) return;
                      dragId = e.id; dragType = g.type;
                      if (ev.dataTransfer) { ev.dataTransfer.setData('text/plain', e.id); ev.dataTransfer.effectAllowed = 'move'; }
                    }}
                    ondragover={(ev) => { if (reorderOk && dragId && dragType === g.type) { ev.preventDefault(); overId = e.id; } }}
                    ondragleave={() => (overId = null)}
                    ondrop={(ev) => { ev.preventDefault(); dropOnRow(g, e.id); }}
                    ondragend={endDrag}>
                  <button type="button" data-entry={e.id} aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown"
                          onkeydown={(ev) => key(ev, g, e.id)} class:active={selectedId === e.id && view === 'entries'}
                          aria-current={selectedId === e.id && view === 'entries' ? 'true' : undefined}
                          onclick={() => select(e.id)}>
                    {e.name}
                    {#if e.collision_count}<span class="flag" title="Shares an alias with another entry" aria-label="shares an alias with another entry">⚠</span>{/if}
                  </button>
                  {#if hasGroups(g.type)}
                    <select class="mv" aria-label="Move {e.name} to group" disabled={!reorderOk} value={e.group_id ?? ''}
                            onchange={(ev) => moveToGroup(g, e.id, ev.currentTarget.value)}>
                      <option value="">Ungrouped</option>
                      {#each groups.filter((x) => x.type === g.type).sort((a, b) => a.sort_order - b.sort_order) as opt (opt.id)}<option value={opt.id}>{opt.name}</option>{/each}
                    </select>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      {/each}
    </section>
  {:else}
    <p class="empty">{entries.length ? 'No entries match.' : 'No entries yet. Create one with “New entry”.'}</p>
  {/each}
  {#if showFilterNote}
    <p class="tip">Clear the filter and search to reorder.</p>
  {:else if sections.some((g) => g.entries.length > 1)}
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
  li { display: flex; align-items: center; gap: 0.25rem; }
  li button { flex: 1; min-width: 0; width: 100%; text-align: left; border-color: transparent; background: none; }
  li button:hover { background: var(--hover); }
  li button.active { background: var(--accent-soft); border-color: var(--accent); }
  .flag { color: var(--accent); margin-left: 0.3rem; }
  .ghead { display: flex; justify-content: space-between; align-items: center; }
  .sort, .small { font-size: 0.75rem; padding: 0.1rem 0.5rem; }
  .gactions { display: flex; gap: 0.3rem; }
  .bhead { display: flex; align-items: center; gap: 0.3rem; margin: 0.4rem 0 0.1rem; padding: 0.1rem 0.2rem; border-radius: var(--radius); }
  .bhead.over { background: var(--accent-soft); }
  .bhead h4 { margin: 0; font-size: 0.85rem; }
  .bhead h4:focus { outline: none; }
  .count { color: var(--muted); font-size: 0.75rem; }
  .tog { padding: 0 0.4rem; border-color: transparent; background: none; }
  .gtools { margin-left: auto; display: flex; gap: 0.15rem; }
  .gtools button { font-size: 0.7rem; padding: 0.05rem 0.35rem; }
  .gform { display: flex; gap: 0.3rem; flex: 1; }
  .gform input { flex: 1; min-width: 0; }
  .confirm { font-size: 0.8rem; margin: 0.2rem 0; display: flex; flex-wrap: wrap; gap: 0.3rem; align-items: center; }
  .mv { width: 6.5rem; flex: none; font-size: 0.75rem; opacity: 0; }
  li:hover .mv, li:focus-within .mv, .mv:focus { opacity: 1; }
  li.over { box-shadow: 0 -2px 0 var(--accent); }
  .tip { font-size: 0.7rem; color: var(--muted); margin: 0; }
  .sr-only { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
  .tpl-link { font-size: 0.85rem; color: var(--accent); }
  .empty { color: var(--muted); font-size: 0.9rem; }
  .pad { padding: 1.5rem; }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.6rem; border-radius: var(--radius); font-size: 0.85rem; }
</style>
