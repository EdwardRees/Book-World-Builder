<script lang="ts">
  /**
   * Theme editor (two panes): list, actions and colour/font controls on the left, a live scoped preview on the
   * right. Drafts are kept per theme until saved or reverted. All values are validated here for messages and again
   * in Rust on save/import; this page only talks to the adapter and the theme store.
   */
  import { beforeNavigate, goto } from '$app/navigation';
  import { open, save } from '$lib/dialogs';
  import type { OpenTarget } from '$lib/files';
  import { data } from '$lib/data';
  import { themeStore } from '$lib/stores/theme.svelte';
  import { VARIABLE_NAMES, type ThemeDef } from '$lib/themes';
  import { evaluatePairs } from '$lib/themes/contrast';
  import { copyName, draftErrors, draftOf, nameError, previewVariables, sameDraft, type Draft } from '$lib/themes/editor';
  import ThemeList, { type ThemeListItem } from '$lib/components/ThemeList.svelte';
  import ThemeToolbar from '$lib/components/ThemeToolbar.svelte';
  import ThemeEditor from '$lib/components/ThemeEditor.svelte';
  import ThemePreview from '$lib/components/ThemePreview.svelte';
  import ContrastSummary from '$lib/components/ContrastSummary.svelte';
  import NameForm from '$lib/components/NameForm.svelte';
  import ConfirmDialog from '$lib/components/ConfirmDialog.svelte';
  import ThemeImportDialog from '$lib/components/ThemeImportDialog.svelte';
  import ThemeExportDialog from '$lib/components/ThemeExportDialog.svelte';

  const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

  const all = $derived(themeStore.all);
  let selectedId = $state(themeStore.all.some((t) => t.id === themeStore.activeId) ? themeStore.activeId : 'light');
  /** Unsaved edits, per theme id. An entry equal to the saved theme counts as clean. */
  let drafts = $state<Record<string, Draft>>({});
  /** What each theme looked like when this page first showed it (the target of Reset). Plain object on purpose. */
  const baselines: Record<string, Draft> = {};

  const selected = $derived<ThemeDef>(all.find((t) => t.id === selectedId) ?? all[0]);
  const isBuiltin = (id: string) => themeStore.builtinIds.has(id);
  const savedOf = (t: ThemeDef) => draftOf(t);
  const draftFor = (t: ThemeDef): Draft => drafts[t.id] ?? savedOf(t);
  const isDirty = (t: ThemeDef) => !!drafts[t.id] && !sameDraft(drafts[t.id], savedOf(t));

  const draft = $derived(draftFor(selected));
  const dirty = $derived(isDirty(selected));
  const anyDirty = $derived(all.some(isDirty));
  const errors = $derived(draftErrors(draft));
  const nameErr = $derived(nameError(draft));
  const errorCount = $derived(Object.keys(errors).length + (nameErr ? 1 : 0));
  const results = $derived(evaluatePairs(previewVariables(draft)));
  const preview = $derived(previewVariables(draft));
  const canReset = $derived.by(() => {
    baselines[selected.id] ??= savedOf(selected);
    return !sameDraft(draft, baselines[selected.id]);
  });
  const items = $derived<ThemeListItem[]>(
    all.map((t) => {
      const v = previewVariables(draftFor(t));
      return { id: t.id, name: draftFor(t).name, builtin: isBuiltin(t.id), dirty: isDirty(t), active: themeStore.activeId === t.id, swatches: [v['--bg'], v['--surface'], v['--accent']] };
    })
  );

  let status = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);
  let renaming = $state(false);
  let confirm = $state<null | { kind: 'delete' | 'leave' | 'reset'; to?: URL }>(null);
  let importing = $state(false);
  let importError = $state<string | null>(null);
  let exporting = $state<null | { id: string; name: string; json: string; dirty: boolean; status: string | null; error: string | null }>(null);

  function setDraft(d: Draft) {
    drafts[selected.id] = d;
    status = '';
  }
  function edit(variable: string, value: string) {
    setDraft({ name: draft.name, variables: { ...draft.variables, [variable]: value } });
  }
  function suggest(vars: Record<string, string>) {
    setDraft({ name: draft.name, variables: { ...draft.variables, ...vars } });
    status = 'Suggested colours filled in. Review them, then Save; Revert undoes this.';
  }
  function cleanVars(d: Draft): Record<string, string> {
    const out: Record<string, string> = {};
    for (const n of VARIABLE_NAMES) out[n] = d.variables[n].trim();
    return out;
  }
  function select(id: string) {
    selectedId = id;
    renaming = false;
    error = null;
    status = '';
  }
  async function refreshThemes() {
    await themeStore.load();
  }
  const takenNames = () => all.map((t) => draftFor(t).name);

  /** Runs one async action with the busy flag and a shared error banner. */
  async function run(fn: () => Promise<void>) {
    if (busy) return;
    busy = true;
    error = null;
    try {
      await fn();
    } catch (e) {
      error = msg(e);
    } finally {
      busy = false;
    }
  }

  const saveTheme = () =>
    run(async () => {
      if (errorCount) return;
      const t = selected;
      if (isBuiltin(t.id)) {
        const saved = await data.saveTheme(null, copyName(draft.name, takenNames()), cleanVars(draft));
        delete drafts[t.id];
        await refreshThemes();
        select(saved.id);
        status = `Saved as a new theme, “${saved.name}”. The built-in theme is unchanged.`;
      } else {
        const saved = await data.saveTheme(t.id, draft.name.trim(), cleanVars(draft));
        delete drafts[t.id];
        await refreshThemes();
        status = `Saved “${saved.name}”.`;
      }
    });

  function revert() {
    delete drafts[selected.id];
    renaming = false;
    status = 'Reverted to the last saved version.';
  }
  function reset() {
    const b = baselines[selected.id];
    if (!b) return;
    drafts[selected.id] = { name: b.name, variables: { ...b.variables } };
    status = 'Reset to how this theme looked when you opened this page. Save to keep it.';
  }
  const duplicate = () =>
    run(async () => {
      if (errorCount) { error = 'Fix the invalid values (or revert) before duplicating.'; return; }
      const saved = await data.saveTheme(null, copyName(draft.name, takenNames()), cleanVars(draft));
      await refreshThemes();
      select(saved.id);
      status = `Created “${saved.name}”.`;
    });
  const doDelete = () =>
    run(async () => {
      confirm = null;
      const t = selected;
      const gone = draft.name;
      const idx = all.findIndex((x) => x.id === t.id);
      await data.deleteTheme(t.id);
      delete drafts[t.id];
      delete baselines[t.id];
      if (themeStore.activeId === t.id) await themeStore.select('light');
      await refreshThemes();
      select((all[idx] ?? all[idx - 1] ?? all[0]).id);
      status = `Deleted “${gone}”.`;
    });
  const apply = () =>
    run(async () => {
      await themeStore.select(selected.id);
      status = `“${selected.name}” is now the app theme.`;
    });

  // ---- import / export ----
  function openImport() {
    importError = null;
    importing = true;
  }
  async function finishImport(fn: () => Promise<{ id: string; name: string }>) {
    if (busy) return;
    busy = true;
    importError = null;
    try {
      const t = await fn();
      importing = false;
      await refreshThemes();
      select(t.id);
      status = `Imported “${t.name}”.`;
    } catch (e) {
      importError = msg(e);
    } finally {
      busy = false;
    }
  }
  const importText = (text: string) => finishImport(() => data.importThemeJson(text));
  async function importFromFile() {
    let path: OpenTarget | null;
    try {
      path = await open({ multiple: false, filters: [{ name: 'Theme', extensions: ['json'] }] });
    } catch (e) {
      importError = msg(e);
      return;
    }
    if (!path) return;
    // Custom themes are files on disk; the browser version has none yet (a later phase).
    if (typeof path !== 'string') { importError = "Custom themes aren't available in the web version yet."; return; }
    if (!path.toLowerCase().endsWith('.json')) { importError = 'Choose a .json file.'; return; }
    await finishImport(() => data.importThemeFile(path as string));
  }
  const openExport = () =>
    run(async () => {
      const t = selected;
      exporting = { id: t.id, name: t.name, json: await data.getThemeJson(t.id), dirty: isDirty(t), status: null, error: null };
    });
  async function exportToFile() {
    if (!exporting) return;
    const ex = exporting;
    ex.error = null;
    ex.status = null;
    try {
      let dest = await save({ defaultPath: `${ex.id}.json`, filters: [{ name: 'Theme', extensions: ['json'] }] });
      if (!dest) return;
      if (typeof dest !== 'string') throw "Custom themes aren't available in the web version yet.";
      if (!dest.toLowerCase().endsWith('.json')) dest += '.json';
      await data.exportThemeFile(ex.id, dest);
      ex.status = `Saved to ${dest}`;
    } catch (e) {
      ex.error = msg(e);
    }
  }
  async function copyExport() {
    if (!exporting) return;
    exporting.error = null;
    try {
      await navigator.clipboard.writeText(exporting.json);
      exporting.status = 'Copied to the clipboard.';
    } catch {
      exporting.error = 'Could not use the clipboard. Select the text and copy it yourself.';
    }
  }

  // ---- leaving with unsaved edits ----
  beforeNavigate(({ cancel, to, willUnload }) => {
    if (!anyDirty) return;
    cancel(); // for a reload or closing the window this raises the browser's own prompt
    if (!willUnload && to) confirm = { kind: 'leave', to: to.url };
  });
  async function leave() {
    const to = confirm?.to;
    confirm = null;
    drafts = {};
    if (to) await goto(to);
  }

  function onkeydown(e: KeyboardEvent) {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's' && !confirm && !importing && !exporting) {
      e.preventDefault();
      if (!errorCount && (dirty || isBuiltin(selected.id))) void saveTheme();
    }
  }
</script>

<svelte:window {onkeydown} />

<main>
  <h1>Themes</h1>
  <p class="lead">Edit the app's colours and fonts. Edits stay in this editor (and the preview) until you save; the whole app only changes when you apply a theme.</p>

  <div class="panes">
    <div class="left">
      <section class="card" aria-labelledby="th-list">
        <h2 id="th-list">Themes</h2>
        <ThemeList {items} selectedId={selected.id} onselect={select} />
        <p class="hint">Drafts are kept per theme until saved or reverted. Built-in themes can’t be changed; saving one makes a copy.</p>
      </section>

      <section class="card" aria-labelledby="th-cur">
        <div class="cur">
          <h2 id="th-cur">{draft.name}{#if isBuiltin(selected.id)} <span class="tag">built-in</span>{/if}</h2>
          <span role="status" class="dirty">{dirty ? '● Unsaved changes' : ''}</span>
        </div>
        <ThemeToolbar builtin={isBuiltin(selected.id)} {dirty} canSave={errorCount === 0} {canReset} active={themeStore.activeId === selected.id} {busy}
                      onsave={() => void saveTheme()} onrevert={revert} onreset={() => (confirm = { kind: 'reset' })} onduplicate={() => void duplicate()}
                      onrename={() => (renaming = true)} ondelete={() => (confirm = { kind: 'delete' })}
                      onimport={openImport} onexport={() => void openExport()} onapply={() => void apply()} />
        {#if renaming}
          <NameForm name={draft.name} oncancel={() => (renaming = false)} onsubmit={(n) => { setDraft({ name: n, variables: draft.variables }); renaming = false; }} />
        {/if}
        {#if errorCount}<p class="err" role="status" data-testid="invalid-summary">{errorCount} {errorCount === 1 ? 'value needs' : 'values need'} fixing before you can save.</p>{/if}
        {#if error}<p class="err" role="alert">{error}</p>{/if}
        <p class="ok" role="status">{status}</p>
      </section>

      {#key selected.id}<ThemeEditor {draft} {errors} {results} onedit={edit} onsuggest={suggest} />{/key}
    </div>

    <div class="right">
      <section class="card" aria-labelledby="th-prev">
        <div class="cur">
          <h2 id="th-prev">Live preview</h2>
          <span class="hint">Preview only: nothing changes in the app until you save and apply.</span>
        </div>
        <ThemePreview variables={preview} />
      </section>
      <ContrastSummary {results} />
    </div>
  </div>
</main>

{#if confirm?.kind === 'delete'}
  <ConfirmDialog title="Delete this theme?" message={`“${selected.name}” will be deleted from your themes folder. This cannot be undone.${themeStore.activeId === selected.id ? ' It is the app theme now, so the app will switch to Light.' : ''}`}
                 confirmLabel="Delete theme" danger onconfirm={() => void doDelete()} oncancel={() => (confirm = null)} />
{:else if confirm?.kind === 'reset'}
  <ConfirmDialog title="Reset this theme?" message="Your edits to this theme will be replaced by how it looked when you opened this page. Nothing is saved until you press Save."
                 confirmLabel="Reset" onconfirm={() => { confirm = null; reset(); }} oncancel={() => (confirm = null)} />
{:else if confirm?.kind === 'leave'}
  <ConfirmDialog title="Leave with unsaved changes?" message="You have unsaved theme edits. If you leave, they are discarded."
                 confirmLabel="Discard and leave" cancelLabel="Stay and keep editing" danger onconfirm={() => void leave()} oncancel={() => (confirm = null)} />
{/if}
{#if importing}
  <ThemeImportDialog error={importError} {busy} onimport={(t) => void importText(t)} onpickfile={() => void importFromFile()} oncancel={() => (importing = false)} />
{/if}
{#if exporting}
  <ThemeExportDialog json={exporting.json} name={exporting.name} unsavedNote={exporting.dirty} status={exporting.status} error={exporting.error}
                     onsavefile={() => void exportToFile()} oncopy={() => void copyExport()} onclose={() => (exporting = null)} />
{/if}

<style>
  main { flex: 1; min-width: 0; overflow: auto; padding: 1.25rem 1.5rem 3rem; }
  h1 { margin: 0 0 0.25rem; font-size: 1.4rem; }
  h2 { margin: 0; font-size: 1rem; }
  .lead { margin: 0 0 1rem; color: var(--muted); max-width: 52rem; }
  .panes { display: grid; grid-template-columns: minmax(18rem, 26rem) minmax(0, 1fr); gap: 1rem; align-items: start; }
  .left, .right { display: grid; gap: 0.8rem; min-width: 0; }
  .right { position: sticky; top: 0; }
  .card { background: var(--surface); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); padding: calc(0.7rem * var(--density)) calc(0.8rem * var(--density)); display: grid; gap: calc(0.5rem * var(--density)); }
  .cur { display: flex; justify-content: space-between; align-items: baseline; gap: 0.5rem; flex-wrap: wrap; }
  .tag { font-size: 0.7rem; color: var(--muted); font-weight: 400; }
  .dirty { font-size: 0.8rem; text-decoration: underline; }
  .hint { margin: 0; color: var(--muted); font-size: 0.75rem; }
  .err { margin: 0; color: var(--spell); font-size: 0.85rem; }
  .ok { margin: 0; color: var(--m-place); font-size: 0.85rem; min-height: 0; }
  @media (max-width: 900px) {
    .panes { grid-template-columns: minmax(0, 1fr); }
    .right { position: static; order: -1; }
  }
</style>
