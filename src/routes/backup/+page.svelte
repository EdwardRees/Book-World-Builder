<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { beforeNavigate } from '$app/navigation';
  import { open, save } from '$lib/dialogs';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { web } from '$lib/stores/web.svelte';
  import WebBackup from '$lib/components/WebBackup.svelte';
  import LegacyMigration from '$lib/components/LegacyMigration.svelte';
  import type { BackupFile, BackupInfo, BackupPreview, BackupRef, BackupStatus, RestoreReport } from '$lib/types';

  let status = $state<BackupStatus | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let made = $state<BackupInfo | null>(null);
  /** The validated backup waiting for the author's confirmation. */
  let pending = $state<{ ref: BackupRef; preview: BackupPreview } | null>(null);
  let restored = $state<RestoreReport | null>(null);
  let confirmHeading = $state<HTMLElement | null>(null);
  let reloadButton = $state<HTMLButtonElement | null>(null);

  async function refresh() {
    try {
      status = await data.backupStatus();
    } catch (e) {
      error = String(e);
    }
  }
  // The browser build shows WebBackup instead (one database file), which needs no folder status.
  onMount(() => { if (!web.active) void refresh(); });

  // After a restore every store is stale; any navigation becomes a full reload.
  beforeNavigate(({ cancel, to }) => {
    if (!restored) return;
    cancel();
    window.location.assign(to?.url.pathname ?? '/write');
  });

  const fmt = (iso: string | null | undefined) => (iso ? new Date(iso).toLocaleString() : 'never');
  const size = (n: number) => (n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);
  const n = (x: number) => x.toLocaleString();
  const KIND_LABELS: Record<string, string> = { 'pre-restore': 'Before a restore', auto: 'Automatic', safety: 'Safety' };
  const kindLabel = (k: string) => KIND_LABELS[k] ?? 'Manual';

  function stamp() {
    const d = new Date();
    const p = (x: number) => String(x).padStart(2, '0');
    return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
  }

  async function backUp() {
    error = null;
    made = null;
    busy = true;
    try {
      await manuscript.flush(); // the backup must include what is on screen
      const base = (manuscript.book?.title ?? 'InkAlly').replace(/[\\/:*?"<>|\u0000-\u001f]/g, ' ').replace(/\s+/g, ' ').trim();
      let dest = await save({ defaultPath: `${base || 'InkAlly'} backup ${stamp()}.zip`, filters: [{ name: 'Backup', extensions: ['zip'] }] });
      if (typeof dest !== 'string') return; // this page is the desktop one; the browser shows WebBackup
      if (!dest.toLowerCase().endsWith('.zip')) dest += '.zip';
      made = await data.createBackup(dest);
      await refresh();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function review(ref: BackupRef) {
    error = null;
    made = null;
    busy = true;
    try {
      await manuscript.flush();
      const preview = await data.inspectBackup(ref); // validates everything before any confirmation is offered
      pending = { ref, preview };
      await tick();
      confirmHeading?.focus();
    } catch (e) {
      pending = null;
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function chooseFile() {
    error = null;
    try {
      const path = await open({ multiple: false, filters: [{ name: 'Backup', extensions: ['zip'] }] });
      if (typeof path !== 'string') return;
      await review({ kind: 'file', path });
    } catch (e) {
      error = String(e);
    }
  }

  const restoreNamed = (f: BackupFile) => review({ kind: 'named', name: f.name });

  async function confirmRestore() {
    if (!pending) return;
    busy = true;
    error = null;
    try {
      await manuscript.flush();
      restored = await data.restoreBackup(pending.ref);
      pending = null;
      await tick();
      reloadButton?.focus();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function cancelRestore() {
    pending = null;
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && pending && !busy) cancelRestore();
  }
</script>

<svelte:window onkeydown={onKey} />

{#if web.active}
  <WebBackup />
{:else}
<main>
  <h1>Backup and restore</h1>
  <p class="lead">A backup is one .zip file holding your whole book: chapters, characters and everything else in the
    database, plus your images and custom themes. Keep copies somewhere safe (another drive, a cloud folder).</p>

  <div aria-live="polite">
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    {#if made}
      <div class="ok" role="status">
        <p><strong>Backup saved</strong> ({size(made.size)}) to <code>{made.path}</code></p>
        <p class="muted">{made.manifest.counts.chapters} chapters, {n(made.manifest.counts.words)} words,
          {made.manifest.counts.entries} entries, {made.manifest.counts.asset_files} images.</p>
      </div>
    {/if}
  </div>

  {#if restored}
    <section class="ok" role="alert" aria-labelledby="done-h">
      <h2 id="done-h">Restore complete</h2>
      <p>Your book now matches the backup from {fmt(restored.restored.created_at)}
        ({restored.restored.counts.chapters} chapters, {n(restored.restored.counts.words)} words).</p>
      <p>What you had before was saved first, in case you want it back:<br /><code>{restored.pre_restore.path}</code></p>
      <p>InkAlly must reload to show the restored book.</p>
      <button class="primary" type="button" bind:this={reloadButton} onclick={() => window.location.assign('/write')}>Reload InkAlly</button>
    </section>
  {:else}
    <section aria-labelledby="now-h">
      <h2 id="now-h">Back up now</h2>
      <p class="muted">Last manual backup: {fmt(status?.last_manual_at)}. Last automatic backup: {fmt(status?.last_auto_at)}.</p>
      <button class="primary" type="button" onclick={backUp} disabled={busy}>Back up now…</button>
    </section>

    {#if pending}
      <section class="confirm" aria-labelledby="confirm-h">
        <h2 id="confirm-h" tabindex="-1" bind:this={confirmHeading}>Replace your book with this backup?</h2>
        <p><strong>{pending.preview.file_name}</strong> ({size(pending.preview.size)}), made {fmt(pending.preview.manifest.created_at)}
          by InkAlly {pending.preview.manifest.app_version}. The file passed all checks.</p>
        <table>
          <caption class="sr">What will be replaced</caption>
          <thead><tr><th scope="col"></th><th scope="col" class="num">Chapters</th><th scope="col" class="num">Words</th><th scope="col" class="num">Entries</th><th scope="col" class="num">Images</th></tr></thead>
          <tbody>
            <tr><th scope="row">Your book now (will be replaced)</th><td class="num">{n(pending.preview.current.chapters)}</td><td class="num">{n(pending.preview.current.words)}</td><td class="num">{n(pending.preview.current.entries)}</td><td class="num">{n(pending.preview.current.asset_files)}</td></tr>
            <tr><th scope="row">The backup (will be restored)</th><td class="num">{n(pending.preview.manifest.counts.chapters)}</td><td class="num">{n(pending.preview.manifest.counts.words)}</td><td class="num">{n(pending.preview.manifest.counts.entries)}</td><td class="num">{n(pending.preview.manifest.counts.asset_files)}</td></tr>
          </tbody>
        </table>
        <p>Everything in your current book, including chapters, characters, images and settings stored with them, is
          replaced by the backup. Before anything changes, InkAlly saves a backup of your current book in
          <code>{status?.dir ?? 'the backups folder'}</code> so you can undo this.</p>
        <div class="row">
          <button type="button" class="danger" onclick={confirmRestore} disabled={busy}>{busy ? 'Restoring…' : 'Replace my book with this backup'}</button>
          <button type="button" onclick={cancelRestore} disabled={busy}>Cancel</button>
        </div>
      </section>
    {/if}

    <section aria-labelledby="restore-h">
      <h2 id="restore-h">Restore from a file</h2>
      <p class="muted">Choose a backup .zip. It is checked completely first; nothing changes until you confirm.</p>
      <button type="button" onclick={chooseFile} disabled={busy}>Restore from file…</button>
    </section>

    <section aria-labelledby="auto-h">
      <h2 id="auto-h">Automatic backups</h2>
      <p class="muted">InkAlly keeps the {status?.keep_auto ?? 5} most recent automatic backups (at most one a day, made
        when you open the app after the book has changed) in <code>{status?.dir ?? ''}</code>. Backups made just before a
        restore are listed too and are kept separately, as are safety backups (made just before a book is deleted), which
        are never removed automatically.</p>
      {#if status && status.backups.length === 0}
        <p>No automatic backups yet.</p>
      {:else if status}
        <table>
          <caption class="sr">Automatic, pre-restore and safety backups, newest first</caption>
          <thead><tr><th scope="col">Made</th><th scope="col">Type</th><th scope="col" class="num">Size</th><th scope="col"><span class="sr">Action</span></th></tr></thead>
          <tbody>
            {#each status.backups as f (f.name)}
              <tr>
                <th scope="row">{fmt(f.created_at)}</th>
                <td>{kindLabel(f.kind)}</td>
                <td class="num">{size(f.size)}</td>
                <td><button type="button" onclick={() => restoreNamed(f)} disabled={busy} aria-label={`Restore this backup from ${fmt(f.created_at)}`}>Restore this</button></td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </section>

    <LegacyMigration />
  {/if}
</main>
{/if}

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem 3rem; max-width: 52rem; }
  h1 { margin: 0 0 0.5rem; font-size: 1.4rem; }
  h2 { margin: 1.5rem 0 0.4rem; font-size: 1rem; }
  p { margin: 0.3rem 0; }
  .muted { color: var(--muted); font-size: 0.85rem; }
  .row { display: flex; gap: 0.6rem; flex-wrap: wrap; margin-top: 0.6rem; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.7rem; cursor: pointer; font: inherit; }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
  button.primary { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  button.danger { background: #b3261e; color: #fff; border-color: #b3261e; }
  table { border-collapse: collapse; width: 100%; font-size: 0.9rem; margin: 0.5rem 0; }
  th, td { text-align: left; padding: 0.3rem 0.5rem; border-bottom: 1px solid var(--divider); font-weight: normal; }
  thead th { font-weight: 600; }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .confirm { margin: 1rem 0; padding: 0.6rem 1rem 1rem; border: 2px solid #b3261e; border-radius: calc(var(--radius) * 1.5); background: var(--surface); }
  .confirm h2 { margin-top: 0.2rem; }
  .confirm h2:focus { outline: 2px solid var(--accent); }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); }
  .ok { border-left: 3px solid var(--accent); background: var(--accent-soft); padding: 0.5rem 0.9rem; margin: 0.6rem 0; }
  code { word-break: break-all; }
</style>
