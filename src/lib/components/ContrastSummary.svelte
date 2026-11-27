<script lang="ts">
  /** All contrast checks for the draft with a one-line verdict. Warnings never block saving; invalid values do. Pure. */
  import type { PairResult } from '$lib/themes/contrast';
  import ContrastBadge from './ContrastBadge.svelte';
  let { results }: { results: PairResult[] } = $props();
  const known = $derived(results.filter((r) => r.grade !== 'unknown'));
  const fails = $derived(known.filter((r) => !r.pass));
</script>

<section class="card" aria-label="Contrast checks">
  <h3>Contrast checks:
    {#if fails.length}<span class="bad" role="status">{'✗'} {fails.length} of {known.length} below target</span>
    {:else}<span class="good" role="status">{'✓'} all {known.length} meet their target</span>{/if}
  </h3>
  <div class="sum">{#each results as r (r.fg + r.bg)}<ContrastBadge result={r} />{/each}</div>
  <p class="hint">WCAG 2.x: text needs 4.5:1 for AA and 7:1 for AAA; borders and controls need 3:1. These are advice: they never block saving.</p>
</section>

<style>
  .card { background: var(--surface); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); padding: calc(0.6rem * var(--density)) calc(0.8rem * var(--density)); }
  h3 { margin: 0 0 0.5rem; font-size: 0.9rem; }
  .bad { color: var(--spell); }
  .good { color: var(--m-place); }
  .sum { display: flex; flex-wrap: wrap; gap: 0.3rem; }
  .hint { margin: 0.5rem 0 0; color: var(--muted); font-size: 0.75rem; }
</style>
