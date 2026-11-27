<script lang="ts">
  /** Import a theme from pasted JSON or a chosen .json file. Errors come from the validator and show inline. Pure. */
  import { onMount } from 'svelte';
  let { error = null, busy = false, onimport, onpickfile, oncancel }: {
    error?: string | null; busy?: boolean; onimport: (text: string) => void; onpickfile: () => void; oncancel: () => void;
  } = $props();
  let text = $state('');
  let area: HTMLTextAreaElement | undefined = $state();
  let box: HTMLDivElement | undefined = $state();
  let opener: Element | null = null;
  onMount(() => {
    opener = document.activeElement;
    area?.focus();
    return () => { if (opener instanceof HTMLElement && opener.isConnected) opener.focus(); };
  });
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); oncancel(); return; }
    if (e.key !== 'Tab' || !box) return;
    const f = [...box.querySelectorAll<HTMLElement>('button:not([disabled]), textarea')];
    const first = f[0], last = f[f.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  }
</script>

<div class="scrim">
  <div class="dlg" role="dialog" aria-modal="true" aria-labelledby="ti-t" bind:this={box} {onkeydown} tabindex="-1">
    <h3 id="ti-t">Import a theme</h3>
    <label for="ti-text">Paste theme JSON</label>
    <textarea id="ti-text" bind:this={area} bind:value={text} rows="10" spellcheck="false"
              aria-invalid={error ? 'true' : undefined} aria-describedby="ti-err"
              placeholder={'{ "id": "sepia", "name": "Sepia", "variables": { "--bg": "#f4ecd8" } }'}></textarea>
    <p class="err" id="ti-err" role="alert">{error ?? ''}</p>
    <p class="hint">Variables you leave out use the Light theme. A theme never replaces an existing one; it gets its own id.</p>
    <div class="btns">
      <button type="button" class="btn" disabled={busy} onclick={onpickfile}>Choose a .json file…</button>
      <span class="grow"></span>
      <button type="button" class="btn" onclick={oncancel}>Cancel</button>
      <button type="button" class="btn pri" disabled={busy || !text.trim()} onclick={() => onimport(text)}>Import</button>
    </div>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 50; background: rgb(0 0 0 / 40%); display: grid; place-items: center; padding: 1rem; }
  .dlg { background: var(--surface); color: var(--fg); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 2); padding: 1rem; max-width: 36rem; width: 100%; box-shadow: 0 8px 32px rgb(0 0 0 / 35%); display: grid; gap: 0.4rem; }
  h3 { margin: 0; font-size: 1rem; }
  label { font-size: 0.8rem; }
  textarea { font-family: ui-monospace, Menlo, monospace; font-size: 0.78rem; background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.4rem; resize: vertical; }
  textarea[aria-invalid='true'] { border-color: var(--spell); }
  .err { margin: 0; color: var(--spell); font-size: 0.8rem; min-height: 0; }
  .hint { margin: 0; color: var(--muted); font-size: 0.75rem; }
  .btns { display: flex; gap: 0.5rem; align-items: center; }
  .grow { flex: 1; }
  .btn { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.8rem; cursor: pointer; }
  .btn:disabled { opacity: 0.5; cursor: not-allowed; }
  .pri { background: var(--accent); color: var(--bg); border-color: var(--accent); }
</style>
