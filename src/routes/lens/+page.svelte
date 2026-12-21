<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { page } from '$app/state';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import FactForm from '$lib/components/FactForm.svelte';
  import KnowledgeForm from '$lib/components/KnowledgeForm.svelte';
  import { chapterOptions, factLabel, learnedText, revealText, STANCE_LABEL } from '$lib/knowledge';
  import type { CharacterKnowledge, Fact, FactEdit, FactKnowers, EntrySummary, IronyGap, Knowledge, KnowledgeEdit, WorldChapter } from '$lib/types';

  type Mode = 'character' | 'fact' | 'irony';
  const MODES: { id: Mode; label: string }[] = [
    { id: 'character', label: 'By character' },
    { id: 'fact', label: 'By fact' },
    { id: 'irony', label: 'Irony gaps' }
  ];

  const worldId = $derived(manuscript.book?.world_id ?? null);

  let facts = $state<Fact[]>([]);
  let entries = $state<EntrySummary[]>([]);
  let chapters = $state<WorldChapter[]>([]);
  let loaded = $state(false);
  let error = $state<string | null>(null);
  let status = $state('');

  let mode = $state<Mode>('character');
  let charId = $state('');
  let factId = $state('');
  /** '' = the end of the story. */
  let asOf = $state('');

  let byCharacter = $state<CharacterKnowledge[]>([]);
  let byFact = $state<FactKnowers | null>(null);
  let gaps = $state<IronyGap[]>([]);
  let lensError = $state<string | null>(null);
  /** Bumped after a change so the lens reloads. */
  let version = $state(0);

  /** 'new' or a fact id. */
  let factForm = $state<string | null>(null);
  let confirmFact = $state<string | null>(null);
  /** 'new' or a record id. */
  let recordForm = $state<string | null>(null);
  let confirmRecord = $state<string | null>(null);
  let actionError = $state<string | null>(null);

  const characters = $derived(entries.filter((e) => e.type === 'character').map((e) => ({ id: e.id, name: e.name })));
  const options = $derived(chapterOptions(chapters));
  const asOfLabel = $derived(asOf ? (options.find((o) => o.id === asOf)?.label ?? '') : '');
  const asOfPhrase = $derived(asOf ? `as of ${asOfLabel}` : 'at the end of the story');
  const charName = $derived(characters.find((c) => c.id === charId)?.name ?? '');
  const selectedFact = $derived(facts.find((f) => f.id === factId) ?? null);
  const editingRecord = $derived.by((): Knowledge | null => {
    if (!recordForm || recordForm === 'new') return null;
    return byCharacter.find((r) => r.record.id === recordForm)?.record ?? byFact?.knowers.find((k) => k.id === recordForm) ?? null;
  });
  const editingFact = $derived(factForm && factForm !== 'new' ? (facts.find((f) => f.id === factForm) ?? null) : null);

  async function loadAll(id: string) {
    try {
      const lists = await Promise.all([data.listFacts(id), data.listEntries(id), data.listWorldChapters(id)]);
      if (worldId !== id) return; // another world was opened meanwhile
      [facts, entries, chapters] = lists;
      error = null;
      if (!loaded) {
        const p = untrack(() => page.url.searchParams);
        const m = p.get('mode');
        if (m === 'character' || m === 'fact' || m === 'irony') mode = m;
        const e = p.get('entry'), f = p.get('fact');
        if (e && entries.some((x) => x.id === e && x.type === 'character')) charId = e;
        if (f && facts.some((x) => x.id === f)) { factId = f; if (!p.get('mode')) mode = 'fact'; }
      }
      if (!charId || !characters.some((c) => c.id === charId)) charId = characters[0]?.id ?? '';
      if (!factId || !facts.some((f) => f.id === factId)) factId = facts[0]?.id ?? '';
      loaded = true;
    } catch (e) {
      error = String(e);
    }
  }
  onMount(async () => {
    try { await manuscript.flush(); } catch {}
  });
  // Another world: the open fact form and the as-of chapter belong to the old one.
  let lensWorld: string | null = null;
  $effect(() => {
    const w = worldId;
    if (!w) return;
    untrack(() => {
      if (lensWorld && lensWorld !== w) { factForm = null; asOf = ''; }
      lensWorld = w;
      void loadAll(w);
    });
  });

  async function loadLens() {
    lensError = null;
    try {
      const at = asOf || null;
      if (mode === 'character') byCharacter = charId ? await data.characterKnowledge(charId, at) : [];
      else if (mode === 'fact') byFact = factId ? await data.factKnowers(factId, at) : null;
      else gaps = charId ? await data.ironyGaps(charId, at) : [];
    } catch (e) {
      lensError = String(e);
    }
  }
  $effect(() => {
    void mode; void charId; void factId; void asOf; void version;
    if (loaded) void loadLens();
  });

  async function refreshFacts() {
    if (worldId) facts = await data.listFacts(worldId);
    version++;
  }

  function setMode(m: Mode) {
    mode = m;
    recordForm = null;
    confirmRecord = null;
    actionError = null;
  }

  async function saveFact(edit: FactEdit) {
    if (!worldId) return;
    const wasNew = factForm === 'new';
    const saved = wasNew ? await data.createFact(worldId, edit) : await data.updateFact(factForm!, edit);
    factForm = null;
    status = wasNew ? 'Fact added.' : 'Fact saved.';
    await refreshFacts();
    if (wasNew && !factId) factId = saved.id;
  }
  async function removeFact(id: string) {
    actionError = null;
    try {
      await data.deleteFact(id);
      confirmFact = null;
      status = 'Fact deleted.';
      await refreshFacts();
      if (factId === id) factId = facts[0]?.id ?? '';
    } catch (e) {
      actionError = String(e);
    }
  }
  async function saveRecord(fId: string, eId: string, edit: KnowledgeEdit) {
    if (recordForm === 'new') await data.createKnowledge(fId, eId, edit);
    else await data.updateKnowledge(recordForm!, edit);
    status = recordForm === 'new' ? 'Record added.' : 'Record saved.';
    recordForm = null;
    await refreshFacts();
  }
  async function removeRecord(id: string) {
    actionError = null;
    try {
      await data.deleteKnowledge(id);
      confirmRecord = null;
      status = 'Record removed.';
      await refreshFacts();
    } catch (e) {
      actionError = String(e);
    }
  }
  async function showWho(id: string) {
    factId = id;
    setMode('fact');
    await tick();
    document.getElementById('lens-results')?.focus();
  }
  const aboutText = (f: Fact) => (f.about_entry_name ? `about ${f.about_entry_name}` : '');
</script>

<main>
  <h1>Story lens</h1>
  <p class="lead">Who knows what, and when. Facts are secrets, lies and rumours that belong to your world; a record says which character learned one at which chapter. Facts and who knows them are private: they are never published with the wiki.</p>

  {#if error}
    <p class="problem" role="alert">{error}</p>
  {:else if !loaded}
    <p class="hint">Loading…</p>
  {:else}
    <div class="modes" role="group" aria-label="Lens">
      {#each MODES as m (m.id)}
        <button type="button" aria-pressed={mode === m.id} class:on={mode === m.id} onclick={() => setMode(m.id)}>{m.label}</button>
      {/each}
    </div>

    <div class="controls">
      {#if mode === 'fact'}
        <label>Fact
          <select id="lens-fact" bind:value={factId} disabled={facts.length === 0}>
            {#each facts as f (f.id)}<option value={f.id}>{factLabel(f)}</option>{/each}
          </select>
        </label>
      {:else}
        <label>Character
          <select id="lens-char" bind:value={charId} disabled={characters.length === 0}>
            {#each characters as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
          </select>
        </label>
      {/if}
      <label>As of
        <select id="lens-asof" bind:value={asOf}>
          <option value="">The end of the story</option>
          {#each options as o (o.id)}<option value={o.id}>{o.label}</option>{/each}
        </select>
      </label>
    </div>
    <p class="hint">Chapters are in story order and the chapter you pick counts (inclusive). A record with no chapter counts as known from the start.</p>

    <p class="visually-hidden" role="status" aria-live="polite">{status}</p>
    {#if lensError}<p class="problem" role="alert">{lensError}</p>{/if}
    {#if actionError}<p class="problem" role="alert">{actionError}</p>{/if}

    <section id="lens-results" tabindex="-1" aria-label="Lens results">
      {#if mode === 'character'}
        <h2>What {charName || 'a character'} knows {asOfPhrase}</h2>
        {#if characters.length === 0}
          <p class="hint">No characters yet. Create one in <a href="/world">World</a>.</p>
        {:else if byCharacter.length === 0}
          <p class="hint">Nothing recorded for {charName} {asOfPhrase}.</p>
        {:else}
          <div class="scroll">
            <table>
              <caption class="visually-hidden">What {charName} knows {asOfPhrase}, one row per fact</caption>
              <thead><tr><th scope="col">Fact</th><th scope="col">Stance</th><th scope="col">Learned at</th><th scope="col">How</th><th scope="col">Reader knows it yet</th><th scope="col">Actions</th></tr></thead>
              <tbody>
                {#each byCharacter as r (r.record.id)}
                  <tr data-record={r.record.id}>
                    <th scope="row"><span class="ft">{r.fact.text}</span>{#if !r.fact.is_true}<span class="tag">lie or rumour</span>{/if}{#if r.fact.about_entry_name}<span class="sub">{aboutText(r.fact)}</span>{/if}</th>
                    <td>{STANCE_LABEL[r.record.stance]}</td>
                    <td>{learnedText(chapters, r.record)}</td>
                    <td>{r.record.how ?? ''}{#if r.record.notes}<span class="sub">{r.record.notes}</span>{/if}</td>
                    <td>{r.reader_knows ? 'Yes' : 'Not yet'}</td>
                    <td class="actions">
                      <button type="button" onclick={() => { actionError = null; confirmRecord = null; recordForm = r.record.id; }} aria-label="Edit record: {factLabel(r.fact, 40)}">Edit</button>
                      {#if confirmRecord === r.record.id}
                        <button type="button" onclick={() => removeRecord(r.record.id)}>Confirm remove</button>
                        <button type="button" onclick={() => (confirmRecord = null)}>Keep</button>
                      {:else}
                        <button type="button" onclick={() => { actionError = null; confirmRecord = r.record.id; }} aria-label="Remove record: {factLabel(r.fact, 40)}">Remove…</button>
                      {/if}
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      {:else if mode === 'fact'}
        {#if !selectedFact || !byFact}
          <h2>Who knows a fact</h2>
          <p class="hint">No facts yet. Add one below.</p>
        {:else}
          <h2>Who knows this {asOfPhrase}</h2>
          <p class="factline"><span class="ft">{selectedFact.text}</span>{#if !selectedFact.is_true}<span class="tag">lie or rumour</span>{/if}{#if selectedFact.about_entry_name}<span class="sub">{aboutText(selectedFact)}</span>{/if}</p>
          <p data-reader class="hint">The reader {byFact.reader_knows ? 'knows it' : 'does not know it yet'} {asOfPhrase} (reader learns it: {revealText(chapters, selectedFact)}).</p>
          {#if byFact.knowers.length === 0}
            <p class="hint">No character knows this {asOfPhrase}.</p>
          {:else}
            <div class="scroll">
              <table>
                <caption class="visually-hidden">Characters who know the fact {asOfPhrase}</caption>
                <thead><tr><th scope="col">Character</th><th scope="col">Stance</th><th scope="col">Learned at</th><th scope="col">How</th><th scope="col">Actions</th></tr></thead>
                <tbody>
                  {#each byFact.knowers as k (k.id)}
                    <tr data-record={k.id}>
                      <th scope="row"><a href={`/world?entry=${encodeURIComponent(k.entry_id)}`}>{k.entry_name}</a></th>
                      <td>{STANCE_LABEL[k.stance]}</td>
                      <td>{learnedText(chapters, k)}</td>
                      <td>{k.how ?? ''}{#if k.notes}<span class="sub">{k.notes}</span>{/if}</td>
                      <td class="actions">
                        <button type="button" onclick={() => { actionError = null; confirmRecord = null; recordForm = k.id; }} aria-label="Edit record: {k.entry_name}">Edit</button>
                        {#if confirmRecord === k.id}
                          <button type="button" onclick={() => removeRecord(k.id)}>Confirm remove</button>
                          <button type="button" onclick={() => (confirmRecord = null)}>Keep</button>
                        {:else}
                          <button type="button" onclick={() => { actionError = null; confirmRecord = k.id; }} aria-label="Remove record: {k.entry_name}">Remove…</button>
                        {/if}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}
        {/if}
      {:else}
        <h2>What the reader knows that {charName || 'a character'} does not {asOfPhrase}</h2>
        {#if characters.length === 0}
          <p class="hint">No characters yet. Create one in <a href="/world">World</a>.</p>
        {:else if gaps.length === 0}
          <p class="hint">No gaps for {charName} {asOfPhrase}: every fact the reader knows by then, {charName} knows too.</p>
        {:else}
          <p class="hint">A gap is a fact that exists and has been revealed to the reader by then, where {charName} has no record, or only believes or suspects it.</p>
          <div class="scroll">
            <table>
              <caption class="visually-hidden">Facts the reader knows that {charName} does not {asOfPhrase}</caption>
              <thead><tr><th scope="col">Fact</th><th scope="col">{charName}'s standing</th><th scope="col">Reader learns it</th></tr></thead>
              <tbody>
                {#each gaps as g (g.fact.id)}
                  <tr data-fact={g.fact.id}>
                    <th scope="row"><span class="ft">{g.fact.text}</span>{#if !g.fact.is_true}<span class="tag">lie or rumour</span>{/if}{#if g.fact.about_entry_name}<span class="sub">{aboutText(g.fact)}</span>{/if}</th>
                    <td>{g.stance ? `${STANCE_LABEL[g.stance]} only` : 'Does not know'}</td>
                    <td>{revealText(chapters, g.fact)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      {/if}
    </section>

    {#if mode !== 'irony'}
      <section aria-labelledby="rec-h" class="block">
        <h2 id="rec-h">{recordForm === 'new' ? 'Add a record' : recordForm ? 'Edit a record' : 'Records'}</h2>
        {#if recordForm}
          {#key recordForm}
            <KnowledgeForm {facts} {characters} {chapters} initial={editingRecord}
              fixedEntryId={mode === 'character' ? charId : null} fixedFactId={mode === 'fact' ? factId : null}
              defaultChapterId={asOf || null} onsave={saveRecord} oncancel={() => (recordForm = null)} />
          {/key}
        {:else if facts.length === 0 || characters.length === 0}
          <p class="hint">Add a fact (and have a character) before recording who knows it.</p>
        {:else}
          <button type="button" onclick={() => { actionError = null; recordForm = 'new'; }}>
            {mode === 'fact' ? 'Add a character who knows this' : `Add what ${charName} knows`}
          </button>
        {/if}
      </section>
    {/if}

    <section aria-labelledby="facts-h" class="block">
      <h2 id="facts-h">Facts</h2>
      {#if factForm}
        {#key factForm}
          <FactForm {chapters} {entries} initial={editingFact} onsave={saveFact} oncancel={() => (factForm = null)} />
        {/key}
      {:else}
        <button type="button" onclick={() => { actionError = null; factForm = 'new'; }}>Add a fact</button>
      {/if}
      {#if facts.length === 0}
        <p class="hint">No facts yet.</p>
      {:else}
        <div class="scroll">
          <table>
            <caption class="visually-hidden">Every fact in the world</caption>
            <thead><tr><th scope="col">Fact</th><th scope="col">Comes to exist</th><th scope="col">Reader learns it</th><th scope="col">Known by</th><th scope="col">Actions</th></tr></thead>
            <tbody>
              {#each facts as f (f.id)}
                <tr data-fact-row={f.id}>
                  <th scope="row"><span class="ft">{f.text}</span>{#if !f.is_true}<span class="tag">lie or rumour</span>{/if}{#if f.about_entry_name}<span class="sub">{aboutText(f)}</span>{/if}</th>
                  <td>{f.from_chapter_id ? revealText(chapters, { reveal_chapter_id: f.from_chapter_id }) : 'From the start'}</td>
                  <td>{revealText(chapters, f)}</td>
                  <td>{f.knower_count} {f.knower_count === 1 ? 'character' : 'characters'}</td>
                  <td class="actions">
                    <button type="button" onclick={() => showWho(f.id)} aria-label="Who knows: {factLabel(f, 40)}">Who knows</button>
                    <button type="button" onclick={() => { actionError = null; confirmFact = null; factForm = f.id; }} aria-label="Edit fact: {factLabel(f, 40)}">Edit</button>
                    {#if confirmFact === f.id}
                      <button type="button" onclick={() => removeFact(f.id)}>Confirm delete</button>
                      <button type="button" onclick={() => (confirmFact = null)}>Keep</button>
                    {:else}
                      <button type="button" onclick={() => { actionError = null; confirmFact = f.id; }} aria-label="Delete fact: {factLabel(f, 40)}">Delete…</button>
                    {/if}
                  </td>
                </tr>
                {#if confirmFact === f.id}
                  <tr><td colspan="5"><span role="alert">Delete this fact{f.knower_count ? ` and the ${f.knower_count} ${f.knower_count === 1 ? 'record' : 'records'} of who knows it` : ''}? This cannot be undone.</span></td></tr>
                {/if}
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>
  {/if}
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem; min-width: 0; }
  h1 { margin-top: 0; }
  h2 { font-size: 1.05rem; margin: 1rem 0 0.4rem; }
  .lead { color: var(--muted); max-width: 45rem; }
  .modes { display: flex; gap: 0.4rem; flex-wrap: wrap; margin: 1rem 0 0.5rem; }
  .controls { display: flex; gap: 1rem; flex-wrap: wrap; align-items: end; margin: 0.5rem 0; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; max-width: 30rem; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover:not(:disabled) { background: var(--hover); }
  .modes button.on { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  .hint { color: var(--muted); font-size: 0.9rem; }
  .hint a { color: var(--accent); }
  .problem { color: var(--danger, #b3261e); }
  #lens-results:focus { outline: none; }
  .block { margin-top: 1.5rem; }
  .scroll { overflow-x: auto; margin: 0.5rem 0; }
  table { border-collapse: collapse; width: 100%; font-size: 0.9rem; }
  th, td { border: 1px solid var(--divider); padding: 0.4rem 0.6rem; text-align: left; vertical-align: top; }
  thead th { background: var(--surface); }
  tbody th { font-weight: 500; background: var(--surface); }
  tbody th a { color: var(--accent); }
  .ft { white-space: pre-wrap; }
  .sub { display: block; font-size: 0.8rem; color: var(--muted); white-space: pre-wrap; font-weight: normal; }
  .tag { display: inline-block; margin-left: 0.4rem; font-size: 0.72rem; border: 1px solid var(--divider); border-radius: 3px; padding: 0 0.3rem; color: var(--muted); }
  .factline { margin: 0.25rem 0; }
  .actions { white-space: nowrap; }
  .actions button { margin-right: 0.25rem; padding: 0.15rem 0.5rem; font-size: 0.85rem; }
  .visually-hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
