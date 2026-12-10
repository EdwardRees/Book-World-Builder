<script lang="ts">
  /** The browser build's backup page: download one file, restore from one file. (The desktop page is file-path based.) */
  import { web } from '$lib/stores/web.svelte';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import ConfirmDialog from './ConfirmDialog.svelte';
  import LegacyMigration from './LegacyMigration.svelte';

  let picked = $state<File | null>(null);
  let input: HTMLInputElement | undefined = $state();
  let done = $state(false);

  async function backUp() {
    await manuscript.flush(); // the backup must include what is on screen
    done = await web.downloadBackup();
  }
  function choose() {
    web.error = null;
    input?.click();
  }
  function onpick(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    picked = el.files?.[0] ?? null;
    el.value = '';
  }
  async function confirmRestore() {
    const f = picked;
    picked = null;
    if (f) await web.restore(f, () => manuscript.flush());
  }
</script>

<main>
  <h1>Backup and restore</h1>
  <p class="lead">InkAlly keeps your book in this browser, on this device only. A backup is one file holding
    everything: chapters, characters, timeline and settings. Keep copies somewhere safe, such as a cloud folder or a USB drive.</p>

  <div aria-live="polite">
    {#if web.error}<p class="err" role="alert">{web.error}</p>{/if}
    {#if done && !web.error}<p class="ok" role="status">Backup downloaded. Look for it in your Downloads folder.</p>{/if}
  </div>

  {#if !web.persistent}
    <p class="warn" role="alert"><strong>Nothing is being saved in this window.</strong> {web.reason ?? ''} Download a backup before you close this tab.</p>
  {/if}

  <section aria-labelledby="now-h">
    <h2 id="now-h">Back up now</h2>
    <p class="muted">{web.lastBackupText}.</p>
    <button class="primary" type="button" onclick={backUp} disabled={web.busy}>Download backup</button>
  </section>

  <section aria-labelledby="restore-h">
    <h2 id="restore-h">Restore from a backup</h2>
    {#if web.persistent}
      <p class="muted">Choose a InkAlly backup file (.db). It is checked first; nothing changes until you confirm.</p>
      <button type="button" onclick={choose} disabled={web.busy}>Restore from backup…</button>
      <input type="file" accept=".db,.sqlite,.sqlite3,application/vnd.sqlite3,application/octet-stream" hidden bind:this={input} onchange={onpick} />
    {:else}
      <p class="muted">Restoring is only available when InkAlly can save in this browser, because the restored book would be lost when the tab closes.</p>
    {/if}
  </section>

  <LegacyMigration />
</main>

{#if picked}
  <ConfirmDialog danger title="Replace your book with this backup?"
    message={`Everything currently in InkAlly on this device will be replaced by "${picked.name}". This cannot be undone, so download a backup of your current book first if you might want it back.`}
    confirmLabel="Replace my book" oncancel={() => (picked = null)} onconfirm={confirmRestore} />
{/if}

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem 3rem; max-width: 52rem; }
  h1 { margin: 0 0 0.5rem; font-size: 1.4rem; }
  h2 { margin: 1.5rem 0 0.4rem; font-size: 1rem; }
  p { margin: 0.3rem 0; }
  .muted { color: var(--muted); font-size: 0.85rem; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.7rem; cursor: pointer; font: inherit; margin-top: 0.4rem; }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
  button.primary { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); }
  .ok { border-left: 3px solid var(--accent); background: var(--accent-soft); padding: 0.5rem 0.9rem; margin: 0.6rem 0; }
  .warn { border-left: 3px solid #b3261e; background: var(--surface); padding: 0.5rem 0.9rem; margin: 0.6rem 0; }
</style>
