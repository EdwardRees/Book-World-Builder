<script lang="ts">
  /** One frame laid over its slot. Measures the slot whenever it could have moved or changed size. */
  import type { Snippet } from 'svelte';

  let { slot, children }: { slot: HTMLElement | null; children: Snippet } = $props();
  let rect = $state({ left: 0, top: 0, width: 0, height: 0 });

  function measure() {
    if (!slot) return;
    const r = slot.getBoundingClientRect();
    if (r.left !== rect.left || r.top !== rect.top || r.width !== rect.width || r.height !== rect.height) rect = { left: r.left, top: r.top, width: r.width, height: r.height };
  }

  $effect(() => {
    if (!slot) return;
    const ro = new ResizeObserver(measure);
    ro.observe(slot);
    ro.observe(document.documentElement);
    window.addEventListener('resize', measure);
    // A move without a resize (the side list opening, say) is not observable, so look again now and then while shown.
    const t = setInterval(measure, 400);
    requestAnimationFrame(measure);
    measure();
    return () => {
      ro.disconnect();
      window.removeEventListener('resize', measure);
      clearInterval(t);
    };
  });
</script>

<div class="layer" class:off={!slot} style:left="{rect.left}px" style:top="{rect.top}px" style:width="{rect.width}px" style:height="{rect.height}px">
  {@render children()}
</div>

<style>
  /* Under dialogs (z-index 50) and the narrow-window page list (20). */
  .layer { position: fixed; z-index: 10; }
  .layer.off { pointer-events: none; }
</style>
