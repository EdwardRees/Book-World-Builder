<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import {
    BUILT_IN_TEMPLATES, FIELD_KINDS, cleanDefinition, definitionProblem, fromRecord, keyFromLabel, type EntryTemplate
  } from '$lib/templates';
  import { ENTRY_TYPES } from '$lib/world';
  import type { EntryType, FieldKind, TemplateDefinition, TemplateRecord } from '$lib/types';

  interface DraftField { uid: number; key: string; label: string; kind: FieldKind; placeholder: string; help: string; entry_types: EntryType[]; optionsText: string }
  interface DraftSection { uid: number; title: string; prompt: string }

  let templates = $state<TemplateRecord[]>([]);
  let selected = $state<string | null>(null); // a template id, or 'new'
  let error = $state<string | null>(null);
  let status = $state('');
  let confirmDelete = $state(false);

  let name = $state('');
  let type = $state<EntryType>('character');
  let subtype = $state('');
  let description = $state('');
  let fields = $state<DraftField[]>([]);
  let sections = $state<DraftSection[]>([]);
  let seq = 0;

  const worldId = $derived(manuscript.book?.world_id ?? null);
  const problem = $derived(definitionProblem(toDefinition()));

  /** Loads the active world's templates; an answer that arrives after a switch to another world is dropped. */
  async function refresh() {
    const wid = worldId;
    if (!wid) return;
    try {
      const list = await data.listTemplates(wid);
      if (worldId === wid) templates = list;
    } catch (e) {
      if (worldId === wid) error = String(e);
    }
  }
  // Another world: the template being edited belongs to the old one, so the editor closes.
  let loadedWorld: string | null = null;
  $effect(() => {
    const w = worldId;
    if (!w) return;
    untrack(() => {
      if (loadedWorld && loadedWorld !== w) { selected = null; confirmDelete = false; status = ''; error = null; templates = []; }
      loadedWorld = w;
      void refresh();
    });
  });
  onMount(() => { void refresh(); });

  function load(t: { name: string; type: EntryType; subtype?: string; description?: string; fields: TemplateDefinition['fields']; sections: TemplateDefinition['sections'] }) {
    name = t.name;
    type = t.type;
    subtype = t.subtype ?? '';
    description = t.description ?? '';
    fields = t.fields.map((f) => ({
      uid: ++seq, key: f.key, label: f.label, kind: f.kind, placeholder: f.placeholder ?? '', help: f.help ?? '',
      entry_types: [...(f.entry_types ?? [])], optionsText: (f.options ?? []).join('\n')
    }));
    sections = t.sections.map((s) => ({ uid: ++seq, title: s.title, prompt: s.prompt ?? '' }));
  }

  function toDefinition(): TemplateDefinition {
    return cleanDefinition({
      subtype, description,
      fields: fields.map((f) => ({
        key: f.key, label: f.label, kind: f.kind, placeholder: f.placeholder, help: f.help, entry_types: f.entry_types,
        options: f.optionsText.split('\n').map((o) => o.trim()).filter(Boolean)
      })),
      sections: sections.map((s) => ({ title: s.title, prompt: s.prompt }))
    });
  }

  function startNew(from?: EntryTemplate) {
    error = null; status = ''; confirmDelete = false;
    selected = 'new';
    load(from ? { ...from, name: `${from.name} (mine)` } : { name: '', type: 'character', fields: [], sections: [] });
  }

  function edit(t: TemplateRecord) {
    error = null; status = ''; confirmDelete = false;
    selected = t.id;
    load(fromRecord(t));
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    const wid = worldId;
    if (!wid || problem) return;
    error = null;
    const def = toDefinition();
    try {
      const saved = selected && selected !== 'new'
        ? await data.updateTemplate(selected, { name, type, definition: def })
        : await data.createTemplate(wid, { name, type, definition: def });
      if (worldId !== wid) return;
      status = `Saved “${saved.name}”.`;
      await refresh();
      selected = saved.id;
    } catch (err) {
      error = String(err);
    }
  }

  async function remove() {
    if (!selected || selected === 'new') return;
    try {
      await data.deleteTemplate(selected);
      status = 'Template deleted. Entries that used it keep their details.';
      selected = null; confirmDelete = false;
      await refresh();
    } catch (err) {
      error = String(err);
    }
  }

  function addField() {
    fields.push({ uid: ++seq, key: '', label: '', kind: 'text', placeholder: '', help: '', entry_types: [], optionsText: '' });
  }
  function labelChanged(f: DraftField, prevLabel: string) {
    if (!f.key || f.key === keyFromLabel(prevLabel)) {
      let k = keyFromLabel(f.label);
      const taken = new Set(fields.filter((o) => o !== f).map((o) => o.key));
      for (let i = 2; k && taken.has(k); i++) k = `${keyFromLabel(f.label)}_${i}`.slice(0, 40);
      f.key = k;
    }
  }
  function move<T>(list: T[], i: number, d: number) {
    const j = i + d;
    if (j < 0 || j >= list.length) return;
    [list[i], list[j]] = [list[j], list[i]];
  }
  const toggleType = (f: DraftField, t: EntryType, on: boolean) => {
    f.entry_types = on ? [...f.entry_types, t] : f.entry_types.filter((x) => x !== t);
  };
</script>

<svelte:head><title>Templates · World</title></svelte:head>

<aside aria-label="Templates">
  <h2>Templates</h2>
  <p class="hint">A template decides which details an entry has (its infobox) and which questions to answer. <a href="/world">Back to World</a></p>
  <button type="button" onclick={() => startNew()}>New template</button>
  <label class="block">Start from a built-in
    <select onchange={(e) => { const t = BUILT_IN_TEMPLATES.find((b) => b.id === e.currentTarget.value); if (t) startNew(t); e.currentTarget.value = ''; }}>
      <option value="">Choose…</option>
      {#each BUILT_IN_TEMPLATES as b (b.id)}<option value={b.id}>{b.name}</option>{/each}
    </select>
  </label>
  <h3>Your templates</h3>
  <ul>
    {#each templates as t (t.id)}
      <li><button type="button" class:active={selected === t.id} aria-current={selected === t.id ? 'true' : undefined} onclick={() => edit(t)}>{t.name}</button></li>
    {:else}<li class="hint">None yet.</li>{/each}
  </ul>
  <h3>Built in</h3>
  <ul class="builtin">{#each BUILT_IN_TEMPLATES as b (b.id)}<li>{b.name}</li>{/each}</ul>
  <p class="hint">Built-in templates can't be edited; start from one to make your own copy.</p>
</aside>

<main>
  <p class="sr" role="status">{status}</p>
  {#if selected}
    <form onsubmit={save} aria-label="Template editor">
      <h2>{selected === 'new' ? 'New template' : 'Edit template'}</h2>
      {#if status}<p class="ok">{status}</p>{/if}
      {#if error}<p class="err" role="alert">{error}</p>{/if}
      <div class="row">
        <label class="grow">Name <input bind:value={name} required maxlength="80" /></label>
        <label>For entries of type
          <select bind:value={type}>{#each ENTRY_TYPES as t}<option value={t.type}>{t.label}</option>{/each}</select>
        </label>
        <label>Suits subtype <input bind:value={subtype} placeholder="e.g. city (optional)" maxlength="80" /></label>
      </div>
      <label class="block">Description <input bind:value={description} placeholder="What is this template for?" maxlength="500" /></label>

      <fieldset>
        <legend>Details (the infobox)</legend>
        {#each fields as f, i (f.uid)}
          <fieldset class="field">
            <legend>Detail {i + 1}{f.label ? `: ${f.label}` : ''}</legend>
            <div class="row">
              <label class="grow">Label
                <input bind:value={f.label} required onfocus={(e) => (e.currentTarget.dataset.prev = f.label)}
                       onchange={(e) => labelChanged(f, e.currentTarget.dataset.prev ?? '')} />
              </label>
              <label>Kind
                <select bind:value={f.kind}>{#each FIELD_KINDS as k}<option value={k.kind}>{k.label}</option>{/each}</select>
              </label>
              <label>Key
                <input bind:value={f.key} required pattern="[a-z][a-z0-9_]*" title="lowercase letters, digits and underscores, starting with a letter" maxlength="40" />
              </label>
            </div>
            <div class="row">
              <label class="grow">Placeholder <input bind:value={f.placeholder} /></label>
              <label class="grow">Help text <input bind:value={f.help} /></label>
            </div>
            {#if f.kind === 'select'}
              <label class="block">Options, one per line <textarea rows="3" bind:value={f.optionsText}></textarea></label>
            {/if}
            {#if f.kind === 'entry-link'}
              <fieldset class="types">
                <legend>May link to (none ticked = any entry)</legend>
                {#each ENTRY_TYPES as t}
                  <label class="chk"><input type="checkbox" checked={f.entry_types.includes(t.type)} onchange={(e) => toggleType(f, t.type, e.currentTarget.checked)} /> {t.label}</label>
                {/each}
              </fieldset>
            {/if}
            <div class="row">
              <button type="button" onclick={() => move(fields, i, -1)} disabled={i === 0} aria-label="Move detail {i + 1} up">Move up</button>
              <button type="button" onclick={() => move(fields, i, 1)} disabled={i === fields.length - 1} aria-label="Move detail {i + 1} down">Move down</button>
              <button type="button" onclick={() => fields.splice(i, 1)} aria-label="Remove detail {i + 1}">Remove</button>
            </div>
          </fieldset>
        {/each}
        <button type="button" onclick={addField}>Add a detail</button>
      </fieldset>

      <fieldset>
        <legend>Questions to answer in the wiki text</legend>
        {#each sections as s, i (s.uid)}
          <div class="row sec">
            <label class="grow">Heading {i + 1} <input bind:value={s.title} required /></label>
            <label class="grow">Question <input bind:value={s.prompt} placeholder="What should the author think about here?" /></label>
            <button type="button" onclick={() => move(sections, i, -1)} disabled={i === 0} aria-label="Move heading {i + 1} up">Up</button>
            <button type="button" onclick={() => move(sections, i, 1)} disabled={i === sections.length - 1} aria-label="Move heading {i + 1} down">Down</button>
            <button type="button" onclick={() => sections.splice(i, 1)} aria-label="Remove heading {i + 1}">Remove</button>
          </div>
        {/each}
        <button type="button" onclick={() => sections.push({ uid: ++seq, title: '', prompt: '' })}>Add a heading</button>
      </fieldset>

      {#if problem}<p class="warn" role="status"><span aria-hidden="true">⚠</span> {problem}</p>{/if}
      <div class="row">
        <button type="submit" disabled={!!problem || !name.trim()}>Save template</button>
        {#if selected !== 'new'}
          {#if confirmDelete}
            <span>Delete this template? Entries keep their details.</span>
            <button type="button" onclick={remove}>Yes, delete</button>
            <button type="button" onclick={() => (confirmDelete = false)}>Cancel</button>
          {:else}
            <button type="button" onclick={() => (confirmDelete = true)}>Delete template…</button>
          {/if}
        {/if}
      </div>
    </form>
  {:else}
    <p class="hint pad">Choose a template to edit, or make a new one.</p>
  {/if}
</main>

<style>
  aside { width: 18rem; flex: none; border-right: 1px solid var(--divider); background: var(--surface); overflow: auto; padding: 0.75rem; display: flex; flex-direction: column; gap: 0.5rem; }
  main { flex: 1; min-width: 0; overflow: auto; padding: 1rem 1.25rem 3rem; }
  form { display: flex; flex-direction: column; gap: 0.8rem; max-width: 52rem; }
  h2 { margin: 0; font-size: 1.1rem; } h3 { margin: 0.6rem 0 0.2rem; font-size: 0.8rem; text-transform: uppercase; letter-spacing: 0.05em; color: var(--muted); }
  ul { list-style: none; margin: 0; padding: 0; }
  .builtin li { padding: 0.15rem 0.5rem; color: var(--muted); font-size: 0.9rem; }
  li button { width: 100%; text-align: left; border-color: transparent; background: none; }
  li button.active { background: var(--accent-soft); border-color: var(--accent); }
  .row { display: flex; gap: 0.6rem; flex-wrap: wrap; align-items: end; }
  .grow { flex: 1; min-width: 9rem; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  label.chk { flex-direction: row; align-items: center; gap: 0.3rem; color: var(--fg); }
  input:not([type='checkbox']), select, textarea { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); }
  button { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.5; cursor: not-allowed; }
  fieldset { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); display: flex; flex-direction: column; gap: calc(0.6rem * var(--density)); }
  fieldset.field { background: var(--surface); }
  fieldset.types { flex-direction: row; flex-wrap: wrap; }
  legend { font-size: 0.85rem; padding: 0 0.4rem; }
  .hint { color: var(--muted); font-size: 0.85rem; margin: 0; } .hint a { color: var(--accent); }
  .pad { padding: 1rem; }
  .warn { margin: 0; padding: 0.35rem 0.6rem; border-left: 3px solid var(--accent); background: var(--accent-soft); font-size: 0.85rem; }
  .ok { margin: 0; color: var(--muted); font-size: 0.85rem; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); margin: 0; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; margin: 0; }
</style>
