<script lang="ts">
  import { BOARD_COLORS, KIND_LABEL, MAX_COORD, MAX_SIZE, MIN_SIZE, clamp, clampSize, connectTargets, directionChoices, directionOf, itemTitle, parseNumber } from '$lib/boards';
  import { wikiHref } from '$lib/wiki';
  import type { BoardColor, BoardItem, BoardItemUpdate, BoardLink, LayerOp, LinkDirection } from '$lib/types';

  let {
    item,
    items,
    links,
    confirmDelete,
    lockImages = true,
    onlockimages = () => {},
    onupdate,
    onlayer,
    onpin,
    onconnect,
    ondisconnect,
    onlabel,
    ondirection = () => {},
    onrequestdelete,
    oncanceldelete,
    onconfirmdelete
  }: {
    item: BoardItem;
    items: BoardItem[];
    links: BoardLink[];
    confirmDelete: boolean;
    /** Resizing an image (by handle, Alt+arrow or the size fields) keeps its proportions. */
    lockImages?: boolean;
    onlockimages?: (lock: boolean) => void;
    onupdate: (patch: BoardItemUpdate) => void;
    /** Bring to front, bring forward, send backward or send to back (works on a pinned item too). */
    onlayer: (op: LayerOp) => void;
    /** Pin or unpin the item: a pinned item cannot be moved, resized or deleted. */
    onpin: (pinned: boolean) => void;
    onconnect: (toId: string, label: string | null, direction: LinkDirection) => void;
    ondisconnect: (linkId: string) => void;
    onlabel: (linkId: string, label: string | null) => void;
    /** Optional: arrowheads of a connector. */
    ondirection?: (linkId: string, direction: LinkDirection) => void;
    onrequestdelete: () => void;
    oncanceldelete: () => void;
    onconfirmdelete: () => void;
  } = $props();

  const uid = $props.id();
  let target = $state('');
  let label = $state('');

  const targets = $derived(connectTargets(item.id, items, links));
  const mine = $derived(links.filter((l) => l.from_item_id === item.id || l.to_item_id === item.id));
  const otherEnd = (l: BoardLink) => items.find((i) => i.id === (l.from_item_id === item.id ? l.to_item_id : l.from_item_id));

  const limits = { x: [-MAX_COORD, MAX_COORD], y: [-MAX_COORD, MAX_COORD] };
  function number(ev: Event, key: 'x' | 'y' | 'width' | 'height') {
    const el = ev.currentTarget as HTMLInputElement;
    const n = parseNumber(el.value);
    if (n === null) { el.value = String(item[key]); return; } // not a number: put the old value back
    const v = key === 'width' || key === 'height' ? clampSize(n) : clamp(n, limits[key][0], limits[key][1]);
    el.value = String(v);
    if (v === item[key]) return;
    if (item.kind === 'image' && lockImages && (key === 'width' || key === 'height') && item.width > 0 && item.height > 0) {
      // Keep the proportion: the other dimension follows (and both stay within the size limits).
      const other = key === 'width' ? 'height' : 'width';
      const ratio = key === 'width' ? item.height / item.width : item.width / item.height;
      const o = clampSize(Math.round(v * ratio));
      onupdate({ [key]: v, [other]: o });
    } else onupdate({ [key]: v });
  }
  let newDirection = $state<LinkDirection>('none');
  const targetName = $derived(target ? itemTitle(items.find((i) => i.id === target) ?? item) : 'the other item');
  const nameOf = (id: string) => { const i = items.find((x) => x.id === id); return i ? itemTitle(i) : 'a deleted item'; };
  function connect() {
    if (!target) return;
    onconnect(target, label.trim() || null, newDirection);
    target = '';
    label = '';
    newDirection = 'none';
  }
</script>

<section class="inspector" aria-labelledby="{uid}-h">
  <h2 id="{uid}-h">{KIND_LABEL[item.kind]}: {itemTitle(item)}</h2>
  {#if item.kind === 'entry' && item.entry_slug}
    <p><a href={wikiHref(item.entry_slug)}>Open the entry “{item.entry_name}”</a></p>
  {/if}

  <label class="check"><input type="checkbox" checked={item.pinned} onchange={(e) => onpin(e.currentTarget.checked)} /> Pin in place</label>

  <div class="grid">
    <label>X <input type="number" step="10" disabled={item.pinned} value={item.x} onchange={(e) => number(e, 'x')} /></label>
    <label>Y <input type="number" step="10" disabled={item.pinned} value={item.y} onchange={(e) => number(e, 'y')} /></label>
    <label>Width <input type="number" step="10" min={MIN_SIZE} max={MAX_SIZE} disabled={item.pinned} value={item.width} onchange={(e) => number(e, 'width')} /></label>
    <label>Height <input type="number" step="10" min={MIN_SIZE} max={MAX_SIZE} disabled={item.pinned} value={item.height} onchange={(e) => number(e, 'height')} /></label>
  </div>
  {#if item.kind === 'image'}
    <label class="check"><input type="checkbox" checked={lockImages} onchange={(e) => onlockimages(e.currentTarget.checked)} /> Keep proportions when resizing</label>
  {/if}
  <p class="hint">Arrow keys move the item on the board and Alt plus arrow keys resize it (Shift for larger steps). Drag a handle to resize; hold Shift to keep proportions. Size is {MIN_SIZE} to {MAX_SIZE}.</p>

  <label class="block">{item.kind === 'note' ? 'Text' : 'Caption'}
    <textarea rows={item.kind === 'note' ? 5 : 2} maxlength="5000" value={item.text ?? ''}
              oninput={(e) => onupdate({ text: e.currentTarget.value.trim() ? e.currentTarget.value : null })}></textarea>
  </label>

  <label class="block">Colour
    <select value={item.color ?? ''} onchange={(e) => onupdate({ color: (e.currentTarget.value || null) as BoardColor | null })}>
      <option value="">Default</option>
      {#each BOARD_COLORS as c (c)}<option value={c}>{c}</option>{/each}
    </select>
  </label>

  <div class="layers" role="group" aria-label="Stacking order">
    <button type="button" onclick={() => onlayer('front')}>Bring to front</button>
    <button type="button" onclick={() => onlayer('forward')}>Bring forward</button>
    <button type="button" onclick={() => onlayer('backward')}>Send backward</button>
    <button type="button" onclick={() => onlayer('back')}>Send to back</button>
  </div>

  <fieldset>
    <legend>Connections</legend>
    {#if mine.length}
      <ul>
        {#each mine as l (l.id)}
          {@const o = otherEnd(l)}
          <li>
            <span>{l.from_item_id === item.id ? 'To' : 'From'} {o ? itemTitle(o) : 'a deleted item'}</span>
            <label class="inline">Label
              <input type="text" maxlength="120" value={l.label ?? ''} onchange={(e) => onlabel(l.id, e.currentTarget.value.trim() || null)} />
            </label>
            <label class="inline">Arrowheads
              <select value={directionOf(l)} onchange={(e) => ondirection(l.id, e.currentTarget.value as LinkDirection)}>
                {#each directionChoices(nameOf(l.from_item_id), nameOf(l.to_item_id)) as c (c.value)}<option value={c.value}>{c.label}</option>{/each}
              </select>
            </label>
            <button type="button" onclick={() => ondisconnect(l.id)}>Disconnect from {o ? itemTitle(o) : 'deleted item'}</button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="hint">Not connected to anything.</p>
    {/if}
    {#if targets.length}
      <div class="connect">
        <label>Connect to…
          <select bind:value={target}>
            <option value="">Choose an item</option>
            {#each targets as t (t.id)}<option value={t.id}>{KIND_LABEL[t.kind]}: {itemTitle(t)}</option>{/each}
          </select>
        </label>
        <label>Label (optional) <input type="text" maxlength="120" bind:value={label} /></label>
        <label>Arrowheads
          <select bind:value={newDirection}>
            {#each directionChoices(itemTitle(item), targetName) as c (c.value)}<option value={c.value}>{c.label}</option>{/each}
          </select>
        </label>
        <button type="button" disabled={!target} onclick={connect}>Connect</button>
      </div>
    {:else}
      <p class="hint">There is nothing else on the board to connect to.</p>
    {/if}
  </fieldset>

  <p class="danger">
    {#if confirmDelete}
      <span role="alert">Delete this {KIND_LABEL[item.kind].toLowerCase()}{mine.length ? ` and its ${mine.length === 1 ? 'connection' : `${mine.length} connections`}` : ''}?
        {item.kind === 'entry' ? 'The entry itself is kept.' : item.kind === 'image' ? 'The image file is kept.' : ''}</span>
      <button type="button" onclick={onconfirmdelete}>Yes, delete</button>
      <button type="button" onclick={oncanceldelete}>Cancel</button>
    {:else}
      <button type="button" disabled={item.pinned} onclick={onrequestdelete}>Delete {KIND_LABEL[item.kind].toLowerCase()}…</button>
      {#if item.pinned}<span class="hint">Unpin to delete.</span>{/if}
    {/if}
  </p>
</section>

<style>
  .inspector { display: flex; flex-direction: column; gap: 0.6rem; }
  h2 { font-size: 1rem; margin: 0; overflow-wrap: anywhere; }
  .grid { display: grid; grid-template-columns: 1fr 1fr; gap: 0.5rem; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.85rem; }
  label.inline { flex-direction: row; align-items: center; }
  label.check { flex-direction: row; align-items: center; gap: 0.4rem; }
  input, select, textarea { background: var(--bg); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.4rem; font: inherit; }
  .hint { color: var(--muted); font-size: 0.8rem; margin: 0; }
  fieldset { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); display: flex; flex-direction: column; gap: calc(0.5rem * var(--density)); }
  ul { margin: 0; padding: 0; list-style: none; display: flex; flex-direction: column; gap: 0.5rem; }
  li { display: flex; flex-direction: column; gap: 0.25rem; }
  .connect { display: flex; flex-direction: column; gap: 0.4rem; }
  p { margin: 0; }
  .layers { display: flex; flex-wrap: wrap; gap: 0.4rem; }
  .danger { display: flex; flex-wrap: wrap; gap: 0.4rem; align-items: center; }
</style>
