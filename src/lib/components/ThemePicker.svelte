<script lang="ts">
  import { inTauri } from '$lib/env';
  import { themeStore } from '$lib/stores/theme.svelte';
  const active = $derived(themeStore.all.some((t) => t.id === themeStore.activeId) ? themeStore.activeId : 'light');
</script>

<label>Theme
  <select value={active} onchange={(e) => themeStore.select(e.currentTarget.value)}>
    {#each themeStore.all as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
  </select>
</label>
<details class="themes">
  <summary aria-label="Theme files">Files{#if themeStore.warnings.length} <span class="badge" title="Some theme files were skipped">{themeStore.warnings.length}</span>{/if}</summary>
  <div class="pop">
    {#if inTauri}
      <p>Add a <code>.json</code> theme file to this folder and restart. Copies of the built-in themes are in its <code>examples</code> subfolder.</p>
      {#if themeStore.dir}<p class="path"><code>{themeStore.dir}</code></p>{/if}
      <button type="button" onclick={() => themeStore.openFolder()}>Open themes folder</button>
    {:else}
      <p>Your own themes are saved in this browser with your book, and are included when you download a backup. Make, import and export them on the <a href="/themes">Themes page</a>.</p>
    {/if}
    {#if themeStore.error}<p class="bad" role="alert">{themeStore.error}</p>{/if}
    {#if themeStore.warnings.length}
      <p><strong>Skipped files</strong></p>
      <ul>{#each themeStore.warnings as w}<li>{w}</li>{/each}</ul>
    {/if}
  </div>
</details>

<style>
  label { font-size: 0.8rem; display: flex; gap: 0.4rem; align-items: center; }
  select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.15rem 0.3rem; }
  .themes { position: relative; font-size: 0.8rem; }
  summary { cursor: pointer; color: var(--muted); }
  .pop { position: absolute; right: 0; top: 1.6rem; z-index: 20; width: 22rem; max-width: 80vw; padding: 0.75rem; background: var(--surface); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); box-shadow: 0 4px 16px rgb(0 0 0 / 25%); }
  .pop p { margin: 0 0 0.5rem; }
  .path { word-break: break-all; }
  .pop ul { margin: 0; padding-left: 1.1rem; }
  .pop button { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.6rem; cursor: pointer; margin-bottom: 0.5rem; }
  .badge { background: var(--accent-soft); border: 1px solid var(--accent); border-radius: 999px; padding: 0 0.4rem; }
  .bad { color: var(--spell); }
</style>
