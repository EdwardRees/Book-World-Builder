<script lang="ts">
  /**
   * The docked side panels: a slim tab strip listing each enabled extension's panels, and a column beside the page for
   * the open one. The column only holds a placeholder; the frame itself is in `FrameLayer` and is laid over it, so closing
   * a panel hides its frame instead of destroying it. Desktop only.
   */
  import { onMount, untrack } from 'svelte';
  import { page } from '$app/state';
  import { frames, frameKey } from './frames.svelte';
  import { getRuntime } from './instance';
  import type { ExtensionRuntime } from './runtime';
  import type { ExtensionInfo, Surface } from './types';

  type Tab = { key: string; ext: ExtensionInfo; surface: Surface };

  let rt = $state<ExtensionRuntime | null>(null);
  let enabled = $state<ExtensionInfo[]>([]);
  let badges = $state<Record<string, string>>({});
  let openKey = $state<string | null>(null);
  let slot: HTMLElement | undefined = $state();

  const tabs = $derived<Tab[]>(
    enabled
      .filter((e) => e.grants.some((g) => g.permission === 'ui'))
      .flatMap((e) => e.manifest.contributes.surfaces.filter((s) => s.type === 'panel').map((s) => ({ key: frameKey(e.id, s.id), ext: e, surface: s }))),
  );
  const open = $derived(tabs.find((t) => t.key === openKey) ?? null);

  function sync(r: ExtensionRuntime) {
    enabled = r.enabled();
    badges = Object.fromEntries(r.badges);
    if (openKey && !tabs.some((t) => t.key === openKey)) openKey = null;
  }

  onMount(() => {
    let live = true;
    let off = () => {};
    void getRuntime().then(async (r) => {
      if (!live) return;
      rt = r;
      off = r.subscribe(() => sync(r));
      await r.refresh();
      sync(r);
    });
    return () => {
      live = false;
      off();
    };
  });

  // Enabling, disabling and changing grants refresh the runtime themselves; this also catches changes made elsewhere.
  $effect(() => {
    page.url.pathname;
    untrack(() => void rt?.refresh());
  });

  // The open panel's frame is shown over this column's placeholder; closing the panel releases it.
  $effect(() => {
    const key = open?.key;
    const el = slot;
    if (!key || !el) return;
    frames.show(key, el);
    return () => frames.hide(key, el);
  });

  async function toggle(t: Tab) {
    if (openKey === t.key) {
      openKey = null;
      return;
    }
    if (!frames.urls[t.key]) {
      const { invoke } = await import('@tauri-apps/api/core');
      try {
        frames.ensure(t.key, await invoke<string>('ext_frame_url', { id: t.ext.id }));
      } catch {
        return;
      }
    }
    openKey = t.key;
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
  <aside class="column" class:shut={!open} aria-label={open?.surface.title ?? 'Extension panel'}>
    {#if open && frames.states[open.key] === 'unresponsive'}
      <div class="bar" role="alert">
        Not responding.
        <button type="button" onclick={() => frames.reload(open.key)}>Reload</button>
        <button type="button" onclick={() => (openKey = null)}>Close</button>
      </div>
    {/if}
    <div class="slot" bind:this={slot}></div>
  </aside>
{/if}

<style>
  .strip { flex: none; display: flex; flex-direction: column; gap: 0.3rem; padding: 0.4rem 0.2rem; border-left: 1px solid var(--divider); background: var(--surface); }
  .tab { writing-mode: vertical-rl; background: transparent; color: var(--fg); border: 1px solid transparent; border-radius: var(--radius); padding: 0.5rem 0.25rem; cursor: pointer; font: inherit; font-size: 0.85rem; display: flex; align-items: center; gap: 0.4rem; }
  .tab.on { background: var(--accent-soft); border-color: var(--border); }
  .badge { writing-mode: horizontal-tb; background: var(--accent); color: var(--bg); border-radius: 999px; font-size: 0.7rem; padding: 0 0.35rem; }
  .column { flex: none; width: min(24rem, 45vw); border-left: 1px solid var(--divider); background: var(--bg); display: flex; flex-direction: column; min-height: 0; }
  .column.shut { display: none; }
  .slot { flex: 1; min-height: 0; }
  .bar { flex: none; background: var(--accent-soft); border-bottom: 1px solid var(--border); padding: 0.3rem 0.6rem; display: flex; gap: 0.5rem; align-items: center; font-size: 0.85rem; }
  .bar button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.1rem 0.5rem; cursor: pointer; font: inherit; }
</style>
