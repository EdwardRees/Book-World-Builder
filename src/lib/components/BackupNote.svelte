<script lang="ts">
  /** What a destructive step says about the safety backup: taken first on desktop; in the browser, a link to make one. */
  let { isWeb = false }: { isWeb?: boolean } = $props();
</script>

{#if isWeb}
  <p>In the browser no backup is taken, so make one first if you might want it back. <a href="/backup">Download a backup first</a></p>
{:else}
  <p>A safety backup is taken first.</p>
{/if}
