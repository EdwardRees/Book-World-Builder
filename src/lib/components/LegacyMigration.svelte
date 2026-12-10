<script lang="ts">
  /**
   * TEMPORARY: brings over a book kept under the app's old name, WorldForge. One button looks for it; if it is there,
   * the author sees what it holds and confirms. Remove this file (and its two uses) when nobody needs it any more.
   * Desktop: src-tauri/src/legacy.rs reads the old app folder. Browser: the old database file in this site's storage.
   */
  import { tick } from 'svelte';
  import { data } from '$lib/data';
  import { webCore } from '$lib/data/wasm';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { web } from '$lib/stores/web.svelte';
  import type { BackupCounts, LegacyFound } from '$lib/types';

  type Found = { dir?: string; old?: BackupCounts; current?: BackupCounts; bytes?: Uint8Array };

  let busy = $state(false);
  let error = $state<string | null>(null);
  let none = $state(false);
  let found = $state<Found | null>(null);
  let done = $state(false);
  let heading = $state<HTMLElement | null>(null);

  const n = (x: number) => x.toLocaleString();
  const size = (b: number) => (b >= 1048576 ? `${(b / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(b / 1024))} KB`);
  const text = (e: unknown) => (typeof e === 'string' ? e : e instanceof Error ? e.message : String(e));
  /** Does the current book hold anything an import would replace? */
  const currentHasData = (c?: BackupCounts) => !c || c.chapters > 0 || c.entries > 0 || c.asset_files > 0;

  async function look() {
    error = null;
    none = false;
    found = null;
    busy = true;
    try {
      if (web.active) {
        const bytes = await webCore.legacyDb();
        if (bytes.length === 0) none = true;
        else found = { bytes };
      } else {
        const f: LegacyFound | null = await data.legacyFind();
        if (!f) none = true;
        else found = f;
      }
      if (found) {
        await tick();
        heading?.focus();
      }
    } catch (e) {
      error = text(e);
    } finally {
      busy = false;
    }
  }

  async function doImport() {
    if (!found) return;
    error = null;
    busy = true;
    try {
      await manuscript.flush(); // what is on screen goes in first, and nothing may write after the import
      if (web.active && found.bytes) {
        await web.restoreBytes(found.bytes, async () => {}); // reloads the page itself
        return;
      }
      await data.legacyImport();
      done = true;
    } catch (e) {
      error = text(e);
      web.restoring = false;
    } finally {
      busy = false;
    }
  }
</script>

<section aria-labelledby="legacy-h" class="legacy">
  <h2 id="legacy-h">Bring over your WorldForge book</h2>
  <p class="muted">InkAlly used to be called WorldForge. If you wrote in WorldForge on this {web.active ? 'browser' : 'computer'}, this finds that book and brings it here. Your WorldForge data is only read, never changed or deleted.</p>

  <div aria-live="polite">
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    {#if none}<p class="note" role="status">No WorldForge data was found{web.active ? ' in this browser. If you used WorldForge on another device or at another web address, open InkAlly there instead.' : ' on this computer.'}</p>{/if}
  </div>

  {#if done}
    <div class="ok" role="alert">
      <p><strong>Your WorldForge book is now in InkAlly.</strong> What you had here before was saved as a backup first (see the list of automatic backups below).</p>
      <button class="primary" type="button" onclick={() => window.location.assign('/write')}>Reload InkAlly</button>
    </div>
  {:else if found}
    <div class="confirm">
      <h3 tabindex="-1" bind:this={heading}>WorldForge data found</h3>
      {#if found.old && found.current}
        <table>
          <caption class="sr">What was found and what is here now</caption>
          <thead><tr><th scope="col"></th><th scope="col" class="num">Chapters</th><th scope="col" class="num">Words</th><th scope="col" class="num">Entries</th><th scope="col" class="num">Images</th></tr></thead>
          <tbody>
            <tr><th scope="row">WorldForge book (will be brought over)</th><td class="num">{n(found.old.chapters)}</td><td class="num">{n(found.old.words)}</td><td class="num">{n(found.old.entries)}</td><td class="num">{n(found.old.asset_files)}</td></tr>
            <tr><th scope="row">InkAlly book now (will be replaced)</th><td class="num">{n(found.current.chapters)}</td><td class="num">{n(found.current.words)}</td><td class="num">{n(found.current.entries)}</td><td class="num">{n(found.current.asset_files)}</td></tr>
          </tbody>
        </table>
        <p class="muted">Found in <code>{found.dir}</code>.</p>
      {:else if found.bytes}
        <p>A WorldForge book ({size(found.bytes.length)}) was found in this browser.</p>
      {/if}
      {#if web.active || currentHasData(found.current)}
        <p>Bringing it over <strong>replaces</strong> what is in InkAlly now.
          {#if web.active}Download a backup first if you want to keep it.{:else}A backup of the current book is saved first, so you can undo this.{/if}</p>
      {/if}
      <div class="row">
        <button type="button" class="primary" onclick={doImport} disabled={busy}>{busy ? 'Bringing it over…' : 'Bring my WorldForge book over'}</button>
        <button type="button" onclick={() => (found = null)} disabled={busy}>Cancel</button>
      </div>
    </div>
  {:else}
    <button type="button" onclick={look} disabled={busy || (web.active && !web.persistent)}>{busy ? 'Looking…' : 'Look for WorldForge data'}</button>
    {#if web.active && !web.persistent}<p class="muted">Not available here: this browser is not letting InkAlly save, so there is nowhere to bring it to.</p>{/if}
  {/if}
</section>

<style>
  .legacy { margin-top: 2rem; padding-top: 0.5rem; border-top: 1px solid var(--divider); }
  h2 { margin: 1rem 0 0.4rem; font-size: 1rem; }
  h3 { margin: 0.2rem 0; font-size: 0.95rem; }
  h3:focus { outline: 2px solid var(--accent); }
  p { margin: 0.3rem 0; }
  .muted { color: var(--muted); font-size: 0.85rem; }
  .row { display: flex; gap: 0.6rem; flex-wrap: wrap; margin-top: 0.6rem; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.7rem; cursor: pointer; font: inherit; margin-top: 0.4rem; }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
  button.primary { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  table { border-collapse: collapse; width: 100%; font-size: 0.9rem; margin: 0.5rem 0; }
  th, td { text-align: left; padding: 0.3rem 0.5rem; border-bottom: 1px solid var(--divider); font-weight: normal; }
  thead th { font-weight: 600; }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .confirm { margin: 0.6rem 0; padding: 0.5rem 1rem 1rem; border: 1px solid var(--border); border-radius: calc(var(--radius) * 1.5); background: var(--surface); }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); }
  .ok, .note { border-left: 3px solid var(--accent); background: var(--accent-soft); padding: 0.5rem 0.9rem; margin: 0.6rem 0; }
  code { word-break: break-all; }
</style>
