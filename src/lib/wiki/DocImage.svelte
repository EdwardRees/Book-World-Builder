<script lang="ts">
  import type { BodyContext } from './context';

  let { assetId, alt = '', caption = '', ctx }: { assetId: string; alt?: string; caption?: string; ctx: BodyContext } = $props();

  const loaded = $derived(ctx.resolveImage ? ctx.resolveImage(assetId) : null);
</script>

<figure class="img">
  {#if loaded}
    {#await loaded}
      <div class="ph" role="img" aria-label="Loading image"></div>
    {:then img}
      <img src={img.src} alt={alt || img.alt} />
    {:catch}
      <div class="ph" role="img" aria-label="Image unavailable">?</div>
    {/await}
  {:else}
    <div class="ph" role="img" aria-label={alt || 'Image'}>?</div>
  {/if}
  {#if caption}<figcaption>{caption}</figcaption>{/if}
</figure>

<style>
  .img { margin: 1rem 0; }
  img { max-width: 100%; height: auto; border-radius: var(--radius); }
  .ph { min-height: 4rem; display: flex; align-items: center; justify-content: center; border: 1px dashed var(--divider); color: var(--muted); border-radius: var(--radius); }
  figcaption { font-size: 0.85rem; color: var(--muted); margin-top: 0.25rem; }
</style>
