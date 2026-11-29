<script lang="ts">
  /** A small, quiet "last backed up" indicator in the header (browser build only); it links to the backup page. */
  import { web } from '$lib/stores/web.svelte';
</script>

{#if web.active}
  <a class="bk" class:due={web.due || !web.persistent} href="/backup" title="Open backup and restore" data-testid="backup-status">
    {web.persistent ? web.lastBackupText : 'Not saved'}
  </a>
{/if}

<style>
  .bk { font-size: 0.8rem; color: var(--muted); text-decoration: none; }
  .bk:hover, .bk:focus-visible { text-decoration: underline; }
  .bk.due { color: #b3261e; }
</style>
