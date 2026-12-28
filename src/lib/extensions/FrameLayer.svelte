<script lang="ts">
  /**
   * Every extension frame, in one place. Frames are siblings here and never children of the panel or page that shows
   * them, so showing, hiding and navigating never reloads one. A frame is destroyed only when its extension is switched
   * off, removed, or no longer allowed to show UI. Desktop only; mounted once by the app layout.
   */
  import { onMount } from 'svelte';
  import FramePlot from './FramePlot.svelte';
  import HostFrame from './host-frame.svelte';
  import { frames } from './frames.svelte';
  import { getRuntime } from './instance';
  import type { ExtensionRuntime } from './runtime';
  import type { FrameSession } from './session';
  import type { ExtensionInfo, Surface } from './types';

  let rt = $state<ExtensionRuntime | null>(null);
  let enabled = $state<ExtensionInfo[]>([]);
  const forgets = new Map<string, () => void>();

  /** Frames that may exist now: an enabled extension that may show UI, and a surface it declares. */
  const known = $derived(
    new Map<string, { ext: ExtensionInfo; surface: Surface }>(
      enabled.filter((e) => e.grants.some((g) => g.permission === 'ui')).flatMap((e) => e.manifest.contributes.surfaces.map((s) => [`${e.id}/${s.id}`, { ext: e, surface: s }] as const)),
    ),
  );

  function forget(k: string) {
    forgets.get(k)?.();
    forgets.delete(k);
  }

  onMount(() => {
    let live = true;
    let off = () => {};
    void getRuntime().then(async (r) => {
      if (!live) return;
      rt = r;
      off = r.subscribe(() => (enabled = r.enabled()));
      await r.refresh();
      enabled = r.enabled();
    });
    return () => {
      live = false;
      off();
      for (const k of [...forgets.keys()]) forget(k);
      frames.reset();
    };
  });

  // A frame whose extension was switched off, removed or stripped of `ui` is torn down.
  $effect(() => {
    if (!rt) return;
    for (const k of frames.alive) {
      if (!known.has(k)) {
        forget(k);
        frames.drop(k);
      }
    }
  });

  function track(key: string, extId: string, s: FrameSession) {
    forget(key);
    if (rt) forgets.set(key, rt.track(extId, s));
  }
</script>

{#each frames.alive as key (key)}
  {@const k = known.get(key)}
  {#if k && rt && frames.urls[key]}
    {#key frames.generation[key] ?? 0}
      <FramePlot slot={frames.slots[key] ?? null}>
        <HostFrame title={k.surface.title} src={frames.urls[key]} hidden={!frames.slots[key]} makeBroker={rt.brokerFor(k.ext.id)} onstate={(s) => (frames.states[key] = s)} onsession={(s) => track(key, k.ext.id, s)} />
      </FramePlot>
    {/key}
  {/if}
{/each}
