// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';

const term = (id: string, w: string, t: string) => ({ id, world_id: w, term: t, definition: null, ignore_spellcheck: true, protect_from_autocorrect: true, created_at: '' });
const api = vi.hoisted(() => ({ listGlossary: vi.fn(), updateGlossaryTerm: vi.fn(), createGlossaryTerm: vi.fn(), deleteGlossaryTerm: vi.fn() }));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/stores/dictionary.svelte', () => ({ dictionary: { refresh: vi.fn(async () => {}) } }));
vi.mock('$lib/stores/manuscript.svelte', async () => {
  const { reactive } = await import('$lib/testing/reactive.svelte');
  return { manuscript: reactive({ book: { book_id: 'b1', world_id: 'w1' } as { book_id: string; world_id: string } | null }) };
});
import { manuscript as store } from '$lib/stores/manuscript.svelte';
import Page from './+page.svelte';
/** The mocked store only carries the active book's ids. */
const manuscript = store as unknown as { book: { book_id: string; world_id: string } | null };

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const settle = async () => { for (let i = 0; i < 8; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const terms = () => [...document.querySelectorAll('ul[aria-label="Glossary terms"] strong')].map((s) => s.textContent);

describe('Glossary on a world switch', () => {
  it('closes the edit form of the old world at once and lists the new world', async () => {
    let releaseNew!: () => void;
    api.listGlossary.mockImplementation(async (w: string) => (w === 'w1' ? [term('g1', 'w1', 'Elvish')] : []));
    app = mount(Page, { target: document.body });
    await settle();
    document.querySelector<HTMLButtonElement>('button[aria-label="Edit Elvish"]')!.click();
    await settle();
    expect(document.querySelector('form[aria-label="Edit glossary term"]')).not.toBeNull();
    api.listGlossary.mockImplementationOnce((w: string) => new Promise((r) => { releaseNew = () => r([term('g9', w, 'Dwarvish')]); }));
    manuscript.book = { book_id: 'b9', world_id: 'w2' };
    await settle();
    // the old world's term (and its form) must not stay usable while the new world loads
    expect(document.querySelector('form[aria-label="Edit glossary term"]')).toBeNull();
    expect(terms()).not.toContain('Elvish');
    releaseNew();
    await settle();
    expect(terms()).toEqual(['Dwarvish']);
    expect(api.updateGlossaryTerm).not.toHaveBeenCalled();
  });
});
