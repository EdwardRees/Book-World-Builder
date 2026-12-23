<script lang="ts">
  import { settings } from '$lib/stores/settings.svelte';
  import { inTauri } from '$lib/env';

  let open = $state(false);
  let error = $state<string | null>(null);
  let root: HTMLDivElement;
  let button: HTMLButtonElement;

  async function toggle(fn: () => Promise<void>) {
    error = null;
    try { await fn(); } catch (e) { error = String(e); }
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && open) { open = false; button.focus(); e.stopPropagation(); }
  }
  function onfocusout(e: FocusEvent) {
    if (open && !root.contains(e.relatedTarget as Node | null)) open = false;
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="settings" bind:this={root} {onkeydown} onfocusout={onfocusout}>
  <button type="button" bind:this={button} aria-expanded={open} aria-controls="settings-panel" onclick={() => (open = !open)}>Settings</button>
  {#if open}
    <div id="settings-panel" class="panel" role="group" aria-label="Settings">
      <label class="row">
        <input type="checkbox" checked={settings.tabIndent} onchange={(e) => toggle(() => settings.setTabIndent(e.currentTarget.checked))} />
        <span>Tab indents text and nests list items
          <small>Off: Tab always moves focus. Press Esc then Tab to leave the editor either way.</small></span>
      </label>
      <label class="row">
        <input type="checkbox" checked={settings.spellcheck} onchange={(e) => toggle(() => settings.setSpellcheck(e.currentTarget.checked))} />
        <span>Check spelling while writing
          <small>Uses the built-in dictionary. Names, aliases and glossary terms are never flagged.</small></span>
      </label>
      {#if __WF_DESKTOP__ && inTauri}
        <label class="row">
          <input type="checkbox" checked={settings.extensions} onchange={(e) => toggle(() => settings.setExtensions(e.currentTarget.checked))} />
          <span>Extensions (advanced)
            <small>Add features made by other people. They run in a sealed box and can only do what you allow. Off: no extension runs and the Extensions page is hidden.</small></span>
        </label>
      {/if}
      {#if error}<div class="err" role="alert">{error}</div>{/if}
    </div>
  {/if}
</div>

<style>
  .settings { position: relative; }
  button { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.2rem 0.6rem; cursor: pointer; }
  button:hover { background: var(--hover); }
  .panel { position: absolute; right: 0; top: calc(100% + 6px); z-index: 40; width: 21rem; display: flex; flex-direction: column; gap: 0.7rem; padding: 0.8rem; background: var(--surface); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); box-shadow: 0 6px 20px rgb(0 0 0 / 0.25); }
  .row { display: flex; gap: 0.6rem; align-items: flex-start; font-size: 0.9rem; }
  .row input { margin-top: 0.2rem; }
  small { display: block; color: var(--muted); font-size: 0.75rem; margin-top: 0.15rem; }
  .err { color: #b3261e; font-size: 0.8rem; }
</style>
