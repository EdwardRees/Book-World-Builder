// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';

const api = vi.hoisted(() => ({
  listChapterOverview: vi.fn(),
  listEntries: vi.fn(),
  updateChapterBreakdown: vi.fn(),
  updateChapterMeta: vi.fn()
}));
const pending = vi.hoisted(() => ({ slot: null as { id: string; patch: unknown } | null }));
const nav = vi.hoisted(() => ({ goto: vi.fn(async () => {}) }));
const store = vi.hoisted(() => ({ manuscript: null as never, settings: null as never }));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$app/navigation', () => nav);
vi.mock('$lib/stores/manuscript.svelte', async () => {
  const { reactive } = await import('$lib/testing/reactive.svelte');
  const base = { kind: 'chapter', position: 0, status: 'draft', word_count: 0 };
  const manuscript = reactive({
    book: { book_id: 'b1', world_id: 'w' } as { book_id: string; world_id: string },
    chapters: [{ ...base, id: 'c1', number_label: '1', title: 'One' }, { ...base, id: 'c2', number_label: '2', title: 'Two' }] as Record<string, unknown>[],
    error: null as string | null,
    breakdownRejected: 0,
    flushBreakdown: vi.fn(async () => {}),
    flush: vi.fn(async () => {}),
    open: vi.fn(async () => {}),
    // Models the store's single pending slot: a call made while another is in flight overwrites it.
    commitBreakdown: vi.fn(async (id: string, patch: unknown) => {
      pending.slot = { id, patch };
      await Promise.resolve(); await Promise.resolve();
      const p = pending.slot;
      pending.slot = null;
      if (!p) return true;
      try { await api.updateChapterBreakdown(p.id, p.patch); return true; } catch (e) { manuscript.error = String(e); manuscript.breakdownRejected++; return false; }
    }),
    updateMeta: vi.fn(async (id: string, meta: { status: string }) => {
      const s = await api.updateChapterMeta(id, meta);
      manuscript.chapters = manuscript.chapters.map((c) => (c.id === id ? { ...c, ...s } : c));
    })
  });
  store.manuscript = manuscript as never;
  return { manuscript, chapterLabel: (c: { number_label: string; title: string }) => `Chapter ${c.number_label}. ${c.title}` };
});
vi.mock('$lib/stores/settings.svelte', async () => {
  const { reactive } = await import('$lib/testing/reactive.svelte');
  const settings = reactive({
    chaptersLayout: 'cards', chaptersStatus: 'all', chaptersPov: 'all',
    setChaptersLayout: vi.fn(async (v: string) => { settings.chaptersLayout = v; }),
    setChaptersStatus: vi.fn(async (v: string) => { settings.chaptersStatus = v; }),
    setChaptersPov: vi.fn(async (v: string) => { settings.chaptersPov = v; })
  });
  store.settings = settings as never;
  return { settings };
});
import Page from './+page.svelte';
import { clearLeftBehind } from '$lib/chapterLeftovers';

type M = { flush: ReturnType<typeof vi.fn>; book: { book_id: string; world_id: string }; chapters: Record<string, unknown>[]; error: string | null; breakdownRejected: number; open: ReturnType<typeof vi.fn>; commitBreakdown: ReturnType<typeof vi.fn> };
const ms = () => store.manuscript as unknown as M;
const st = () => store.settings as unknown as { chaptersLayout: string; chaptersStatus: string; chaptersPov: string; setChaptersLayout: ReturnType<typeof vi.fn> };
let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 10; i++) { await tick(); await Promise.resolve(); } flushSync(); };
async function show() { app = mount(Page, { target: document.body }); await settle(); }
const row = (id: string, n: number, words: number, over: Record<string, unknown> = {}) =>
  ({ id, position: n, kind: 'chapter', number_label: String(n), title: n === 1 ? 'One' : 'Two', word_count: words, status: 'draft', summary_text: null, pov_entry_id: null, ...over });
const cards = () => [...document.querySelectorAll<HTMLElement>('[data-testid="chapter-card"]')];
const summaryOf = (i: number) => cards()[i].querySelector<HTMLTextAreaElement>('textarea')!;
const type = (el: HTMLTextAreaElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); };
const countText = () => document.querySelector('[aria-live="polite"]')!.textContent;

beforeEach(() => {
  api.listChapterOverview.mockReset().mockImplementation(async () => [
    row('c1', 1, 100, { summary_text: 'Plain <b>x</b> here', pov_entry_id: 'e1' }),
    row('c2', 2, 50, { status: 'final', pov_entry_id: 'gone' })
  ]);
  api.listEntries.mockReset().mockImplementation(async () => [{ id: 'e1', name: 'Mara', type: 'character' }, { id: 'e2', name: 'Joss', type: 'character' }]);
  api.updateChapterBreakdown.mockReset().mockResolvedValue(undefined);
  api.updateChapterMeta.mockReset().mockImplementation(async (id: string, m: { status: string }) => ({ id, ...m }));
  nav.goto.mockClear();
  clearLeftBehind();
  ms().book = { book_id: 'b1', world_id: 'w' };
  ms().error = null;
  ms().breakdownRejected = 0;
  ms().open.mockClear();
  ms().flush.mockClear();
  ms().commitBreakdown.mockClear();
  Object.assign(st(), { chaptersLayout: 'cards', chaptersStatus: 'all', chaptersPov: 'all' });
  st().setChaptersLayout.mockClear();
});
afterEach(() => { pending.slot = null; if (app) unmount(app); app = undefined; document.body.innerHTML = ''; vi.useRealTimers(); });

describe('Chapters page', () => {
  it('renders a card per chapter with title, words and a literal summary', async () => {
    await show();
    expect(cards()).toHaveLength(2);
    expect(cards()[0].textContent).toContain('Chapter 1. One');
    expect(cards()[0].textContent).toContain('100');
    expect(summaryOf(0).value).toBe('Plain <b>x</b> here');
    expect(document.querySelector('b')).toBeNull();
    expect(countText()).toContain('2 of 2');
  });
  it('status and POV filters narrow the cards; Clear restores them', async () => {
    await show();
    const sel = (label: string) => document.querySelector<HTMLSelectElement>(`select[aria-label="${label}"]`)!;
    sel('Filter by status').value = 'final';
    sel('Filter by status').dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(cards()).toHaveLength(1);
    expect(countText()).toContain('1 of 2');
    sel('Filter by POV').value = 'e1';
    sel('Filter by POV').dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(cards()).toHaveLength(0);
    expect(document.body.textContent).toContain('No chapters match');
    [...document.querySelectorAll('button')].find((b) => b.textContent === 'Clear filters')!.click();
    await settle();
    expect(cards()).toHaveLength(2);
  });
  it('changing status saves through updateMeta and the store reflects it', async () => {
    await show();
    const s = cards()[0].querySelector<HTMLSelectElement>('select[aria-label^="Status"]')!;
    s.value = 'revising';
    s.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(api.updateChapterMeta).toHaveBeenCalledWith('c1', { status: 'revising' });
    expect(ms().chapters.find((c) => c.id === 'c1')!.status).toBe('revising');
  });
  it('blur saves the summary; editing B right after A saves both', async () => {
    await show();
    type(summaryOf(0), 'A text');
    summaryOf(0).dispatchEvent(new Event('blur'));
    type(summaryOf(1), 'B text');
    summaryOf(1).dispatchEvent(new Event('blur'));
    await settle();
    expect(api.updateChapterBreakdown).toHaveBeenNthCalledWith(1, 'c1', { summary: 'A text' });
    expect(api.updateChapterBreakdown).toHaveBeenNthCalledWith(2, 'c2', { summary: 'B text' });
  });
  it('saves after an idle pause', async () => {
    await show();
    vi.useFakeTimers();
    type(summaryOf(0), 'later');
    await vi.advanceTimersByTimeAsync(800);
    expect(api.updateChapterBreakdown).toHaveBeenCalledWith('c1', { summary: 'later' });
  });
  it('opening a chapter saves the pending summary first', async () => {
    await show();
    type(summaryOf(1), 'pending');
    const t = [...cards()[1].querySelectorAll('button')].find((b) => b.textContent!.includes('Chapter 2'))!;
    t.click();
    await settle();
    expect(api.updateChapterBreakdown).toHaveBeenCalledWith('c2', { summary: 'pending' });
    expect(ms().open).toHaveBeenCalledWith('c2');
    expect(nav.goto).toHaveBeenCalledWith('/write');
    expect(api.updateChapterBreakdown.mock.invocationCallOrder[0]).toBeLessThan(ms().open.mock.invocationCallOrder[0]);
  });
  it('a rejected summary save keeps the text and alerts on that card', async () => {
    api.updateChapterBreakdown.mockRejectedValue(new Error('nope'));
    await show();
    type(summaryOf(0), 'kept');
    summaryOf(0).dispatchEvent(new Event('blur'));
    await settle();
    expect(summaryOf(0).value).toBe('kept');
    expect(cards()[0].querySelector('[role="alert"]')).toBeTruthy();
    expect(cards()[1].querySelector('[role="alert"]')).toBeNull();
  });
  it('a POV id missing from the characters shows No POV', async () => {
    await show();
    const p = cards()[1].querySelector<HTMLSelectElement>('select[aria-label^="POV"]')!;
    expect(p.value).toBe('');
    expect(p.selectedOptions[0].textContent).toBe('No POV');
    const p0 = cards()[0].querySelector<HTMLSelectElement>('select[aria-label^="POV"]')!;
    expect(p0.selectedOptions[0].textContent).toBe('Mara');
  });
  it('shows an alert when loading fails', async () => {
    api.listChapterOverview.mockRejectedValue(new Error('boom'));
    await show();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('boom');
  });
  it('ignores a slow response after a book switch', async () => {
    let release!: (v: unknown[]) => void;
    api.listChapterOverview.mockImplementationOnce(() => new Promise((r) => { release = r; }));
    await show();
    api.listChapterOverview.mockImplementation(async () => [row('x1', 1, 5)]);
    ms().book = { book_id: 'b2', world_id: 'w' };
    await settle();
    release([row('c1', 1, 100), row('c2', 2, 50)]);
    await settle();
    expect(cards()).toHaveLength(1);
  });
  it('the layout toggle switches to list and saves the choice', async () => {
    await show();
    const r = [...document.querySelectorAll<HTMLInputElement>('[role="radiogroup"][aria-label="Layout"] input')].find((i) => i.parentElement!.textContent!.includes('List'))!;
    r.click();
    await settle();
    expect(st().setChaptersLayout).toHaveBeenCalledWith('list');
    expect(document.querySelector('textarea')).toBeNull();
    expect(document.querySelectorAll('[data-testid="chapter-row"]')).toHaveLength(2);
  });
  it('shows No chapters yet when the book is empty', async () => {
    api.listChapterOverview.mockImplementation(async () => []);
    await show();
    expect(document.body.textContent).toContain('No chapters yet');
  });
  it('exposes the cards as a list', async () => {
    await show();
    const ul = document.querySelector('ul.cards')!;
    expect(ul.querySelectorAll(':scope > li')).toHaveLength(2);
    expect(cards().every((c) => c.tagName === 'LI')).toBe(true);
  });
  it('a failed status change restores the select and alerts on the card', async () => {
    api.updateChapterMeta.mockRejectedValue(new Error('no'));
    await show();
    const s = cards()[0].querySelector<HTMLSelectElement>('select[aria-label^="Status"]')!;
    s.value = 'final';
    s.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(s.value).toBe('draft');
    expect(cards()[0].querySelector('[role="alert"]')).toBeTruthy();
  });
  it('a POV change saves the id, or null for No POV', async () => {
    await show();
    const p = cards()[0].querySelector<HTMLSelectElement>('select[aria-label^="POV"]')!;
    p.value = 'e2';
    p.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(api.updateChapterBreakdown).toHaveBeenCalledWith('c1', { pov_entry_id: 'e2' });
    p.value = '';
    p.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(api.updateChapterBreakdown).toHaveBeenLastCalledWith('c1', { pov_entry_id: null });
  });
  it('a failed POV change restores the select and alerts on the card', async () => {
    api.updateChapterBreakdown.mockRejectedValue(new Error('no'));
    await show();
    const p = cards()[0].querySelector<HTMLSelectElement>('select[aria-label^="POV"]')!;
    p.value = 'e2';
    p.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(p.value).toBe('e1');
    expect(cards()[0].querySelector('[role="alert"]')).toBeTruthy();
  });
  it('a POV save does not clobber a failed summary draft', async () => {
    api.updateChapterBreakdown.mockImplementation(async (_id: string, patch: Record<string, unknown>) => { if ('summary' in patch) throw new Error('no'); });
    await show();
    type(summaryOf(0), 'kept');
    summaryOf(0).dispatchEvent(new Event('blur'));
    await settle();
    const p = cards()[0].querySelector<HTMLSelectElement>('select[aria-label^="POV"]')!;
    p.value = 'e2';
    p.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(summaryOf(0).value).toBe('kept');
  });
  it('opening aborts when the pending save fails', async () => {
    api.updateChapterBreakdown.mockRejectedValue(new Error('no'));
    await show();
    type(summaryOf(1), 'pending');
    [...cards()[1].querySelectorAll('button')].find((b) => b.textContent!.includes('Chapter 2'))!.click();
    await settle();
    expect(ms().open).not.toHaveBeenCalled();
    expect(nav.goto).not.toHaveBeenCalled();
    expect(cards()[1].querySelector('[role="alert"]')).toBeTruthy();
  });
  it('leaving the page saves a dirty draft', async () => {
    await show();
    type(summaryOf(0), 'unsaved');
    unmount(app!);
    app = undefined;
    await settle();
    expect(api.updateChapterBreakdown).toHaveBeenCalledWith('c1', { summary: 'unsaved' });
  });
  it('a remembered POV filter that is not available falls back to All', async () => {
    st().chaptersPov = 'e2';
    await show();
    const f = document.querySelector<HTMLSelectElement>('select[aria-label="Filter by POV"]')!;
    expect(f.selectedOptions[0].textContent).toBe('All POVs');
    expect(cards()).toHaveLength(2);
    expect(countText()).toContain('2 of 2');
  });
  it('restores the remembered POV filter once its id is available again', async () => {
    st().chaptersPov = 'e1';
    api.listChapterOverview.mockImplementation(async () => [row('c1', 1, 100), row('c2', 2, 50)]);
    await show();
    expect(cards()).toHaveLength(2);
    api.listChapterOverview.mockImplementation(async () => [row('d1', 1, 5, { pov_entry_id: 'e1' }), row('d2', 2, 5)]);
    ms().book = { book_id: 'b2', world_id: 'w' };
    await settle();
    expect(cards()).toHaveLength(1);
    expect(document.querySelector<HTMLSelectElement>('select[aria-label="Filter by POV"]')!.value).toBe('e1');
  });
  it('an id filter does not match a chapter whose POV is not a known character', async () => {
    st().chaptersPov = 'e1';
    await show();
    expect(cards()).toHaveLength(1);
    expect(cards()[0].textContent).toContain('Chapter 1');
  });
  it('saves pending Write-page edits before reading the overview', async () => {
    await show();
    expect(ms().flush.mock.invocationCallOrder[0]).toBeLessThan(api.listChapterOverview.mock.invocationCallOrder[0]);
  });
  it('labels each summary with its chapter', async () => {
    await show();
    expect(summaryOf(0).getAttribute('aria-label')).toBe('Summary of Chapter 1. One');
  });
  it('a save that fails while leaving is kept and shown the next time Chapters opens', async () => {
    await show();
    type(summaryOf(0), 'unsaved');
    api.updateChapterBreakdown.mockRejectedValue(new Error('disk full'));
    unmount(app!);
    app = undefined;
    await settle();
    api.updateChapterBreakdown.mockResolvedValue(undefined);
    await show();
    expect(summaryOf(0).value).toBe('unsaved');
    const alert = cards()[0].querySelector('[role="alert"]')!;
    expect(alert.textContent).toContain('Your last edit to Chapter 1. One could not be saved');
    expect(alert.textContent).toContain('disk full');
    expect(cards()[1].querySelector('[role="alert"]')).toBeNull();
  });
  it('a save that fails on a book switch is shown when that book comes back', async () => {
    await show();
    type(summaryOf(0), 'unsaved');
    api.updateChapterBreakdown.mockRejectedValue(new Error('disk full'));
    api.listChapterOverview.mockImplementation(async () => [row('x1', 1, 5)]);
    ms().book = { book_id: 'b2', world_id: 'w' };
    await settle();
    expect(document.body.textContent).not.toContain('could not be saved');
    api.listChapterOverview.mockImplementation(async () => [row('c1', 1, 100), row('c2', 2, 50)]);
    ms().book = { book_id: 'b1', world_id: 'w' };
    await settle();
    expect(summaryOf(0).value).toBe('unsaved');
    expect(cards()[0].querySelector('[role="alert"]')!.textContent).toContain('could not be saved');
  });
  it('when a filter removes the edited card, focus moves to the next card, else the previous, else the filter bar', async () => {
    api.listChapterOverview.mockImplementation(async () => [row('c1', 1, 1), row('c2', 2, 2), row('c3', 3, 3)]);
    st().chaptersStatus = 'draft';
    await show();
    const finalise = async (i: number) => {
      const s = cards()[i].querySelector<HTMLSelectElement>('select[aria-label^="Status"]')!;
      s.focus();
      s.value = 'final';
      s.dispatchEvent(new Event('change', { bubbles: true }));
      await settle();
    };
    const firstControl = (i: number) => cards()[i].querySelector<HTMLElement>('button.title')!;
    expect(cards()).toHaveLength(3);
    await finalise(0); // c1 gone: next is c2
    expect(cards()).toHaveLength(2);
    expect(document.activeElement).toBe(firstControl(0));
    expect(cards()[0].textContent).toContain('Chapter 2');
    await finalise(1); // c3 gone (last): previous is c2
    expect(cards()).toHaveLength(1);
    expect(document.activeElement).toBe(firstControl(0));
    await finalise(0); // nothing left: the filter bar
    expect(cards()).toHaveLength(0);
    expect(document.activeElement).toBe(document.querySelector('select[aria-label="Filter by status"]'));
  });
  it('clears the previous book\'s rows as soon as the book changes, while saving and reloading', async () => {
    await show();
    expect(cards()).toHaveLength(2);
    let release!: () => void;
    ms().flush.mockImplementationOnce(() => new Promise<void>((r) => { release = r; }));
    ms().book = { book_id: 'b2', world_id: 'w' };
    await settle();
    expect(cards()).toHaveLength(0);
    expect(document.body.textContent).not.toContain('Chapter 1. One');
    api.listChapterOverview.mockImplementation(async () => [row('x1', 7, 5)]);
    release();
    await settle();
    expect(cards()).toHaveLength(1);
  });
});
