<script lang="ts">
  // The paged Read view's page strip: the content laid out as page-sized CSS columns over tiled sheets, scrolled one
  // page at a time. Zoom is a transform on the strip (not CSS `zoom`, whose scroll metrics differ between the
  // webviews), so the page count is measured on the unscaled text box and the viewport scrolls in scaled pixels
  // (see viewportScrollForPage / pageFromViewportScroll). Page breaks are approximate, as in the Print preview.
  import { onMount, untrack, type Snippet } from 'svelte';
  import { sheetBackground, STRIP_PX } from '$lib/printPreview';
  import { clampPage, pageCountFor, pageFromViewportScroll, viewportScrollForPage, zoomScale, type ReaderGeometry } from '$lib/readerPages';

  let {
    geometry,
    zoom,
    label,
    page = $bindable(0),
    pages = $bindable(1),
    children
  }: { geometry: ReaderGeometry; zoom: number; label: string; page?: number; pages?: number; children: Snippet } = $props();

  let viewport: HTMLDivElement | undefined = $state();
  let textBox: HTMLDivElement | undefined = $state();
  let flow: HTMLDivElement | undefined = $state();
  let viewportWidth = $state(0);

  const scale = $derived(zoomScale(zoom));
  const count = $derived(Math.max(1, Math.trunc(pages) || 1));
  const current = $derived(clampPage(page, count));
  const pageWs = $derived(geometry.pageW * scale);
  const stripH = $derived(geometry.pageH + 2 * STRIP_PX);
  // Trailing room so the last page can be scrolled to the left edge when the viewport shows more than one page.
  const boxW = $derived(count * pageWs + Math.max(0, viewportWidth - pageWs));
  const sheetStyle = $derived(
    `width: ${count * geometry.pageW}px; height: ${stripH}px; transform: scale(${scale}); transform-origin: top left; ` +
      sheetBackground(geometry.pageW, geometry.pageH, 'var(--bg)')
  );
  const textStyle = $derived(
    `left: ${geometry.side}px; top: ${STRIP_PX + geometry.top}px; width: ${geometry.textW}px; height: ${geometry.textH}px; ` +
      `column-width: ${geometry.textW}px; column-gap: ${geometry.gap}px;`
  );

  function measure() {
    if (!textBox) return;
    const n = pageCountFor(textBox.scrollWidth, geometry);
    if (n !== pages) pages = n;
    const p = clampPage(page, n);
    if (p !== page) page = p;
    viewportWidth = viewport?.clientWidth ?? 0;
  }

  let destroyed = false;
  let measurePending = false;
  function scheduleMeasure() {
    if (destroyed || measurePending) return;
    if (typeof requestAnimationFrame !== 'function') return measure();
    measurePending = true;
    requestAnimationFrame(() => { measurePending = false; if (!destroyed) measure(); });
  }

  onMount(() => {
    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(() => scheduleMeasure()) : undefined;
    for (const el of [textBox, flow, viewport]) if (el) ro?.observe(el);
    // A fixed-size text box does not resize when its content spills into more columns, so watch the content too.
    const mo = typeof MutationObserver === 'function' && flow ? new MutationObserver(() => scheduleMeasure()) : undefined;
    if (flow) mo?.observe(flow, { childList: true, subtree: true, characterData: true });
    document.fonts?.ready?.then(() => scheduleMeasure(), () => {});
    return () => { destroyed = true; ro?.disconnect(); mo?.disconnect(); };
  });

  // Recount when the geometry or zoom changes (and once on mount).
  $effect(() => {
    void geometry; void scale;
    untrack(measure);
  });

  // The page last set from a user scroll: its scroll position is already where the user put it.
  let userPage = -1;
  $effect(() => {
    const p = current;
    const x = viewportScrollForPage(p, geometry, zoom);
    if (!viewport) return;
    if (p === userPage) { userPage = -1; return; }
    if (Math.abs(viewport.scrollLeft - x) >= 1) viewport.scrollLeft = x;
  });

  let scrollPending = false;
  function onscroll() {
    if (scrollPending) return;
    const read = () => {
      scrollPending = false;
      if (destroyed || !viewport) return;
      const p = clampPage(pageFromViewportScroll(viewport.scrollLeft, geometry, zoom), count);
      if (p !== current) { userPage = p; page = p; }
    };
    if (typeof requestAnimationFrame !== 'function') return read();
    scrollPending = true;
    requestAnimationFrame(read);
  }

  function go(p: number) {
    page = clampPage(p, count);
  }

  function onkeydown(e: KeyboardEvent) {
    // Keys typed inside the content belong to it (caret movement); only the focused region turns pages.
    if (e.target !== e.currentTarget || e.altKey || e.ctrlKey || e.metaKey) return;
    const to =
      e.key === 'ArrowRight' || e.key === 'PageDown' ? current + 1
      : e.key === 'ArrowLeft' || e.key === 'PageUp' ? current - 1
      : e.key === 'Home' ? 0
      : e.key === 'End' ? count - 1
      : null;
    if (to === null) return;
    e.preventDefault();
    go(to);
  }
</script>

<div class="ps">
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
  <div class="viewport" role="region" aria-label={label} tabindex="0" bind:this={viewport} {onscroll} {onkeydown}>
    <div class="box" style:width={`${boxW}px`} style:height={`${stripH * scale}px`}>
      {#each { length: count } as _, i (i)}
        <span class="snap" style:left={`${i * pageWs}px`} style:width={`${pageWs}px`}></span>
      {/each}
      <div class="sheets" data-testid="page-sheets" style={sheetStyle}>
        <div class="text" data-testid="page-text" style={textStyle} bind:this={textBox}>
          <div class="flow" bind:this={flow}>{@render children()}</div>
        </div>
      </div>
    </div>
  </div>
  <div class="nav">
    <button type="button" aria-label="Previous page" onclick={() => go(current - 1)} disabled={current <= 0}>‹ Previous</button>
    <span class="indicator" data-testid="page-indicator" aria-live="polite">Page {current + 1} of {count}</span>
    <button type="button" aria-label="Next page" onclick={() => go(current + 1)} disabled={current >= count - 1}>Next ›</button>
  </div>
</div>

<style>
  .ps { display: flex; flex-direction: column; gap: 0.5rem; min-width: 0; }
  .viewport {
    overflow-x: auto; overflow-y: hidden; scroll-snap-type: x mandatory;
    background: #6b6b6b; border: 1px solid var(--divider); border-radius: var(--radius);
  }
  .viewport:focus-visible { outline: 2px solid var(--fg); outline-offset: 2px; }
  .box { position: relative; overflow: hidden; }
  .snap { position: absolute; top: 0; height: 1px; scroll-snap-align: start; pointer-events: none; }
  .sheets { position: absolute; top: 0; left: 0; }
  .text { position: absolute; box-sizing: content-box; column-fill: auto; color: var(--fg); overflow: visible; }
  .nav { display: flex; gap: 0.6rem; align-items: center; justify-content: center; }
  .indicator { color: var(--muted); font-size: 0.9rem; min-width: 8rem; text-align: center; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; font: inherit; }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
</style>
