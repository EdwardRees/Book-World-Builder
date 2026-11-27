<script lang="ts">
  import { KIND_LABEL, describeLink, itemTitle, readingOrder } from '$lib/boards';
  import { toggleId } from '$lib/boardSelection';
  import { wikiHref } from '$lib/wiki';
  import type { BoardItem, BoardLink } from '$lib/types';

  let {
    items,
    links,
    selectedIds,
    onselectset,
    ondisconnect
  }: {
    items: BoardItem[];
    links: BoardLink[];
    selectedIds: string[];
    /** Replaces the selection (the Select buttons and the checkboxes). */
    onselectset: (ids: string[]) => void;
    ondisconnect: (linkId: string) => void;
  } = $props();

  const rows = $derived(readingOrder(items));
  const chosen = $derived(new Set(selectedIds));
  const count = (id: string) => links.filter((l) => l.from_item_id === id || l.to_item_id === id).length;
</script>

<div class="list">
  <h2 id="items-h">Items ({items.length})</h2>
  {#if rows.length === 0}
    <p class="hint">This board is empty. Add a note, an entry card or an image.</p>
  {:else}
    <table aria-labelledby="items-h">
      <thead><tr><th scope="col">Item</th><th scope="col">Type</th><th scope="col">Position</th><th scope="col">Connections</th><th scope="col">Actions</th></tr></thead>
      <tbody>
        {#each rows as i (i.id)}
          <tr class:selected={chosen.has(i.id)}>
            <th scope="row">
              {#if i.kind === 'entry' && i.entry_slug}<a href={wikiHref(i.entry_slug)}>{itemTitle(i)}</a>{:else}{itemTitle(i)}{/if}
            </th>
            <td>{KIND_LABEL[i.kind]}{i.kind === 'entry' && i.entry_type ? ` (${i.entry_type})` : ''}</td>
            <td>{Math.round(i.x)}, {Math.round(i.y)}</td>
            <td>{count(i.id)}</td>
            <td><button type="button" aria-pressed={chosen.has(i.id)} aria-label="Select {itemTitle(i)}" onclick={() => onselectset([i.id])}>{chosen.has(i.id) ? 'Selected' : 'Select'}</button></td>
          </tr>
        {/each}
      </tbody>
    </table>

    <fieldset class="pick">
      <legend>Select items…</legend>
      <p class="hint">Tick several items to edit or move them together. {selectedIds.length} selected.</p>
      <p class="row">
        <button type="button" onclick={() => onselectset(rows.map((r) => r.id))}>Select all</button>
        <button type="button" disabled={selectedIds.length === 0} onclick={() => onselectset([])}>Clear selection</button>
      </p>
      <ul class="checks">
        {#each rows as i (i.id)}
          <li><label><input type="checkbox" checked={chosen.has(i.id)} onchange={() => onselectset(toggleId(selectedIds, i.id))} /> {itemTitle(i)} <span class="muted">({KIND_LABEL[i.kind].toLowerCase()})</span></label></li>
        {/each}
      </ul>
    </fieldset>
  {/if}

  <h2 id="links-h">Connections ({links.length})</h2>
  {#if links.length === 0}
    <p class="hint">Nothing is connected yet. Select an item and use “Connect to…”.</p>
  {:else}
    <ul aria-labelledby="links-h">
      {#each links as l (l.id)}
        <li><span>{describeLink(l, items)}</span>
          <button type="button" onclick={() => ondisconnect(l.id)}>Disconnect<span class="sr"> {describeLink(l, items)}</span></button></li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .list { padding: 1rem; overflow: auto; height: 100%; box-sizing: border-box; }
  h2 { font-size: 1rem; margin: 0.5rem 0; }
  table { border-collapse: collapse; width: 100%; }
  th, td { text-align: left; padding: 0.3rem 0.5rem; border-bottom: 1px solid var(--divider); font-weight: normal; }
  thead th { font-weight: 600; }
  tbody th { font-weight: 600; }
  tr.selected { background: var(--accent-soft); }
  ul { padding: 0; list-style: none; display: flex; flex-direction: column; gap: 0.4rem; }
  li { display: flex; gap: 0.75rem; align-items: center; }
  .hint { color: var(--muted); }
  .muted { color: var(--muted); }
  .pick { margin: 1rem 0; border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); }
  .pick p { margin: 0.25rem 0; }
  .row { display: flex; gap: 0.4rem; }
  .checks { margin: 0; }
  .checks li { display: block; }
  .checks label { display: flex; gap: 0.4rem; align-items: center; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
