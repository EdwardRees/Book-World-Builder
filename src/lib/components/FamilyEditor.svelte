<script lang="ts">
  /**
   * A character's family: parents, children and partners, with link kinds, chapter ranges and end reasons.
   * Everything else (siblings, cousins, in-laws) is computed from these and never entered here.
   * Rules are enforced by the backend (same world, characters only, no loops, no duplicates); its message
   * is shown as-is when a change is refused.
   */
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { data } from '$lib/data';
  import EntryPicker from '$lib/components/EntryPicker.svelte';
  import { chapterOptionLabel, isMultiBook, spanText } from '$lib/graph';
  import { END_REASONS, LINK_KINDS, PARTNER_KINDS, linkKindLabel, partnershipText } from '$lib/family';
  import type {
    CharacterMembership, EndReason, EntryFamilyLink, EntryPartnership, EntrySummary, FamilyLinkKind, PartnershipKind, WorldChapter
  } from '$lib/types';

  let { entryId, worldId, allEntries }: { entryId: string; worldId: string; allEntries: EntrySummary[] } = $props();

  const uid = $props.id();
  let links = $state<EntryFamilyLink[]>([]);
  let partners = $state<EntryPartnership[]>([]);
  let houses = $state<CharacterMembership[]>([]);
  let chapters = $state<WorldChapter[]>([]);
  let error = $state<string | null>(null);

  const parents = $derived(links.filter((l) => !l.entry_is_parent));
  const children = $derived(links.filter((l) => l.entry_is_parent));
  const multiBook = $derived(isMultiBook(chapters));
  const byId = $derived(new Map(chapters.map((c) => [c.id, c])));
  const span = (s: string | null, e: string | null) => spanText(s, e, byId, multiBook);
  const candidates = $derived(allEntries.filter((e) => e.type === 'character' && e.id !== entryId));
  const nameOf = (id: string | null) => allEntries.find((e) => e.id === id)?.name ?? '';

  async function reload() {
    try {
      [links, partners, houses] = await Promise.all([
        data.listEntryFamilyLinks(entryId),
        data.listEntryPartnerships(entryId),
        data.listCharacterMemberships(entryId)
      ]);
      houses = houses.filter((h) => h.group_type === 'family');
    } catch (e) {
      error = String(e);
    }
  }
  onMount(async () => {
    try { chapters = await data.listWorldChapters(worldId); } catch (e) { error = String(e); }
  });
  $effect(() => { void entryId; void reload(); });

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

  // ---------------- one form for all three kinds of change ----------------
  interface Draft {
    role: 'parent' | 'child' | 'partner';
    /** The id of the link or partnership being edited; null when adding. */
    id: string | null;
    otherId: string | null;
    linkKind: FamilyLinkKind;
    partnerKind: PartnershipKind;
    endReason: EndReason | '';
    order: string;
    start: string;
    end: string;
    notes: string;
  }
  let draft = $state<Draft | null>(null);
  let formEl: HTMLFormElement | undefined = $state();

  function blank(role: Draft['role']): Draft {
    return { role, id: null, otherId: null, linkKind: 'biological', partnerKind: 'marriage', endReason: '', order: '', start: '', end: '', notes: '' };
  }
  async function begin(d: Draft) {
    error = null;
    draft = d;
    // move to the form so keyboard and screen-reader users land in it
    await Promise.resolve();
    formEl?.querySelector<HTMLElement>('input, select')?.focus();
  }
  const add = (role: Draft['role']) => begin(blank(role));
  const editLink = (l: EntryFamilyLink) =>
    begin({
      ...blank(l.entry_is_parent ? 'child' : 'parent'), id: l.id, otherId: l.other_entry_id, linkKind: l.kind,
      order: l.child_order === null ? '' : String(l.child_order), start: l.start_chapter_id ?? '', end: l.end_chapter_id ?? '', notes: l.notes ?? ''
    });
  const editPartner = (p: EntryPartnership) =>
    begin({
      ...blank('partner'), id: p.id, otherId: p.other_entry_id, partnerKind: p.kind, endReason: p.end_reason ?? '',
      start: p.start_chapter_id ?? '', end: p.end_chapter_id ?? '', notes: p.notes ?? ''
    });

  async function submit(ev: SubmitEvent) {
    ev.preventDefault();
    const d = draft;
    if (!d) return;
    if (!d.otherId) { error = d.role === 'partner' ? 'Choose the partner.' : d.role === 'parent' ? 'Choose the parent.' : 'Choose the child.'; return; }
    const start = d.start || null, end = d.end || null, notes = d.notes.trim() || null;
    let ok: boolean;
    if (d.role === 'partner') {
      const reason = d.endReason || null;
      ok = await run(() =>
        d.id
          ? data.updatePartnership(d.id, { kind: d.partnerKind, start_chapter_id: start, end_chapter_id: end, end_reason: reason, notes })
          : data.createPartnership({ entry_a_id: entryId, entry_b_id: d.otherId!, kind: d.partnerKind, start_chapter_id: start, end_chapter_id: end, end_reason: reason, notes })
      );
    } else {
      const order = d.order.trim() === '' ? null : Math.trunc(Number(d.order));
      if (order !== null && !Number.isFinite(order)) { error = 'The order must be a number.'; return; }
      ok = await run(() =>
        d.id
          ? data.updateFamilyLink(d.id, { kind: d.linkKind, child_order: order, start_chapter_id: start, end_chapter_id: end, notes })
          : data.createFamilyLink({
              parent_id: d.role === 'parent' ? d.otherId! : entryId, child_id: d.role === 'parent' ? entryId : d.otherId!,
              kind: d.linkKind, child_order: order, start_chapter_id: start, end_chapter_id: end, notes
            })
      );
    }
    if (ok) draft = null;
  }

  const roleWord = { parent: 'parent', child: 'child', partner: 'partner' } as const;
</script>

{#snippet chapterSelect(label: string, none: string, value: string, set: (v: string) => void)}
  <label>{label}
    <select {value} onchange={(e) => set(e.currentTarget.value)}>
      <option value="">{none}</option>
      {#each chapters as c (c.id)}<option value={c.id}>{chapterOptionLabel(c, multiBook)}</option>{/each}
    </select>
  </label>
{/snippet}

<section aria-labelledby="{uid}-h">
  <h3 id="{uid}-h">Family</h3>
  <p class="hint">Record parents, children and partners. Siblings, half-siblings, grandparents, cousins and in-laws are worked out from these. <a href="/family?entry={encodeURIComponent(entryId)}">View the family tree</a></p>
  {#if error}<div class="err" role="alert">{error}</div>{/if}

  <h4>Parents</h4>
  {#if parents.length === 0}<p class="hint">No parents recorded.</p>{:else}
    <ul class="items" aria-label="Parents">
      {#each parents as l (l.id)}
        <li>
          <div class="line">
            <button type="button" class="link" onclick={() => open(l.other_entry_id)}>{l.other_name}</button>
            <span class="badge" class:dashed={l.kind !== 'biological'}>{linkKindLabel(l.kind)}</span>
            {#if l.start_chapter_id || l.end_chapter_id}<span class="muted">{span(l.start_chapter_id, l.end_chapter_id)}</span>{/if}
            <button type="button" aria-label="Edit parent link with {l.other_name}" onclick={() => editLink(l)}>Edit</button>
            <button type="button" aria-label="Remove {l.other_name} as a parent" onclick={() => run(() => data.deleteFamilyLink(l.id))}>Remove</button>
          </div>
          {#if l.notes}<p class="desc">{l.notes}</p>{/if}
        </li>
      {/each}
    </ul>
  {/if}

  <h4>Partners</h4>
  {#if partners.length === 0}<p class="hint">No partners recorded.</p>{:else}
    <ul class="items" aria-label="Partners">
      {#each partners as p (p.id)}
        <li>
          <div class="line">
            <button type="button" class="link" onclick={() => open(p.other_entry_id)}>{p.other_name}</button>
            <span class="badge">{partnershipText(p)}</span>
            {#if p.start_chapter_id || p.end_chapter_id}<span class="muted">{span(p.start_chapter_id, p.end_chapter_id)}</span>{/if}
            <button type="button" aria-label="Edit partnership with {p.other_name}" onclick={() => editPartner(p)}>Edit</button>
            <button type="button" aria-label="Remove partnership with {p.other_name}" onclick={() => run(() => data.deletePartnership(p.id))}>Remove</button>
          </div>
          {#if p.notes}<p class="desc">{p.notes}</p>{/if}
        </li>
      {/each}
    </ul>
  {/if}

  <h4>Children</h4>
  {#if children.length === 0}<p class="hint">No children recorded.</p>{:else}
    <ul class="items" aria-label="Children">
      {#each children as l (l.id)}
        <li>
          <div class="line">
            <button type="button" class="link" onclick={() => open(l.other_entry_id)}>{l.other_name}</button>
            <span class="badge" class:dashed={l.kind !== 'biological'}>{linkKindLabel(l.kind)}</span>
            {#if l.child_order !== null}<span class="muted">order {l.child_order}</span>{/if}
            {#if l.start_chapter_id || l.end_chapter_id}<span class="muted">{span(l.start_chapter_id, l.end_chapter_id)}</span>{/if}
            <button type="button" aria-label="Edit child link with {l.other_name}" onclick={() => editLink(l)}>Edit</button>
            <button type="button" aria-label="Remove {l.other_name} as a child" onclick={() => run(() => data.deleteFamilyLink(l.id))}>Remove</button>
          </div>
          {#if l.notes}<p class="desc">{l.notes}</p>{/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if houses.length}
    <h4>Houses</h4>
    <ul class="items" aria-label="Houses">
      {#each houses as h (h.id)}
        <li>
          <div class="line">
            <button type="button" class="link" onclick={() => open(h.group_id)}>{h.group_name}</button>
            {#if h.role}<span><strong>{h.role}</strong></span>{/if}
            <span class="muted">{span(h.start_chapter_id, h.end_chapter_id)}</span>
          </div>
        </li>
      {/each}
    </ul>
    <p class="hint">A house is a membership of a family entry. Change its role (for example “by marriage”) under Groups below.</p>
  {/if}

  {#if draft}
    <form class="form" bind:this={formEl} onsubmit={submit}
          aria-label="{draft.id ? 'Edit' : 'Add'} {roleWord[draft.role]}">
      <div class="grid">
        {#if draft.id}
          <p class="fixed">{draft.role === 'partner' ? 'Partner' : draft.role === 'parent' ? 'Parent' : 'Child'}: <strong>{nameOf(draft.otherId)}</strong></p>
        {:else}
          <EntryPicker label={draft.role === 'partner' ? 'Partner' : draft.role === 'parent' ? 'Parent' : 'Child'} entries={candidates}
                       value={draft.otherId} onchange={(id) => { if (draft) draft.otherId = id; }} placeholder="Search characters…" />
        {/if}
        {#if draft.role === 'partner'}
          <label>Kind
            <select bind:value={draft.partnerKind}>{#each PARTNER_KINDS as k}<option value={k}>{k}</option>{/each}</select>
          </label>
        {:else}
          <label>Kind of link
            <select bind:value={draft.linkKind}>{#each LINK_KINDS as k}<option value={k}>{linkKindLabel(k)}</option>{/each}</select>
          </label>
        {/if}
        {@render chapterSelect(draft.role === 'partner' ? 'Starts at' : 'Link starts at', 'From the beginning', draft.start, (v) => { if (draft) draft.start = v; })}
        {@render chapterSelect(draft.role === 'partner' ? 'Ends at' : 'Link ends at', 'Ongoing', draft.end, (v) => { if (draft) draft.end = v; })}
        {#if draft.role === 'partner'}
          <label>How it ended
            <select bind:value={draft.endReason}>
              <option value="">Not ended / not recorded</option>
              {#each END_REASONS as r}<option value={r}>{r}</option>{/each}
            </select>
          </label>
        {:else}
          <label>Birth order among siblings (optional)
            <input type="number" step="1" min="0" bind:value={draft.order} placeholder="0 = eldest" />
          </label>
        {/if}
      </div>
      <label>Notes (optional)<textarea rows="2" bind:value={draft.notes}></textarea></label>
      <div class="actions">
        <button type="submit">{draft.id ? 'Save' : `Add ${roleWord[draft.role]}`}</button>
        <button type="button" onclick={() => (draft = null)}>Cancel</button>
      </div>
    </form>
  {:else}
    <div class="actions">
      <button type="button" onclick={() => add('parent')}>Add a parent…</button>
      <button type="button" onclick={() => add('partner')}>Add a partner…</button>
      <button type="button" onclick={() => add('child')}>Add a child…</button>
    </div>
  {/if}
</section>

<style>
  section { display: block; }
  h3 { margin: 0.5rem 0 0.25rem; font-size: 1rem; }
  h4 { margin: 0.6rem 0 0.15rem; font-size: 0.9rem; color: var(--muted); font-weight: 600; }
  ul { list-style: none; margin: 0 0 0.5rem; padding: 0; }
  li { padding: 0.3rem 0; border-bottom: 1px solid var(--divider); }
  .line { display: flex; gap: 0.5rem; align-items: baseline; flex-wrap: wrap; }
  .desc { margin: 0.2rem 0 0; font-size: 0.85rem; color: var(--muted); }
  .hint, .muted { color: var(--muted); font-size: 0.85rem; }
  .hint { margin: 0.15rem 0 0.5rem; }
  .hint a { color: var(--accent); }
  .badge { font-size: 0.75rem; padding: 0.05rem 0.45rem; border-radius: 999px; background: var(--accent-soft); border: 1px solid var(--accent); }
  .badge.dashed { border-style: dashed; }
  .form { display: flex; flex-direction: column; gap: calc(0.6rem * var(--density)); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); padding: calc(0.75rem * var(--density)); margin-top: 0.5rem; }
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(13rem, 1fr)); gap: 0.6rem; align-items: end; }
  .fixed { margin: 0; font-size: 0.9rem; }
  .actions { display: flex; gap: 0.5rem; flex-wrap: wrap; margin-top: 0.4rem; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  input, select, textarea { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; }
  textarea { resize: vertical; font-family: inherit; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover { background: var(--hover); }
  .link { background: none; border: none; padding: 0; color: var(--accent); text-decoration: underline; text-align: left; }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.75rem; border-radius: var(--radius); margin-bottom: 0.4rem; }
</style>
