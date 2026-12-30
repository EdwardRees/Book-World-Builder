<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { beforeNavigate } from '$app/navigation';
  import { open, save } from '$lib/dialogs';
  import { data } from '$lib/data';
  import { fileNameOf, savedWhere, type OpenTarget } from '$lib/files';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { web } from '$lib/stores/web.svelte';
  import type { ImportMode, ShelfWorld, TransferPreview, TransferScope } from '$lib/types';

  const FILTERS = [{ name: 'Inkally world', extensions: ['inkally-world'] }];

  let shelf = $state<ShelfWorld[]>([]);
  let error = $state<string | null>(null);
  let status = $state<string | null>(null);
  let busy = $state(false);
  /** The inspected file waiting for a decision. */
  let pending = $state<{ file: OpenTarget; preview: TransferPreview } | null>(null);
  let imported = $state(false);
  let cancelButton = $state<HTMLButtonElement | null>(null);
  let reloadButton = $state<HTMLButtonElement | null>(null);

  onMount(async () => {
    try {
      shelf = await data.listShelf();
    } catch (e) {
      error = String(e);
    }
  });

  // After an import every store is stale; any navigation becomes a full reload.
  beforeNavigate(({ cancel, to }) => {
    if (!imported) return;
    cancel();
    window.location.assign(to?.url.pathname ?? '/write');
  });

  const safeName = (s: string) => s.replace(/[\\/:*?"<>|\u0000-\u001f]/g, ' ').replace(/\s+/g, ' ').trim() || 'Inkally';
  const when = (iso: string | null | undefined) => (iso ? new Date(iso).toLocaleString() : 'never');

  async function exportScope(scope: TransferScope, name: string, fileBase: string) {
    error = null;
    status = null;
    busy = true;
    try {
      await manuscript.flush(); // the file must include what is on screen
      const dest = await save({ defaultPath: `${safeName(fileBase)}.inkally-world`, filters: FILTERS });
      if (!dest) return;
      await data.exportTransfer(scope, dest);
      status = `Saved ${name} ${savedWhere(dest)}`;
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function chooseFile() {
    error = null;
    status = null;
    imported = false;
    busy = true;
    try {
      await manuscript.flush();
      const file = await open({ filters: FILTERS });
      if (!file) return;
      const preview = await data.inspectTransfer(file);
      pending = { file, preview };
      busy = false; // a disabled button cannot take focus
      await tick();
      cancelButton?.focus();
    } catch (e) {
      pending = null;
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function run(mode: ImportMode) {
    if (!pending) return;
    error = null;
    busy = true;
    try {
      await manuscript.flush();
      await data.importTransfer(pending.file, mode);
      status = `Imported ${label(pending.preview)}.`;
      pending = null;
      imported = true;
      busy = false;
      await tick();
      reloadButton?.focus();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  /** Saves what is here now, so a Replace can be undone by importing that file back (the browser build keeps no safety backup). */
  async function saveCurrent() {
    if (!pending) return;
    const m = pending.preview.manifest;
    const scope: TransferScope = m.book_id ? { kind: 'book', world_id: m.world_id, book_id: m.book_id } : { kind: 'world', world_id: m.world_id };
    await exportScope(scope, 'your current version', `${m.book_title ?? m.world_name} (before import)`);
  }

  const label = (p: TransferPreview) => p.manifest.book_title ?? p.manifest.world_name;
  const kindOf = (p: TransferPreview) => (p.manifest.scope_kind === 'book' ? 'Book' : p.manifest.is_series ? 'Series' : 'World');
  const risky = (s: string) => s === 'local_changed' || s === 'diverged' || s === 'never_transferred';
  const counts = (c: { books?: number; chapters: number; entries: number; images: number }) =>
    `${c.books !== undefined ? `${c.books} ${c.books === 1 ? 'book' : 'books'}, ` : ''}${c.chapters} chapters, ${c.entries} entries, ${c.images} images`;
</script>

<main>
  <h1>Move between computers</h1>
  <p class="lead">Save a world, a series or a single book as one file, then open that file on another computer. No account or
    cloud is needed: copy the file with a USB drive, email or any shared folder.</p>

  <div aria-live="polite">
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    {#if status}<p class="ok" role="status">{status}</p>{/if}
  </div>

  {#if imported}
    <p>Inkally must reload to show what you imported.</p>
    <button class="primary" type="button" bind:this={reloadButton} onclick={() => window.location.assign('/write')}>Reload</button>
  {/if}

  <section aria-labelledby="export-h">
    <h2 id="export-h">Export</h2>
    {#each shelf as w (w.world_id)}
      <div class="world">
        <button type="button" disabled={busy} onclick={() => exportScope({ kind: 'world', world_id: w.world_id }, w.name, w.name)}>
          {w.is_series ? `Export series ${w.name}…` : `Export ${w.name}…`}
        </button>
        {#each w.books as b (b.book_id)}
          <button type="button" class="book" disabled={busy} onclick={() => exportScope({ kind: 'book', world_id: w.world_id, book_id: b.book_id }, b.title, b.title)}>
            Export book {b.title}…
          </button>
        {/each}
      </div>
    {/each}
    <p class="muted">A world file holds everything in it: books, characters, places, maps, boards and images. A book file holds
      that book and the characters, places and images it uses.</p>
  </section>

  <section aria-labelledby="import-h">
    <h2 id="import-h">Import</h2>
    <button type="button" disabled={busy} onclick={chooseFile}>Choose a file…</button>

    {#if pending}
      {@const p = pending.preview}
      <div class="panel">
        <h3>{label(p)}</h3>
        <p class="muted">{kindOf(p)} · file {fileNameOf(typeof pending.file === 'string' ? pending.file : pending.file.name)} · exported {when(p.manifest.exported_at)}</p>
        <table>
          <thead><tr><th scope="col"></th><th scope="col">Contents</th></tr></thead>
          <tbody>
            <tr><th scope="row">In the file</th><td>{counts(p.manifest.counts)}</td></tr>
            {#if p.local.exists}<tr><th scope="row">On this computer</th><td>{counts(p.local)}</td></tr>{/if}
          </tbody>
        </table>

        {#if p.state === 'new_here'}
          <p>This will add {label(p)}.</p>
        {:else if p.state === 'identical'}
          <p>This file matches your copy. Nothing to import.</p>
        {:else if p.state === 'in_sync'}
          <p>Your copy hasn't changed since you last moved it. Importing replaces it with this file.</p>
        {:else if p.state === 'local_changed'}
          <p class="warn" role="alert">You have changed this on this computer since you last moved it (latest change {when(p.local.last_change)}). Replacing it will discard those changes.</p>
        {:else if p.state === 'diverged'}
          <p class="warn" role="alert">This file was made from a different version than the one on this computer, so it may not include work you have here. Replacing it will discard that work.</p>
        {:else}
          <p class="warn" role="alert">This computer has its own copy of this world that was never exported or imported here. It may contain work that is not in this file.</p>
        {/if}
        {#if p.file_older}<p>This file is older than your last transfer of this world.</p>{/if}
        {#if p.id_conflict}<p>Some of this file's items already live in a different world here, so it can only be imported as a separate copy.</p>{/if}

        <div class="row">
          {#if p.state === 'new_here' && p.id_conflict}
            <button type="button" class="primary" disabled={busy} onclick={() => run('copy')}>Import as a separate copy</button>
          {:else if p.state === 'new_here'}
            <button type="button" class="primary" disabled={busy} onclick={() => run('replace')}>Import</button>
          {:else if p.state === 'identical'}
            <button type="button" disabled={busy} onclick={() => run('copy')}>Import as a separate copy</button>
          {:else}
            {#if p.can_replace}
              <button type="button" class={risky(p.state) ? 'danger' : 'primary'} disabled={busy} onclick={() => run('replace')}>
                {risky(p.state) ? 'Replace my copy (discard my changes)' : 'Replace my copy'}
              </button>
            {/if}
            <button type="button" disabled={busy} onclick={() => run('copy')}>Import as a separate copy</button>
            {#if web.active && p.local.exists}
              <button type="button" disabled={busy} onclick={saveCurrent}>Save a copy of your current version first</button>
            {/if}
          {/if}
          <button type="button" bind:this={cancelButton} disabled={busy} onclick={() => (pending = null)}>Cancel</button>
        </div>
      </div>
    {/if}
  </section>
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem 3rem; max-width: 52rem; }
  h1 { margin: 0 0 0.5rem; font-size: 1.4rem; }
  h2 { margin: 1.5rem 0 0.4rem; font-size: 1rem; }
  h3 { margin: 0 0 0.2rem; font-size: 1rem; }
  p { margin: 0.3rem 0; }
  .muted { color: var(--muted); font-size: 0.85rem; }
  .world { display: flex; flex-wrap: wrap; gap: 0.5rem; margin: 0.4rem 0; align-items: center; }
  .row { display: flex; gap: 0.6rem; flex-wrap: wrap; margin-top: 0.8rem; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.7rem; cursor: pointer; font: inherit; }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
  button.primary { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  button.danger { background: #b3261e; color: #fff; border-color: #b3261e; }
  button.book { font-size: 0.9rem; }
  .panel { margin: 1rem 0; padding: 0.7rem 1rem 1rem; border: 1px solid var(--border); border-radius: calc(var(--radius) * 1.5); background: var(--surface); }
  table { border-collapse: collapse; width: 100%; font-size: 0.9rem; margin: 0.5rem 0; }
  th, td { text-align: left; padding: 0.3rem 0.5rem; border-bottom: 1px solid var(--divider); font-weight: normal; }
  thead th { font-weight: 600; }
  .warn { border: 2px solid #b3261e; border-radius: var(--radius); padding: 0.5rem 0.8rem; font-weight: 600; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); }
  .ok { border-left: 3px solid var(--accent); background: var(--accent-soft); padding: 0.5rem 0.9rem; margin: 0.6rem 0; }
</style>
