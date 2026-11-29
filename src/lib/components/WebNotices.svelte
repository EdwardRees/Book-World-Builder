<script lang="ts">
  /** Browser-only notices under the header: unsaved-data warning, first-run explanation, backup reminder, install. */
  import { web } from '$lib/stores/web.svelte';
  import { manuscript } from '$lib/stores/manuscript.svelte';

  let showIos = $state(false);

  async function reload() {
    await manuscript.flush();
    web.applyUpdate();
  }

  async function backUp() {
    await manuscript.flush();
    await web.downloadBackup();
  }
</script>

{#if web.active}
  <div class="notices">
    {#if !web.persistent}
      <div class="bar warn" role="alert" data-testid="fallback-banner">
        <p><strong>Your work is not being saved.</strong> {web.reason ?? 'This browser window cannot store WorldForge data.'}
          Everything you write here will be lost when you close this tab. Download a backup before you leave.</p>
        <button type="button" class="primary" onclick={backUp} disabled={web.busy}>Download backup</button>
      </div>
    {:else if !web.firstRunSeen}
      <div class="bar info" role="region" aria-label="About your data" data-testid="first-run">
        <p><strong>Your book is stored in this browser, on this device.</strong> It is not uploaded anywhere. If you
          clear your browser data, or use a different browser or computer, it will not be there, so download a backup
          now and then to keep it safe.</p>
        <span class="acts">
          <button type="button" class="primary" onclick={backUp} disabled={web.busy}>Download backup</button>
          <button type="button" onclick={() => web.dismissFirstRun()}>Got it</button>
        </span>
      </div>
    {:else if web.due && !web.reminderDismissed}
      <div class="bar info" role="status" data-testid="backup-reminder">
        <p>It has been a while since your last backup ({web.lastBackupText.toLowerCase()}). A quick download keeps your book safe.</p>
        <span class="acts">
          <button type="button" class="primary" onclick={backUp} disabled={web.busy}>Download backup</button>
          <button type="button" onclick={() => (web.reminderDismissed = true)}>Later</button>
        </span>
      </div>
    {/if}
    {#if web.updateReady}
      <div class="bar info" role="status" data-testid="update-ready">
        <p><strong>A new version of WorldForge is ready.</strong> Reload to use it. Your work is saved first and nothing is lost.</p>
        <span class="acts">
          <button type="button" class="primary" onclick={reload}>Reload now</button>
          <button type="button" onclick={() => (web.updateReady = false)}>Later</button>
        </span>
      </div>
    {/if}
    {#if web.error}<div class="bar warn" role="alert"><p>{web.error}</p></div>{/if}
    {#if web.persistent && web.firstRunSeen && !web.installed && (web.installEvent || web.ios)}
      <div class="bar slim" data-testid="install">
        {#if web.installEvent}
          <p>Install WorldForge as an app on this device.</p>
          <button type="button" onclick={() => void web.install()}>Install app</button>
        {:else if showIos}
          <p>In Safari, tap the Share button, then choose <strong>Add to Home Screen</strong>.</p>
          <button type="button" onclick={() => (showIos = false)}>Close</button>
        {:else}
          <p>Want WorldForge on your home screen?</p>
          <button type="button" onclick={() => (showIos = true)}>How to install</button>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem 1rem; padding: 0.5rem 1rem; border-bottom: 1px solid var(--divider); background: var(--surface); }
  .bar p { margin: 0; flex: 1 1 24rem; font-size: 0.9rem; }
  .warn { background: #fdecea; color: #5f1410; border-bottom-color: #b3261e; }
  .info { background: var(--accent-soft); }
  .slim p { font-size: 0.8rem; color: var(--muted); }
  .acts { display: flex; gap: 0.5rem; flex-wrap: wrap; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; font: inherit; }
  .warn button { color: #5f1410; }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
  button.primary { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  .warn button.primary { background: #b3261e; color: #fff; border-color: #b3261e; }
</style>
