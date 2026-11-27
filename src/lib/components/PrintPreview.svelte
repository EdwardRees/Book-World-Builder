<script lang="ts">
  // Page preview for print/PDF: the print document in a sandboxed, script-free iframe, laid out as page-sized
  // columns (an approximation of the real pagination), with zoom and a button that starts the print flow.
  // Pure: props only.
  import type { PrintDocument } from '$lib/types';
  import { clampZoomIndex, DEFAULT_ZOOM_INDEX, frameHeightPx, previewDocument, ZOOMS } from '$lib/printPreview';

  let { doc, onprint, printing = false }: { doc: PrintDocument; onprint?: () => void; printing?: boolean } = $props();

  let zoomIndex = $state(DEFAULT_ZOOM_INDEX);
  const zoom = $derived(ZOOMS[clampZoomIndex(zoomIndex)]);
  const srcdoc = $derived(previewDocument(doc, zoom));
  const height = $derived(frameHeightPx(doc, zoom));
  const size = $derived(`${+doc.page_w_mm.toFixed(1)} × ${+doc.page_h_mm.toFixed(1)} mm`);

  function setZoom(i: number) {
    zoomIndex = clampZoomIndex(i);
  }
</script>

<section class="pp" aria-label="Print page preview">
  <div class="controls">
    <button type="button" onclick={() => setZoom(zoomIndex - 1)} disabled={zoomIndex <= 0} aria-label="Zoom out">−</button>
    <label class="zl">Zoom
      <select aria-label="Zoom" value={zoomIndex} onchange={(e) => setZoom(Number(e.currentTarget.value))}>
        {#each ZOOMS as z, i (z)}<option value={i}>{z}%</option>{/each}
      </select>
    </label>
    <button type="button" onclick={() => setZoom(zoomIndex + 1)} disabled={zoomIndex >= ZOOMS.length - 1} aria-label="Zoom in">+</button>
    <span class="muted" data-testid="page-size">Page {size}</span>
    <button type="button" class="primary" onclick={() => onprint?.()} disabled={printing || !onprint}>
      {printing ? 'Opening…' : 'Print / Save as PDF…'}
    </button>
  </div>
  {#if doc.warnings.length}
    <ul class="warns" role="status">{#each doc.warnings as w}<li>{w}</li>{/each}</ul>
  {/if}
  <iframe title="Print page preview" sandbox="" {srcdoc} style:height={`${height}px`} data-testid="print-frame"></iframe>
  <p class="muted">Approximate: pages are shown side by side in one scrolling strip, with the left and right margins averaged. The printed pages
    (right-hand chapter starts, mirrored margins, page numbers) are decided by the print engine. Scroll sideways, or focus the preview and use the arrow keys.</p>
</section>

<style>
  .pp { display: flex; flex-direction: column; gap: 0.6rem; }
  .controls { display: flex; gap: 0.5rem; align-items: center; flex-wrap: wrap; }
  .zl { display: flex; gap: 0.3rem; align-items: center; }
  iframe { width: 100%; border: 1px solid var(--divider); background: #6b6b6b; display: block; }
  button, select { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; font: inherit; }
  button.primary { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
  .muted { color: var(--muted); font-size: 0.85rem; margin: 0; }
  .warns { margin: 0; padding-left: 1.2rem; font-size: 0.9rem; }
</style>
