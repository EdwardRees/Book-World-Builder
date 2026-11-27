<script lang="ts">
  import type { SuggestUi } from '$lib/editor/extensions/wikilink';

  let { ui }: { ui: SuggestUi | null } = $props();

  // Sit below the caret, or above it when there is no room.
  const style = $derived.by(() => {
    if (!ui) return '';
    const below = typeof window === 'undefined' || ui.bottom + 220 < window.innerHeight;
    const left = Math.max(8, Math.min(ui.left, (typeof window === 'undefined' ? 1000 : window.innerWidth) - 300));
    return below ? `left:${left}px;top:${ui.bottom + 4}px` : `left:${left}px;bottom:${window.innerHeight - ui.top + 4}px`;
  });
</script>

{#if ui}
  <!-- mousedown (not click) so the editor keeps focus -->
  <ul id={ui.listId} class="suggest" role="listbox" aria-label="Link to an entry" {style}>
    {#each ui.items as it, i (it.key)}
      <li id="{ui.listId}-opt-{i}" role="option" aria-selected={i === ui.active} class:active={i === ui.active}
          onmousedown={(e) => { e.preventDefault(); ui.pick(i); }}>
        <span class="t">{it.text}</span><span class="d">{it.detail}</span>
      </li>
    {/each}
    {#if ui.items.length === 0}<li class="none" role="presentation">Type the name of an entry to link to.</li>{/if}
  </ul>
  <div class="sr" role="status">{ui.items.length} {ui.items.length === 1 ? 'suggestion' : 'suggestions'}. Use the up and down arrow keys, then Enter to link.</div>
{/if}

<style>
  .suggest { position: fixed; z-index: 50; width: 18rem; max-height: 14rem; overflow: auto; margin: 0; padding: 0.25rem; list-style: none; background: var(--bg); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); box-shadow: 0 6px 18px rgb(0 0 0 / 0.2); font-family: var(--font-ui); }
  li { display: flex; flex-direction: column; padding: 0.25rem 0.5rem; border-radius: var(--radius); cursor: pointer; }
  li.active { background: var(--accent-soft); outline: 1px solid var(--accent); }
  .d { font-size: 0.75rem; color: var(--muted); }
  .none { color: var(--muted); font-size: 0.85rem; cursor: default; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
