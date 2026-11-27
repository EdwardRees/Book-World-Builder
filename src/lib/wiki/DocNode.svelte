<script lang="ts">
  /**
   * Renders one node of a TipTap/ProseMirror JSON document as plain HTML (no editor, no scripts beyond the
   * link-preview callbacks), so the same markup can be produced for the V2 static export.
   * Supported: paragraphs, headings (shifted down one level under the page title), lists, quotes, code,
   * rules, scene breaks, letters, text threads, images, bold/italic/strike/code/link/small-caps marks, and wiki links
   * (`wikiLink` nodes and plain `[[text]]`).
   */
  import DocNode from './DocNode.svelte';
  import WikiLink from './WikiLink.svelte';
  import DocImage from './DocImage.svelte';
  import { splitTextLinks, type TextPart } from './links';
  import type { BodyContext } from './context';
  import type { TipTapNode } from '$lib/types';

  let { node, ctx }: { node: TipTapNode; ctx: BodyContext } = $props();

  type Mark = { type: string; attrs?: Record<string, unknown> };
  const kids = $derived(node.content ?? []);
  const marks = $derived((node.marks ?? []) as Mark[]);
  const parts = $derived(node.type === 'text' ? splitTextLinks(node.text ?? '') : []);
  const level = $derived(Math.min(6, Number(node.attrs?.level ?? 1) + 1));
  const safeHref = (h: unknown) => (typeof h === 'string' && /^(https?:|mailto:|\/|#)/i.test(h) ? h : null);
</script>

{#snippet leaf(part: TextPart)}
  {#if 'link' in part}<WikiLink target={part.link} {ctx} />{:else}{part.text}{/if}
{/snippet}

{#snippet styled(part: TextPart, i: number)}
  {#if i >= marks.length}
    {@render leaf(part)}
  {:else if marks[i].type === 'bold'}<strong>{@render styled(part, i + 1)}</strong>
  {:else if marks[i].type === 'italic'}<em>{@render styled(part, i + 1)}</em>
  {:else if marks[i].type === 'strike'}<s>{@render styled(part, i + 1)}</s>
  {:else if marks[i].type === 'code'}<code>{@render styled(part, i + 1)}</code>
  {:else if marks[i].type === 'smallCaps'}<span class="small-caps">{@render styled(part, i + 1)}</span>
  {:else if marks[i].type === 'link' && safeHref(marks[i].attrs?.href)}
    <a href={safeHref(marks[i].attrs?.href)} rel="noopener noreferrer">{@render styled(part, i + 1)}</a>
  {:else}{@render styled(part, i + 1)}{/if}
{/snippet}

{#snippet inner()}{#each kids as k}<DocNode node={k} {ctx} />{/each}{/snippet}

{#if node.type === 'text'}
  {#each parts as part}{@render styled(part, 0)}{/each}
{:else if node.type === 'doc'}{@render inner()}
{:else if node.type === 'paragraph'}<p>{@render inner()}</p>
{:else if node.type === 'heading'}<svelte:element this={`h${level}`}>{@render inner()}</svelte:element>
{:else if node.type === 'bulletList'}<ul>{@render inner()}</ul>
{:else if node.type === 'orderedList'}<ol start={Number(node.attrs?.start ?? 1)}>{@render inner()}</ol>
{:else if node.type === 'listItem'}<li>{@render inner()}</li>
{:else if node.type === 'blockquote'}<blockquote>{@render inner()}</blockquote>
{:else if node.type === 'codeBlock'}<pre><code>{@render inner()}</code></pre>
{:else if node.type === 'horizontalRule'}<hr />
{:else if node.type === 'sceneBreak'}<div class="scene-break" role="separator">* * *</div>
{:else if node.type === 'letter'}<div class="letter" role="group" aria-label="Letter">{@render inner()}</div>
{:else if node.type === 'textThread'}<div class="text-thread" role="group" aria-label="Text thread">{@render inner()}</div>
{:else if node.type === 'textMessage'}<div class="thread-message" data-side={node.attrs?.side === 'right' ? 'right' : 'left'}>{@render inner()}</div>
{:else if node.type === 'textSender'}<div class="thread-sender">{@render inner()}</div>
{:else if node.type === 'textBody'}<div class="thread-body">{@render inner()}</div>
{:else if node.type === 'hardBreak'}<br />
{:else if node.type === 'wikiLink'}
  <WikiLink target={String(node.attrs?.target ?? '')} entryId={typeof node.attrs?.entryId === 'string' ? node.attrs.entryId : null} {ctx} />
{:else if node.type === 'image' && typeof node.attrs?.assetId === 'string'}
  <DocImage assetId={node.attrs.assetId} alt={String(node.attrs?.alt ?? '')} caption={String(node.attrs?.caption ?? '')} {ctx} />
{:else}{@render inner()}{/if}

<style>
  .small-caps { font-variant-caps: small-caps; }
  .scene-break { text-align: center; letter-spacing: 0.5em; margin: 1.25rem 0; color: var(--muted); }
  blockquote { margin: 0.75rem 0; padding-left: 1rem; border-left: 3px solid var(--divider); color: var(--muted); }
  .letter { margin: 1rem 2rem; padding: 0.6rem 1.2rem 0.1rem; background: var(--surface); border: 1px solid var(--divider); border-left: 4px solid var(--accent); border-radius: 3px; }
  .text-thread { margin: 1rem 0; display: flex; flex-direction: column; gap: 0.5rem; }
  .thread-message { max-width: 75%; padding: 0.4rem 0.8rem; border-radius: 14px; background: var(--surface); border: 1px solid var(--divider); align-self: flex-start; }
  .thread-message[data-side='right'] { align-self: flex-end; background: var(--accent-soft); border-color: var(--accent); }
  .thread-sender { font-weight: 700; font-size: 0.8em; color: var(--muted); }
  pre { background: var(--surface); padding: 0.6rem 0.8rem; border-radius: var(--radius); overflow: auto; }
  code { font-family: ui-monospace, Menlo, Consolas, monospace; font-size: 0.9em; }
  a { color: var(--accent); }
</style>
