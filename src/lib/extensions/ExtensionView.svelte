<script lang="ts">
  /**
   * Shows one extension's page in the content area. The frame is not inside this component: it lives in `FrameLayer`
   * and is laid over the placeholder below, so leaving the page hides it and coming back shows the same frame, with its
   * state, instead of loading it again. Desktop only.
   */
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { extensionsApi } from './api';
  import { frames, frameKey } from './frames.svelte';
  import { getRuntime } from './instance';
  import { toExtError } from './view';
  import { settings } from '$lib/stores/settings.svelte';
  import type { ExtensionInfo } from './types';

  let info = $state<ExtensionInfo | null>(null);
  let problem = $state<string | null>(null);
  let slot: HTMLElement | undefined = $state();

  const id = $derived(page.url.searchParams.get('id') ?? '');
  const surfaceId = $derived(page.url.searchParams.get('surface') ?? '');
  const key = $derived(frameKey(id, surfaceId));
  const surface = $derived(info?.manifest.contributes.surfaces.find((s) => s.id === surfaceId));
  const frameState = $derived(frames.states[key]);

  onMount(async () => {
    if (!settings.extensions) {
      problem = 'Extensions are switched off.';
      return;
    }
    try {
      const rt = await getRuntime();
      await rt.refresh();
      info = rt.enabled().find((i) => i.id === id) ?? null;
      if (!info) problem = 'That extension is not installed or is switched off.';
      else if (!info.manifest.contributes.surfaces.some((s) => s.id === surfaceId && s.type === 'page')) problem = 'That extension has no such page.';
      else if (!info.grants.some((g) => g.permission === 'ui')) problem = 'That extension has not been allowed to show a page.';
      else if (!frames.urls[key]) frames.ensure(key, await (await import('@tauri-apps/api/core')).invoke<string>('ext_frame_url', { id }));
    } catch (e) {
      problem = toExtError(e).message;
    }
  });

  // Show the frame over the placeholder while this page is open; release it on leaving, which only hides it.
  $effect(() => {
    const k = key;
    const el = slot;
    if (!el || problem || !frames.urls[k]) return;
    frames.show(k, el);
    return () => frames.hide(k, el);
  });

  async function disable() {
    await extensionsApi.setEnabled(id, false).catch(() => {});
    problem = 'The extension is switched off.';
  }
</script>

<div class="view">
  {#if problem}
    <p class="problem" role="alert">{problem} <a href="/extensions">Go to Extensions</a></p>
  {:else if surface}
    {#if frameState === 'unresponsive'}
      <div class="bar" role="alert">
        {info?.name} is not responding.
        <button type="button" onclick={() => frames.reload(key)}>Reload</button>
        <button type="button" onclick={disable}>Switch off</button>
      </div>
    {/if}
    <div class="slot" bind:this={slot} aria-label={surface.title} role="region"></div>
  {:else}
    <p class="muted">Loading…</p>
  {/if}
</div>

<style>
  .view { flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .slot { flex: 1; min-height: 0; }
  .problem, .muted { padding: 1.5rem 2rem; }
  .muted { color: var(--muted); }
  .bar { background: var(--accent-soft); border-bottom: 1px solid var(--border); padding: 0.4rem 1rem; display: flex; gap: 0.6rem; align-items: center; }
  .bar button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.2rem 0.6rem; cursor: pointer; font: inherit; }
</style>
