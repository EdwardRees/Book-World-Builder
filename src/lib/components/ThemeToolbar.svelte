<script lang="ts">
  /** The theme actions as one button row. Built-ins cannot be renamed or deleted; Save on one saves a copy. Pure. */
  let { builtin, dirty, canSave, canReset, active, busy = false, onsave, onrevert, onreset, onduplicate, onrename, ondelete, onimport, onexport, onapply }: {
    builtin: boolean; dirty: boolean; canSave: boolean; canReset: boolean; active: boolean; busy?: boolean;
    onsave: () => void; onrevert: () => void; onreset: () => void; onduplicate: () => void; onrename: () => void;
    ondelete: () => void; onimport: () => void; onexport: () => void; onapply: () => void;
  } = $props();
</script>

<div class="tb" role="group" aria-label="Theme actions">
  <button type="button" class="btn pri" disabled={!canSave || busy || (!dirty && !builtin)} onclick={onsave}
          title={builtin ? 'Built-in themes cannot be changed; this saves your edits as a new theme' : ''}>{builtin ? 'Save as copy' : 'Save'}</button>
  <button type="button" class="btn" disabled={!dirty || busy} onclick={onrevert} title="Discard unsaved edits (back to the last saved version)">Revert</button>
  <button type="button" class="btn" disabled={!canReset || busy} onclick={onreset} title="Back to the values this theme had when you opened this page">Reset</button>
  <button type="button" class="btn" disabled={busy} onclick={onduplicate}>Duplicate</button>
  <button type="button" class="btn" disabled={builtin || busy} onclick={onrename} title={builtin ? 'Built-in themes cannot be renamed; duplicate it first' : ''}>Rename</button>
  <button type="button" class="btn dng" disabled={builtin || busy} onclick={ondelete} title={builtin ? 'Built-in themes cannot be deleted' : ''}>Delete</button>
  <button type="button" class="btn" disabled={busy} onclick={onimport}>Import…</button>
  <button type="button" class="btn" disabled={busy} onclick={onexport}>Export…</button>
  <button type="button" class="btn" disabled={dirty || active || busy} onclick={onapply}
          title={dirty ? 'Save your edits first' : active ? 'This theme is already in use' : 'Use this theme for the whole app'}>Apply to app</button>
</div>

<style>
  .tb { display: flex; flex-wrap: wrap; gap: 0.4rem; }
  .btn { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; font-size: 0.8rem; }
  .btn:hover:not(:disabled) { background: var(--hover); }
  .btn:disabled { opacity: 0.5; cursor: not-allowed; }
  .pri { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  .pri:hover:not(:disabled) { background: var(--accent); filter: brightness(1.1); }
  .dng { border-color: var(--spell); color: var(--spell); }
</style>
