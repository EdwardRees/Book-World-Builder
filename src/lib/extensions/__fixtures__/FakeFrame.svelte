<script lang="ts">
  /** Stands in for the real frame in tests: records what it was given, creates no iframe. */
  let { src, hidden = false }: { src: string; hidden?: boolean; [k: string]: unknown } = $props();
</script>

<div data-fake-frame data-src={src} data-hidden={String(hidden)}></div>
