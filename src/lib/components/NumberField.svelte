<script lang="ts">
  /**
   * A scalar theme variable (corner radius, density, a text size, line height): a slider and a number field that
   * edit the same value. The number field is the primary control and works without a pointer; the slider is a
   * convenience. The stored text carries the unit (`4px`, `1.15`); anything that is not a number is passed on
   * as typed so the inline error can explain it. Pure: edits go out through `onchange`.
   */
  import { SCALARS, formatScalar, scalarNumber } from '$lib/themes/validate';

  let { id, label, value, error = null, hint = '', onchange }: {
    id: string; label: string; value: string; error?: string | null; hint?: string; onchange: (v: string) => void;
  } = $props();

  const spec = $derived(SCALARS[id]);
  const unit = $derived(spec.units[0]);
  const n = $derived(scalarNumber(id, value));
  /** Plain numbers show without their unit; a value in another unit (e.g. `0.5rem`) is shown as written. */
  const text = $derived(unit && value.trim().endsWith(unit) ? value.trim().slice(0, -unit.length) : value);
  const slider = $derived(Math.min(spec.max, Math.max(spec.min, n ?? spec.min)));

  function fromText(raw: string) {
    const t = raw.trim();
    onchange(t !== '' && Number.isFinite(Number(t)) ? t + unit : raw);
  }
</script>

<div class="f" data-var={id}>
  <label for={`${id}-num`}>{label} <code>{id}</code></label>
  <div class="row">
    <input type="range" class="rng" min={spec.min} max={spec.max} step={spec.step} value={slider}
           aria-label={`${label} slider`} oninput={(e) => onchange(formatScalar(id, Number(e.currentTarget.value)))} />
    <input id={`${id}-num`} class="num" type="text" inputmode="decimal" value={text} spellcheck="false" autocomplete="off" maxlength="12"
           aria-invalid={error ? 'true' : undefined} aria-describedby={error ? `${id}-err` : undefined}
           oninput={(e) => fromText(e.currentTarget.value)} />
    {#if unit}<span class="unit" aria-hidden="true">{unit}</span>{/if}
  </div>
  {#if hint}<p class="hint">{hint}</p>{/if}
  {#if error}<p class="err" id={`${id}-err`} role="alert">{label} {error}</p>{/if}
</div>

<style>
  .f { display: grid; gap: 0.25rem; padding: 0.4rem 0; }
  label { font-size: 0.8rem; }
  code { color: var(--muted); font-size: 0.72rem; }
  .row { display: flex; gap: 0.5rem; align-items: center; }
  .rng { flex: 1; min-width: 0; accent-color: var(--accent); }
  .num { width: 4.5rem; font-family: ui-monospace, Menlo, monospace; background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.25rem 0.4rem; text-align: right; }
  .num[aria-invalid='true'] { border-color: var(--spell); }
  .unit { color: var(--muted); font-size: 0.75rem; width: 1.6rem; }
  .hint { margin: 0; color: var(--muted); font-size: 0.72rem; }
  .err { margin: 0; color: var(--spell); font-size: 0.75rem; }
</style>
