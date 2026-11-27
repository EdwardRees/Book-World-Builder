<script lang="ts">
  /**
   * Record that a character learned a fact (or edit such a record). Props in, callbacks out. When editing, the
   * character and the fact are fixed; `fixedFactId` / `fixedEntryId` lock one side when the page already chose it.
   * A blank chapter means "from the start". Esc or Cancel closes.
   */
  import { chapterOptions, factLabel } from '$lib/knowledge';
  import { KNOWLEDGE_LIMITS, STANCES, type Fact, type Knowledge, type KnowledgeEdit, type Stance, type WorldChapter } from '$lib/types';
  import { STANCE_LABEL } from '$lib/knowledge';

  let {
    facts,
    characters,
    chapters,
    initial = null,
    fixedFactId = null,
    fixedEntryId = null,
    defaultChapterId = null,
    onsave,
    oncancel
  }: {
    facts: Fact[];
    characters: { id: string; name: string }[];
    /** In story order. */
    chapters: WorldChapter[];
    initial?: Knowledge | null;
    fixedFactId?: string | null;
    fixedEntryId?: string | null;
    /** Preselected learned-at chapter for a new record (the lens's current chapter). */
    defaultChapterId?: string | null;
    onsave: (factId: string, entryId: string, edit: KnowledgeEdit) => Promise<void>;
    oncancel: () => void;
  } = $props();

  const uid = $props.id();
  const options = $derived(chapterOptions(chapters));
  // svelte-ignore state_referenced_locally
  let factId = $state(initial?.fact_id ?? fixedFactId ?? '');
  // svelte-ignore state_referenced_locally
  let entryId = $state(initial?.entry_id ?? fixedEntryId ?? '');
  // svelte-ignore state_referenced_locally
  let learned = $state(initial ? (initial.learned_chapter_id ?? '') : (defaultChapterId ?? ''));
  // svelte-ignore state_referenced_locally
  let stance = $state<Stance>(initial?.stance ?? 'knows');
  // svelte-ignore state_referenced_locally
  let how = $state(initial?.how ?? '');
  // svelte-ignore state_referenced_locally
  let notes = $state(initial?.notes ?? '');
  let error = $state<string | null>(null);
  let busy = $state(false);
  const locked = (fixed: string | null) => !!initial || !!fixed;

  async function submit(e: Event) {
    e.preventDefault();
    if (busy) return;
    if (!factId) { error = 'Choose a fact.'; return; }
    if (!entryId) { error = 'Choose a character.'; return; }
    busy = true;
    error = null;
    try {
      await onsave(factId, entryId, { learned_chapter_id: learned || null, stance, how: how.trim() || null, notes: notes.trim() || null });
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }
  function keydown(e: KeyboardEvent) {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); oncancel(); }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form onsubmit={submit} onkeydown={keydown} aria-label={initial ? 'Edit what a character knows' : 'Add what a character knows'}>
  <div class="row">
    <label>Character
      <select id="{uid}-entry" bind:value={entryId} disabled={locked(fixedEntryId)}>
        <option value="">Choose…</option>
        {#each characters as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
      </select>
    </label>
    <label class="wide">Fact
      <select id="{uid}-fact" bind:value={factId} disabled={locked(fixedFactId)}>
        <option value="">Choose…</option>
        {#each facts as f (f.id)}<option value={f.id}>{factLabel(f)}</option>{/each}
      </select>
    </label>
  </div>
  <div class="row">
    <label>Stance
      <select id="{uid}-stance" bind:value={stance}>
        {#each STANCES as s (s)}<option value={s}>{STANCE_LABEL[s]}</option>{/each}
      </select>
    </label>
    <label>Learned at
      <select id="{uid}-learned" bind:value={learned}>
        <option value="">From the start</option>
        {#each options as o (o.id)}<option value={o.id}>{o.label}</option>{/each}
      </select>
    </label>
    <label class="wide">How (optional)
      <input id="{uid}-how" maxlength={KNOWLEDGE_LIMITS.how} bind:value={how} placeholder="e.g. overheard at the dock" />
    </label>
  </div>
  <label>Notes (optional)
    <textarea id="{uid}-notes" rows="2" maxlength={KNOWLEDGE_LIMITS.notes} bind:value={notes}></textarea>
  </label>
  {#if error}<p class="problem" role="alert">{error}</p>{/if}
  <div class="row">
    <button type="submit" disabled={busy}>Save</button>
    <button type="button" onclick={oncancel}>Cancel</button>
  </div>
</form>

<style>
  form { display: flex; flex-direction: column; gap: 0.5rem; max-width: 44rem; }
  .row { display: flex; gap: 0.75rem; flex-wrap: wrap; align-items: end; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  label.wide { flex: 1; min-width: 12rem; }
  input, textarea, select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; font-family: inherit; min-width: 0; }
  textarea { resize: vertical; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.5; cursor: not-allowed; }
  .problem { margin: 0; font-size: 0.85rem; color: var(--danger, #b3261e); }
</style>
