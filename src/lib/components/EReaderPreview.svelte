<script lang="ts">
  // An e-reader shaped preview of the EPUB: one page (title page, matter page or chapter) at a time in a sandboxed,
  // script-free iframe, with font size and theme controls. Pure: props only (the exporter's HTML and CSS come in).
  import type { EpubPreviewPage } from '$lib/types';
  import { clampIndex, DEFAULT_FONT_INDEX, FONT_STEPS, readerDocument, THEMES, type ReaderTheme } from '$lib/ereader';

  let { pages, css, startIndex = 0 }: { pages: EpubPreviewPage[]; css: string; startIndex?: number } = $props();

  let index = $state(0);
  let fontIndex = $state(DEFAULT_FONT_INDEX);
  let theme = $state<ReaderTheme>('light');
  $effect(() => {
    index = clampIndex(startIndex, pages.length);
  });

  const current = $derived(pages[clampIndex(index, pages.length)]);
  const doc = $derived(current ? readerDocument(css, current.html, theme, FONT_STEPS[fontIndex]) : '');
  const atStart = $derived(index <= 0);
  const atEnd = $derived(index >= pages.length - 1);

  function go(d: number) {
    index = clampIndex(index + d, pages.length);
  }
  function key(e: KeyboardEvent) {
    if (e.target instanceof HTMLSelectElement || e.target instanceof HTMLInputElement) return;
    if (e.key === 'ArrowRight' || e.key === 'PageDown') { go(1); e.preventDefault(); }
    else if (e.key === 'ArrowLeft' || e.key === 'PageUp') { go(-1); e.preventDefault(); }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="reader" aria-label="E-reader preview" onkeydown={key}>
  <div class="controls">
    <button type="button" onclick={() => (fontIndex = Math.max(0, fontIndex - 1))} disabled={fontIndex === 0} aria-label="Smaller text">A−</button>
    <span class="size" aria-live="polite" data-testid="font-size">{FONT_STEPS[fontIndex]}%</span>
    <button type="button" onclick={() => (fontIndex = Math.min(FONT_STEPS.length - 1, fontIndex + 1))} disabled={fontIndex === FONT_STEPS.length - 1} aria-label="Larger text">A+</button>
    <div class="themes" role="group" aria-label="Theme">
      {#each THEMES as t (t.id)}
        <button type="button" aria-pressed={theme === t.id} onclick={() => (theme = t.id)}>{t.label}</button>
      {/each}
    </div>
  </div>

  {#if current}
    <div class="device">
      <iframe title={`Preview of ${current.title}`} sandbox="" srcdoc={doc} data-testid="reader-frame"></iframe>
    </div>
    <div class="nav">
      <button type="button" onclick={() => go(-1)} disabled={atStart}>Previous</button>
      <span aria-live="polite" data-testid="position">{current.title} ({index + 1} of {pages.length})</span>
      <button type="button" onclick={() => go(1)} disabled={atEnd}>Next</button>
    </div>
    <p class="hint">Scroll inside the page (or use Space and Page Down while it is focused). With focus on the controls, the Left and Right arrow keys change page.
      Fonts a reader does not have are replaced by its own.</p>
  {:else}
    <p class="muted">Nothing to preview yet.</p>
  {/if}
</section>

<style>
  .reader { display: flex; flex-direction: column; align-items: center; gap: 0.6rem; }
  .controls, .nav { display: flex; gap: 0.5rem; align-items: center; flex-wrap: wrap; justify-content: center; }
  .themes { display: flex; gap: 0.25rem; margin-left: 0.5rem; }
  .size { min-width: 3rem; text-align: center; }
  .device { width: 22rem; max-width: 100%; height: 36rem; border: 0.6rem solid #222; border-radius: 1.6rem; overflow: hidden; background: #222; }
  iframe { width: 100%; height: 100%; border: 0; display: block; background: #fff; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; font: inherit; }
  button[aria-pressed='true'] { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
  .hint, .muted { color: var(--muted); font-size: 0.85rem; margin: 0; max-width: 28rem; text-align: center; }
</style>
