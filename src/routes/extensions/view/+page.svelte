<script lang="ts">
  import { inTauri } from '$lib/env';
  // Desktop only, like the management page: the web build removes this import, so no extension code is in its bundle.
  const view = __WF_DESKTOP__ && inTauri ? import('$lib/extensions/ExtensionView.svelte') : null;
</script>

{#if view}
  {#await view then m}
    {@const View = m.default}
    <View />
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
