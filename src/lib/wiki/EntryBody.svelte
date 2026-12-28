<script lang="ts">
  /**
   * The entry's wiki text, read-only. Wiki links are real links; hovering or focusing one shows a preview card
   * (name, type, summary). The card stays while the pointer is over it, and Escape dismisses it.
   */
  import DocNode from './DocNode.svelte';
  import { externalHref } from './external';
  import { inTauri } from '$lib/env';
  import { typeLabel } from '$lib/world';
  import type { BodyContext } from './context';
  import type { ResolvedLink } from './links';
  import type { TipTapNode } from '$lib/types';
  import type { EntryType } from '$lib/types';

  let {
    body,
    resolveLink,
    href,
    resolveImage,
    label = 'Wiki text',
    empty = null
  }: {
    /** TipTap JSON (serialized) */
    body: string;
    resolveLink: BodyContext['resolveLink'];
    href: BodyContext['href'];
    resolveImage?: BodyContext['resolveImage'];
    label?: string;
    /** Shown when the body has no content; null shows nothing. */
    empty?: string | null;
  } = $props();

  const uid = $props.id();
  const cardId = `${uid}-preview`;

  const doc = $derived.by((): TipTapNode | null => {
    try {
      const d = JSON.parse(body);
      return d?.type === 'doc' ? d : null;
    } catch {
      return null;
    }
  });
  const hasContent = $derived(
    !!doc?.content?.some((n) => n.type !== 'paragraph' || (n.content?.length ?? 0) > 0)
  );

  let wrap: HTMLDivElement | undefined = $state();
  let preview = $state<{ link: ResolvedLink; top: number; left: number; uid: string } | null>(null);
  let hideTimer: ReturnType<typeof setTimeout> | null = null;

  function cancelHide() {
    if (hideTimer) clearTimeout(hideTimer);
    hideTimer = null;
  }

  function onpreview(link: ResolvedLink | null, el: HTMLElement | null, linkUid: string) {
    cancelHide();
    if (link && el && wrap) {
      const w = wrap.getBoundingClientRect();
      const r = el.getBoundingClientRect();
      preview = { link, uid: linkUid, top: r.bottom - w.top + 6, left: Math.max(0, Math.min(r.left - w.left, w.width - 280)) };
    } else if (preview?.uid === linkUid) {
      // a short grace period lets the pointer travel from the link onto the card
      hideTimer = setTimeout(() => (preview = null), 180);
    }
  }

  function key(e: KeyboardEvent) {
    if (e.key === 'Escape' && preview) {
      preview = null;
      cancelHide();
    }
  }

  const ctx: BodyContext = {
    resolveLink: (t, id) => resolveLink(t, id),
    href: (id, slug) => href(id, slug),
    get resolveImage() { return resolveImage; },
    onpreview,
    describedBy: (u) => (preview?.uid === u ? cardId : undefined)
  };

  // In the desktop app a link to a web page opens in the person's browser: the app's own window may never navigate
  // away. The browser version keeps the plain link. The compile-time flag drops this from the web build.
  function onclick(e: MouseEvent) {
    if (!(__WF_DESKTOP__ && inTauri)) return;
    const url = externalHref(e.target);
    if (!url) return;
    e.preventDefault();
    void import('@tauri-apps/plugin-opener').then((m) => m.openUrl(url)).catch(() => {});
  }
</script>

<svelte:window onkeydown={key} />


<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<div class="body" bind:this={wrap} role="region" aria-label={label} {onclick}>
  {#if doc && hasContent}
    <DocNode node={doc} {ctx} />
  {:else if empty}
    <p class="empty">{empty}</p>
  {/if}

  {#if preview}
    <div class="card" id={cardId} role="tooltip" style="top: {preview.top}px; left: {preview.left}px"
         onmouseenter={cancelHide} onmouseleave={() => (preview = null)}>
      <strong>{preview.link.name}</strong>
      <span class="type">{typeLabel(preview.link.type as EntryType)}</span>
      <p>{preview.link.summary || 'No summary yet.'}</p>
    </div>
  {/if}
</div>

<style>
  .body { position: relative; font-family: var(--font-prose); line-height: 1.6; max-width: 42rem; }
  .empty { color: var(--muted); font-style: italic; font-family: var(--font-ui); }
  .card { position: absolute; z-index: 20; width: 17.5rem; padding: calc(0.6rem * var(--density)) calc(0.75rem * var(--density)); background: var(--bg); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); box-shadow: 0 6px 18px rgb(0 0 0 / 0.18); font-family: var(--font-ui); font-size: 0.9rem; line-height: 1.4; }
  .card p { margin: 0.3rem 0 0; color: var(--fg); }
  .type { margin-left: 0.4rem; font-size: 0.75rem; color: var(--muted); text-transform: uppercase; letter-spacing: 0.04em; }
</style>
