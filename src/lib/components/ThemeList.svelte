<script lang="ts">
  /** The themes as a radio group (arrow keys move and select), with built-in, unsaved and in-use markers. Pure. */
  export interface ThemeListItem {
    id: string; name: string; builtin: boolean; dirty: boolean; active: boolean; swatches: [string, string, string];
  }
  let { items, selectedId, onselect }: { items: ThemeListItem[]; selectedId: string; onselect: (id: string) => void } = $props();
</script>

<div role="radiogroup" aria-label="Themes" class="list">
  {#each items as t (t.id)}
    <label class="tl" class:sel={t.id === selectedId} data-theme-id={t.id}>
      <input type="radio" name="theme-list" value={t.id} checked={t.id === selectedId} onchange={() => onselect(t.id)} />
      <span class="sw" aria-hidden="true">{#each t.swatches as c}<i style:background={c}></i>{/each}</span>
      <span class="nm">{t.name}</span>
      {#if t.builtin}<span class="tg">built-in</span>{/if}
      {#if t.active}<span class="tg">in use</span>{/if}
      {#if t.dirty}<span class="tg dirty">{'●'} unsaved</span>{/if}
    </label>
  {/each}
</div>

<style>
  .list { display: grid; gap: 0.2rem; }
  .tl { display: flex; align-items: center; gap: 0.5rem; padding: 0.3rem 0.5rem; border: 1px solid transparent; border-radius: calc(var(--radius) * 1.5); cursor: pointer; font-size: 0.85rem; }
  .tl:hover { background: var(--hover); }
  .tl.sel { background: var(--accent-soft); border-color: var(--accent); }
  .tl:has(input:focus-visible) { outline: 2px solid var(--accent); outline-offset: 1px; }
  input { position: absolute; opacity: 0; pointer-events: none; }
  .sw { display: inline-flex; border: 1px solid var(--border); border-radius: var(--radius); overflow: hidden; }
  .sw i { width: 0.7rem; height: 1.1rem; display: block; }
  .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tg { font-size: 0.7rem; color: var(--muted); }
  .dirty { color: var(--fg); text-decoration: underline; }
</style>
