// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import EReaderPreview from './EReaderPreview.svelte';
import type { EpubPreviewPage } from '$lib/types';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const pages: EpubPreviewPage[] = [
  { id: 'a', kind: 'title', title: 'Title Page', html: '<h1>The Tide</h1>' },
  { id: 'b', kind: 'chapter', title: 'Chapter 1', html: '<p>One &amp; only</p>' },
  { id: 'c', kind: 'chapter', title: 'Chapter 2', html: '<p>Two</p>' }
];
const show = (p = pages, extra = {}) => { app = mount(EReaderPreview, { target: document.body, props: { pages: p, css: 'p{margin:0}', ...extra } }); flushSync(); };
const btn = (t: string) => [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent!.trim() === t || b.getAttribute('aria-label') === t)!;
const frame = () => document.querySelector<HTMLIFrameElement>('[data-testid="reader-frame"]')!;
const click = (el: HTMLElement) => { el.click(); flushSync(); };

describe('EReaderPreview', () => {
  it('renders the first page in a sandboxed iframe without scripts', () => {
    show();
    expect(frame().getAttribute('sandbox')).toBe('');
    const d = frame().getAttribute('srcdoc')!;
    expect(d).toContain('<h1>The Tide</h1>');
    expect(d).toContain('p{margin:0}');
    expect(d).toContain("default-src 'none'");
    expect(document.querySelector('[data-testid="position"]')!.textContent).toContain('1 of 3');
  });

  it('moves between pages and disables the ends', () => {
    show();
    expect(btn('Previous').disabled).toBe(true);
    click(btn('Next'));
    expect(frame().getAttribute('srcdoc')).toContain('One &amp; only');
    click(btn('Next'));
    expect(btn('Next').disabled).toBe(true);
    expect(document.querySelector('[data-testid="position"]')!.textContent).toContain('Chapter 2 (3 of 3)');
    click(btn('Previous'));
    expect(frame().getAttribute('srcdoc')).toContain('One &amp; only');
  });

  it('changes font size within limits', () => {
    show();
    expect(document.querySelector('[data-testid="font-size"]')!.textContent).toBe('100%');
    click(btn('Larger text'));
    expect(document.querySelector('[data-testid="font-size"]')!.textContent).toBe('115%');
    expect(frame().getAttribute('srcdoc')).toContain('font-size: 115%');
    for (let i = 0; i < 10; i++) click(btn('Smaller text'));
    expect(document.querySelector('[data-testid="font-size"]')!.textContent).toBe('80%');
    expect(btn('Smaller text').disabled).toBe(true);
  });

  it('switches theme with aria-pressed state', () => {
    show();
    expect(btn('Light').getAttribute('aria-pressed')).toBe('true');
    click(btn('Sepia'));
    expect(btn('Sepia').getAttribute('aria-pressed')).toBe('true');
    expect(frame().getAttribute('srcdoc')).toContain('#f4ecd8');
    click(btn('Dark'));
    expect(frame().getAttribute('srcdoc')).toContain('#121212');
    expect(btn('Light').getAttribute('aria-pressed')).toBe('false');
  });

  it('supports arrow keys on the controls', () => {
    show();
    const next = btn('Next');
    next.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
    flushSync();
    expect(document.querySelector('[data-testid="position"]')!.textContent).toContain('2 of 3');
    next.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true }));
    flushSync();
    expect(document.querySelector('[data-testid="position"]')!.textContent).toContain('1 of 3');
  });

  it('starts at the given page and handles an empty list', () => {
    show(pages, { startIndex: 2 });
    expect(document.querySelector('[data-testid="position"]')!.textContent).toContain('3 of 3');
    unmount(app!);
    document.body.innerHTML = '';
    show([]);
    expect(document.querySelector('iframe')).toBeNull();
    expect(document.body.textContent).toContain('Nothing to preview');
  });

  it('never puts page HTML in a script-capable context', () => {
    show([{ id: 'x', kind: 'chapter', title: 'X', html: '<p>safe</p>' }]);
    expect(frame().getAttribute('sandbox')).toBe('');
    expect(document.querySelector('script')).toBeNull();
  });
});
