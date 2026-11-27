<script lang="ts">
  /** Inline rename form: only the display name changes (the id and file name stay). Pure. */
  import { onMount } from 'svelte';
  import { validateName } from '$lib/themes/validate';
  let { name, onsubmit, oncancel }: { name: string; onsubmit: (name: string) => void; oncancel: () => void } = $props();
  let value = $state('');
  let input: HTMLInputElement | undefined = $state();
  let touched = $state(false);
  const error = $derived(touched ? validateName(value) : null);
  onMount(() => { value = name; input?.focus(); input?.select(); });
  function submit(e: Event) {
    e.preventDefault();
    touched = true;
    if (validateName(value) === null) onsubmit(value.trim());
  }
</script>

<form onsubmit={submit} novalidate>
  <label for="theme-name">Theme name</label>
  <input id="theme-name" bind:this={input} bind:value maxlength="80" onkeydown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); oncancel(); } }} aria-invalid={error ? 'true' : undefined} aria-describedby="theme-name-err" />
  <button type="submit" class="btn pri">Rename</button>
  <button type="button" class="btn" onclick={oncancel}>Cancel</button>
  <small>Only the display name changes; the file stays the same.</small>
  <p class="err" id="theme-name-err" role="alert">{error ?? ''}</p>
</form>

<style>
  form { display: flex; flex-wrap: wrap; gap: 0.4rem; align-items: center; padding: 0.5rem 0; }
  label { font-size: 0.8rem; }
  input { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.25rem 0.4rem; min-width: 10rem; }
  input[aria-invalid='true'] { border-color: var(--spell); }
  .btn { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; font-size: 0.8rem; }
  .pri { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  small { flex-basis: 100%; color: var(--muted); }
  .err { flex-basis: 100%; margin: 0; color: var(--spell); font-size: 0.75rem; min-height: 0; }
</style>
