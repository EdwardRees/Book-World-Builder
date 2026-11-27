<script lang="ts">
  /** One contrast result: ratio plus a pass/fail grade in words (never colour alone). Pure. */
  import type { PairResult } from '$lib/themes/contrast';
  let { result }: { result: PairResult } = $props();
  const text = $derived(
    result.ratio === null
      ? 'n/a'
      : `${result.grade === 'pass' ? '3:1 pass' : result.grade === 'fail' ? (result.kind === 'ui' ? '3:1 fail' : 'Fails AA') : result.grade} ${result.ratio.toFixed(2)}:1`
  );
  const title = $derived(
    result.ratio === null
      ? `${result.label}: contrast cannot be computed for this colour format`
      : `${result.label}: ${result.ratio.toFixed(2)}:1. ${result.kind === 'text' ? 'AA needs 4.5:1, AAA needs 7:1.' : 'UI parts need 3:1.'}`
  );
</script>

<span class="badge" class:ok={result.pass} class:unknown={result.grade === 'unknown'} {title} data-grade={result.grade} data-pair={`${result.fg}|${result.bg}`}>
  <span aria-hidden="true">{result.grade === 'unknown' ? '?' : result.pass ? '✓' : '✗'}</span>
  <span class="lbl">{result.label}</span> <b>{text}</b>
</span>

<style>
  .badge { display: inline-flex; gap: 0.3rem; align-items: baseline; font-size: 0.72rem; border: 1px solid var(--spell); color: var(--fg); border-radius: 999px; padding: 0 0.5rem; background: var(--bg); }
  .ok { border-color: var(--m-place); }
  .unknown { border-color: var(--border); color: var(--muted); }
  .lbl { color: var(--muted); }
</style>
