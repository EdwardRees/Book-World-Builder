// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { FactHit, SearchResults } from '$lib/types';

const hit = (id: string, over: Partial<FactHit> = {}): FactHit => ({ id, snippet: `The \u0001heir\u0002 is ${id}`, is_true: true, about_entry_id: null, about_entry_name: null, ...over });
const api = vi.hoisted(() => ({
  search: vi.fn(),
  findInManuscript: vi.fn(async () => ({ entries: [], chapters: [] })),
  wikiIndex: vi.fn(async () => [])
}));
const url = vi.hoisted(() => ({ value: new URL('http://x/wiki?q=heir') }));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/stores/manuscript.svelte', () => ({ manuscript: { book: { world_id: 'w' }, open: vi.fn() } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/state', () => ({ page: { get url() { return url.value; } } }));
import Page from './+page.svelte';

let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 10; i++) { await tick(); await Promise.resolve(); } flushSync(); };
async function open(search: string) {
  url.value = new URL(`http://x/wiki${search}`);
  app = mount(Page, { target: document.body });
  await settle();
}
beforeEach(() => {
  vi.clearAllMocks();
  api.search.mockImplementation(async (_w: string, _q: string, scope: string): Promise<SearchResults> =>
    scope === 'facts'
      ? { entries: [], chapters: [], facts: [hit('f1'), hit('f2', { is_true: false, about_entry_name: 'Mira Cole' })] }
      : { entries: [], chapters: [], facts: [] });
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const facts = () => [...document.querySelectorAll<HTMLElement>('[data-fact]')];

describe('wiki search: story facts', () => {
  it('lists matching facts under "everything" with a link to the story lens at that fact', async () => {
    await open('?q=heir');
    expect(api.search).toHaveBeenCalledWith('w', 'heir', 'facts', 40);
    expect(facts().map((f) => f.dataset.fact)).toEqual(['f1', 'f2']);
    const a = facts()[0].querySelector('a')!;
    expect(a.getAttribute('href')).toBe('/lens?mode=fact&fact=f1');
    expect(a.getAttribute('aria-label')).toContain('The heir is f1');
    expect(facts()[0].querySelector('mark')!.textContent).toBe('heir');
    expect(facts()[1].textContent).toContain('lie or rumour');
    expect(facts()[1].textContent).toContain('about Mira Cole');
    expect(document.querySelector('#r-facts')!.textContent).toContain('Story facts');
  });
  it('escapes fact text (never HTML)', async () => {
    api.search.mockImplementation(async (_w: string, _q: string, scope: string) => ({
      entries: [], chapters: [], facts: scope === 'facts' ? [hit('f1', { snippet: '<img src=x onerror=alert(1)> \u0001heir\u0002' })] : []
    }));
    await open('?q=heir');
    expect(document.querySelector('[data-fact] img')).toBeNull();
    expect(facts()[0].textContent).toContain('<img src=x onerror=alert(1)>');
  });
  it('the Facts scope shows only facts and does not search entries or the manuscript', async () => {
    await open('?q=heir&scope=facts');
    expect(api.search.mock.calls.map((c) => c[2])).toEqual(['facts']);
    expect(api.findInManuscript).not.toHaveBeenCalled();
    expect(facts()).toHaveLength(2);
    expect(document.querySelector('#r-entries')).toBeNull();
    expect(document.querySelector('#r-chapters')).toBeNull();
  });
  it('the Entries and Manuscript scopes leave facts out', async () => {
    await open('?q=heir&scope=entries');
    expect(api.search.mock.calls.map((c) => c[2])).toEqual(['entries']);
    expect(document.querySelector('#r-facts')).toBeNull();
    unmount(app!);
    document.body.innerHTML = '';
    api.search.mockClear();
    await open('?q=heir&scope=manuscript');
    expect(api.search).not.toHaveBeenCalled();
    expect(document.querySelector('#r-facts')).toBeNull();
  });
  it('says so when no fact matches', async () => {
    api.search.mockImplementation(async () => ({ entries: [], chapters: [], facts: [] }));
    await open('?q=zzz&scope=facts');
    expect(document.querySelector('#r-facts')!.parentElement!.textContent).toContain('No facts match.');
  });
  it('has a Facts scope link', async () => {
    await open('?q=heir');
    const link = [...document.querySelectorAll<HTMLAnchorElement>('.scopes a')].find((a) => a.textContent === 'Facts')!;
    expect(link.getAttribute('href')).toContain('scope=facts');
  });
});
