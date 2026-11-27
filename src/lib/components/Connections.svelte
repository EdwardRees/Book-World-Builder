<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { data } from '$lib/data';
  import EntryPicker from '$lib/components/EntryPicker.svelte';
  import { chapterOptionLabel, isMultiBook, kindLabel, spanText } from '$lib/graph';
  import { typeLabel } from '$lib/world';
  import type {
    CharacterMembership, EntryRelationship, EntrySummary, EntryType, GroupMember, KindSuggestion, WorldChapter
  } from '$lib/types';

  let {
    entryId,
    entryType,
    worldId,
    allEntries
  }: { entryId: string; entryType: EntryType; worldId: string; allEntries: EntrySummary[] } = $props();

  const uid = $props.id();
  const isCharacter = $derived(entryType === 'character');
  const isGroup = $derived(entryType === 'faction' || entryType === 'family');

  let kinds = $state<KindSuggestion[]>([]);
  let chapters = $state<WorldChapter[]>([]);
  let rels = $state<EntryRelationship[]>([]);
  let groups = $state<CharacterMembership[]>([]);
  let members = $state<GroupMember[]>([]);
  let asOf = $state('');
  let error = $state<string | null>(null);

  const multiBook = $derived(isMultiBook(chapters));
  const byId = $derived(new Map(chapters.map((c) => [c.id, c])));
  const span = (s: string | null, e: string | null) => spanText(s, e, byId, multiBook);

  async function reload() {
    try {
      rels = await data.listEntryRelationships(entryId);
      groups = isCharacter ? await data.listCharacterMemberships(entryId) : [];
      members = isGroup ? await data.listGroupMembers(entryId, asOf || null) : [];
    } catch (e) {
      error = String(e);
    }
  }

  onMount(async () => {
    try {
      [kinds, chapters] = await Promise.all([data.relationshipKinds(), data.listWorldChapters(worldId)]);
    } catch (e) {
      error = String(e);
    }
  });
  // Reload when the entry's type changes (the sections shown depend on it) or the members' as-of changes.
  $effect(() => {
    void entryType; void asOf;
    void reload();
  });

  /** Runs a mutation, then refreshes. Errors (validation) are shown and the form stays open. */
  async function run(fn: () => Promise<unknown>): Promise<boolean> {
    error = null;
    try {
      await fn();
      await reload();
      return true;
    } catch (e) {
      error = String(e);
      return false;
    }
  }

  const open = (id: string) => goto(`/world?entry=${id}`);

  // ---------------- Relationship form ----------------
  interface RelDraft {
    id: string | null; otherId: string | null; kind: string; label: string; directional: boolean;
    outgoing: boolean; description: string; start: string; end: string;
  }
  let relDraft = $state<RelDraft | null>(null);
  let dirTouched = false;
  const otherOptions = $derived(allEntries.filter((e) => e.id !== entryId));

  function newRel() {
    dirTouched = false;
    relDraft = { id: null, otherId: null, kind: '', label: '', directional: false, outgoing: true, description: '', start: '', end: '' };
  }
  function editRel(r: EntryRelationship) {
    dirTouched = true;
    relDraft = {
      id: r.id, otherId: r.other_entry_id, kind: r.kind, label: r.label ?? '', directional: r.directional,
      outgoing: r.outgoing, description: r.description ?? '', start: r.start_chapter_id ?? '', end: r.end_chapter_id ?? ''
    };
  }
  function kindInput(v: string) {
    if (!relDraft) return;
    relDraft.kind = v;
    const s = kinds.find((k) => k.kind === v.trim().toLowerCase().replace(/ /g, '_'));
    if (s && !dirTouched) relDraft.directional = s.directional;
  }
  async function saveRel(ev: SubmitEvent) {
    ev.preventDefault();
    const d = relDraft;
    if (!d || !d.otherId) { error = 'Choose the other entry.'; return; }
    const common = {
      kind: d.kind, label: d.label.trim() || null, directional: d.directional,
      description: d.description.trim() || null, start_chapter_id: d.start || null, end_chapter_id: d.end || null
    };
    const original = d.id ? rels.find((r) => r.id === d.id) : null;
    const ok = await run(() =>
      d.id
        ? data.updateRelationship(d.id, { ...common, reverse: original ? original.outgoing !== d.outgoing : false })
        : data.createRelationship({
            ...common, from_entry_id: d.outgoing || !d.directional ? entryId : d.otherId!,
            to_entry_id: d.outgoing || !d.directional ? d.otherId! : entryId
          })
    );
    if (ok) relDraft = null;
  }

  // ---------------- Membership form ----------------
  interface MemDraft {
    id: string | null; otherId: string | null; role: string; rank: string; start: string; end: string; notes: string;
  }
  let memDraft = $state<MemDraft | null>(null);
  /** The picker offers factions/families for a character, and characters for a group. */
  const memOptions = $derived(
    allEntries.filter((e) => (isCharacter ? e.type === 'faction' || e.type === 'family' : e.type === 'character'))
  );

  function newMem() {
    memDraft = { id: null, otherId: null, role: '', rank: '', start: '', end: '', notes: '' };
  }
  function editMem(m: CharacterMembership | GroupMember) {
    memDraft = {
      id: m.id, otherId: isCharacter ? m.group_id : m.character_id, role: m.role ?? '', rank: m.rank ?? '',
      start: m.start_chapter_id ?? '', end: m.end_chapter_id ?? '', notes: m.notes ?? ''
    };
  }
  async function saveMem(ev: SubmitEvent) {
    ev.preventDefault();
    const d = memDraft;
    if (!d || !d.otherId) { error = isCharacter ? 'Choose a faction or family.' : 'Choose a character.'; return; }
    const common = {
      role: d.role.trim() || null, rank: d.rank.trim() || null, notes: d.notes.trim() || null,
      start_chapter_id: d.start || null, end_chapter_id: d.end || null
    };
    const ok = await run(() =>
      d.id
        ? data.updateMembership(d.id, common)
        : data.createMembership({
            ...common, character_id: isCharacter ? entryId : d.otherId!, group_id: isCharacter ? d.otherId! : entryId
          })
    );
    if (ok) memDraft = null;
  }
</script>

{#snippet chapterSelect(label: string, none: string, value: string, set: (v: string) => void)}
  <label>{label}
    <select {value} onchange={(e) => set(e.currentTarget.value)}>
      <option value="">{none}</option>
      {#each chapters as c (c.id)}<option value={c.id}>{chapterOptionLabel(c, multiBook)}</option>{/each}
    </select>
  </label>
{/snippet}

<section aria-labelledby="{uid}-rel">
  <h3 id="{uid}-rel">Relationships</h3>
  {#if error}<div class="err" role="alert">{error}</div>{/if}
  {#if rels.length === 0}
    <p class="hint">No relationships yet.</p>
  {:else}
    <ul class="items">
      {#each rels as r (r.id)}
        <li>
          <div class="line">
            <span class="dir" aria-hidden="true">{r.directional ? (r.outgoing ? '→' : '←') : '↔'}</span>
            <button type="button" class="link" onclick={() => open(r.other_entry_id)}>{r.other_name}</button>
            <span class="badge">{typeLabel(r.other_type)}</span>
            <span><strong>{r.label || kindLabel(r.kind)}</strong>
              {#if r.label}<span class="muted">({kindLabel(r.kind)})</span>{/if}
              {#if r.directional}<span class="muted">{r.outgoing ? 'from this entry to them' : 'from them to this entry'}</span>{/if}
            </span>
            <span class="muted">{span(r.start_chapter_id, r.end_chapter_id)}</span>
            <button type="button" aria-label="Edit relationship with {r.other_name}" onclick={() => editRel(r)}>Edit</button>
            <button type="button" aria-label="Delete relationship with {r.other_name}"
                    onclick={() => run(() => data.deleteRelationship(r.id))}>Delete</button>
          </div>
          {#if r.description}<p class="desc">{r.description}</p>{/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if relDraft}
    <form class="form" onsubmit={saveRel} aria-label={relDraft.id ? 'Edit relationship' : 'Add relationship'}>
      <div class="grid">
        {#if relDraft.id}
          <p class="fixed">With <strong>{allEntries.find((e) => e.id === relDraft?.otherId)?.name}</strong></p>
        {:else}
          <EntryPicker label="Other entry" entries={otherOptions} value={relDraft.otherId}
                       onchange={(id) => { if (relDraft) relDraft.otherId = id; }} placeholder="Search entries…" />
        {/if}
        <label>Kind
          <input list="{uid}-kinds" value={relDraft.kind} required placeholder="e.g. rival, mentor"
                 oninput={(e) => kindInput(e.currentTarget.value)} />
          <datalist id="{uid}-kinds">{#each kinds as k (k.kind)}<option value={k.kind}>{k.label}</option>{/each}</datalist>
        </label>
        <label>Label (optional)
          <input bind:value={relDraft.label} placeholder="Shown instead of the kind" />
        </label>
        <label class="chk"><input type="checkbox" checked={relDraft.directional}
               onchange={(e) => { dirTouched = true; if (relDraft) relDraft.directional = e.currentTarget.checked; }} />
          Directional (one-way)</label>
        {#if relDraft.directional}
          <label>Direction
            <select value={relDraft.outgoing ? 'out' : 'in'}
                    onchange={(e) => { if (relDraft) relDraft.outgoing = e.currentTarget.value === 'out'; }}>
              <option value="out">This entry → other entry</option>
              <option value="in">Other entry → this entry</option>
            </select>
          </label>
        {/if}
        {@render chapterSelect('Starts at', 'From the beginning', relDraft.start, (v) => { if (relDraft) relDraft.start = v; })}
        {@render chapterSelect('Ends at', 'Ongoing', relDraft.end, (v) => { if (relDraft) relDraft.end = v; })}
      </div>
      <label>Description (optional)
        <textarea rows="2" bind:value={relDraft.description}></textarea>
      </label>
      <div class="actions">
        <button type="submit">{relDraft.id ? 'Save relationship' : 'Add relationship'}</button>
        <button type="button" onclick={() => (relDraft = null)}>Cancel</button>
      </div>
    </form>
  {:else}
    <button type="button" onclick={newRel}>Add relationship…</button>
  {/if}
</section>

{#if isCharacter}
  <section aria-labelledby="{uid}-grp">
    <h3 id="{uid}-grp">Groups</h3>
    <p class="hint">Factions and families this character belongs to, and when.</p>
    {#if groups.length === 0}
      <p class="hint">Not in any group yet.</p>
    {:else}
      <ul class="items">
        {#each groups as m (m.id)}
          <li>
            <div class="line">
              <button type="button" class="link" onclick={() => open(m.group_id)}>{m.group_name}</button>
              <span class="badge">{typeLabel(m.group_type)}</span>
              {#if m.role}<span><strong>{m.role}</strong></span>{/if}
              {#if m.rank}<span class="muted">rank: {m.rank}</span>{/if}
              <span class="muted">{span(m.start_chapter_id, m.end_chapter_id)}</span>
              <button type="button" aria-label="Edit membership in {m.group_name}" onclick={() => editMem(m)}>Edit</button>
              <button type="button" aria-label="Remove membership in {m.group_name}"
                      onclick={() => run(() => data.deleteMembership(m.id))}>Remove</button>
            </div>
            {#if m.notes}<p class="desc">{m.notes}</p>{/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{/if}

{#if isGroup}
  <section aria-labelledby="{uid}-mem">
    <h3 id="{uid}-mem">Members</h3>
    <label class="asof">Show members as of
      <select bind:value={asOf}>
        <option value="">Whole story</option>
        {#each chapters as c (c.id)}<option value={c.id}>{chapterOptionLabel(c, multiBook)}</option>{/each}
      </select>
    </label>
    {#if members.length === 0}
      <p class="hint">{asOf ? 'No members at that point in the story.' : 'No members yet.'}</p>
    {:else}
      <ul class="items">
        {#each members as m (m.id)}
          <li>
            <div class="line">
              <button type="button" class="link" onclick={() => open(m.character_id)}>{m.member_name}</button>
              {#if m.role}<span><strong>{m.role}</strong></span>{/if}
              {#if m.rank}<span class="muted">rank: {m.rank}</span>{/if}
              <span class="muted">{span(m.start_chapter_id, m.end_chapter_id)}</span>
              <button type="button" aria-label="Edit membership of {m.member_name}" onclick={() => editMem(m)}>Edit</button>
              <button type="button" aria-label="Remove {m.member_name} from this group"
                      onclick={() => run(() => data.deleteMembership(m.id))}>Remove</button>
            </div>
            {#if m.notes}<p class="desc">{m.notes}</p>{/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>
{/if}

{#if (isCharacter || isGroup)}
  {#if memDraft}
    <form class="form" onsubmit={saveMem} aria-label={memDraft.id ? 'Edit membership' : 'Add membership'}>
      <div class="grid">
        {#if memDraft.id}
          <p class="fixed">{isCharacter ? 'Group' : 'Member'}: <strong>{allEntries.find((e) => e.id === memDraft?.otherId)?.name}</strong></p>
        {:else}
          <EntryPicker label={isCharacter ? 'Faction or family' : 'Character'} entries={memOptions} value={memDraft.otherId}
                       onchange={(id) => { if (memDraft) memDraft.otherId = id; }} placeholder="Search…" />
        {/if}
        <label>Role <input bind:value={memDraft.role} placeholder="e.g. spy, heir, by marriage" /></label>
        <label>Rank <input bind:value={memDraft.rank} /></label>
        {@render chapterSelect('Joins at', 'From the beginning', memDraft.start, (v) => { if (memDraft) memDraft.start = v; })}
        {@render chapterSelect('Leaves at', 'Ongoing', memDraft.end, (v) => { if (memDraft) memDraft.end = v; })}
      </div>
      <label>Notes (optional)<textarea rows="2" bind:value={memDraft.notes}></textarea></label>
      <div class="actions">
        <button type="submit">{memDraft.id ? 'Save membership' : 'Add membership'}</button>
        <button type="button" onclick={() => (memDraft = null)}>Cancel</button>
      </div>
    </form>
  {:else}
    <button type="button" onclick={newMem}>{isCharacter ? 'Add to a group…' : 'Add a member…'}</button>
  {/if}
{/if}

<style>
  section { display: block; }
  h3 { margin: 0.5rem 0 0.25rem; font-size: 1rem; }
  ul { list-style: none; margin: 0 0 0.5rem; padding: 0; }
  li { padding: 0.3rem 0; border-bottom: 1px solid var(--divider); }
  .line { display: flex; gap: 0.5rem; align-items: baseline; flex-wrap: wrap; }
  .dir { font-weight: 700; }
  .desc { margin: 0.2rem 0 0; font-size: 0.85rem; color: var(--muted); }
  .hint, .muted { color: var(--muted); font-size: 0.85rem; }
  .hint { margin: 0.15rem 0 0.5rem; }
  .badge { font-size: 0.75rem; padding: 0.05rem 0.45rem; border-radius: 999px; background: var(--accent-soft); border: 1px solid var(--accent); }
  .form { display: flex; flex-direction: column; gap: calc(0.6rem * var(--density)); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); padding: calc(0.75rem * var(--density)); margin-top: 0.5rem; }
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(13rem, 1fr)); gap: 0.6rem; align-items: end; }
  .fixed { margin: 0; font-size: 0.9rem; }
  .actions { display: flex; gap: 0.5rem; }
  .asof { max-width: 20rem; margin-bottom: 0.4rem; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  label.chk { flex-direction: row; align-items: center; gap: 0.3rem; color: var(--fg); }
  input:not([type='checkbox']), select, textarea { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; }
  textarea { resize: vertical; font-family: inherit; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover { background: var(--hover); }
  .link { background: none; border: none; padding: 0; color: var(--accent); text-decoration: underline; text-align: left; }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.75rem; border-radius: var(--radius); margin-bottom: 0.4rem; }
</style>
