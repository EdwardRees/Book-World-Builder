<script lang="ts">
  // The panel for a selection of two or more items: a count, a colour for all of them, and a confirmed delete.
  import { BOARD_COLORS, itemTitle } from '$lib/boards';
  import { countItems } from '$lib/boardSelection';
  import type { BoardColor, BoardItem, LayerOp } from '$lib/types';

  let {
    items,
    linkCount,
    confirmDelete,
    oncolor,
    onlayer,
    onpin,
    onclear,
    onrequestdelete,
    oncanceldelete,
    onconfirmdelete
  }: {
    /** The selected items. */
    items: BoardItem[];
    /** Connectors that attach to any of them (they go with a delete). */
    linkCount: number;
    confirmDelete: boolean;
    oncolor: (color: BoardColor | null) => void;
    /** Restack the whole selection. */
    onlayer: (op: LayerOp) => void;
    /** Pin or unpin the whole selection. */
    onpin: (pinned: boolean) => void;
    onclear: () => void;
    onrequestdelete: () => void;
    oncanceldelete: () => void;
    onconfirmdelete: () => void;
  } = $props();

  const uid = $props.id();
  // A shared colour when every item has the same one; blank (mixed) otherwise.
  const allPinned = $derived(items.every((i) => i.pinned));
  const shared = $derived(items.every((i) => i.color === items[0]?.color) ? (items[0]?.color ?? '') : 'mixed');
</script>

<section class="multi" aria-labelledby="{uid}-h">
  <h2 id="{uid}-h">{countItems(items.length)} selected</h2>
  <ul class="names">
    {#each items.slice(0, 8) as i (i.id)}<li>{itemTitle(i)}</li>{/each}
    {#if items.length > 8}<li>and {items.length - 8} more</li>{/if}
  </ul>
  <p class="hint">Arrow keys move all of them (Shift for larger steps). Drag any selected item to move the group. Escape clears the selection.</p>

  <label class="block">Colour for all
    <select value={shared} onchange={(e) => { if (e.currentTarget.value !== 'mixed') oncolor((e.currentTarget.value || null) as BoardColor | null); }}>
      {#if shared === 'mixed'}<option value="mixed" disabled>Mixed</option>{/if}
      <option value="">Default</option>
      {#each BOARD_COLORS as c (c)}<option value={c}>{c}</option>{/each}
    </select>
  </label>

  <p><button type="button" onclick={() => onpin(!allPinned)}>{allPinned ? 'Unpin all' : 'Pin all'}</button></p>

  <div class="layers" role="group" aria-label="Stacking order">
    <button type="button" onclick={() => onlayer('front')}>Bring to front</button>
    <button type="button" onclick={() => onlayer('forward')}>Bring forward</button>
    <button type="button" onclick={() => onlayer('backward')}>Send backward</button>
    <button type="button" onclick={() => onlayer('back')}>Send to back</button>
  </div>

  <p><button type="button" onclick={onclear}>Clear selection</button></p>

  <p class="danger">
    {#if confirmDelete}
      <span role="alert">Delete these {items.length} items{linkCount ? ` and ${linkCount === 1 ? 'their connection' : `their ${linkCount} connections`}` : ''}? Entries and image files are kept.</span>
      <button type="button" onclick={onconfirmdelete}>Yes, delete</button>
      <button type="button" onclick={oncanceldelete}>Cancel</button>
    {:else}
      <button type="button" onclick={onrequestdelete}>Delete {items.length} items…</button>
    {/if}
  </p>
</section>

<style>
  .multi { display: flex; flex-direction: column; gap: 0.6rem; }
  h2 { font-size: 1rem; margin: 0; }
  .names { margin: 0; padding-left: 1.1rem; font-size: 0.85rem; overflow-wrap: anywhere; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.85rem; }
  select { background: var(--bg); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.4rem; font: inherit; }
  .hint { color: var(--muted); font-size: 0.8rem; margin: 0; }
  .layers { display: flex; flex-wrap: wrap; gap: 0.4rem; }
  p { margin: 0; }
  .danger { display: flex; flex-wrap: wrap; gap: 0.4rem; align-items: center; }
</style>
