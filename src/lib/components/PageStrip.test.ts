// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createRawSnippet, flushSync, mount, unmount } from 'svelte';
import PageStrip from './PageStrip.svelte';
import pageStripSource from './PageStrip.svelte?raw';
import { reactive } from '$lib/testing/reactive.svelte';
import { pageStride, scrollForPage, type ReaderGeometry } from '$lib/readerPages';

const g: ReaderGeometry = { pageW: 400, pageH: 600, side: 50, top: 60, bottom: 60, textW: 300, textH: 480, gap: 100 };
const S = pageStride(g); // 400
/** scrollWidth of a text box holding `n` columns. */
const widthFor = (n: number) => n * g.textW + (n - 1) * g.gap;

type Entry = { cb: ResizeObserverCallback; targets: Element[]; disconnected: boolean };
let observers: Entry[] = [];
class FakeResizeObserver {
  entry: Entry;
  constructor(cb: ResizeObserverCallback) { this.entry = { cb, targets: [], disconnected: false }; observers.push(this.entry); }
  observe(el: Element) { this.entry.targets.push(el); }
  unobserve() {}
  disconnect() { this.entry.targets = []; this.entry.disconnected = true; }
}

// Animation frames run at once unless a test queues them (`syncFrames = false`) and runs them with runFrames().
let syncFrames = true;
let frames: FrameRequestCallback[] = [];
function runFrames() {
  while (frames.length) frames.shift()!(0);
  flushSync();
}

let app: ReturnType<typeof mount> | undefined;
let state: { page: number; pages: number; zoom: number; geometry: ReaderGeometry };

// jsdom has no layout: the text box reports a scrollWidth for `columns` columns, and the region (the scroll
// viewport) keeps its scrollLeft in `scrollPos`, recording every write.
let columns = 0;
let scrollPos = 0;
let scrollWrites: number[] = [];
let viewportWidth = 0;
const isText = (el: HTMLElement) => el.dataset.testid === 'page-text';
const isViewport = (el: HTMLElement) => el.getAttribute('role') === 'region';
const ownScrollWidth = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollWidth');
const ownScrollLeft = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollLeft');
const ownClientWidth = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'clientWidth');

beforeEach(() => {
  observers = [];
  columns = 0; scrollPos = 0; scrollWrites = []; viewportWidth = 0; syncFrames = true; frames = [];
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => { if (syncFrames) cb(0); else frames.push(cb); return 1; });
  vi.stubGlobal('cancelAnimationFrame', () => {});
  Object.defineProperty(HTMLElement.prototype, 'scrollWidth', {
    configurable: true, get(this: HTMLElement) {
      // Like a browser: a rendered text box is never narrower than its own width, even when empty.
      return isText(this) ? Math.max(g.textW, columns > 0 ? widthFor(columns) : 0) : 0;
    }
  });
  Object.defineProperty(HTMLElement.prototype, 'clientWidth', {
    configurable: true, get(this: HTMLElement) { return isViewport(this) ? viewportWidth : 0; }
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
  for (const [name, d] of [['scrollWidth', ownScrollWidth], ['scrollLeft', ownScrollLeft], ['clientWidth', ownClientWidth]] as const) {
    if (d) Object.defineProperty(HTMLElement.prototype, name, d);
    else delete (HTMLElement.prototype as unknown as Record<string, unknown>)[name];
  }
  delete (document as unknown as { fonts?: unknown }).fonts;
});

const children = createRawSnippet(() => ({
  render: () =>
    '<div class="content"><p>Words <span role="button" tabindex="0" class="mention">Ann</span></p>' +
    '<input aria-label="field"><div contenteditable="true" class="note">x</div></div>'
}));

function show(props: Partial<{ zoom: number; page: number; label: string; empty: boolean }> = {}) {
  state = reactive({ page: props.page ?? 0, pages: 1, zoom: props.zoom ?? 100, geometry: g });
  app = mount(PageStrip, {
    target: document.body,
    props: {
      get geometry() { return state.geometry; }, get zoom() { return state.zoom; }, label: props.label ?? 'Chapter pages', children: props.empty ? undefined : children,
      get page() { return state.page; }, set page(v: number) { state.page = v; },
      get pages() { return state.pages; }, set pages(v: number) { state.pages = v; }
    }
  });
  flushSync();
}

/** Installs a document.fonts whose `ready` resolves when the returned function is called. */
function pendingFonts(): () => Promise<void> {
  let done!: () => void;
  const ready = new Promise<void>((r) => { done = r; });
  Object.defineProperty(document, 'fonts', { configurable: true, value: { ready } });
  return async () => { done(); await ready; await Promise.resolve(); flushSync(); };
}
/** Puts content into the (empty) flow, as an editor mounting into it later would, and lays out `n` columns. */
function addContent(n: number) {
  const p = document.createElement('p');
  p.textContent = 'Late words';
  document.querySelector('.flow')!.append(p);
  layout(n);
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
    expect(textBox().querySelector('p')!.textContent).toBe('Words Ann');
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

  it('exposes the text box height as --page-text-h and follows geometry changes', () => {
    show();
    const box = () => document.querySelector('[data-testid="page-text"]') as HTMLElement;
    expect(box().getAttribute('style')).toContain('--page-text-h: 480px');
    state.geometry = { ...g, textH: 300 }; flushSync();
    expect(box().getAttribute('style')).toContain('--page-text-h: 300px');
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

  it('turns pages from a focused non-editable element inside, but not from editable ones', () => {
    show();
    layout(4);
    const mention = textBox().querySelector('.mention')!;
    key('ArrowRight', mention); expect(state.page).toBe(1);
    key('End', mention); expect(state.page).toBe(3);
    const e = new KeyboardEvent('keydown', { key: 'Home', bubbles: true, cancelable: true });
    mention.dispatchEvent(e); flushSync();
    expect(state.page).toBe(0);
    expect(e.defaultPrevented).toBe(true);
    for (const el of [textBox().querySelector('input')!, textBox().querySelector('.note')!]) {
      const k = new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true, cancelable: true });
      el.dispatchEvent(k); flushSync();
      expect(state.page).toBe(0);
      expect(k.defaultPrevented).toBe(false);
    }
    key('ArrowRight'); expect(state.page).toBe(1);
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
    const fontsLoaded = pendingFonts();
    show();
    columns = 5;
    await fontsLoaded();
    expect(indicator().textContent!.trim()).toBe('Page 1 of 5');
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
    expect('fonts' in document).toBe(false);
    show();
    expect(indicator().textContent!.trim()).toBe('Page 1 of 1');
    expect(btn('Next page').disabled).toBe(true);
    unmount(app!); app = undefined; document.body.innerHTML = '';
    columns = 3;
    show();
    expect(indicator().textContent!.trim()).toBe('Page 1 of 3');
    btn('Next page').click(); flushSync();
    expect(state.page).toBe(1);
    expect(scrollPos).toBe(S);
    btn('Previous page').click(); flushSync();
    expect(state.page).toBe(0);
    expect(scrollPos).toBe(0);
  });

  it('keeps a bound page while the flow is empty, then shows it once content and fonts are ready', async () => {
    const fontsLoaded = pendingFonts();
    show({ page: 2, empty: true });
    recount();
    expect(state.page).toBe(2);
    expect(indicator().textContent!.trim()).toBe('Page 1 of 1');
    addContent(3);
    await fontsLoaded();
    expect(state.page).toBe(2);
    expect(indicator().textContent!.trim()).toBe('Page 3 of 3');
    expect(scrollPos).toBe(2 * S);
  });

  it('keeps a bound page while the flow is empty without a fonts API', () => {
    show({ page: 2, empty: true });
    recount();
    expect(state.page).toBe(2);
    expect(indicator().textContent!.trim()).toBe('Page 1 of 1');
    addContent(3);
    expect(state.page).toBe(2);
    expect(scrollPos).toBe(2 * S);
  });

  it('settles at once with content and no fonts API: a page beyond the end is written back', () => {
    columns = 2;
    show({ page: 5 });
    expect(state.page).toBe(1);
  });

  it('does not write back while fonts are loading, even if the count is smaller for now', async () => {
    const fontsLoaded = pendingFonts();
    columns = 1;
    show({ page: 2 });
    recount();
    expect(state.page).toBe(2);
    expect(indicator().textContent!.trim()).toBe('Page 1 of 1');
    columns = 3;
    await fontsLoaded();
    expect(state.page).toBe(2);
    expect(indicator().textContent!.trim()).toBe('Page 3 of 3');
    // settled now: a real shrink clamps and writes back
    layout(1);
    expect(state.page).toBe(0);
  });

  it('leaves Enter and Space on a focused button inside to the button', () => {
    show();
    layout(3);
    const mention = textBox().querySelector('.mention')!;
    for (const k of ['Enter', ' ']) {
      const e = new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true });
      mention.dispatchEvent(e); flushSync();
      expect(e.defaultPrevented).toBe(false);
    }
    const pd = new KeyboardEvent('keydown', { key: 'PageDown', bubbles: true, cancelable: true });
    mention.dispatchEvent(pd); flushSync();
    expect(pd.defaultPrevented).toBe(true);
    expect(state.page).toBe(1);
  });

  it('a scroll event after a programmatic page turn changes nothing', () => {
    show();
    layout(3);
    btn('Next page').click(); flushSync();
    scrollWrites = [];
    region().dispatchEvent(new Event('scroll')); flushSync();
    expect(state.page).toBe(1);
    expect(scrollWrites).toEqual([]);
  });

  it('re-applies the scroll position when the page count or viewport width changes', () => {
    show();
    layout(3);
    key('End');
    scrollPos = 500; // the browser moved it (e.g. clamped while the strip was narrower)
    layout(4);
    expect(scrollPos).toBe(2 * S);
    scrollPos = 300;
    viewportWidth = 1000; recount();
    expect(scrollPos).toBe(2 * S);
    expect(state.page).toBe(2);
  });

  it('does not let a scroll clamped by a layout change move the page back', () => {
    show();
    layout(3);
    key('End');
    syncFrames = false;
    // In one frame: the viewport widens (ResizeObserver) and the browser clamps scrollLeft (scroll event).
    viewportWidth = 1200;
    for (const o of observers) o.cb([], o as unknown as ResizeObserver);
    scrollPos = S;
    region().dispatchEvent(new Event('scroll'));
    runFrames();
    expect(state.page).toBe(2);
    expect(scrollPos).toBe(2 * S);
    // later user scrolls still turn pages
    scrollPos = S;
    region().dispatchEvent(new Event('scroll'));
    runFrames();
    expect(state.page).toBe(1);
  });

  it('disconnects its observers on unmount', () => {
    const mos: { disconnected: boolean }[] = [];
    vi.stubGlobal('MutationObserver', class { e = { disconnected: false }; constructor() { mos.push(this.e); } observe() {} disconnect() { this.e.disconnected = true; } });
    show();
    expect(observers.length).toBeGreaterThan(0);
    expect(mos.length).toBe(1);
    unmount(app!); app = undefined;
    expect(observers.every((o) => o.disconnected)).toBe(true);
    expect(mos[0].disconnected).toBe(true);
  });

  it('leaves the page boxes free of their own scroll container so the viewport snaps to them', () => {
    const box = /\.box\s*\{([^}]*)\}/.exec(pageStripSource)?.[1] ?? '';
    expect(box).not.toMatch(/overflow(-[xy])?\s*:\s*(hidden|auto|scroll)/);
    // trailing room comes from CSS (100% = the viewport width), so it is always in step with the layout
    expect(box).toMatch(/padding-right:\s*max\(0px,\s*calc\(100% - var\(--page-w\)\)\)/);
    show({ zoom: 150 });
    expect(document.querySelector<HTMLElement>('.box')!.style.getPropertyValue('--page-w')).toBe('600px');
    expect(/\.snap\s*\{[^}]*scroll-snap-align:\s*start/.test(pageStripSource)).toBe(true);
    expect(/\.viewport\s*\{[^}]*scroll-snap-type:\s*x mandatory/.test(pageStripSource)).toBe(true);
  });

  it('draws the sheets in the theme page colour', () => {
    show();
    const strip = document.querySelector<HTMLElement>('[data-testid="page-sheets"]')!;
    expect(strip.getAttribute('style')).toContain('var(--bg)');
    expect(strip.getAttribute('style')).toContain('scale(1)');
  });
});
