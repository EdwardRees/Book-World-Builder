<script lang="ts">
  import { untrack } from 'svelte';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { dictionary } from '$lib/stores/dictionary.svelte';
  import type { GlossaryTerm } from '$lib/types';

  let terms = $state<GlossaryTerm[]>([]);
  let search = $state('');
  let error = $state<string | null>(null);
  let loaded = $state(false);

  /** null = closed, 'new' = add form, otherwise the id being edited. */
  let editing = $state<string | null>(null);
  let confirmDeleteId = $state<string | null>(null);
  let fTerm = $state('');
  let fDef = $state('');
  let fIgnore = $state(true);
  let fProtect = $state(true);
  let formError = $state<string | null>(null);
  let termInput = $state<HTMLInputElement>();

  const worldId = $derived(manuscript.book?.world_id ?? null);
  const shown = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return q ? terms.filter((t) => t.term.toLowerCase().includes(q) || (t.definition ?? '').toLowerCase().includes(q)) : terms;
  });

  /** Loads the active world's terms; an answer that arrives after a switch to another world is dropped. */
  async function refresh() {
    const wid = worldId;
    if (!wid) return;
    try {
      const list = await data.listGlossary(wid);
      if (worldId !== wid) return;
      terms = list;
      loaded = true;
    } catch (e) {
      if (worldId === wid) error = String(e);
    }
    if (worldId === wid) void dictionary.refresh(wid); // autocorrect protection follows the glossary
  }
  // Another world: the open form and the list belong to the old one, so they close (Save must not edit the old term).
  let loadedWorld: string | null = null;
  $effect(() => {
    const w = worldId;
    if (!w) return;
    untrack(() => {
      if (loadedWorld && loadedWorld !== w) {
        closeForm();
        confirmDeleteId = null;
        error = null;
        terms = [];
        loaded = false;
      }
      loadedWorld = w;
      void refresh();
    });
  });

  function openForm(t: GlossaryTerm | null) {
    editing = t ? t.id : 'new';
    fTerm = t?.term ?? '';
    fDef = t?.definition ?? '';
    fIgnore = t?.ignore_spellcheck ?? true;
    fProtect = t?.protect_from_autocorrect ?? true;
    formError = null;
    confirmDeleteId = null;
    queueMicrotask(() => termInput?.focus());
  }
  function closeForm() { editing = null; formError = null; }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    const wid = worldId;
    if (!wid) return;
    formError = null;
    try {
      const input = { term: fTerm, definition: fDef.trim() || null, ignore_spellcheck: fIgnore, protect_from_autocorrect: fProtect };
      if (editing === 'new') await data.createGlossaryTerm(wid, input);
      else if (editing) await data.updateGlossaryTerm(editing, input);
      closeForm();
      await refresh();
    } catch (err) {
      formError = String(err);
    }
  }

  async function remove(id: string) {
    try {
      await data.deleteGlossaryTerm(id);
      confirmDeleteId = null;
      if (editing === id) closeForm();
      await refresh();
    } catch (err) {
      error = String(err);
    }
  }
</script>

{#snippet form()}
  <form class="form" onsubmit={save} aria-label={editing === 'new' ? 'Add glossary term' : 'Edit glossary term'}>
    <label>Term
      <input bind:this={termInput} bind:value={fTerm} required maxlength="200" aria-describedby={formError ? 'gl-err' : undefined}
             aria-invalid={formError ? 'true' : undefined} />
    </label>
    <label>Definition (optional)
      <textarea bind:value={fDef} rows="3"></textarea>
    </label>
    <label class="check"><input type="checkbox" bind:checked={fIgnore} /> Never flag as a spelling mistake</label>
    <label class="check"><input type="checkbox" bind:checked={fProtect} /> Never change with autocorrect (smart quotes, dashes)</label>
    {#if formError}<div id="gl-err" class="err" role="alert">{formError}</div>{/if}
    <div class="actions">
      <button type="submit" class="primary">{editing === 'new' ? 'Add term' : 'Save'}</button>
      <button type="button" onclick={closeForm}>Cancel</button>
    </div>
  </form>
{/snippet}

<main>
  <div class="head">
    <h2>Glossary</h2>
    <button type="button" onclick={() => openForm(null)} aria-expanded={editing === 'new'}>Add term</button>
  </div>
  <p class="lead">Your personal dictionary. Entry names and aliases are already known to the spell-checker and autocorrect, so only add other invented words here.</p>

  {#if error}<div class="err" role="alert">{error}</div>{/if}
  {#if editing === 'new'}{@render form()}{/if}

  <label class="search">Search glossary <input type="search" bind:value={search} /></label>

  {#if !loaded}
    <p class="empty">Loading…</p>
  {:else if shown.length === 0}
    <p class="empty">{terms.length ? 'No terms match.' : 'No glossary terms yet. Add one with “Add term”.'}</p>
  {:else}
    <ul aria-label="Glossary terms">
      {#each shown as t (t.id)}
        <li>
          {#if editing === t.id}
            {@render form()}
          {:else}
            <div class="row">
              <div class="main">
                <strong>{t.term}</strong>
                {#if t.definition}<p class="def">{t.definition}</p>{/if}
                <p class="flags">
                  {t.ignore_spellcheck ? 'Not spell-checked' : 'Spell-checked'} ·
                  {t.protect_from_autocorrect ? 'Autocorrect-protected' : 'Autocorrect may change it'}
                </p>
              </div>
              <div class="btns">
                <button type="button" onclick={() => openForm(t)} aria-label="Edit {t.term}">Edit</button>
                {#if confirmDeleteId === t.id}
                  <button type="button" onclick={() => remove(t.id)} aria-label="Confirm delete {t.term}">Yes, delete</button>
                  <button type="button" onclick={() => (confirmDeleteId = null)}>Cancel</button>
                {:else}
                  <button type="button" onclick={() => (confirmDeleteId = t.id)} aria-label="Delete {t.term}">Delete…</button>
                {/if}
              </div>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</main>

<style>
  main { flex: 1; min-width: 0; overflow: auto; padding: 1.25rem 1.5rem; max-width: 46rem; display: flex; flex-direction: column; gap: 0.8rem; }
  .head { display: flex; justify-content: space-between; align-items: center; }
  h2 { margin: 0; font-size: 1.2rem; }
  .lead { margin: 0; color: var(--muted); font-size: 0.9rem; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.85rem; color: var(--muted); }
  label.check { flex-direction: row; align-items: center; gap: 0.5rem; color: var(--fg); }
  input:not([type='checkbox']), textarea { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font: inherit; }
  button { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover { background: var(--hover); }
  button.primary { background: var(--accent-soft); border-color: var(--accent); }
  .form { display: flex; flex-direction: column; gap: calc(0.6rem * var(--density)); padding: calc(0.8rem * var(--density)); background: var(--surface); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); }
  .actions, .btns { display: flex; gap: 0.4rem; flex-wrap: wrap; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.4rem; }
  .row { display: flex; justify-content: space-between; gap: calc(1rem * var(--density)); align-items: flex-start; padding: calc(0.6rem * var(--density)) calc(0.8rem * var(--density)); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); }
  .def { margin: 0.2rem 0 0; font-size: 0.9rem; }
  .flags { margin: 0.25rem 0 0; font-size: 0.75rem; color: var(--muted); }
  .empty { color: var(--muted); }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.6rem; border-radius: var(--radius); font-size: 0.85rem; }
</style>
