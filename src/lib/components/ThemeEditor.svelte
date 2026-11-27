<script lang="ts">
  /** The grouped colour and font controls for one draft, with contrast badges. Pure: edits go out through `onedit`. */
  import { GROUPS, HINTS, LABELS, type Draft } from '$lib/themes/editor';
  import { pairsFor, type PairResult } from '$lib/themes/contrast';
  import { isFontVariable, isScalarVariable } from '$lib/themes/validate';
  import ColorField from './ColorField.svelte';
  import FontField from './FontField.svelte';
  import NumberField from './NumberField.svelte';

  import PaletteSuggest from './PaletteSuggest.svelte';

  let { draft, errors, results, onedit, onsuggest }: {
    draft: Draft; errors: Record<string, string>; results: PairResult[]; onedit: (variable: string, value: string) => void;
    /** Fills several draft fields at once (the accent suggestion). Omit to hide the helper. */
    onsuggest?: (variables: Record<string, string>) => void;
  } = $props();
</script>

<div class="groups">
  {#if onsuggest}
    <PaletteSuggest bg={draft.variables['--bg']} fg={draft.variables['--fg']} surface={draft.variables['--surface']} accent={draft.variables['--accent']} onapply={onsuggest} />
  {/if}
  {#each GROUPS as g (g.id)}
    {@const bad = g.vars.filter((v) => errors[v]).length}
    <details open={g.open || bad > 0}>
      <summary>{g.title}{#if bad} <span class="warn">{bad} invalid</span>{/if}</summary>
      <div class="fields">
        {#each g.vars as v (v)}
          {#if isScalarVariable(v)}
            <NumberField id={v} label={LABELS[v]} value={draft.variables[v]} error={errors[v] ?? null} hint={HINTS[v]} onchange={(x) => onedit(v, x)} />
          {:else if isFontVariable(v)}
            <FontField id={v} label={LABELS[v]} value={draft.variables[v]} error={errors[v] ?? null} onchange={(x) => onedit(v, x)} />
          {:else}
            <ColorField id={v} label={LABELS[v]} value={draft.variables[v]} error={errors[v] ?? null} checks={pairsFor(v, results)} hint={HINTS[v]} onchange={(x) => onedit(v, x)} />
          {/if}
        {/each}
      </div>
    </details>
  {/each}
</div>

<style>
  .groups { display: grid; gap: 0.4rem; }
  details { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); background: var(--surface); }
  summary { cursor: pointer; padding: 0.4rem 0.7rem; font-weight: 600; font-size: 0.85rem; }
  .fields { padding: 0 0.7rem 0.5rem; }
  .warn { color: var(--spell); font-weight: 400; font-size: 0.75rem; }
</style>
