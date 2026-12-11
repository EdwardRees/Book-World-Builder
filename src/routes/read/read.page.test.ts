// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { defaultLayout } from '$lib/testing/bookLayoutFixture';

const doc = JSON.stringify({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Hello Mara.' }] }] });
const api = vi.hoisted(() => ({
  getBookLayout: vi.fn(),
  listWorldAliases: vi.fn(async () => [{ entry_id: 'e1', alias: 'Mara', case_sensitive: false, ambiguous: false, name: 'Mara', type: 'character' }]),
  chapterCharacters: vi.fn(async () => [{ entry_id: 'e1', name: 'Mara', type: 'character', mention_count: 1 }]),
  getAsset: vi.fn(async () => ({ alt_text: '' }))
}));
const store = vi.hoisted(() => ({ manuscript: null as never, settings: null as never }));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/assets', () => ({ assetUrl: () => '' }));
vi.mock('$lib/components/CharacterPanel.svelte', async () => ({ default: (await import('$lib/testing/CharacterPanelStub.svelte')).default }));
vi.mock('$lib/stores/manuscript.svelte', async () => {
  const { reactive } = await import('$lib/testing/reactive.svelte');
  const c1 = { id: 'c1', book_id: 'b1', kind: 'chapter', number_label: '1', title: 'One', content: JSON.stringify({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Hello Mara.' }] }] }) };
  const c2 = { ...c1, id: 'c2', number_label: '2', title: 'Two' };
  const manuscript = reactive({
    book: { book_id: 'b1', world_id: 'w' }, chapters: [c1, c2], current: c1, version: 1,
    flush: vi.fn(async () => {}), open: vi.fn(async () => {})
  });
  store.manuscript = manuscript as never;
  return { manuscript, chapterLabel: (c: { number_label: string; title: string }) => `Chapter ${c.number_label}: ${c.title}` };
});
vi.mock('$lib/stores/settings.svelte', async () => {
  const { reactive } = await import('$lib/testing/reactive.svelte');
  const settings = reactive({ readMode: 'book', setReadMode: vi.fn(async (m: string) => { settings.readMode = m; }) });
  store.settings = settings as never;
  return { settings };
});
import Page from './+page.svelte';
import { bookStyle } from '$lib/stores/bookStyle.svelte';

type M = { current: unknown; version: number; open: ReturnType<typeof vi.fn> };
const ms = () => store.manuscript as unknown as M;
const st = () => store.settings as unknown as { readMode: string; setReadMode: ReturnType<typeof vi.fn> };
let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 10; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const region = () => document.querySelector<HTMLElement>('[role="region"]');

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} });
  api.getBookLayout.mockImplementation(async () => ({ settings: defaultLayout(), saved: false }));
  st().readMode = 'book';
  st().setReadMode.mockClear();
  ms().open.mockClear();
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; vi.unstubAllGlobals(); });
async function show() { app = mount(Page, { target: document.body }); await settle(); }
const radio = (name: string) => [...document.querySelectorAll<HTMLInputElement>('input[type=radio]')].find((r) => r.parentElement!.textContent!.includes(name))!;

describe('Read page', () => {
  it('defaults to Book view: paged strip, no highlight controls, legend or panel', async () => {
    await show();
    expect(region()).toBeTruthy();
    expect(document.body.textContent).not.toContain('Highlight names');
    expect(document.querySelector('[aria-label="Highlight key"]')).toBeNull();
    expect(document.querySelector('aside')).toBeNull();
    expect(document.querySelector('.mention[data-entry-id]')).toBeNull();
    expect(document.querySelector('[data-testid="page-indicator"]')!.textContent).toMatch(/Page 1 of/);
    expect(document.querySelector('h1.chapter-heading')!.textContent).toBe('Chapter 1: One');
  });
  it('the mode group is named and both radios are keyboard reachable', async () => {
    await show();
    expect(document.querySelector('[role="radiogroup"]')!.getAttribute('aria-label')).toBe('Read as');
    for (const n of ['Book view', 'Reference view']) { expect(radio(n).disabled).toBe(false); expect(radio(n).tabIndex).toBeGreaterThanOrEqual(0); }
  });
  it('Reference view saves the mode and shows highlights, legend and panel; the strip is not remounted', async () => {
    await show();
    const before = region();
    radio('Reference view').click();
    await settle();
    expect(st().setReadMode).toHaveBeenCalledWith('reference');
    expect(document.body.textContent).toContain('Highlight names');
    expect(document.querySelector('[aria-label="Highlight key"]')).toBeTruthy();
    expect(document.querySelector('aside[aria-label="Characters and details"]')).toBeTruthy();
    expect(document.querySelector('.mention[data-entry-id]')).toBeTruthy();
    expect(region()).toBe(before);
    expect(ms().open).not.toHaveBeenCalled();
  });
  it('clicking a name opens the panel and closing it returns focus to the name', async () => {
    st().readMode = 'reference';
    await show();
    const name = document.querySelector<HTMLElement>('.mention[data-entry-id]')!;
    name.click();
    await settle();
    const close = document.querySelector<HTMLButtonElement>('[data-testid="panel-close"]')!;
    expect(close).toBeTruthy();
    close.click();
    await settle();
    expect(document.querySelector('[data-testid="panel-close"]')).toBeNull();
    expect(document.activeElement).toBe(name);
  });
  it('a failed layout load shows an alert and the unpaged chapter text', async () => {
    api.getBookLayout.mockImplementation(async () => { throw new Error('nope'); });
    await show();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('layout');
    expect(region()).toBeNull();
    expect(document.body.textContent).toContain('Hello Mara.');
  });
  it('a new chapter returns to page 1', async () => {
    await show();
    ms().current = { id: 'c2', number_label: '2', title: 'Two', content: doc };
    ms().version++;
    await settle();
    expect(document.querySelector('[data-testid="page-indicator"]')!.textContent).toMatch(/Page 1 of/);
    expect(document.querySelector('h1.chapter-heading')!.textContent).toBe('Chapter 2: Two');
  });
  describe('paragraph formatting end to end', () => {
    const fmtDoc = JSON.stringify({
      type: 'doc',
      content: [
        { type: 'paragraph', attrs: { indentFirst: 36 }, content: [{ type: 'text', text: 'Formatted para.' }] },
        { type: 'paragraph', content: [{ type: 'text', text: 'Plain para.' }] }
      ]
    });
    const paras = () => [...document.querySelectorAll<HTMLElement>('p')].filter((p) => /para\./.test(p.textContent ?? ''));
    const root = () => document.querySelector<HTMLElement>('.reader')!;
    beforeEach(() => {
      bookStyle.paraDefaults = { indentFirst: 18 };
      ms().current = { id: 'c1', number_label: '1', title: 'One', content: fmtDoc };
      ms().version++;
    });
    afterEach(() => { bookStyle.paraDefaults = null; });

    it('keeps the first-line indent and picks up the book default, in both modes, with identical geometry', async () => {
      await show();
      const snap = () => {
        const [f, p] = paras();
        return { f: f.getAttribute('style'), p: p.getAttribute('style'), root: root().getAttribute('style') };
      };
      const book = snap();
      expect(book.f).toContain('text-indent: 36pt');
      expect(book.root).toContain('--para-indent-first: 18pt');
      expect(book.p ?? '').not.toContain('text-indent');
      radio('Reference view').click();
      await settle();
      const ref = snap();
      expect(ref.f).toContain('text-indent: 36pt');
      expect(ref.root).toContain('--para-indent-first: 18pt');
      expect(ref).toEqual(book);
    });
  });
});
