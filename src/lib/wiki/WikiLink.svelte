<script lang="ts">
  import type { BodyContext } from './context';

  let { target, entryId = null, ctx }: { target: string; entryId?: string | null; ctx: BodyContext } = $props();

  const uid = $props.id();
  const link = $derived(ctx.resolveLink(target, entryId));
</script>

{#if link}
  <a class="wikilink" href={ctx.href(link.id, link.slug)} aria-describedby={ctx.describedBy(uid)}
     onmouseenter={(e) => ctx.onpreview(link, e.currentTarget, uid)}
     onmouseleave={() => ctx.onpreview(null, null, uid)}
     onfocus={(e) => ctx.onpreview(link, e.currentTarget, uid)}
     onblur={() => ctx.onpreview(null, null, uid)}>{target}</a>
{:else}
  <!-- Broken: dashed underline plus a visible "?" and spoken text, so it never relies on colour alone. -->
  <span class="wikilink broken" title="No entry called “{target}” yet">{target}<span class="mark" aria-hidden="true">?</span><span class="sr-only"> (broken link: no matching entry)</span></span>
{/if}

<style>
  .wikilink { color: var(--accent); text-decoration: underline; text-underline-offset: 0.15em; }
  .wikilink.broken { color: var(--muted); text-decoration: underline dashed; text-decoration-thickness: 1px; cursor: help; }
  .mark { font-size: 0.75em; vertical-align: super; margin-left: 0.1em; font-weight: 700; }
  .sr-only { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
</style>
