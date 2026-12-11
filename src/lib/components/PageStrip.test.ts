// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import PageStrip from './PageStrip.svelte';
import { reactive } from '$lib/testing/reactive.svelte';
import { pageStride, scrollForPage, type ReaderGeometry } from '$lib/readerPages';

const g: ReaderGeometry = { pageW: 400, pageH: 600, side: 50, top: 60, bottom: 60, textW: 300, textH: 480, gap: 100 };
const S = pageStride(g); // 400
/** scrollWidth of a text box holding `n` columns. */
const widthFor = (n: number) => n * g.textW + (n - 1) * g.gap;

let observers: { cb: ResizeObserverCallback; targets: Element[] }[] = [];
class FakeResizeObserver {
  entry: { cb: ResizeObserverCallback; targets: Element[] };
  constructor(cb: ResizeObserverCallback) { this.entry = { cb, targets: [] }; observers.push(this.entry); }
  observe(el: Element) { this.entry.targets.push(el); }
  unobserve() {}
  disconnect() { this.entry.targets = []; }
}

let app: ReturnType<typeof mount> | undefined;
let state: { page: number; pages: number; zoom: number; geometry: ReaderGeometry };

// jsdom has no layout: the text box reports a scrollWidth for `columns` columns, and the region (the scroll
// viewport) keeps its scrollLeft in `scrollPos`, recording every write.
let columns = 0;
let scrollPos = 0;
let scrollWrites: number[] = [];
const isText = (el: HTMLElement) => el.dataset.testid === 'page-text';
const isViewport = (el: HTMLElement) => el.getAttribute('role') === 'region';
const ownScrollWidth = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollWidth');
const ownScrollLeft = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollLeft');

beforeEach(() => {
  observers = [];
  columns = 0; scrollPos = 0; scrollWrites = [];
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => { cb(0); return 1; });
  vi.stubGlobal('cancelAnimationFrame', () => {});
  Object.defineProperty(HTMLElement.prototype, 'scrollWidth', {
    configurable: true, get(this: HTMLElement) { return isText(this) && columns > 0 ? widthFor(columns) : 0; }
  });
  Object.defineProperty(HTMLElement.prototype, 'scrollLeft', {
    configurable: true,
    get(this: HTMLElement) { return isViewport(this) ? scrollPos : 0; },
    set(this: HTMLElement, v: number) { if (isViewport(this)) { scrollPos = v; scrollWrites.push(v); } }
  });
});
afterEach(() => {
  if (app) unmount(app);
  app = undefined;
  document.body.innerHTML = '';
  vi.unstubAllGlobals();
  for (const [name, d] of [['scrollWidth', ownScrollWidth], ['scrollLeft', ownScrollLeft]] as const) {
    if (d) Object.defineProperty(HTMLElement.prototype, name, d);
    else delete (HTMLElement.prototype as unknown as Record<string, unknown>)[name];
  }
});

const children = createRawSnippet(() => ({ render: () => '<div class="content"><p>Words</p></div>' }));

function show(props: Partial<{ zoom: number; page: number; label: string }> = {}) {
  state = reactive({ page: props.page ?? 0, pages: 1, zoom: props.zoom ?? 100, geometry: g });
  app = mount(PageStrip, {
    target: document.body,
    props: {
      get geometry() { return state.geometry; }, get zoom() { return state.zoom; }, label: props.label ?? 'Chapter pages', children,
      get page() { return state.page; }, set page(v: number) { state.page = v; },
      get pages() { return state.pages; }, set pages(v: number) { state.pages = v; }
    }
  });
  flushSync();
}

const region = () => document.querySelector<HTMLElement>('[role="region"]')!;
const textBox = () => document.querySelector<HTMLElement>('[data-testid="page-text"]')!;
const indicator = () => document.querySelector<HTMLElement>('[data-testid="page-indicator"]')!;
const btn = (l: string) => [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.getAttribute('aria-label') === l)!;

function recount() {
  for (const o of observers) o.cb([], o as unknown as ResizeObserver);
  flushSync();
}
function layout(n: number) { columns = n; recount(); }
const key = (k: string, target: Element = region()) => { target.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true })); flushSync(); };

describe('PageStrip', () => {
  it('is a focusable, labelled region with a polite live page indicator', () => {
    show({ label: 'Pages of Chapter 1' });
    expect(region().getAttribute('aria-label')).toBe('Pages of Chapter 1');
    expect(region().getAttribute('tabindex')).toBe('0');
    expect(indicator().getAttribute('aria-live')).toBe('polite');
    expect(textBox().querySelector('.content')!.textContent).toBe('Words');
  });

  it('counts pages from the text box scrollWidth and reports them', () => {
    show();
    layout(3);
    expect(indicator().textContent!.trim()).toBe('Page 1 of 3');
    expect(state.pages).toBe(3);
    expect(btn('Previous page').disabled).toBe(true);
    expect(btn('Next page').disabled).toBe(false);
  });

  it('turns pages with the buttons, scrolling the viewport, and disables Next on the last page', () => {
    show();
    layout(3);
    btn('Next page').click(); flushSync();
    expect(indicator().textContent!.trim()).toBe('Page 2 of 3');
    expect(state.page).toBe(1);
    expect(scrollPos).toBe(scrollForPage(1, g));
    btn('Next page').click(); flushSync();
    expect(indicator().textContent!.trim()).toBe('Page 3 of 3');
    expect(btn('Next page').disabled).toBe(true);
    expect(btn('Previous page').disabled).toBe(false);
    btn('Previous page').click(); flushSync();
    expect(state.page).toBe(1);
    expect(scrollPos).toBe(S);
  });

  it('scrolls in scaled pixels at zoom 150', () => {
    show({ zoom: 150 });
    layout(3);
    btn('Next page').click(); flushSync();
    expect(scrollPos).toBeCloseTo(scrollForPage(1, g) * 1.5);
    // a user scroll in scaled pixels maps back to the nearest page
    scrollPos = 2 * S * 1.5 - 10;
    region().dispatchEvent(new Event('scroll')); flushSync();
    expect(state.page).toBe(2);
    expect(indicator().textContent!.trim()).toBe('Page 3 of 3');
  });

  it('keeps the current page in view when the zoom changes', () => {
    show();
    layout(3);
    btn('Next page').click(); flushSync();
    expect(scrollPos).toBe(S);
    state.zoom = 150; flushSync();
    expect(state.page).toBe(1);
    expect(scrollPos).toBeCloseTo(S * 1.5);
  });

  it('recounts when the geometry changes', () => {
    show();
    layout(3); // 1100px of columns
    state.geometry = { ...g, pageW: 200, side: 30, textW: 140, gap: 60 }; flushSync();
    expect(state.pages).toBe(6);
  });

  it('turns pages with the keyboard on the region', () => {
    show();
    layout(4);
    key('ArrowRight'); expect(state.page).toBe(1);
    key('PageDown'); expect(state.page).toBe(2);
    key('ArrowLeft'); expect(state.page).toBe(1);
    key('PageUp'); expect(state.page).toBe(0);
    key('End'); expect(state.page).toBe(3);
    expect(scrollPos).toBe(3 * S);
    key('ArrowRight'); expect(state.page).toBe(3);
    key('Home'); expect(state.page).toBe(0);
    key('ArrowLeft'); expect(state.page).toBe(0);
  });

  it('prevents the default action for handled keys only', () => {
    show();
    layout(2);
    const e = new KeyboardEvent('keydown', { key: 'PageDown', bubbles: true, cancelable: true });
    region().dispatchEvent(e);
    expect(e.defaultPrevented).toBe(true);
    const other = new KeyboardEvent('keydown', { key: 'a', bubbles: true, cancelable: true });
    region().dispatchEvent(other);
    expect(other.defaultPrevented).toBe(false);
  });

  it('ignores keys typed inside the content (they belong to the editor)', () => {
    show();
    layout(3);
    key('ArrowRight', textBox().querySelector('p')!);
    key('End', textBox().querySelector('p')!);
    expect(state.page).toBe(0);
  });

  it('updates the page from a user scroll without scrolling back', () => {
    show();
    layout(3);
    scrollWrites = [];
    scrollPos = 1.4 * S; // mid-gesture, nearest page is 1
    region().dispatchEvent(new Event('scroll')); flushSync();
    expect(state.page).toBe(1);
    expect(indicator().textContent!.trim()).toBe('Page 2 of 3');
    expect(scrollWrites).toEqual([]);
  });

  it('clamps the page when the count shrinks', () => {
    show();
    layout(3);
    key('End');
    expect(state.page).toBe(2);
    layout(1);
    expect(state.page).toBe(0);
    expect(state.pages).toBe(1);
    expect(indicator().textContent!.trim()).toBe('Page 1 of 1');
    expect(btn('Next page').disabled).toBe(true);
  });

  it('shows Page 1 of 1 with both buttons disabled for empty content', () => {
    show();
    layout(0);
    expect(indicator().textContent!.trim()).toBe('Page 1 of 1');
    expect(btn('Previous page').disabled).toBe(true);
    expect(btn('Next page').disabled).toBe(true);
  });

  it('recounts when fonts finish loading', async () => {
    let done!: () => void;
    const ready = new Promise<void>((r) => { done = r; });
    Object.defineProperty(document, 'fonts', { configurable: true, value: { ready } });
    try {
      show();
      columns = 5;
      done();
      await ready; await Promise.resolve(); flushSync();
      expect(indicator().textContent!.trim()).toBe('Page 1 of 5');
    } finally {
      delete (document as unknown as { fonts?: unknown }).fonts;
    }
  });

  it('starts on a bound page and scrolls to it', () => {
    columns = 3;
    show({ page: 2 });
    expect(state.page).toBe(2);
    expect(scrollPos).toBe(2 * S);
    expect(indicator().textContent!.trim()).toBe('Page 3 of 3');
  });

  it('clamps a bound page beyond the end', () => {
    columns = 3;
    show({ page: 7 });
    expect(state.page).toBe(2);
    expect(indicator().textContent!.trim()).toBe('Page 3 of 3');
  });

  it('works without ResizeObserver or document.fonts', () => {
    vi.stubGlobal('ResizeObserver', undefined);
    show();
    expect(indicator().textContent!.trim()).toBe('Page 1 of 1');
  });

  it('draws the sheets in the theme page colour', () => {
    show();
    const strip = document.querySelector<HTMLElement>('[data-testid="page-sheets"]')!;
    expect(strip.getAttribute('style')).toContain('var(--bg)');
    expect(strip.getAttribute('style')).toContain('scale(1)');
  });
});
