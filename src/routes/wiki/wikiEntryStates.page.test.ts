// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { BookState, RevealPoint } from '$lib/types';
import type { WikiPageData } from '$lib/wiki/page';

const st = (order: number, summary: string): BookState => ({
  id: `s${order}`, entry_id: 'e1', book_id: `b${order}`, book_title: `Book ${order}`, series_order: order,
  role: 'ally', summary, status: 'alive', created_at: 'x', updated_at: 'x'
});
const page: WikiPageData = {
  id: 'e1', name: 'Aria', type: 'character', subtype: null, summary: null, aliases: [], fields: {}, body: '', template: null, image: null,
  tags: [], links: [], backlinks: [], appearances: [], firstAppearance: null, relationships: [], memberships: [], members: [], entries: {}
};
const reveal = (order: number): RevealPoint => ({ chapter_id: 'c', book_id: `b${order}`, book_title: `Book ${order}`, series_order: order, kind: 'chapter', number_label: '9', title: 'T' });

const api = vi.hoisted(() => ({ resolveSlug: vi.fn(), listEntryBookStates: vi.fn(), entryRevealPoint: vi.fn() }));
const ms = vi.hoisted(() => ({ book: { book_id: 'b2', world_id: 'w' }, books: [{ book_id: 'b1', series_order: 1 }, { book_id: 'b2', series_order: 2 }, { book_id: 'b3', series_order: 3 }] }));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/stores/manuscript.svelte', () => ({ manuscript: ms }));
vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/state', () => ({ page: { params: { slug: 'aria' } } }));
vi.mock('$lib/wikiData', () => ({ loadWikiPage: vi.fn(async () => structuredClone(page)), resolveBodyImage: vi.fn() }));
import Route from './[slug]/+page.svelte';

let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 10; i++) { await tick(); await Promise.resolve(); } flushSync(); };
async function open(revealPoint: RevealPoint | null) {
  api.resolveSlug.mockResolvedValue({ entry_id: 'e1', slug: 'aria', redirected: false });
  api.listEntryBookStates.mockResolvedValue([st(1, 'Met in book one'), st(2, 'Secret in book two'), st(3, 'Dies in book three')]);
  api.entryRevealPoint.mockResolvedValue(revealPoint);
  app = mount(Route, { target: document.body });
  await settle();
}
beforeEach(() => { vi.clearAllMocks(); });
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const box = (label: string) => [...document.querySelectorAll<HTMLInputElement>('.book-states input[type=checkbox]')].find((i) => i.parentElement!.textContent!.includes(label))!;
const click = (el: HTMLElement) => { el.click(); flushSync(); };
const section = () => document.querySelector('.book-states')!;

describe('wiki entry page: In each book', () => {
  it('lists states in story order up to the active book when the entry has no reveal chapter', async () => {
    await open(null);
    expect(section().querySelector('h2')!.textContent).toBe('In each book');
    expect([...section().querySelectorAll('li strong')].map((s) => s.textContent)).toEqual(['1. Book 1', '2. Book 2']);
    expect(section().textContent).toContain('Secret in book two');
    expect(section().textContent).not.toContain('Dies in book three');
    expect(box('Show per-book notes').checked).toBe(true);
    expect(section().textContent).toContain('1 more book has notes');
  });
  it('hides the notes by default when the reveal chapter is in the active book, and shows them on request', async () => {
    await open(reveal(2));
    expect(box('Show per-book notes').checked).toBe(false);
    expect(section().textContent).not.toContain('Secret in book two');
    expect(section().textContent).not.toContain('Met in book one');
    expect(section().textContent).toContain('is revealed in Book 2');
    click(box('Show per-book notes'));
    expect(section().textContent).toContain('Secret in book two');
    expect(section().textContent).not.toContain('Dies in book three');
  });
  it('shows later books only after "Include later books"', async () => {
    await open(null);
    click(box('Include later books'));
    expect([...section().querySelectorAll('li strong')].map((s) => s.textContent)).toEqual(['1. Book 1', '2. Book 2', '3. Book 3']);
  });
  it('treats a reveal in an earlier book as safe', async () => {
    await open(reveal(1));
    expect(box('Show per-book notes').checked).toBe(true);
    expect(section().textContent).toContain('Secret in book two');
  });
  it('has no section when the entry has no states', async () => {
    api.resolveSlug.mockResolvedValue({ entry_id: 'e1', slug: 'aria', redirected: false });
    api.listEntryBookStates.mockResolvedValue([]);
    api.entryRevealPoint.mockResolvedValue(null);
    app = mount(Route, { target: document.body });
    await settle();
    expect(document.querySelector('.book-states')).toBeNull();
    expect(document.querySelector('h1')!.textContent).toBe('Aria');
  });
});
