// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { Matcher } from '$lib/mentions';
import type { MentionConfig } from '$lib/editor/extensions/mentions';

vi.mock('$lib/data', () => ({ data: { getAsset: vi.fn(async () => ({ alt_text: '' })) } }));
vi.mock('$lib/assets', () => ({ assetUrl: () => '' }));
import ReadView from './ReadView.svelte';
import { bookStyle } from '$lib/stores/bookStyle.svelte';
import src from './ReadView.svelte?raw';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

const doc = (...blocks: unknown[]) => JSON.stringify({ type: 'doc', content: blocks });
const para = (t: string, attrs?: Record<string, unknown>) => ({ type: 'paragraph', ...(attrs ? { attrs } : {}), content: [{ type: 'text', text: t }] });
const cfg = (enabled = true): MentionConfig => ({
  matcher: new Matcher([{ entryId: 'e1', alias: 'Mara', caseSensitive: false, ambiguous: false }]),
  entries: new Map([['e1', { name: 'Mara', type: 'character' as const }]]),
  enabled, filterEntryId: null
});
const settle = async () => { for (let i = 0; i < 5; i++) { await tick(); await Promise.resolve(); } flushSync(); };
async function render(props: Record<string, unknown>) {
  const onmention = vi.fn();
  app = mount(ReadView, { target: document.body, props: { content: doc(para('Hello Mara.')), mentions: cfg(), onmention, ...props } as never });
  await settle();
  return { onmention, root: document.querySelector('.reader') as HTMLElement };
}

describe('ReadView', () => {
  it('keeps the first paragraph default variable when bodyStyle has no trailing semicolon', async () => {
    bookStyle.paraDefaults = { indentFirst: 36 };
    try {
      const { root } = await render({ paged: true, bodyStyle: '--book-indent:1.5em' });
      const st = root.getAttribute('style')!;
      expect(st).toContain('--book-indent: 1.5em');
      expect(st).toContain('--para-indent-first: 36pt');
      expect(root.style.getPropertyValue('--book-indent').trim()).toBe('1.5em');
      expect(root.style.getPropertyValue('--para-indent-first').trim()).toBe('36pt');
    } finally { bookStyle.paraDefaults = null; }
  });

  it('sizes paged images from --page-text-h (source-level check; jsdom cannot compute it)', () => {
    expect(src).toMatch(/\.reader\.paged[^{]*wf-image img[^{]*\{[^}]*max-height:\s*var\(--page-text-h,\s*70vh\)/);
  });

  it('renders a paragraph own format inline', async () => {
    await render({ content: doc(para('Hi', { indentFirst: 36, spaceAfter: 12 })) });
    const p = document.querySelector('.prose p') as HTMLElement;
    expect(p.getAttribute('style')).toContain('text-indent: 36pt');
    expect(p.getAttribute('style')).toContain('margin-bottom: 12pt');
  });

  it('leaves unattributed paragraphs unstyled and puts bodyStyle on the root when paged', async () => {
    const { root } = await render({ content: doc(para('Hi')), paged: true, bodyStyle: '--book-indent:1.5em;--book-gap:0;' });
    expect(document.querySelector('.prose p')!.hasAttribute('style')).toBe(false);
    expect(root.getAttribute('style')).toContain('--book-indent: 1.5em');
  });

  it('shows the heading only when paged and non-empty', async () => {
    const { root } = await render({ paged: true, heading: 'Chapter 1. The Ferry' });
    const h = root.querySelector('h1')!;
    expect(h.textContent).toBe('Chapter 1. The Ferry');
    expect(h.compareDocumentPosition(root.querySelector('.prose')!) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    unmount(app!); document.body.innerHTML = '';
    expect((await render({ paged: false, heading: 'X' })).root.querySelector('h1')).toBeNull();
    unmount(app!); document.body.innerHTML = '';
    expect((await render({ paged: true, heading: '' })).root.querySelector('h1')).toBeNull();
  });

  it('highlights mentions and reports clicks', async () => {
    const { onmention } = await render({});
    const m = document.querySelector('.mention[data-entry-id="e1"]') as HTMLElement;
    expect(m).toBeTruthy();
    m.click();
    expect(onmention).toHaveBeenCalledWith('e1', m);
  });

  it('activates a focused mention with Enter and Space', async () => {
    const { onmention } = await render({});
    const m = document.querySelector('.mention[data-entry-id="e1"]') as HTMLElement;
    m.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    m.dispatchEvent(new KeyboardEvent('keydown', { key: ' ', bubbles: true }));
    expect(onmention).toHaveBeenCalledTimes(2);
  });

  it('draws no mentions when disabled', async () => {
    await render({ mentions: cfg(false) });
    expect(document.querySelector('.mention')).toBeNull();
  });
});
