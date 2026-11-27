<script lang="ts">
  /**
   * "Suggest from accent": pick one colour, see the accent, link, selection and mention-highlight colours derived
   * from it (adjusted to pass AA on the current page colours), then apply them to the draft or not. Applying only
   * fills draft fields; nothing is saved. The hex field is the primary control, the swatch a convenience. Pure.
   */
  import { parseColor, toHex } from '$lib/themes/contrast';
  import { suggestFromAccent } from '$lib/themes/palette';
  import { LABELS } from '$lib/themes/editor';

  let { bg, fg, surface, accent, onapply }: {
    bg: string; fg: string; surface: string; accent: string; onapply: (variables: Record<string, string>) => void;
  } = $props();

  /** What the user typed; empty means "the draft's current accent". */
  let typed = $state<string | null>(null);
  const pick = $derived(typed ?? accent);
  const parsed = $derived(parseColor(pick));
  const swatch = $derived(toHex(parsed ?? { r: 0, g: 0, b: 0, a: 1 }));
  const suggestion = $derived(suggestFromAccent({ pick, bg, fg, surface }));
  const why = $derived(
    !parsed ? 'Enter the colour as hex (#7a4fd6) or rgb().' : !suggestion ? 'Fix the page, text or card colours first; they cannot be read as colours.' : ''
  );
  const rows = $derived(
    suggestion
      ? ([
          ['--accent', 'also the link colour', `${suggestion.ratios.accentOnPage.toFixed(2)}:1 on the page`],
          ['--accent-soft', 'selection background', suggestion.ratios.textOnSelection === null ? '' : `${suggestion.ratios.textOnSelection.toFixed(2)}:1 for text on it`],
          ['--m-character', 'mention highlight', `${suggestion.ratios.accentOnPage.toFixed(2)}:1 on the page`]
        ] as const)
      : []
  );
</script>

<section class="ps" aria-labelledby="ps-h" data-testid="palette-suggest">
  <h3 id="ps-h">Suggest from accent</h3>
  <p class="hint">Pick one colour; the accent, selection and mention colours are derived from it and nudged to pass AA on your page colours. Review, then apply to the draft.</p>
  <div class="row">
    <input type="color" class="sw" value={swatch} aria-label="Accent swatch picker" onchange={(e) => (typed = e.currentTarget.value)} />
    <input class="hex" type="text" value={pick} spellcheck="false" autocomplete="off" maxlength="200" aria-label="Accent colour"
           aria-invalid={parsed ? undefined : 'true'} oninput={(e) => (typed = e.currentTarget.value)} />
  </div>
  {#if why}<p class="err" role="alert">{why}</p>{/if}
  {#if suggestion}
    <ul class="out" aria-label="Suggested colours">
      {#each rows as [name, role, note] (name)}
        <li data-suggest={name}>
          <span class="chip" style:background={suggestion.variables[name]} aria-hidden="true"></span>
          <span class="nm">{LABELS[name]}</span> <code>{suggestion.variables[name]}</code>
          <span class="note">{role}{note ? `; ${note}` : ''}</span>
        </li>
      {/each}
    </ul>
    <p class="hint" role="status">{suggestion.adjusted ? 'Your colour was adjusted to meet AA.' : 'Your colour already meets AA.'}</p>
    <div class="act">
      <button type="button" class="btn" onclick={() => onapply({ ...suggestion.variables })}>Apply to draft</button>
    </div>
  {/if}
</section>

<style>
  .ps { display: grid; gap: 0.4rem; border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); background: var(--surface); padding: calc(0.5rem * var(--density)) 0.7rem; }
  h3 { margin: 0; font-size: 0.85rem; }
  .hint { margin: 0; color: var(--muted); font-size: 0.72rem; }
  .row { display: flex; gap: 0.4rem; align-items: center; }
  .sw { width: 2.2rem; height: 1.8rem; padding: 0; border: 1px solid var(--border); border-radius: var(--radius); background: none; cursor: pointer; }
  .hex { flex: 1; min-width: 0; font-family: ui-monospace, Menlo, monospace; background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.25rem 0.4rem; }
  .hex[aria-invalid='true'] { border-color: var(--spell); }
  .err { margin: 0; color: var(--spell); font-size: 0.75rem; }
  .out { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.25rem; font-size: 0.78rem; }
  .out li { display: flex; flex-wrap: wrap; gap: 0.4rem; align-items: center; }
  .chip { width: 1rem; height: 1rem; border-radius: var(--radius); border: 1px solid var(--border); flex: none; }
  code { color: var(--muted); font-size: 0.72rem; }
  .note { color: var(--muted); font-size: 0.72rem; }
  .btn { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; font-size: 0.8rem; }
</style>
