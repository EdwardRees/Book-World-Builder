<script lang="ts">
  import { inTauri } from '$lib/env';
  // The browser build removes this import at compile time (`__WF_DESKTOP__` is false there), so the setup screen is not
  // in its bundle at all. In the desktop app it is imported on demand.
  const setup = __WF_DESKTOP__ && inTauri ? import('$lib/localAi/LocalAiSetup.svelte') : null;
</script>

{#if setup}
  {#await setup then m}
    {@const Setup = m.default}
    <Setup />
  {/await}
{:else}
  <main>
    <h1>Local AI</h1>
    <p>Local AI is only available in the InkAlly desktop app.</p>
  </main>
{/if}

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem 3rem; max-width: 52rem; }
  h1 { margin: 0 0 0.5rem; font-size: 1.4rem; }
</style>
