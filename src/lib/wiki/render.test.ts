// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import EntryPage from './EntryPage.svelte';
import type { WikiPageData } from './page';
import { builtinById } from '$lib/templates';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

const para = (content: object[]) => ({ type: 'paragraph', content });
const page = (over: Partial<WikiPageData> = {}): WikiPageData => ({
  id: 'city1', name: 'Old Harbour', type: 'place', subtype: 'city', summary: 'A port.', aliases: ['the Docks'],
  fields: { ruler: 'mira', population: 1200, legacy: 'kept' },
  body: JSON.stringify({ type: 'doc', content: [
    para([{ type: 'text', text: 'Ruled by ' }, { type: 'wikiLink', attrs: { target: 'Mira', entryId: null } },
      { type: 'text', text: ', beyond [[Nowhere]] and <b>not bold</b>.' }])
  ] }),
  template: builtinById('builtin:city'), image: null, tags: [{ id: 't', name: 'port', count: 1 }],
  links: [
    { target_text: 'Mira', target: { id: 'mira', name: 'Mira Cole', slug: 'mira-cole', type: 'character', summary: 'The ferrywoman.' } },
    { target_text: 'Nowhere', target: null }
  ],
  backlinks: [{ source_id: 'b', source_name: 'Battle', source_slug: 'battle', source_type: 'event', source_summary: null, texts: ['Old Harbour'] }],
  appearances: [{ chapter_id: 'c1', book_id: 'b', book_title: 'B', kind: 'chapter', number_label: '1', title: 'Arrival', position: 1, mention_count: 3 }],
  firstAppearance: { chapter_id: 'c1', book_id: 'b', book_title: 'B', kind: 'chapter', number_label: '1', title: 'Arrival', position: 1, mention_count: 3 },
  relationships: [], memberships: [], members: [],
  entries: { mira: { id: 'mira', name: 'Mira Cole', slug: 'mira-cole', type: 'character', summary: 'The ferrywoman.' } },
  ...over
});

function render(p: WikiPageData, extra: Record<string, unknown> = {}) {
  app = mount(EntryPage, {
    target: document.body,
    props: { page: p, href: (_id: string, slug?: string) => `/wiki/${slug}`, tagHref: (t: { name: string }) => `/wiki?tag=${t.name}`, editHref: '/world?entry=city1', ...extra }
  });
  flushSync();
}

describe('EntryPage (pure wiki components)', () => {
  it('renders the title, infobox with a link-typed field, body links, backlinks and first appearance', () => {
    render(page());
    expect(document.querySelector('h1')!.textContent).toBe('Old Harbour');
    expect(document.querySelector('.infobox')!.textContent).toContain('Population');
    expect(document.querySelector('.infobox')!.textContent).toContain('1,200');
    // the ruler field holds an entry id and renders as a link to that entry
    const ruler = [...document.querySelectorAll('.infobox a')].find((a) => a.textContent === 'Mira Cole') as HTMLAnchorElement;
    expect(ruler.getAttribute('href')).toBe('/wiki/mira-cole');
    // fields the template doesn't define are still shown
    expect(document.querySelector('.infobox')!.textContent).toContain('kept');
    // resolved link in the body, and an un-resolved one marked broken
    const link = document.querySelector('.wiki-entry a.wikilink') as HTMLAnchorElement;
    expect(link.getAttribute('href')).toBe('/wiki/mira-cole');
    const broken = document.querySelector('.wikilink.broken')!;
    expect(broken.textContent).toContain('Nowhere');
    expect(broken.textContent).toContain('broken link');
    expect(broken.querySelector('.mark')!.textContent).toBe('?');
    // text is text, never markup
    expect(document.body.innerHTML).not.toContain('<b>not bold');
    expect(document.body.textContent).toContain('<b>not bold</b>');
    expect(document.querySelector('#backlinks-h')!.closest('section')!.textContent).toContain('Battle');
    expect(document.querySelector('#appears-h')!.closest('section')!.textContent).toContain('First appearance: Chapter 1. Arrival');
    expect([...document.querySelectorAll('a')].some((a) => a.getAttribute('href') === '/world?entry=city1' && a.textContent === 'Edit')).toBe(true);
    expect(document.querySelector('.aka')!.textContent).toContain('the Docks');
  });

  it('renders list fields as lists with notes, skips empty ones, and keeps wikilinks in the body', () => {
    render(page({
      type: 'system', subtype: null, template: builtinById('builtin:system'),
      fields: { who_can_use: 'Tide-born', costs: [{ text: 'A year of memory', note: 'per working' }, { text: 'Silence' }], limits: [] },
      body: JSON.stringify({ type: 'doc', content: [para([{ type: 'text', text: 'Used by ' }, { type: 'wikiLink', attrs: { target: 'Mira', entryId: null } }])] })
    }));
    const box = document.querySelector('.infobox')!;
    expect(box.textContent).toContain('Costs');
    const items = [...box.querySelectorAll('ul.items li')].map((li) => li.textContent);
    expect(items).toEqual(['A year of memory – per working', 'Silence']);
    expect(box.textContent).not.toContain('Limits');
    expect(box.textContent).toContain('Tide-born');
    expect(document.body.textContent).not.toContain('[object Object]');
    expect(document.querySelector('.wiki-entry a.wikilink')).not.toBeNull();
  });

  it('shows a deleted link target in an infobox field as unknown, not as an id', () => {
    render(page({ entries: {} }));
    expect(document.querySelector('.infobox')!.textContent).toContain('Unknown or deleted entry');
    expect(document.querySelector('.infobox')!.textContent).not.toContain('mira');
  });

  it('shows a preview card on hover and on focus, and Escape dismisses it', () => {
    render(page());
    const link = document.querySelector('.wiki-entry a.wikilink') as HTMLAnchorElement;
    link.dispatchEvent(new MouseEvent('mouseenter'));
    flushSync();
    let card = document.querySelector('[role=tooltip]')!;
    expect(card.textContent).toContain('Mira Cole');
    expect(card.textContent).toContain('The ferrywoman.');
    expect(link.getAttribute('aria-describedby')).toBe(card.id);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    flushSync();
    expect(document.querySelector('[role=tooltip]')).toBeNull();
    expect(link.hasAttribute('aria-describedby')).toBe(false);
    link.dispatchEvent(new FocusEvent('focus'));
    flushSync();
    card = document.querySelector('[role=tooltip]')!;
    expect(card.textContent).toContain('Mira Cole');
    link.dispatchEvent(new FocusEvent('blur'));
  });

  it('slots extension content in (family tree and place sections arrive in later steps)', async () => {
    const { createRawSnippet } = await import('svelte');
    const snip = (id: string) => createRawSnippet(() => ({ render: () => `<div id="${id}">x</div>` }));
    render(page(), { lead: snip('lead'), aside: snip('aside'), sections: snip('sections') });
    for (const id of ['lead', 'aside', 'sections']) expect(document.getElementById(id)).not.toBeNull();
  });

  it('hides the Edit link when no editHref is given (published site)', () => {
    render(page(), { editHref: null });
    expect([...document.querySelectorAll('a')].some((a) => a.textContent === 'Edit')).toBe(false);
  });
});

describe('AppearsIn across books', () => {
  const ap = (id: string, book: string, title: string) => ({ chapter_id: id, book_id: book, book_title: `Book ${book}`, kind: 'chapter' as const, number_label: id, title, position: 1, mention_count: 1 });
  it('groups chapters under their book when there are several, in the order given', () => {
    const list = [ap('1', 'a', 'Start'), ap('2', 'a', 'Next'), ap('3', 'b', 'Return')];
    render(page({ appearances: list, firstAppearance: list[0] }));
    const heads = [...document.querySelectorAll('.book-h')].map((h) => h.textContent);
    expect(heads).toEqual(['Book a', 'Book b']);
    const lists = [...document.querySelectorAll('#appears-h')[0].parentElement!.querySelectorAll('ul')];
    expect(lists.map((u) => [...u.querySelectorAll('li')].map((li) => li.textContent!.replace(/\s+/g, ' ').trim()))).toEqual([
      ['Chapter 1. Start 1 mention', 'Chapter 2. Next 1 mention'],
      ['Chapter 3. Return 1 mention']
    ]);
    expect(document.body.textContent).toContain('in Book a');
  });
  it('shows no book headings for a single book', () => {
    render(page());
    expect(document.querySelector('.book-h')).toBeNull();
    expect(document.body.textContent).not.toContain('in B');
  });
});
