<script lang="ts">
  /**
   * "Leave series…": takes a book out of its series into a world of its own, with copies of what it uses; the series
   * keeps everything. One confirm step. An error from the backup or the leave shows here and the dialog stays open;
   * nothing changes. Focus moves to the summary on open (and to the dialog while busy or after an error), Tab stays
   * inside, Escape cancels. Props and callbacks only: the page takes the backup and leaves, then closes it.
   */
  import { onMount, tick } from 'svelte';
  import BackupNote from './BackupNote.svelte';

  let {
    bookTitle,
    seriesName,
    isWeb = false,
    onconfirm,
    oncancel
  }: {
    bookTitle: string;
    /** The series as the shelf shows it. */
    seriesName: string;
    /** The in-browser build: no safety backup is taken, so the note links to the Backup page instead. */
    isWeb?: boolean;
    /** Backs up and leaves; rejects (with a message to show) when anything refuses. */
    onconfirm: () => Promise<void>;
    oncancel: () => void;
  } = $props();

  let busy = $state(false);
  let error = $state<string | null>(null);
  let box: HTMLDivElement | undefined = $state();

  const focusables = () => (box ? [...box.querySelectorAll<HTMLElement>('button:not([disabled]), a[href]')] : []);
  onMount(async () => {
    await tick();
    box?.querySelector<HTMLElement>('[data-lead]')?.focus();
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (!busy) oncancel();
      return;
    }
    if (e.key !== 'Tab') return;
    const f = focusables();
    if (!f.length) return;
    const first = f[0], last = f[f.length - 1];
    // from the first control, or from the dialog or the summary (not in the list), Shift+Tab wraps
    if (e.shiftKey && f.indexOf(document.activeElement as HTMLElement) <= 0) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  }

  async function leave(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    error = null;
    busy = true;
    // the buttons are disabled meanwhile, so focus moves to the dialog rather than the page
    box?.focus();
    try {
      await onconfirm();
    } catch (err) {
      error = String(err);
      box?.focus();
    } finally {
      busy = false;
    }
  }
</script>

<div class="scrim">
  <div class="dlg" role="dialog" aria-modal="true" aria-labelledby="leave-t" bind:this={box} {onkeydown} tabindex="-1">
    <h3 id="leave-t">Take “{bookTitle}” out of its series</h3>
    <div role="alert">{#if error}<p class="err">{error}</p>{/if}</div>
    <form onsubmit={leave}>
      <p data-lead tabindex="-1">“{bookTitle}” leaves the series “{seriesName}” and becomes a standalone book with a world of its own.</p>
      <p>A copy of the characters this book uses goes with it. The series keeps its own.</p>
      <p>What goes with it, as copies:</p>
      <ul>
        <li>the characters, places and other entries it mentions or uses as a point of view or setting, with their aliases, tags and pictures;</li>
        <li>relationships, families and other links between them, when both ends go with it;</li>
        <li>timeline events and facts set in this book's chapters; other events and facts only when all the characters in them go with it;</li>
        <li>the maps, glossary terms and calendars it refers to.</li>
      </ul>
      <p>Everything else stays with the series, which keeps all of its entries, including the ones that were copied. Links in the book to entries that stay become plain text. Changes to the copies later do not change the series.</p>
      <p>In the series, anything that began, ended or was revealed in one of this book's chapters loses that chapter. A relationship that began in this book will start from the beginning, one that ended in it will have no end, and a fact or reveal set in it is no longer tied to a chapter. Nothing is deleted.</p>
      <BackupNote {isWeb} />
      <div class="btns">
        <button type="button" class="btn" disabled={busy} onclick={oncancel}>Cancel</button>
        <button type="submit" class="btn pri" disabled={busy}>Leave series</button>
      </div>
    </form>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 50; background: rgb(0 0 0 / 40%); display: grid; place-items: center; padding: 1rem; }
  .dlg { background: var(--surface); color: var(--fg); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 2); padding: 1rem; max-width: 30rem; width: 100%; max-height: 90vh; overflow: auto; box-shadow: 0 8px 32px rgb(0 0 0 / 35%); }
  h3 { margin: 0 0 0.5rem; font-size: 1rem; }
  .dlg :global(p) { margin: 0 0 0.75rem; }
  ul { margin: 0 0 0.75rem; padding-left: 1.25rem; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 0.75rem; border-radius: var(--radius); }
  .btns { display: flex; justify-content: flex-end; gap: 0.5rem; }
  .btn { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.8rem; cursor: pointer; }
  .pri { background: var(--accent); color: var(--bg); border-color: var(--accent); }
</style>
