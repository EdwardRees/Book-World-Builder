<script lang="ts">
  /**
   * The docked side panels. A slim tab strip lists each enabled extension's panels; opening one shows a column beside
   * the page. The frame itself is never a child of that column: it lives in a fixed layer and is moved over it, because
   * moving an iframe in the DOM reloads it. A panel that was opened stays alive (hidden with `visibility:hidden`) so
   * its state survives closing and navigating. Desktop only.
   */
  import { onMount, untrack } from 'svelte';
  import { page } from '$app/state';
  import HostFrame from './host-frame.svelte';
  import { getRuntime } from './instance';
  import type { ExtensionRuntime } from './runtime';
  import type { FrameSession, SessionState } from './session';
  import type { ExtensionInfo, Surface } from './types';

  type Tab = { key: string; ext: ExtensionInfo; surface: Surface };

  let rt = $state<ExtensionRuntime | null>(null);
  let enabled = $state<ExtensionInfo[]>([]);
  let badges = $state<Record<string, string>>({});
  let openKey = $state<string | null>(null);
  /** Panels that have been opened at least once, in the order they were first opened. */
  let alive = $state<string[]>([]);
  let urls = $state<Record<string, string>>({});
  let states = $state<Record<string, SessionState>>({});
  let generation = $state<Record<string, number>>({});
  let rect = $state({ left: 0, top: 0, width: 0, height: 0 });
  let column: HTMLElement | undefined = $state();
  const forgets = new Map<string, () => void>();

  const tabs = $derived<Tab[]>(
    enabled
      .filter((e) => e.grants.some((g) => g.permission === 'ui'))
      .flatMap((e) => e.manifest.contributes.surfaces.filter((s) => s.type === 'panel').map((s) => ({ key: `${e.id}/${s.id}`, ext: e, surface: s }))),
  );
  const open = $derived(tabs.find((t) => t.key === openKey) ?? null);

  async function refresh() {
    if (!rt) return;
    await rt.refresh();
    enabled = rt.enabled();
    badges = Object.fromEntries(rt.badges);
    // A panel whose extension was switched off, removed or stripped of its grant is torn down.
    const keys = new Set(tabs.map((t) => t.key));
    for (const k of alive) if (!keys.has(k)) forget(k);
    alive = alive.filter((k) => keys.has(k));
    if (openKey && !keys.has(openKey)) openKey = null;
  }

  function forget(k: string) {
    forgets.get(k)?.();
    forgets.delete(k);
  }

  onMount(() => {
    let live = true;
    void getRuntime().then(async (r) => {
      if (!live) return;
      rt = r;
      r.onChange = () => {
        enabled = r.enabled();
        badges = Object.fromEntries(r.badges);
      };
      await refresh();
    });
    return () => {
      live = false;
      for (const k of [...forgets.keys()]) forget(k);
      if (rt) rt.onChange = () => {};
    };
  });

  // Enabling, disabling and changing grants happen on the Extensions page, so look again whenever the page changes.
  $effect(() => {
    page.url.pathname;
    untrack(() => void refresh());
  });

  async function toggle(t: Tab) {
    if (openKey === t.key) {
      openKey = null;
      return;
    }
    if (!urls[t.key]) {
      const { invoke } = await import('@tauri-apps/api/core');
      try {
        urls[t.key] = await invoke<string>('ext_frame_url', { id: t.ext.id });
      } catch {
        return;
      }
    }
    if (!alive.includes(t.key)) alive = [...alive, t.key];
    openKey = t.key;
  }

  function measure() {
    if (!column) return;
    const r = column.getBoundingClientRect();
    rect = { left: r.left, top: r.top, width: r.width, height: r.height };
  }

  $effect(() => {
    if (!column) return;
    openKey; // measure again after the column opens or closes
    const ro = new ResizeObserver(measure);
    ro.observe(column);
    ro.observe(document.documentElement);
    window.addEventListener('resize', measure);
    requestAnimationFrame(measure);
    return () => {
      ro.disconnect();
      window.removeEventListener('resize', measure);
    };
  });

  function track(t: Tab, s: FrameSession) {
    forget(t.key);
    if (rt) forgets.set(t.key, rt.track(t.ext.id, s));
  }
</script>

{#if tabs.length}
  <div class="strip" role="toolbar" aria-label="Extension panels" aria-orientation="vertical">
    {#each tabs as t (t.key)}
      <button type="button" class="tab" class:on={openKey === t.key} aria-pressed={openKey === t.key} title={t.surface.title} onclick={() => toggle(t)}>
        <span class="lbl">{t.surface.title}</span>
        {#if badges[t.ext.id]}<span class="badge">{badges[t.ext.id]}</span>{/if}
      </button>
    {/each}
  </div>
  <aside class="column" class:shut={!open} bind:this={column} aria-label={open?.surface.title ?? 'Extension panel'}>
    {#if open && states[open.key] === 'unresponsive'}
      <div class="bar" role="alert">
        Not responding.
        <button type="button" onclick={() => (generation[open.key] = (generation[open.key] ?? 0) + 1)}>Reload</button>
        <button type="button" onclick={() => (openKey = null)}>Close</button>
      </div>
    {/if}
  </aside>
{/if}

<!-- The layer. Frames are siblings, not children of the column, so they are never moved in the DOM. -->
{#each alive as key (key)}
  {@const t = tabs.find((x) => x.key === key)}
  {#if t && rt && urls[key]}
    {#key generation[key] ?? 0}
      <div class="layer" class:off={openKey !== key} style:left="{rect.left}px" style:top="{rect.top + (states[key] === 'unresponsive' ? 36 : 0)}px" style:width="{rect.width}px" style:height="{Math.max(0, rect.height - (states[key] === 'unresponsive' ? 36 : 0))}px">
        <HostFrame title={t.surface.title} src={urls[key]} hidden={openKey !== key} makeBroker={rt.brokerFor(t.ext.id)} onstate={(s) => (states[key] = s)} onsession={(s) => track(t, s)} />
      </div>
    {/key}
  {/if}
{/each}

<style>
  .strip { flex: none; display: flex; flex-direction: column; gap: 0.3rem; padding: 0.4rem 0.2rem; border-left: 1px solid var(--divider); background: var(--surface); }
  .tab { writing-mode: vertical-rl; background: transparent; color: var(--fg); border: 1px solid transparent; border-radius: var(--radius); padding: 0.5rem 0.25rem; cursor: pointer; font: inherit; font-size: 0.85rem; display: flex; align-items: center; gap: 0.4rem; }
  .tab.on { background: var(--accent-soft); border-color: var(--border); }
  .badge { writing-mode: horizontal-tb; background: var(--accent); color: var(--bg); border-radius: 999px; font-size: 0.7rem; padding: 0 0.35rem; }
  .column { flex: none; width: min(24rem, 45vw); border-left: 1px solid var(--divider); background: var(--bg); position: relative; min-height: 0; }
  .column.shut { display: none; }
  .bar { position: absolute; inset: 0 0 auto 0; height: 36px; box-sizing: border-box; background: var(--accent-soft); border-bottom: 1px solid var(--border); padding: 0.3rem 0.6rem; display: flex; gap: 0.5rem; align-items: center; font-size: 0.85rem; }
  .bar button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.1rem 0.5rem; cursor: pointer; font: inherit; }
  .layer { position: fixed; z-index: 10; }
  .layer.off { pointer-events: none; }
</style>
