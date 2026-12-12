<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { Editor } from '@tiptap/core';
  import StarterKit from '@tiptap/starter-kit';
  import Typography from '@tiptap/extension-typography';
  import { SmallCaps } from '$lib/editor/extensions/smallCaps';
  import { SceneBreak } from '$lib/editor/extensions/sceneBreak';
  import { Image } from '$lib/editor/extensions/image';
  import { Letter } from '$lib/editor/extensions/letter';
  import { TextThreadBlock } from '$lib/editor/extensions/textThread';
  import { assetUrl } from '$lib/assets';
  import { data } from '$lib/data';
  import { bookStyle } from '$lib/stores/bookStyle.svelte';
  import { ParagraphFormat } from '$lib/editor/extensions/paragraphFormat';
  import { Mentions, setMentionConfig, type MentionConfig } from '$lib/editor/extensions/mentions';

  let {
    content,
    mentions,
    onmention,
    label = 'Chapter text (read only)',
    paged = false,
    bodyStyle = '',
    heading = null
  }: {
    content: string;
    mentions: MentionConfig;
    /** Called with the entry id when a highlighted mention is clicked or activated by keyboard. */
    onmention: (entryId: string, trigger: HTMLElement) => void;
    label?: string;
    /** Lay out for the page strip: no padding, width or height of its own; content flows into columns. */
    paged?: boolean;
    /** `bodyCss(layout)`; applied as the root style when paged. */
    bodyStyle?: string;
    /** Chapter title shown above the text when paged. */
    heading?: string | null;
  } = $props();

  /** Paged root style: the body custom properties then the book's paragraph defaults, joined safely. */
  const rootStyle = $derived(
    [paged ? bodyStyle : '', bookStyle.paraDefaultsCss].map((p) => p.trim().replace(/;+$/, '')).filter(Boolean).join('; ') || undefined
  );

  let el: HTMLDivElement;
  let editor = $state.raw<Editor>();

  function parse(json: string) {
    try {
      const d = JSON.parse(json);
      return d?.type === 'doc' ? d : { type: 'doc', content: [{ type: 'paragraph' }] };
    } catch {
      return { type: 'doc', content: [{ type: 'paragraph' }] };
    }
  }

  onMount(() => {
    editor = new Editor({
      element: el,
      editable: false,
      content: parse(content),
      extensions: [StarterKit.configure({ heading: { levels: [1, 2, 3] } }), Typography, SmallCaps,
        SceneBreak.configure({ getDefault: () => bookStyle.sceneBreak, resolveSrc: assetUrl }),
        Image.configure({ resolveSrc: assetUrl, resolveAlt: async (id) => (await data.getAsset(id)).alt_text }),
        Letter, ...TextThreadBlock, ParagraphFormat,
        Mentions],
      editorProps: { attributes: { class: 'prose', 'aria-label': label, 'aria-readonly': 'true' } }
    });
  });
  onDestroy(() => editor?.destroy());

  // Highlights follow the alias set / toggle / filter; the document is never touched.
  $effect(() => {
    void bookStyle.sceneBreak;
    editor?.storage.sceneBreak.refresh();
  });
  $effect(() => {
    if (editor && !editor.isDestroyed) setMentionConfig(editor.view, mentions);
  });

  function target(e: Event): HTMLElement | null {
    return (e.target as HTMLElement | null)?.closest<HTMLElement>('.mention[data-entry-id]') ?? null;
  }
  function click(e: MouseEvent) {
    const t = target(e);
    if (t) onmention(t.dataset.entryId!, t);
  }
  function keydown(e: KeyboardEvent) {
    if (e.key !== 'Enter' && e.key !== ' ') return;
    const t = target(e);
    if (!t) return;
    e.preventDefault();
    onmention(t.dataset.entryId!, t);
  }
</script>

<!-- Interaction is delegated to the focusable, role=button mention spans inside. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="reader" class:paged style={rootStyle} onclick={click} onkeydown={keydown}>
  {#if paged && heading}<h1 class="chapter-heading">{heading}</h1>{/if}
  <div bind:this={el}></div>
</div>

<style>
  .reader { padding: 2rem 1rem; }
  .reader :global(.prose) { max-width: 42rem; margin: 0 auto; outline: none; font-family: var(--font-prose); font-size: calc(var(--font-size-base) * 1.1); line-height: var(--line-height); }
  .reader :global(.prose p) { margin: 0 0 0.9em; }
  .reader :global(.scene-break) { text-align: center; margin: 1.5em 0; color: var(--muted); letter-spacing: 0.4em; }
  .reader :global(.scene-break-img) { max-height: 2.5em; max-width: 60%; vertical-align: middle; }
  /* A sized ornament: width is set inline (percent of the text width); height is capped at a third of the text height. */
  .reader :global(.scene-break-img.sized) { max-width: 100%; max-height: calc(var(--page-text-h, 100vh) / 3); height: auto; object-fit: contain; }
  .reader :global(.wf-image) { margin: 1.2em 0; text-align: center; }
  .reader :global(.wf-image img) { max-width: 100%; height: auto; border-radius: 2px; }
  .reader :global(.wf-image img:not([src])) { display: none; }
  .reader :global(.wf-image.broken)::before { content: 'Image unavailable'; display: block; padding: 1rem; border: 1px dashed var(--divider); color: var(--muted); font-size: 0.85rem; }
  .reader :global(.wf-image figcaption) { font-size: 0.85rem; color: var(--muted); margin-top: 0.3em; }
  .reader:not(.paged) :global(.prose > p) {
    margin: var(--para-space-before, 0) var(--para-indent-right, 0) var(--para-space-after, 0.9em) var(--para-indent-left, 0);
    text-indent: var(--para-indent-first, 0); line-height: var(--para-line-height, inherit); text-align: var(--para-align, start);
  }
  .reader.paged { padding: 0; }
  .reader.paged :global(.prose) { max-width: none; margin: 0; }
  .reader.paged :global(.prose > p) {
    margin: var(--para-space-before, 0) var(--para-indent-right, 0) var(--para-space-after, var(--book-gap, 0)) var(--para-indent-left, 0);
    text-indent: var(--para-indent-first, var(--book-indent, 0)); line-height: var(--para-line-height, inherit); text-align: var(--para-align, start);
  }
  .reader.paged :global(.prose) { font-family: inherit; font-size: inherit; line-height: inherit; }
  .chapter-heading { text-align: center; font-size: 1.8em; margin: 1em 0 1em; break-after: avoid; }
  .reader.paged :global(.wf-image img) { max-height: var(--page-text-h, 70vh); width: auto; object-fit: contain; }
  .reader.paged :global(.wf-image), .reader.paged :global(.letter), .reader.paged :global(.text-thread), .reader.paged :global(.scene-break) { break-inside: avoid; }
  .reader :global(.prose blockquote) { border-left: 3px solid var(--divider); margin-left: 0; padding-left: 1rem; color: var(--muted); }

  /* Custom blocks (letters, text threads); colours come from the theme variables. */
  .reader :global(.letter) { margin: 1.2em 0; padding: 0.9em 1.4em 0.3em; margin-left: 2rem; margin-right: 2rem; background: var(--surface); border: 1px solid var(--divider); border-left: 4px solid var(--accent); border-radius: 3px; }
  .reader :global(.letter p) { text-indent: 0; }
  .reader :global(.text-thread) { margin: 1.2em 0; display: flex; flex-direction: column; gap: 0.5rem; font-family: var(--font-ui, inherit); font-size: 0.95em; line-height: 1.4; }
  .reader :global(.thread-message) { max-width: 75%; padding: 0.4rem 0.8rem; border-radius: 14px; background: var(--surface); border: 1px solid var(--divider); align-self: flex-start; }
  .reader :global(.thread-message[data-side='right']) { align-self: flex-end; background: var(--accent-soft); border-color: var(--accent); }
  .reader :global(.thread-sender) { font-weight: 700; font-size: 0.8em; color: var(--muted); min-height: 1.2em; }
  .reader :global(.thread-body) { min-height: 1.4em; }

  /* Type groups differ by underline style as well as colour. */
  .reader :global(.mention) { cursor: pointer; text-decoration-line: underline; text-decoration-thickness: 2px; text-underline-offset: 0.2em; border-radius: 2px; }
  .reader :global(.mention[data-type='character']) { text-decoration-style: solid; text-decoration-color: var(--m-character); background: color-mix(in srgb, var(--m-character) 14%, transparent); }
  .reader :global(.mention[data-type='place']) { text-decoration-style: dotted; text-decoration-color: var(--m-place); background: color-mix(in srgb, var(--m-place) 14%, transparent); }
  .reader :global(.mention[data-type='faction']),
  .reader :global(.mention[data-type='family']) { text-decoration-style: dashed; text-decoration-color: var(--m-group); background: color-mix(in srgb, var(--m-group) 14%, transparent); }
  .reader :global(.mention[data-type='item']),
  .reader :global(.mention[data-type='event']),
  .reader :global(.mention[data-type='concept']),
  .reader :global(.mention[data-type='system']),
  .reader :global(.mention[data-type='other']) { text-decoration-style: double; text-decoration-color: var(--m-thing); background: color-mix(in srgb, var(--m-thing) 14%, transparent); }
  .reader :global(.mention:hover) { background: var(--accent-soft); }
  .reader :global(.mention-ambiguous) { outline: 1px dashed var(--m-ambiguous); outline-offset: 1px; border-radius: 2px; }
</style>
