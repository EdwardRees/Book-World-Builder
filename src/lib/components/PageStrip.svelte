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
  }: { geometry: ReaderGeometry; zoom: number; label: string; page?: number; pages?: number; children?: Snippet } = $props();

  let viewport: HTMLDivElement | undefined = $state();
  let textBox: HTMLDivElement | undefined = $state();
  let flow: HTMLDivElement | undefined = $state();
  let viewportWidth = $state(0);

  const scale = $derived(zoomScale(zoom));
  const count = $derived(Math.max(1, Math.trunc(pages) || 1));
  const current = $derived(clampPage(page, count));
  const pageWs = $derived(geometry.pageW * scale);
  const stripH = $derived(geometry.pageH + 2 * STRIP_PX);
  const sheetStyle = $derived(
    `width: ${count * geometry.pageW}px; height: ${stripH}px; transform: scale(${scale}); transform-origin: top left; ` +
      sheetBackground(geometry.pageW, geometry.pageH, 'var(--bg)')
  );
  const textStyle = $derived(
    `left: ${geometry.side}px; top: ${STRIP_PX + geometry.top}px; width: ${geometry.textW}px; height: ${geometry.textH}px; --page-text-h: ${geometry.textH}px; ` +
      `column-width: ${geometry.textW}px; column-gap: ${geometry.gap}px;`
  );

  // Set when a recount changed the layout (page count or viewport width): scroll events read in the same frame were
  // caused by the browser clamping or re-snapping, not by the user, so they must not move the page.
  let layoutChanged = false;

  // Until the strip is settled (content in the flow and web fonts loaded) the count may still grow, so only the shown
  // page is clamped and the bound `page` (perhaps a restored one) is left alone.
  let fontsReady = typeof document === 'undefined' || !document.fonts?.ready;
  let settled = false;
  const hasContent = (el: HTMLElement) =>
    [...el.childNodes].some((n) => n.nodeType === Node.ELEMENT_NODE || (n.nodeType === Node.TEXT_NODE && !!n.textContent?.trim()));

  function measure() {
    if (!textBox) return;
    if (!settled && fontsReady && flow && hasContent(flow)) settled = true;
    const width = textBox.scrollWidth;
    const n = pageCountFor(width, geometry);
    const vw = viewport?.clientWidth ?? 0;
    if (n !== pages || vw !== viewportWidth) {
      layoutChanged = true;
      onFrame(() => { layoutChanged = false; });
    }
    if (n !== pages) pages = n;
    viewportWidth = vw;
    if (settled) {
      const p = clampPage(page, n);
      if (p !== page) page = p;
    }
  }

  function onFrame(cb: () => void) {
    if (typeof requestAnimationFrame === 'function') requestAnimationFrame(cb);
    else cb();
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
    // Images change the flow's height without a DOM mutation; `load` does not bubble, so listen while capturing.
    const onload = () => scheduleMeasure();
    flow?.addEventListener('load', onload, true);
    document.fonts?.ready?.then(
      () => { fontsReady = true; scheduleMeasure(); },
      () => { fontsReady = true; scheduleMeasure(); }
    );
    return () => { destroyed = true; ro?.disconnect(); mo?.disconnect(); flow?.removeEventListener('load', onload, true); };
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
    void count; void viewportWidth; // re-apply after the strip or the viewport changes size
    if (!viewport) return;
    if (p === userPage) { userPage = -1; return; }
    if (Math.abs(viewport.scrollLeft - x) >= 1) viewport.scrollLeft = x;
  });

  let scrollPending = false;
  function onscroll() {
    if (scrollPending) return;
    const read = () => {
      scrollPending = false;
      if (destroyed || !viewport || layoutChanged) return;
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

  /** Editable elements keep their keys (caret movement); anything else inside the region turns pages. */
  const EDITABLE = 'input, textarea, select, [contenteditable]:not([contenteditable="false"])';

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.target instanceof Element && e.target.closest(EDITABLE)) return;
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
    <div class="box" style:width={`${count * pageWs}px`} style:--page-w={`${pageWs}px`} style:height={`${stripH * scale}px`}>
      {#each { length: count } as _, i (i)}
        <span class="snap" style:left={`${i * pageWs}px`} style:width={`${pageWs}px`}></span>
      {/each}
      <div class="sheets" data-testid="page-sheets" style={sheetStyle}>
        <div class="text" data-testid="page-text" style={textStyle} bind:this={textBox}>
          <div class="flow" bind:this={flow}>{@render children?.()}</div>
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
  /* No overflow rule: a scroll container here would capture the snap areas from the viewport. The padding is trailing
     room (100% is the viewport width) so the last page can reach the left edge when several pages fit. */
  .box { position: relative; box-sizing: content-box; padding-right: max(0px, calc(100% - var(--page-w))); }
  .snap { position: absolute; top: 0; height: 1px; scroll-snap-align: start; pointer-events: none; }
  .sheets { position: absolute; top: 0; left: 0; }
  .text { position: absolute; box-sizing: content-box; column-fill: auto; color: var(--fg); overflow: visible; }
  .nav { display: flex; gap: 0.6rem; align-items: center; justify-content: center; }
  .indicator { color: var(--muted); font-size: 0.9rem; min-width: 8rem; text-align: center; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; font: inherit; }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
</style>
