<script lang="ts">
  /**
   * The sandboxed iframe for one extension. `sandbox="allow-scripts"` and nothing else, so the frame has an opaque
   * origin: no cookies, no storage, no top navigation, no popups, no forms. All behaviour lives in `FrameSession`.
   *
   * The frame is created once and never moved in the DOM (re-parenting reloads it). It is hidden with
   * `visibility:hidden` only: `display:none` is throttled on Windows and off-screen positioning throttles everywhere.
   * Desktop only; nothing in the web build imports this file.
   */
  import { onDestroy, onMount } from 'svelte';
  import { FrameSession, type SessionOptions, type SessionState } from './session';

  let { title, src, hidden = false, makeBroker, onstate, onsession }: {
    title: string;
    src: string;
    hidden?: boolean;
    makeBroker: SessionOptions['makeBroker'];
    onstate?: (s: SessionState) => void;
    /** Hands the parent the session so it can send events (changes, theme) and close it. */
    onsession?: (s: FrameSession) => void;
  } = $props();

  let frame: HTMLIFrameElement | undefined = $state();
  let session: FrameSession | undefined;

  function onmessage(e: MessageEvent) {
    session?.onWindowMessage({ source: e.source, origin: e.origin, data: e.data });
  }

  onMount(() => {
    session = new FrameSession({
      frameWindow: () => frame?.contentWindow ?? null,
      makeBroker,
      onState: (s) => onstate?.(s),
      createChannel: () => new MessageChannel() as never,
      setInterval: (fn, ms) => window.setInterval(fn, ms),
      clearInterval: (h) => window.clearInterval(h as number),
    });
    onsession?.(session);
    window.addEventListener('message', onmessage);
  });

  onDestroy(() => {
    if (typeof window !== 'undefined') window.removeEventListener('message', onmessage);
    session?.close();
  });
</script>

<!-- No load handler: the frame's hello arrives before its load event. A reloaded frame says hello again, and the session
     replaces its port (only for that same window). -->
<iframe
  bind:this={frame}
  {title}
  {src}
  sandbox="allow-scripts"
  referrerpolicy="no-referrer"
  allow=""
  class:hidden
></iframe>

<style>
  iframe { width: 100%; height: 100%; border: 0; display: block; background: transparent; }
  iframe.hidden { visibility: hidden; }
</style>
