<script lang="ts">
  /**
   * A character's "Knows" section: every record of what they learned, in story order, with Add, Edit and Delete
   * (forms and buttons only). Props in, callbacks out; the parent talks to the data adapter. The full lens (as of a
   * chapter, irony gaps) lives on the Lens page.
   */
  import { tick } from 'svelte';
  import KnowledgeForm from './KnowledgeForm.svelte';
  import { factLabel, learnedText, STANCE_LABEL } from '$lib/knowledge';
  import type { CharacterKnowledge, Fact, KnowledgeEdit, WorldChapter } from '$lib/types';

  let {
    entryId,
    entryName,
    records,
    facts,
    chapters,
    onadd,
    onupdate,
    ondelete
  }: {
    entryId: string;
    entryName: string;
    records: CharacterKnowledge[];
    facts: Fact[];
    chapters: WorldChapter[];
    onadd: (factId: string, edit: KnowledgeEdit) => Promise<void>;
    onupdate: (id: string, edit: KnowledgeEdit) => Promise<void>;
    ondelete: (id: string) => Promise<void>;
  } = $props();

  const uid = $props.id();
  /** 'new', a record id being edited, or null. */
  let editing = $state<string | null>(null);
  let confirming = $state<string | null>(null);
  let error = $state<string | null>(null);

  async function closeTo(id: string) {
    editing = null;
    confirming = null;
    await tick();
    document.getElementById(`${uid}-${id}`)?.focus();
  }
  async function remove(id: string) {
    error = null;
    try { await ondelete(id); confirming = null; } catch (e) { error = String(e); }
  }
</script>

<section aria-labelledby="{uid}-h" class="knows">
  <h3 id="{uid}-h">Knows</h3>
  <p class="hint">Secrets and facts {entryName} has learned, and when. <a href={`/lens?mode=character&entry=${encodeURIComponent(entryId)}`}>See this as of a chapter in the story lens</a>.</p>
  {#if records.length === 0}<p class="hint">Nothing recorded yet.</p>{/if}
  <ul>
    {#each records as r (r.record.id)}
      <li data-record={r.record.id}>
        {#if editing === r.record.id}
          <KnowledgeForm {facts} characters={[{ id: entryId, name: entryName }]} {chapters} initial={r.record}
            onsave={async (_f, _e, edit) => { await onupdate(r.record.id, edit); await closeTo(r.record.id); }} oncancel={() => closeTo(r.record.id)} />
        {:else}
          <p class="fact">{r.fact.text}</p>
          <p class="meta">
            {STANCE_LABEL[r.record.stance]}{r.fact.is_true ? '' : ' (a lie or rumour)'}; learned: {learnedText(chapters, r.record)}{r.record.how ? `; ${r.record.how}` : ''}
          </p>
          {#if r.record.notes}<p class="meta notes">{r.record.notes}</p>{/if}
          {#if confirming === r.record.id}
            <p role="alert">Remove this record?</p>
            <div class="row">
              <button type="button" onclick={() => remove(r.record.id)}>Remove</button>
              <button type="button" onclick={() => (confirming = null)}>Keep it</button>
            </div>
          {:else}
            <div class="row">
              <button type="button" id="{uid}-{r.record.id}" onclick={() => { error = null; confirming = null; editing = r.record.id; }} aria-label="Edit: {factLabel(r.fact, 40)}">Edit</button>
              <button type="button" onclick={() => { error = null; confirming = r.record.id; }} aria-label="Remove: {factLabel(r.fact, 40)}">Remove…</button>
            </div>
          {/if}
        {/if}
      </li>
    {/each}
  </ul>
  {#if error}<p class="problem" role="alert">{error}</p>{/if}
  {#if editing === 'new'}
    <KnowledgeForm {facts} characters={[{ id: entryId, name: entryName }]} {chapters} fixedEntryId={entryId}
      onsave={async (factId, _e, edit) => { await onadd(factId, edit); await closeTo('add'); }} oncancel={() => closeTo('add')} />
  {:else if facts.length === 0}
    <p class="hint">There are no facts yet. Add one on the <a href="/lens">Lens page</a> first.</p>
  {:else}
    <button type="button" id="{uid}-add" onclick={() => { error = null; editing = 'new'; }}>Add what {entryName} knows</button>
  {/if}
</section>

<style>
  .knows { display: flex; flex-direction: column; gap: 0.3rem; }
  h3 { margin: 0.5rem 0 0.25rem; font-size: 1rem; }
  .hint { color: var(--muted); font-size: 0.85rem; margin: 0.15rem 0 0.4rem; }
  .hint a { color: var(--accent); }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.5rem; }
  li { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); padding: calc(0.5rem * var(--density)) calc(0.75rem * var(--density)); }
  p { margin: 0 0 0.25rem; }
  .fact { white-space: pre-wrap; }
  .meta { color: var(--muted); font-size: 0.85rem; }
  .notes { white-space: pre-wrap; }
  .row { display: flex; gap: 0.5rem; flex-wrap: wrap; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); align-self: flex-start; }
  button:hover:not(:disabled) { background: var(--hover); }
  .problem { color: var(--danger, #b3261e); font-size: 0.85rem; }
</style>
