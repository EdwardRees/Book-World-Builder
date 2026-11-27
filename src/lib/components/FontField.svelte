<script lang="ts">
  /** A font-stack variable: a preset list plus a validated custom stack. Pure. */
  import { FONT_PRESETS } from '$lib/themes/editor';

  let { id, label, value, error = null, onchange }: {
    id: string; label: string; value: string; error?: string | null; onchange: (v: string) => void;
  } = $props();
  let customMode = $state(false);
  const known = $derived(FONT_PRESETS.some((p) => p.value === value));
  const custom = $derived(customMode || !known);
</script>

<div class="f" data-var={id}>
  <label for={`${id}-sel`}>{label} <code>{id}</code></label>
  <select id={`${id}-sel`} value={custom ? '__custom' : value}
          onchange={(e) => {
            const v = e.currentTarget.value;
            if (v === '__custom') customMode = true;
            else { customMode = false; onchange(v); }
          }}>
    {#each FONT_PRESETS as p (p.value)}<option value={p.value}>{p.label}</option>{/each}
    <option value="__custom">Custom stack…</option>
  </select>
  {#if custom}
    <input id={`${id}-custom`} type="text" {value} spellcheck="false" autocomplete="off" maxlength="200"
           aria-label={`${label} custom stack`} placeholder="'Merriweather', Georgia, serif"
           aria-invalid={error ? 'true' : undefined} aria-describedby={error ? `${id}-err` : undefined}
           oninput={(e) => onchange(e.currentTarget.value)} />
  {/if}
  {#if error}<p class="err" id={`${id}-err`} role="alert">{label} {error}</p>{/if}
</div>

<style>
  .f { display: grid; gap: 0.25rem; padding: 0.4rem 0; }
  label { font-size: 0.8rem; }
  code { color: var(--muted); font-size: 0.72rem; }
  select, input { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.25rem 0.4rem; min-width: 0; }
  input { font-family: ui-monospace, Menlo, monospace; }
  input[aria-invalid='true'] { border-color: var(--spell); }
  .err { margin: 0; color: var(--spell); font-size: 0.75rem; }
</style>
