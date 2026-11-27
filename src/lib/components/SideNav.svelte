<script lang="ts">
  /** Vertical area tabs plus the page list of the viewed area. Pure: the layout supplies the route and handles toggling. */
  import { tick } from 'svelte';
  import type { NavArea } from '$lib/nav';

  let {
    areas,
    activeAreaId,
    activeHref,
    open,
    narrow = false,
    onopenchange,
    onnavigate,
    lastPages = {},
    onopenarea
  }: {
    areas: NavArea[];
    /** Area of the current route (the viewed area follows it). */
    activeAreaId: string | null;
    /** Page of the current route, highlighted with aria-current. */
    activeHref: string | null;
    /** Whether the page list is showing (a column, or the sheet when narrow). */
    open: boolean;
    narrow?: boolean;
    onopenchange: (open: boolean) => void;
    /** A page link was followed. */
    onnavigate?: (href: string) => void;
    /** Area id to the page last visited there; the keyboard lands on it when entering that area's list. */
    lastPages?: Record<string, string>;
    /** A tab was clicked for an area other than the one being viewed in the app; the host opens its last page. */
    onopenarea?: (areaId: string) => void;
  } = $props();

  let viewed = $state<string | null>(null);
  $effect(() => { viewed = activeAreaId; });
  const viewedId = $derived(areas.some((a) => a.id === viewed) ? viewed! : (areas[0]?.id ?? ''));
  const viewedArea = $derived(areas.find((a) => a.id === viewedId));

  let root: HTMLElement;
  const tabs = () => [...root.querySelectorAll<HTMLElement>('[role=tab]')];
  const items = () => [...root.querySelectorAll<HTMLElement>('nav a')];

  function view(id: string, focus = false) {
    viewed = id;
    if (focus) void tick().then(() => root.querySelector<HTMLElement>(`#sidenav-tab-${id}`)?.focus());
  }
  async function enterList() {
    if (!open) { onopenchange(true); await tick(); }
    const remembered = lastPages[viewedId];
    (items().find((a) => a.getAttribute('aria-current') === 'page')
      ?? items().find((a) => remembered && a.getAttribute('href') === remembered)
      ?? items()[0])?.focus();
  }
  const focusTab = () => root.querySelector<HTMLElement>(`#sidenav-tab-${viewedId}`)?.focus();

  function tabKey(e: KeyboardEvent, i: number) {
    const n = areas.length;
    let to = -1;
    if (e.key === 'ArrowDown') to = (i + 1) % n;
    else if (e.key === 'ArrowUp') to = (i - 1 + n) % n;
    else if (e.key === 'Home') to = 0;
    else if (e.key === 'End') to = n - 1;
    if (to >= 0) { e.preventDefault(); view(areas[to].id, true); return; }
    if (e.key === 'ArrowRight' || e.key === 'Enter' || e.key === ' ') { e.preventDefault(); void enterList(); }
    else if (e.key === 'Escape' && narrow && open) { e.preventDefault(); onopenchange(false); }
  }
  function listKey(e: KeyboardEvent) {
    const els = items();
    const i = els.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowDown') { e.preventDefault(); els[Math.min(els.length - 1, i + 1)]?.focus(); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); els[Math.max(0, i - 1)]?.focus(); }
    else if (e.key === 'Home') { e.preventDefault(); els[0]?.focus(); }
    else if (e.key === 'End') { e.preventDefault(); els[els.length - 1]?.focus(); }
    else if (e.key === 'ArrowLeft' || e.key === 'Escape') {
      e.preventDefault();
      if (e.key === 'Escape' && narrow) onopenchange(false);
      focusTab();
    }
  }
  function windowKey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key === '\\') { e.preventDefault(); onopenchange(!open); }
  }
  function pick(id: string) {
    view(id);
    if (!open) onopenchange(true);
    if (id !== activeAreaId) onopenarea?.(id);
  }
</script>

<svelte:window onkeydown={windowKey} />

<div class="sidenav" class:narrow class:closed={!open} bind:this={root}>
  <div class="tabs" role="tablist" aria-orientation="vertical" aria-label="Areas">
    {#each areas as a, i (a.id)}
      <button type="button" role="tab" id="sidenav-tab-{a.id}" class="tab" aria-selected={a.id === viewedId}
              aria-controls="sidenav-pages" tabindex={a.id === viewedId ? 0 : -1}
              class:current={a.id === activeAreaId}
              onclick={() => pick(a.id)} onkeydown={(e) => tabKey(e, i)}>
        <svg class="ic" viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          {#if a.id === 'write'}<path d="M4 20l4-1 11-11-3-3L5 16z" /><path d="M14 7l3 3" />
          {:else if a.id === 'world'}<circle cx="12" cy="12" r="8" /><path d="M4 12h16M12 4c3 3 3 13 0 16M12 4c-3 3-3 13 0 16" />
          {:else if a.id === 'book'}<path d="M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3z" /><path d="M5 17a3 3 0 0 1 3-3h11" />
          {:else if a.id === 'publish'}<path d="M12 15V4M8 8l4-4 4 4" /><path d="M5 14v5h14v-5" />
          {:else}<circle cx="12" cy="12" r="3" /><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M5.6 18.4l2.1-2.1M16.3 7.7l2.1-2.1" />{/if}
        </svg>
        <span>{a.label}</span>
      </button>
    {/each}
    <span class="spc"></span>
    <button type="button" class="tgl" aria-label={open ? 'Hide page list' : 'Show page list'} aria-pressed={!open}
            aria-controls="sidenav-pages" aria-expanded={open} title="{open ? 'Hide' : 'Show'} page list (Ctrl+\)"
            onclick={() => onopenchange(!open)}>
      <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        <rect x="4" y="5" width="16" height="14" rx="2" /><path d="M10 5v14" />
      </svg>
    </button>
  </div>
  {#if narrow && open}<button type="button" class="scrim" tabindex="-1" aria-hidden="true" onclick={() => onopenchange(false)}></button>{/if}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <nav id="sidenav-pages" class="pages" aria-label="{viewedArea?.label ?? ''} pages" hidden={!open} onkeydown={listKey}>
    {#if viewedArea}
      <h2>{viewedArea.label}</h2>
      <p class="d">{viewedArea.description}</p>
      <ul>
        {#each viewedArea.pages as p (p.href)}
          <li>
            <a class="item" href={p.href} aria-current={p.href === activeHref ? 'page' : undefined}
               onclick={() => onnavigate?.(p.href)}>
              <span class="lbl">{p.label}</span><small>{p.description}</small>
            </a>
          </li>
        {/each}
      </ul>
    {/if}
  </nav>
</div>

<style>
  .sidenav { display: flex; flex: none; position: relative; z-index: 20; min-height: 0; }
  .tabs { width: 84px; flex: none; background: var(--surface); border-right: 1px solid var(--border); display: flex; flex-direction: column; padding: calc(0.55rem * var(--density)) 0.4rem; gap: calc(0.2rem * var(--density)); overflow-y: auto; }
  .tab { display: flex; flex-direction: column; align-items: center; gap: 0.25rem; padding: calc(0.6rem * var(--density)) 0.2rem calc(0.5rem * var(--density)); border: 0; background: none; border-radius: calc(var(--radius) * 2); font-size: 0.7rem; font-weight: 500; color: var(--muted); cursor: pointer; }
  .tab:hover { background: var(--hover); color: var(--fg); }
  .tab[aria-selected='true'] { background: var(--bg); color: var(--fg); font-weight: 700; box-shadow: inset 3px 0 var(--accent); }
  .tab[aria-selected='true'] .ic, .tab.current .ic { color: var(--accent); }
  .spc { flex: 1; }
  .tgl { border: 1px solid var(--border); background: var(--bg); border-radius: calc(var(--radius) * 1.5); padding: 0.3rem; display: flex; justify-content: center; cursor: pointer; color: var(--muted); }
  .tgl:hover { background: var(--hover); color: var(--fg); }
  .pages { width: 216px; flex: none; background: var(--bg); border-right: 1px solid var(--divider); padding: calc(0.8rem * var(--density)) 0.5rem; overflow-y: auto; }
  .pages[hidden] { display: none; }
  h2 { margin: 0.1rem 0.5rem 0; font: 600 1.05rem var(--font-prose); }
  .d { margin: 0.1rem 0.5rem 0.7rem; font-size: 0.74rem; color: var(--muted); line-height: 1.4; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 1px; }
  .item { display: block; padding: calc(0.45rem * var(--density)) 0.6rem; border-radius: calc(var(--radius) * 1.5); color: var(--fg); text-decoration: none; font-weight: 500; }
  .item:hover { background: var(--hover); }
  .item small { display: block; font-weight: 400; color: var(--muted); font-size: 0.7rem; }
  .item[aria-current='page'] { box-shadow: inset 0 0 0 1px var(--accent); background: var(--accent-soft); }
  .scrim { display: none; }

  /* Narrow: the tab strip stays; the page list floats over the content as a sheet. */
  @media (max-width: 639px) {
    .tabs { width: 62px; padding-inline: 0.25rem; }
    .tab { font-size: 0.62rem; }
    .pages { position: absolute; left: 62px; top: 0; bottom: 0; width: min(230px, calc(100vw - 62px)); box-shadow: 6px 0 24px rgb(0 0 0 / 28%); }
    .scrim { display: block; position: fixed; inset: 0 0 0 62px; background: transparent; border: 0; padding: 0; z-index: -1; }
  }
</style>
