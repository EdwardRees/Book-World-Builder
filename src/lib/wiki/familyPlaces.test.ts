// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import EntryPage from './EntryPage.svelte';
import PlaceTree from './PlaceTree.svelte';
import { branchIds, treeKey, visibleRows } from './placeTree';
import type { WikiPageData } from './page';
import type { CharacterRelatives, PlaceTreeNode } from '$lib/types';
import { builtinById } from '$lib/templates';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

const base = (over: Partial<WikiPageData>): WikiPageData => ({
  id: 'x', name: 'X', type: 'character', subtype: null, summary: null, aliases: [], fields: {}, body: '{}', template: null, image: null,
  tags: [], links: [], backlinks: [], appearances: [], firstAppearance: null, relationships: [], memberships: [], members: [], entries: {}, ...over
});
const href = (_id: string, slug?: string) => `/wiki/${slug ?? _id}`;
const mountPage = (p: WikiPageData, extra: Record<string, unknown> = {}) => {
  app = mount(EntryPage, { target: document.body, props: { page: p, href, tagHref: () => '/t', ...extra } });
  flushSync();
};
const rel = (id: string, name: string) => ({ id, name, slug: id });

const relatives: CharacterRelatives = {
  parents: [{ ...rel('mum', 'Mum'), kind: 'biological', link_id: 'l1' }, { ...rel('sp', 'Stepdad'), kind: 'step', link_id: 'l2' }],
  partners: [
    { ...rel('w2', 'Second'), kind: 'marriage', ended: false, end_reason: null, partnership_id: 'p2' },
    { ...rel('w1', 'First'), kind: 'marriage', ended: true, end_reason: 'divorce', partnership_id: 'p1' }
  ],
  children: [{ ...rel('kid', 'Kid'), kind: 'adoptive', link_id: 'l3' }],
  siblings: [rel('sis', 'Sis')], half_siblings: [rel('half', 'Half')], step_siblings: [rel('ss', 'Stepsib')],
  grandparents: [rel('gran', 'Gran')], aunts_uncles: [rel('unc', 'Uncle')], cousins: [rel('cuz', 'Cuz')], in_laws: [rel('il', 'Inlaw')]
};

describe('character page: family', () => {
  it('shows parents, partners, children and siblings in a family box, naming non-biological links and ended partnerships in words', () => {
    mountPage(base({ name: 'Alex', relatives, memberships: [
      { id: 'm1', character_id: 'x', group_id: 'h', role: 'by marriage', rank: null, start_chapter_id: null, end_chapter_id: null, notes: null, group_name: 'House Voss', group_type: 'family' },
      { id: 'm2', character_id: 'x', group_id: 'f', role: 'spy', rank: null, start_chapter_id: null, end_chapter_id: null, notes: null, group_name: 'The Guild', group_type: 'faction' }
    ] }), { familyHref: '/family?entry=x' });
    const box = document.querySelector('aside.family')!;
    const text = box.textContent!;
    for (const w of ['Mum', 'Stepdad', 'Second', 'First', 'Kid', 'Sis', 'Half']) expect(text).toContain(w);
    expect(text).toContain('(step)');
    expect(text).toContain('(adoptive)');
    expect(text).toContain('marriage, ended (divorce)');
    expect(text).not.toContain('(biological)');
    // the house and its role are surfaced; a faction is not a house
    expect(text).toContain('House Voss');
    expect(text).toContain('(by marriage)');
    expect(text).not.toContain('The Guild');
    const mum = [...box.querySelectorAll('a')].find((a) => a.textContent === 'Mum') as HTMLAnchorElement;
    expect(mum.getAttribute('href')).toBe('/wiki/mum');
    expect([...box.querySelectorAll('a')].some((a) => a.getAttribute('href') === '/family?entry=x')).toBe(true);
    // the wider family sits in a section in the main column
    const section = document.querySelector('section[aria-labelledby="family-h"]')!;
    for (const w of ['Gran', 'Uncle', 'Cuz', 'Stepsib', 'Inlaw']) expect(section.textContent).toContain(w);
  });

  it('shows nothing when there is no family, and no tree link without a family href', () => {
    mountPage(base({ relatives: { ...relatives, parents: [], partners: [], children: [], siblings: [], half_siblings: [], step_siblings: [], grandparents: [], aunts_uncles: [], cousins: [], in_laws: [] } }));
    expect(document.querySelector('aside.family')).toBeNull();
    expect(document.querySelector('section[aria-labelledby="family-h"]')).toBeNull();
    app && unmount(app); document.body.innerHTML = '';
    mountPage(base({ relatives }));
    expect(document.querySelector('aside.family')).not.toBeNull();
    expect([...document.querySelectorAll('a')].some((a) => (a.getAttribute('href') ?? '').startsWith('/family'))).toBe(false);
  });

  it('non-characters get no family sections', () => {
    mountPage(base({ type: 'faction' }));
    expect(document.querySelector('aside.family')).toBeNull();
  });
});

describe('place page', () => {
  const place = (over: Partial<NonNullable<WikiPageData['place']>> = {}): WikiPageData['place'] => ({
    breadcrumb: [
      { id: 'c', name: 'Continent', slug: 'continent', subtype: 'continent' },
      { id: 'r', name: 'Region', slug: 'region', subtype: 'region' },
      { id: 'x', name: 'Saltmarsh', slug: 'saltmarsh', subtype: 'city' }
    ],
    children: [{ id: 'd', name: 'Docks', slug: 'docks', subtype: 'district', summary: 'Where ships come in.', child_count: 2 }],
    residents: [{ entry_id: 'mira', name: 'Mira', slug: 'mira', type: 'character', relationship_id: 'r1', label: null, description: 'the ferrywoman', start_chapter_id: null, end_chapter_id: null }],
    rulers: [{ entry_id: 'q', name: 'The Queen', slug: 'queen', type: 'character', relationship_id: 'r2', label: null, description: null, start_chapter_id: null, end_chapter_id: null }],
    basedHere: [{ entry_id: 'g', name: 'Guild', slug: 'guild', type: 'faction', relationship_id: 'r3', label: null, description: null, start_chapter_id: null, end_chapter_id: null }],
    maps: { maps: [{ id: 'm2', name: 'Saltmarsh street map' }], items: [{ map_id: 'm1', map_name: 'World', kind: 'pin', item_id: 'pin1', label: 'Saltmarsh', x: 0.25, y: 0.5 }] },
    ...over
  });
  const atlasHref = (m: string, i?: string) => `/atlas?map=${m}${i ? `&item=${i}` : ''}`;
  const mountPlace = (over: Partial<WikiPageData> = {}) =>
    mountPage(base({ id: 'x', name: 'Saltmarsh', type: 'place', subtype: 'city', template: builtinById('builtin:city'), fields: { ruler: 'q', population: 900 },
      entries: { q: { id: 'q', name: 'The Queen', slug: 'queen', type: 'character', summary: null } }, place: place(), ...over }), { atlasHref });

  it('has a breadcrumb of links ending in the current place', () => {
    mountPlace();
    const nav = document.querySelector('nav[aria-label="Where this place is"]')!;
    const links = [...nav.querySelectorAll('a')].map((a) => [a.textContent, a.getAttribute('href')]);
    expect(links).toEqual([['Continent', '/wiki/continent'], ['Region', '/wiki/region']]);
    expect(nav.querySelector('[aria-current="page"]')!.textContent).toBe('Saltmarsh');
  });

  it('has no breadcrumb for a top-level place', () => {
    mountPlace({ place: place({ breadcrumb: [{ id: 'x', name: 'Saltmarsh', slug: 'saltmarsh', subtype: 'city' }] }) });
    expect(document.querySelector('nav[aria-label="Where this place is"]')).toBeNull();
  });

  it('lists what it contains, residents, rulers, who is based there, and the map card', () => {
    mountPlace();
    const text = document.body.textContent!;
    expect(document.querySelector('#contains-h')!.textContent).toBe('Contains');
    expect(text).toContain('Docks');
    expect(text).toContain('2 places inside');
    expect(text).toContain('Where ships come in.');
    expect(document.querySelector('#residents-h')!.textContent).toBe('Notable residents');
    expect(text).toContain('the ferrywoman');
    expect(document.querySelector('#rulers-h')!.textContent).toBe('Ruled by');
    expect(document.querySelector('#based-h')!.textContent).toBe('Based here');
    const hrefs = [...document.querySelectorAll('a')].map((a) => a.getAttribute('href'));
    expect(hrefs).toContain('/wiki/docks');
    expect(hrefs).toContain('/wiki/mira');
    expect(hrefs).toContain('/wiki/guild');
    // map links: the pin deep-links to its item, an attached map to the map
    expect(hrefs).toContain('/atlas?map=m1&item=pin1');
    expect(hrefs).toContain('/atlas?map=m2');
    const loc = document.querySelector('svg[role="img"]')!;
    expect(loc.getAttribute('aria-label')).toContain('25% from the left');
    expect(loc.getAttribute('aria-label')).toContain('50% from the top');
  });

  it('infobox shows the ruler field as a link to the character', () => {
    mountPlace();
    const ruler = [...document.querySelectorAll('.infobox a')].find((a) => a.textContent === 'The Queen') as HTMLAnchorElement;
    expect(ruler.getAttribute('href')).toBe('/wiki/queen');
  });

  it('omits empty sections and the atlas links when no atlas is available', () => {
    mountPage(base({ type: 'place', place: place({ children: [], residents: [], rulers: [], basedHere: [] }) }));
    for (const id of ['contains-h', 'residents-h', 'rulers-h', 'based-h']) expect(document.getElementById(id)).toBeNull();
    expect(document.getElementById('map-h')).not.toBeNull();
    expect([...document.querySelectorAll('a')].some((a) => (a.getAttribute('href') ?? '').startsWith('/atlas'))).toBe(false);
    app && unmount(app); document.body.innerHTML = '';
    mountPage(base({ type: 'place', place: place({ maps: { maps: [], items: [] } }) }), { atlasHref });
    expect(document.getElementById('map-h')).toBeNull();
  });
});

describe('places tree', () => {
  const n = (id: string, children: PlaceTreeNode[] = []): PlaceTreeNode => ({ id, name: id.toUpperCase(), slug: id, subtype: null, summary: null, children });
  const tree = [n('a', [n('b', [n('c')]), n('d')]), n('e')];

  it('lists only rows under expanded branches, with levels and set positions', () => {
    const rows = visibleRows(tree, new Set(['a']));
    expect(rows.map((r) => [r.node.id, r.level, r.posinset, r.setsize, r.expanded])).toEqual([
      ['a', 1, 1, 2, true], ['b', 2, 1, 2, false], ['d', 2, 2, 2, false], ['e', 1, 2, 2, false]
    ]);
    expect(visibleRows(tree, new Set(['a', 'b'])).map((r) => r.node.id)).toEqual(['a', 'b', 'c', 'd', 'e']);
    expect(visibleRows(tree, new Set(['b'])).map((r) => r.node.id)).toEqual(['a', 'e']);
    expect(branchIds(tree)).toEqual(['a', 'b']);
  });

  it('follows the ARIA tree keys', () => {
    const open = new Set(['a']);
    const rows = visibleRows(tree, open); // a b d e
    expect(treeKey(rows, 'a', 'ArrowDown')).toEqual({ focus: 'b' });
    expect(treeKey(rows, 'e', 'ArrowDown')).toEqual({ focus: 'e' });
    expect(treeKey(rows, 'a', 'ArrowUp')).toEqual({ focus: 'a' });
    expect(treeKey(rows, 'd', 'ArrowUp')).toEqual({ focus: 'b' });
    expect(treeKey(rows, 'a', 'ArrowRight')).toEqual({ focus: 'b' }); // open branch: into the first child
    expect(treeKey(rows, 'b', 'ArrowRight')).toEqual({ focus: 'b', toggle: { id: 'b', expand: true } });
    expect(treeKey(rows, 'd', 'ArrowRight')).toEqual({ focus: 'd' }); // a leaf
    expect(treeKey(rows, 'a', 'ArrowLeft')).toEqual({ focus: 'a', toggle: { id: 'a', expand: false } });
    expect(treeKey(rows, 'b', 'ArrowLeft')).toEqual({ focus: 'a' }); // a closed branch: out to the parent
    expect(treeKey(rows, 'd', 'ArrowLeft')).toEqual({ focus: 'a' });
    expect(treeKey(rows, 'e', 'ArrowLeft')).toEqual({ focus: 'e' }); // top level
    expect(treeKey(rows, 'd', 'Home')).toEqual({ focus: 'a' });
    expect(treeKey(rows, 'a', 'End')).toEqual({ focus: 'e' });
    expect(treeKey(rows, 'd', 'Enter')).toEqual({ focus: 'd', activate: true });
    expect(treeKey(rows, 'd', 'x')).toBeNull();
    expect(treeKey(rows, 'gone', 'ArrowDown')).toEqual({ focus: 'a' });
    expect(treeKey([], 'a', 'ArrowDown')).toBeNull();
  });

  it('renders a tree widget with levels, one tab stop, and keyboard open/close', () => {
    app = mount(PlaceTree, { target: document.body, props: { nodes: tree, href } });
    flushSync();
    const t = document.querySelector('[role="tree"]')!;
    expect(t.getAttribute('aria-label')).toBe('Places');
    let items = [...t.querySelectorAll('[role="treeitem"]')] as HTMLElement[];
    expect(items.map((i) => i.dataset.id)).toEqual(['a', 'b', 'd', 'e']);
    expect(items.map((i) => i.getAttribute('aria-level'))).toEqual(['1', '2', '2', '1']);
    expect(items[0].getAttribute('aria-expanded')).toBe('true');
    expect(items[1].getAttribute('aria-expanded')).toBe('false');
    expect(items[2].hasAttribute('aria-expanded')).toBe(false);
    expect(items.filter((i) => i.tabIndex === 0)).toHaveLength(1);
    // Right on a closed branch opens it
    items[1].focus();
    items[1].dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
    flushSync();
    items = [...t.querySelectorAll('[role="treeitem"]')] as HTMLElement[];
    expect(items.map((i) => i.dataset.id)).toEqual(['a', 'b', 'c', 'd', 'e']);
    // Left on the top branch closes it
    items[0].dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true }));
    flushSync();
    expect([...t.querySelectorAll('[role="treeitem"]')].map((i) => (i as HTMLElement).dataset.id)).toEqual(['a', 'e']);
    // buttons
    const buttons = [...document.querySelectorAll('button')];
    buttons.find((b) => b.textContent === 'Expand all')!.click();
    flushSync();
    expect(t.querySelectorAll('[role="treeitem"]')).toHaveLength(5);
    buttons.find((b) => b.textContent === 'Collapse all')!.click();
    flushSync();
    expect(t.querySelectorAll('[role="treeitem"]')).toHaveLength(2);
    // links point at the pages
    expect((t.querySelector('a') as HTMLAnchorElement).getAttribute('href')).toBe('/wiki/a');
  });

  it('says so when there are no places', () => {
    app = mount(PlaceTree, { target: document.body, props: { nodes: [], href } });
    flushSync();
    expect(document.querySelector('[role="tree"]')).toBeNull();
    expect(document.body.textContent).toContain('No places yet');
  });
});
