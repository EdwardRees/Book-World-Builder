// @vitest-environment jsdom
// The header book switcher works on every route: switching to a book of another world while on /world must not keep
// the old world's entry open, nor let a late answer from the old world overwrite the new one.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';

type E = { id: string; name: string; type: string };
const worlds: Record<string, E[]> = {
  w1: [{ id: 'a1', name: 'Alice', type: 'character' }, { id: 'a2', name: 'Harbor', type: 'place' }],
  w2: [{ id: 'z1', name: 'Zed', type: 'character' }]
};
const api = vi.hoisted(() => ({
  listEntries: vi.fn(),
  listEntryGroups: vi.fn(async () => []),
  ambiguousReviewList: vi.fn(async () => []),
  listTemplates: vi.fn(async () => [])
}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/world') } }));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$lib/stores/manuscript.svelte', async () => {
  const { reactive } = await import('$lib/testing/reactive.svelte');
  return { manuscript: reactive({ book: { book_id: 'b1', world_id: 'w1' } as { book_id: string; world_id: string } | null }) };
});
vi.mock('$lib/components/EntryDetail.svelte', async () => ({ default: (await import('$lib/testing/EntryDetailStub.svelte')).default }));
import { manuscript as store } from '$lib/stores/manuscript.svelte';
import Page from './+page.svelte';
/** The mocked store only carries the active book's ids. */
const manuscript = store as unknown as { book: { book_id: string; world_id: string } | null };

let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 10; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const names = () => [...document.querySelectorAll('[data-entry]')].map((b) => b.textContent!.trim());
const entry = (id: string) => document.querySelector<HTMLButtonElement>(`[data-entry="${id}"]`)!;
const switchTo = async (world: string, book: string) => { manuscript.book = { book_id: book, world_id: world }; await settle(); };

beforeEach(() => {
  api.listEntries.mockReset();
  api.listEntries.mockImplementation(async (w: string) => worlds[w]);
  manuscript.book = { book_id: 'b1', world_id: 'w1' };
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

describe('World page on a world switch', () => {
  it('closes the open entry of the old world and lists the new world', async () => {
    app = mount(Page, { target: document.body });
    await settle();
    entry('a1').click();
    await settle();
    expect(document.querySelector('[data-testid="entry-detail"]')!.getAttribute('data-entry-id')).toBe('a1');
    await switchTo('w2', 'b9');
    expect(names()).toEqual(['Zed']);
    expect(document.querySelector('[data-testid="entry-detail"]')).toBeNull();
    expect(document.body.textContent).toContain('Select an entry, or create a new one.');
  });

  it('ignores a late answer from the old world', async () => {
    let releaseOld!: () => void;
    api.listEntries.mockImplementationOnce((w: string) => new Promise((r) => { releaseOld = () => r(worlds[w]); }));
    app = mount(Page, { target: document.body });
    await settle();
    await switchTo('w2', 'b9');
    expect(names()).toEqual(['Zed']);
    releaseOld();
    await settle();
    expect(names()).toEqual(['Zed']);
  });
});
