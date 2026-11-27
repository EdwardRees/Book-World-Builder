<script lang="ts">
  /**
   * The whole place hierarchy as a collapsible tree (WAI-ARIA tree pattern). One row is in the tab order
   * (roving tabindex): Up/Down move, Right/Left open and close or step in and out, Home/End jump, Enter
   * opens the place's page. "Expand all" and "Collapse all" are ordinary buttons. Mouse users can also click
   * the arrow to open and close.
   */
  import { tick } from 'svelte';
  import type { PlaceTreeNode } from '$lib/types';
  import { branchIds, treeKey, visibleRows } from './placeTree';

  let {
    nodes,
    href,
    label = 'Places'
  }: {
    nodes: PlaceTreeNode[];
    href: (id: string, slug: string) => string;
    label?: string;
  } = $props();

  let expanded = $state(new Set<string>());
  let focusId = $state<string | null>(null);
  let treeEl: HTMLElement | undefined = $state();
  let seeded = '';

  // Start with the top level open, and whenever a different tree arrives.
  $effect(() => {
    const key = nodes.map((n) => n.id).join(',');
    if (key === seeded) return;
    seeded = key;
    expanded = new Set(nodes.filter((n) => n.children.length).map((n) => n.id));
    focusId = nodes[0]?.id ?? null;
  });

  const rows = $derived(visibleRows(nodes, expanded));
  const branches = $derived(branchIds(nodes));
  const current = $derived(rows.some((r) => r.node.id === focusId) ? focusId : (rows[0]?.node.id ?? null));

  function setOpen(id: string, open: boolean) {
    const next = new Set(expanded);
    if (open) next.add(id); else next.delete(id);
    expanded = next;
  }

  async function focusRow(id: string) {
    focusId = id;
    await tick();
    treeEl?.querySelector<HTMLElement>(`[data-id="${CSS.escape(id)}"]`)?.focus();
  }

  function key(ev: KeyboardEvent, id: string) {
    if (ev.ctrlKey || ev.metaKey || ev.altKey) return;
    const out = treeKey(rows, id, ev.key);
    if (!out) return;
    ev.preventDefault();
    if (out.toggle) setOpen(out.toggle.id, out.toggle.expand);
    if (out.activate) {
      treeEl?.querySelector<HTMLAnchorElement>(`[data-id="${CSS.escape(id)}"] a`)?.click();
      return;
    }
    if (out.focus !== id) void focusRow(out.focus);
  }
</script>

{#if nodes.length === 0}
  <p class="empty">No places yet. Create entries of type Place in World, and set which place each one is inside.</p>
{:else}
  <div class="bar">
    <button type="button" onclick={() => (expanded = new Set(branches))} disabled={branches.length === 0}>Expand all</button>
    <button type="button" onclick={() => (expanded = new Set())} disabled={branches.length === 0}>Collapse all</button>
    <span class="hint">Arrow keys move, Right and Left open and close, Enter opens a place.</span>
  </div>
  <ul role="tree" aria-label={label} bind:this={treeEl}>
    {#each rows as r (r.node.id)}
      <li role="treeitem" data-id={r.node.id} aria-level={r.level} aria-setsize={r.setsize} aria-posinset={r.posinset}
          aria-expanded={r.hasChildren ? r.expanded : undefined} aria-selected={r.node.id === current} tabindex={r.node.id === current ? 0 : -1}
          style="padding-left: {(r.level - 1) * 1.4}rem"
          onkeydown={(ev) => { if (ev.target === ev.currentTarget) key(ev, r.node.id); }}
          onfocus={(ev) => { if (ev.target === ev.currentTarget) focusId = r.node.id; }}>
        <span class="row">
          {#if r.hasChildren}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
            <span class="twisty" aria-hidden="true" onclick={() => setOpen(r.node.id, !r.expanded)}>{r.expanded ? '▾' : '▸'}</span>
          {:else}<span class="twisty" aria-hidden="true"></span>{/if}
          <a href={href(r.node.id, r.node.slug)} tabindex="-1">{r.node.name}</a>
          {#if r.node.subtype}<span class="meta">{r.node.subtype}</span>{/if}
          {#if r.hasChildren}<span class="meta">{r.node.children.length} inside</span>{/if}
        </span>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .bar { display: flex; flex-wrap: wrap; gap: 0.5rem; align-items: center; margin-bottom: 0.6rem; }
  .hint, .empty { color: var(--muted); font-size: 0.85rem; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.25rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.5; cursor: not-allowed; }
  ul { list-style: none; margin: 0; padding: 0; }
  li { padding-top: 0.15rem; padding-bottom: 0.15rem; border-radius: var(--radius); }
  li:focus-visible { outline: 2px solid var(--accent); outline-offset: 0; background: var(--accent-soft); }
  .row { display: inline-flex; gap: 0.4rem; align-items: baseline; }
  .twisty { display: inline-block; width: 1rem; text-align: center; color: var(--muted); cursor: pointer; user-select: none; }
  a { color: var(--accent); font-weight: 600; }
  .meta { color: var(--muted); font-size: 0.8rem; }
</style>
