<script lang="ts">
  /** Shows one extension's surface in the content area, with a bar if it stops answering. Desktop only. */
  import { onDestroy, onMount } from 'svelte';
  import { page } from '$app/state';
  import HostFrame from './host-frame.svelte';
  import { extensionsApi } from './api';
  import { getRuntime } from './instance';
  import { toExtError } from './view';
  import { settings } from '$lib/stores/settings.svelte';
  import type { ExtensionRuntime } from './runtime';
  import type { FrameSession, SessionState } from './session';
  import type { ExtensionInfo } from './types';

  let rt = $state<ExtensionRuntime | null>(null);
  let info = $state<ExtensionInfo | null>(null);
  let src = $state<string | null>(null);
  let problem = $state<string | null>(null);
  let frameState = $state<SessionState>('waiting');
  let generation = $state(0);
  let forget: (() => void) | null = null;

  const id = $derived(page.url.searchParams.get('id') ?? '');
  const surfaceId = $derived(page.url.searchParams.get('surface') ?? '');
  const surface = $derived(info?.manifest.contributes.surfaces.find((s) => s.id === surfaceId));

  onMount(async () => {
    if (!settings.extensions) {
      problem = 'Extensions are switched off.';
      return;
    }
    try {
      rt = await getRuntime();
      await rt.refresh();
      info = rt.enabled().find((i) => i.id === id) ?? null;
      if (!info) problem = 'That extension is not installed or is switched off.';
      else if (!info.manifest.contributes.surfaces.some((s) => s.id === surfaceId && s.type === 'page')) problem = 'That extension has no such page.';
      else if (!info.grants.some((g) => g.permission === 'ui')) problem = 'That extension has not been allowed to show a page.';
      else src = await (await import('@tauri-apps/api/core')).invoke<string>('ext_frame_url', { id });
    } catch (e) {
      problem = toExtError(e).message;
    }
  });

  onDestroy(() => forget?.());

  function onsession(s: FrameSession) {
    forget?.();
    forget = rt!.track(id, s);
  }

  async function disable() {
    await extensionsApi.setEnabled(id, false).catch(() => {});
    await rt?.refresh();
    src = null;
    problem = 'The extension is switched off.';
  }
</script>

<div class="view">
  {#if problem}
    <p class="problem" role="alert">{problem} <a href="/extensions">Go to Extensions</a></p>
  {:else if src && surface}
    {#if frameState === 'unresponsive'}
      <div class="bar" role="alert">
        {info?.name} is not responding.
        <button type="button" onclick={() => generation++}>Reload</button>
        <button type="button" onclick={disable}>Switch off</button>
      </div>
    {/if}
    {#key generation}
      <div class="frame"><HostFrame title={surface.title} {src} makeBroker={rt!.brokerFor(id)} onstate={(s) => (frameState = s)} {onsession} /></div>
    {/key}
  {:else}
    <p class="muted">Loading…</p>
  {/if}
</div>

<style>
  .view { flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .frame { flex: 1; min-height: 0; }
  .problem, .muted { padding: 1.5rem 2rem; }
  .muted { color: var(--muted); }
  .bar { background: var(--accent-soft); border-bottom: 1px solid var(--border); padding: 0.4rem 1rem; display: flex; gap: 0.6rem; align-items: center; }
  .bar button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.2rem 0.6rem; cursor: pointer; font: inherit; }
</style>
