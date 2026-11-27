<script lang="ts">
  import { KIND_LABEL, describeLink, itemTitle, readingOrder } from '$lib/boards';
  import { wikiHref } from '$lib/wiki';
  import type { BoardItem, BoardLink } from '$lib/types';

  let {
    items,
    links,
    selectedId,
    onselect,
    ondisconnect
  }: {
    items: BoardItem[];
    links: BoardLink[];
    selectedId: string | null;
    onselect: (id: string) => void;
    ondisconnect: (linkId: string) => void;
  } = $props();

  const rows = $derived(readingOrder(items));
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
          <tr class:selected={i.id === selectedId}>
            <th scope="row">
              {#if i.kind === 'entry' && i.entry_slug}<a href={wikiHref(i.entry_slug)}>{itemTitle(i)}</a>{:else}{itemTitle(i)}{/if}
            </th>
            <td>{KIND_LABEL[i.kind]}{i.kind === 'entry' && i.entry_type ? ` (${i.entry_type})` : ''}</td>
            <td>{Math.round(i.x)}, {Math.round(i.y)}</td>
            <td>{count(i.id)}</td>
            <td><button type="button" aria-pressed={i.id === selectedId} aria-label="Select {itemTitle(i)}" onclick={() => onselect(i.id)}>{i.id === selectedId ? 'Selected' : 'Select'}</button></td>
          </tr>
        {/each}
      </tbody>
    </table>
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
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
