<script lang="ts">
  import { inTauri } from '$lib/env';
  // Like Local AI: the browser build removes this import at compile time, so none of it is in that bundle.
  const page = __WF_DESKTOP__ && inTauri ? import('$lib/extensions/ExtensionsPage.svelte') : null;
</script>

{#if page}
  {#await page then m}
    {@const Page = m.default}
    <Page />
  {/await}
{:else}
  <main>
    <h1>Extensions</h1>
    <p>Extensions are only available in the InkAlly desktop app.</p>
  </main>
{/if}

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem 3rem; max-width: 52rem; }
  h1 { margin: 0 0 0.5rem; font-size: 1.4rem; }
</style>
