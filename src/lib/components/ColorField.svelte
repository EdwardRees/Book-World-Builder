<script lang="ts">
  /**
   * A colour variable: swatch picker, hex text field, inline error and its contrast badges.
   * The text field is the primary control (works without a pointer); the swatch is a convenience. Pure.
   */
  import { parseColor, toHex, type PairResult } from '$lib/themes/contrast';
  import ContrastBadge from './ContrastBadge.svelte';

  let { id, label, value, error = null, checks = [], hint = '', onchange }: {
    id: string; label: string; value: string; error?: string | null; checks?: PairResult[]; hint?: string; onchange: (v: string) => void;
  } = $props();
  const swatch = $derived(toHex(parseColor(value) ?? { r: 0, g: 0, b: 0, a: 1 }));
</script>

<div class="f" data-var={id}>
  <label for={`${id}-hex`}>{label} <code>{id}</code></label>
  <div class="row">
    <input type="color" class="sw" value={swatch} aria-label={`${label} swatch picker`} onchange={(e) => onchange(e.currentTarget.value)} />
    <input id={`${id}-hex`} class="hex" type="text" {value} spellcheck="false" autocomplete="off" maxlength="200"
           aria-invalid={error ? 'true' : undefined} aria-describedby={error ? `${id}-err` : undefined}
           oninput={(e) => onchange(e.currentTarget.value)} />
  </div>
  {#if hint}<p class="hint">{hint}</p>{/if}
  {#if error}<p class="err" id={`${id}-err`} role="alert">{label} {error}</p>{/if}
  {#if checks.length}<div class="checks">{#each checks as c (c.fg + c.bg)}<ContrastBadge result={c} />{/each}</div>{/if}
</div>

<style>
  .f { display: grid; gap: 0.25rem; padding: 0.4rem 0; }
  label { font-size: 0.8rem; }
  code { color: var(--muted); font-size: 0.72rem; }
  .row { display: flex; gap: 0.4rem; align-items: center; }
  .sw { width: 2.2rem; height: 1.8rem; padding: 0; border: 1px solid var(--border); border-radius: var(--radius); background: none; cursor: pointer; }
  .hex { flex: 1; min-width: 0; font-family: ui-monospace, Menlo, monospace; background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.25rem 0.4rem; }
  .hex[aria-invalid='true'] { border-color: var(--spell); }
  .hint { margin: 0; color: var(--muted); font-size: 0.72rem; }
  .err { margin: 0; color: var(--spell); font-size: 0.75rem; }
  .checks { display: flex; flex-wrap: wrap; gap: 0.25rem; }
</style>
