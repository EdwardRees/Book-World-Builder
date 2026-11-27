<script lang="ts">
  /** Export a theme: read-only JSON to copy, or save to a .json file. Pure. */
  import { onMount } from 'svelte';
  let { json, name, unsavedNote = false, status = null, error = null, onsavefile, oncopy, onclose }: {
    json: string; name: string; unsavedNote?: boolean; status?: string | null; error?: string | null;
    onsavefile: () => void; oncopy: () => void; onclose: () => void;
  } = $props();
  let area: HTMLTextAreaElement | undefined = $state();
  let box: HTMLDivElement | undefined = $state();
  let opener: Element | null = null;
  onMount(() => {
    opener = document.activeElement;
    area?.focus();
    return () => { if (opener instanceof HTMLElement && opener.isConnected) opener.focus(); };
  });
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); onclose(); return; }
    if (e.key !== 'Tab' || !box) return;
    const f = [...box.querySelectorAll<HTMLElement>('button:not([disabled]), textarea')];
    const first = f[0], last = f[f.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  }
</script>

<div class="scrim">
  <div class="dlg" role="dialog" aria-modal="true" aria-labelledby="te-t" bind:this={box} {onkeydown} tabindex="-1">
    <h3 id="te-t">Export “{name}”</h3>
    <label for="te-text">Theme JSON (select and copy, or use the buttons)</label>
    <textarea id="te-text" bind:this={area} readonly rows="12" spellcheck="false" value={json}></textarea>
    {#if unsavedNote}<p class="hint">This is the last saved version; unsaved edits are not included.</p>{/if}
    <p class="msg" role="status">{status ?? ''}</p>
    <p class="err" role="alert">{error ?? ''}</p>
    <div class="btns">
      <button type="button" class="btn" onclick={oncopy}>Copy to clipboard</button>
      <button type="button" class="btn" onclick={onsavefile}>Save as .json file…</button>
      <span class="grow"></span>
      <button type="button" class="btn pri" onclick={onclose}>Close</button>
    </div>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 50; background: rgb(0 0 0 / 40%); display: grid; place-items: center; padding: 1rem; }
  .dlg { background: var(--surface); color: var(--fg); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 2); padding: 1rem; max-width: 36rem; width: 100%; box-shadow: 0 8px 32px rgb(0 0 0 / 35%); display: grid; gap: 0.4rem; }
  h3 { margin: 0; font-size: 1rem; }
  label { font-size: 0.8rem; }
  textarea { font-family: ui-monospace, Menlo, monospace; font-size: 0.78rem; background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.4rem; resize: vertical; }
  .hint { margin: 0; color: var(--muted); font-size: 0.75rem; }
  .msg, .err { margin: 0; font-size: 0.8rem; }
  .err { color: var(--spell); }
  .btns { display: flex; gap: 0.5rem; align-items: center; flex-wrap: wrap; }
  .grow { flex: 1; }
  .btn { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.8rem; cursor: pointer; }
  .pri { background: var(--accent); color: var(--bg); border-color: var(--accent); }
</style>
