import { describe, expect, it } from 'vitest';
import {
  CARD_H, CARD_W, buildOutline, exportFileName, familyCountsText, inlineCssVars, initials, layoutFamily, lifeSpan, linkKindLabel, parentsText,
  SIBLING_KINDS, partnerClusters, partnershipText, shiftPath, siblingDash, siblingKindLabel, standaloneSvg, truncate
} from './family';
import type { FamilyGraph, FamilyLink, FamilyLinkKind, FamilyNode, Partnership, PartnershipKind, SiblingKind, SiblingLink } from './types';

const node = (id: string, over: Partial<FamilyNode> = {}): FamilyNode => ({
  id, name: id.toUpperCase(), slug: id, profile_asset_id: null, born: null, died: null, ...over
});
let n = 0;
const link = (parent: string, child: string, kind: FamilyLinkKind = 'biological', order: number | null = null): FamilyLink => ({
  id: `l${++n}`, parent_id: parent, child_id: child, kind, child_order: order, start_chapter_id: null, end_chapter_id: null, notes: null
});
const partner = (a: string, b: string, kind: PartnershipKind = 'marriage', over: Partial<Partnership> = {}): Partnership => ({
  id: `p${++n}`, entry_a_id: a, entry_b_id: b, kind, start_chapter_id: null, end_chapter_id: null, end_reason: null, notes: null, ...over
});
const sibling = (a: string, b: string, kind: SiblingKind = 'full'): SiblingLink => ({
  id: `s${++n}`, entry_a_id: a, entry_b_id: b, kind, notes: null
});
const graph = (ids: string[], links: FamilyLink[], partnerships: Partnership[], focus = ids[0], siblings: SiblingLink[] = []): FamilyGraph => ({
  focus_id: focus, nodes: ids.map((i) => node(i)), links, partnerships, sibling_links: siblings
});

const person = (l: ReturnType<typeof layoutFamily>, id: string) => l.people.find((p) => p.id === id)!;
const cx = (l: ReturnType<typeof layoutFamily>, id: string) => person(l, id).x + CARD_W / 2;
const overlaps = (l: ReturnType<typeof layoutFamily>) => {
  const ps = l.people;
  for (let i = 0; i < ps.length; i++)
    for (let j = i + 1; j < ps.length; j++) {
      const a = ps[i], b = ps[j];
      if (a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h) return [a.id, b.id];
    }
  return null;
};

describe('partner clusters', () => {
  it('keeps everyone, with partners as neighbours', () => {
    expect(partnerClusters(['a', 'b', 'c'], [])).toEqual([['a'], ['b'], ['c']]);
    expect(partnerClusters(['a', 'b', 'c'], [{ entry_a_id: 'a', entry_b_id: 'b' }])).toEqual([['a', 'b'], ['c']]);
  });
  it('puts a person with two partners in the middle (remarriage, polygamy)', () => {
    const row = partnerClusters(['x', 'a', 'b'], [{ entry_a_id: 'a', entry_b_id: 'x' }, { entry_a_id: 'x', entry_b_id: 'b' }])[0];
    expect(row).toHaveLength(3);
    expect(row[1]).toBe('x');
  });
  it('orders longer chains and stars without losing anyone', () => {
    const chain = partnerClusters(['a', 'b', 'c', 'd'], [
      { entry_a_id: 'a', entry_b_id: 'b' }, { entry_a_id: 'b', entry_b_id: 'c' }, { entry_a_id: 'c', entry_b_id: 'd' }
    ])[0];
    expect([...chain].sort()).toEqual(['a', 'b', 'c', 'd']);
    // every partnership is between neighbours in a chain
    const adjacent = (x: string, y: string) => Math.abs(chain.indexOf(x) - chain.indexOf(y)) === 1;
    expect(adjacent('a', 'b') && adjacent('b', 'c') && adjacent('c', 'd')).toBe(true);
    const star = partnerClusters(['h', 'a', 'b', 'c'], [
      { entry_a_id: 'h', entry_b_id: 'a' }, { entry_a_id: 'h', entry_b_id: 'b' }, { entry_a_id: 'h', entry_b_id: 'c' }
    ])[0];
    expect([...star].sort()).toEqual(['a', 'b', 'c', 'h']);
  });
  it('ignores partnerships with unknown people or oneself, and duplicates', () => {
    expect(partnerClusters(['a', 'b'], [{ entry_a_id: 'a', entry_b_id: 'zz' }, { entry_a_id: 'a', entry_b_id: 'a' }])).toEqual([['a'], ['b']]);
    expect(partnerClusters(['a', 'b'], [{ entry_a_id: 'a', entry_b_id: 'b' }, { entry_a_id: 'b', entry_b_id: 'a' }])).toEqual([['a', 'b']]);
  });
});

describe('layout: the basic family', () => {
  const g = graph(['mum', 'dad', 'kid1', 'kid2'], [link('mum', 'kid1'), link('dad', 'kid1'), link('mum', 'kid2'), link('dad', 'kid2')], [partner('mum', 'dad')]);
  const l = layoutFamily(g);

  it('puts parents above children and partners side by side on one row', () => {
    expect(person(l, 'mum').y).toBe(person(l, 'dad').y);
    expect(Math.abs(person(l, 'mum').x - person(l, 'dad').x)).toBeGreaterThan(CARD_W);
    expect(Math.abs(person(l, 'mum').x - person(l, 'dad').x)).toBeLessThan(CARD_W * 1.5);
    expect(person(l, 'kid1').y).toBeGreaterThan(person(l, 'mum').y + CARD_H);
    expect(person(l, 'kid1').y).toBe(person(l, 'kid2').y);
  });
  it('centres the children beneath the partnership', () => {
    const mid = (cx(l, 'mum') + cx(l, 'dad')) / 2;
    const kids = (cx(l, 'kid1') + cx(l, 'kid2')) / 2;
    expect(Math.abs(mid - kids)).toBeLessThan(CARD_W / 2);
  });
  it('draws one partner line and one drop per child from the shared junction', () => {
    expect(l.partnerLines).toHaveLength(1);
    expect(l.partnerLines[0].adjacent).toBe(true);
    expect(l.parentEdges).toHaveLength(2);
    for (const e of l.parentEdges) {
      expect([...e.parentIds].sort()).toEqual(['dad', 'mum']);
      expect(e.dashed).toBe(false);
      expect(e.d.startsWith(`M${l.partnerLines[0].junction.x} ${l.partnerLines[0].junction.y}`)).toBe(true);
    }
    // marriage is a double line, a plain partnership a single one
    expect(l.partnerLines[0].d.match(/M/g)).toHaveLength(2);
    const single = layoutFamily({ ...g, partnerships: [partner('mum', 'dad', 'partnership')] });
    expect(single.partnerLines[0].d.match(/M/g)).toHaveLength(1);
  });
  it('has no overlaps and a size that contains everyone', () => {
    expect(overlaps(l)).toBeNull();
    for (const p of l.people) {
      expect(p.x).toBeGreaterThanOrEqual(0);
      expect(p.x + p.w).toBeLessThanOrEqual(l.width);
      expect(p.y + p.h).toBeLessThanOrEqual(l.height);
    }
  });
  it('is deterministic', () => {
    expect(layoutFamily(g)).toEqual(l);
  });
});

describe('layout: hard cases', () => {
  it('handles an empty graph and a lone person', () => {
    expect(layoutFamily(graph([], [], []))).toEqual({ x: 0, y: 0, width: 0, height: 0, people: [], partnerLines: [], parentEdges: [], siblingLines: [] });
    const one = layoutFamily(graph(['a'], [], []));
    expect(one.people).toHaveLength(1);
    expect(one.width).toBeGreaterThan(CARD_W);
  });

  it('an unknown second parent: the child hangs from the one parent', () => {
    const l = layoutFamily(graph(['mum', 'kid'], [link('mum', 'kid')], []));
    expect(l.partnerLines).toHaveLength(0);
    expect(l.parentEdges).toHaveLength(1);
    expect(l.parentEdges[0].parentIds).toEqual(['mum']);
    expect(person(l, 'kid').y).toBeGreaterThan(person(l, 'mum').y);
    expect(Math.abs(cx(l, 'kid') - cx(l, 'mum'))).toBeLessThan(1);
    // a straight drop
    expect(l.parentEdges[0].d).toMatch(/^M[\d.]+ [\d.]+V[\d.]+$/);
  });

  it('multiple partners and half-siblings: the person sits between partners, children under the right couple', () => {
    // dad has two partners, a child with each; the children are half-siblings
    const g = graph(
      ['dad', 'w1', 'w2', 'c1', 'c2'],
      [link('dad', 'c1'), link('w1', 'c1'), link('dad', 'c2'), link('w2', 'c2')],
      [partner('dad', 'w1', 'marriage', { end_reason: 'death' }), partner('dad', 'w2')]
    );
    const l = layoutFamily(g);
    expect(overlaps(l)).toBeNull();
    const row = ['w1', 'dad', 'w2'].map((i) => person(l, i));
    expect(new Set(row.map((p) => p.y)).size).toBe(1);
    const xs = [person(l, 'w1').x, person(l, 'dad').x, person(l, 'w2').x];
    expect(xs[1]).toBeGreaterThan(Math.min(xs[0], xs[2]));
    expect(xs[1]).toBeLessThan(Math.max(xs[0], xs[2]));
    expect(l.partnerLines).toHaveLength(2);
    expect(l.partnerLines.every((p) => p.adjacent)).toBe(true);
    expect(l.partnerLines.filter((p) => p.ended)).toHaveLength(1);
    // each child hangs from its own couple's junction (two distinct junction x values)
    const j = new Set(l.parentEdges.map((e) => e.d.split('V')[0]));
    expect(j.size).toBe(2);
    expect(l.parentEdges).toHaveLength(2);
  });

  it('remarriage of the same pair is one line, ended only if every marriage ended', () => {
    const g = graph(['a', 'b'], [], [partner('a', 'b', 'marriage', { end_reason: 'divorce' }), partner('b', 'a', 'marriage')]);
    const l = layoutFamily(g);
    expect(l.partnerLines).toHaveLength(1);
    expect(l.partnerLines[0].ids).toHaveLength(2);
    expect(l.partnerLines[0].ended).toBe(false);
    const both = layoutFamily(graph(['a', 'b'], [], [partner('a', 'b', 'marriage', { end_reason: 'divorce' }), partner('a', 'b', 'marriage', { end_chapter_id: 'c' })]));
    expect(both.partnerLines[0].ended).toBe(true);
  });

  it('adoptive, step and foster links are dashed and labelled; biological are not', () => {
    const g = graph(['p', 'b', 'a', 's', 'f', 'w'], [
      link('p', 'b'), link('p', 'a', 'adoptive'), link('p', 's', 'step'), link('p', 'f', 'foster'), link('p', 'w', 'guardian')
    ], []);
    const l = layoutFamily(g);
    const byChild = (c: string) => l.parentEdges.find((e) => e.childId === c)!;
    expect(byChild('b').dashed).toBe(false);
    expect(byChild('b').label).toBeNull();
    for (const c of ['a', 's', 'f', 'w']) {
      expect(byChild(c).dashed).toBe(true);
      expect(byChild(c).label).not.toBeNull();
    }
    expect(byChild('a').kind).toBe('adoptive');
    expect(overlaps(l)).toBeNull();
  });

  it('a child whose two parents' + ' links differ in kind gets one edge per parent', () => {
    const g = graph(['m', 'd', 'k'], [link('m', 'k', 'biological'), link('d', 'k', 'adoptive')], [partner('m', 'd')]);
    const l = layoutFamily(g);
    expect(l.parentEdges).toHaveLength(2);
    expect(l.parentEdges.map((e) => e.kind).sort()).toEqual(['adoptive', 'biological']);
    expect(l.parentEdges.every((e) => e.parentIds.length === 1)).toBe(true);
  });

  it('unmarried co-parents get two edges and sit above the child', () => {
    const l = layoutFamily(graph(['m', 'd', 'k'], [link('m', 'k'), link('d', 'k')], []));
    expect(l.parentEdges).toHaveLength(2);
    expect(person(l, 'k').y).toBeGreaterThan(person(l, 'm').y);
    expect(overlaps(l)).toBeNull();
  });

  it('three generations with a spouse from outside: generations stack, no overlaps', () => {
    const ids = ['gp1', 'gp2', 'mum', 'dad', 'kid', 'aunt', 'cousin'];
    const g = graph(ids, [
      link('gp1', 'mum'), link('gp2', 'mum'), link('gp1', 'aunt'), link('gp2', 'aunt'),
      link('mum', 'kid'), link('dad', 'kid'), link('aunt', 'cousin')
    ], [partner('gp1', 'gp2'), partner('mum', 'dad')]);
    const l = layoutFamily(g);
    expect(overlaps(l)).toBeNull();
    expect(person(l, 'gp1').y).toBeLessThan(person(l, 'mum').y);
    expect(person(l, 'mum').y).toBeLessThan(person(l, 'kid').y);
    expect(person(l, 'mum').y).toBe(person(l, 'dad').y);
    expect(person(l, 'mum').y).toBe(person(l, 'aunt').y);
    expect(person(l, 'kid').y).toBe(person(l, 'cousin').y);
  });

  it('a generation-skipping link is routed, and a data cycle does not crash', () => {
    const skip = layoutFamily(graph(['g', 'm', 'k'], [link('g', 'm'), link('m', 'k'), link('g', 'k', 'guardian')], []));
    expect(skip.parentEdges).toHaveLength(3);
    expect(overlaps(skip)).toBeNull();
    for (const e of skip.parentEdges) expect(e.d).toMatch(/^M/);
    const loop = layoutFamily(graph(['a', 'b', 'c'], [link('a', 'b'), link('b', 'c'), link('c', 'a')], []));
    expect(loop.people).toHaveLength(3);
    expect(overlaps(loop)).toBeNull();
  });

  it('a non-adjacent partner pair gets an arc', () => {
    const l = layoutFamily(graph(['h', 'a', 'b', 'c'], [], [partner('h', 'a'), partner('h', 'b'), partner('h', 'c')]));
    expect(l.partnerLines).toHaveLength(3);
    expect(l.partnerLines.some((p) => !p.adjacent && p.d.includes('Q'))).toBe(true);
    expect(overlaps(l)).toBeNull();
    for (const p of l.people) expect(p.y + p.h).toBeLessThanOrEqual(l.height);
  });

  it('ignores links and partnerships that mention people not in the graph', () => {
    const l = layoutFamily(graph(['a', 'b'], [link('a', 'ghost'), link('ghost', 'b')], [partner('a', 'ghost')]));
    expect(l.parentEdges).toHaveLength(0);
    expect(l.partnerLines).toHaveLength(0);
  });

  it('handles a wide family (12 children) without overlap', () => {
    const kids = Array.from({ length: 12 }, (_, i) => `k${i}`);
    const l = layoutFamily(graph(['m', 'd', ...kids], kids.flatMap((k) => [link('m', k), link('d', k)]), [partner('m', 'd')]));
    expect(overlaps(l)).toBeNull();
    expect(l.parentEdges).toHaveLength(12);
  });

  it('keeps sibling order from child_order where nothing else decides', () => {
    const l = layoutFamily(graph(['p', 'x', 'y', 'z'], [link('p', 'x', 'biological', 2), link('p', 'y', 'biological', 0), link('p', 'z', 'biological', 1)], []));
    const order = ['x', 'y', 'z'].sort((a, b) => cx(l, a) - cx(l, b));
    expect(order).toEqual(['y', 'z', 'x']);
    const kids = Array.from({ length: 6 }, (_, i) => `k${i}`);
    const shuffled = [3, 0, 5, 1, 4, 2].map((i) => link('q', kids[i], 'biological', i));
    const l2 = layoutFamily(graph(['q', ...kids], shuffled, []));
    expect([...kids].sort((a, b) => cx(l2, a) - cx(l2, b))).toEqual(kids);
    // the same with two parents who are partners
    const l3 = layoutFamily(graph(['m', 'd', ...kids], kids.flatMap((k, i) => [link('m', k, 'biological', 5 - i), link('d', k, 'biological', 5 - i)]), [partner('m', 'd')]));
    expect([...kids].sort((a, b) => cx(l3, a) - cx(l3, b))).toEqual([...kids].reverse());
  });
});

describe('layout: sibling links', () => {
  it('parentless siblings sit on the same row', () => {
    const l = layoutFamily(graph(['a', 'b', 'kid'], [link('a', 'kid')], [], 'a', [sibling('a', 'b')]));
    expect(person(l, 'a').y).toBe(person(l, 'b').y);
    expect(l.siblingLines).toHaveLength(1);
    expect(l.siblingLines[0].kind).toBe('full');
    expect(l.siblingLines[0].d.length).toBeGreaterThan(0);
    expect(overlaps(l)).toBeNull();
    // the virtual sibling node adds no empty row above the top generation
    expect(Math.min(...l.people.map((p) => p.y))).toBe(24);
  });

  it('a sibling link moves a parentless person down to the row of a sibling whose parent is shown', () => {
    const g = graph(['a', 'b', 'kid', 'p'], [link('a', 'kid'), link('p', 'b')], [], 'a');
    expect(person(layoutFamily(g), 'a').y).not.toBe(person(layoutFamily(g), 'b').y);
    const l = layoutFamily({ ...g, sibling_links: [sibling('a', 'b')] });
    expect(person(l, 'a').y).toBe(person(l, 'b').y);
    expect(person(l, 'kid').y).toBeGreaterThan(person(l, 'a').y);
    expect(overlaps(l)).toBeNull();
  });

  it('siblings with a shared parent are not drawn twice', () => {
    // the shared parent's connectors already show them as siblings: no extra sibling line
    const l = layoutFamily(graph(['p', 'a', 'b'], [link('p', 'a'), link('p', 'b')], [], 'p', [sibling('a', 'b', 'half')]));
    expect(l.siblingLines).toEqual([]);
    expect(overlaps(l)).toBeNull();
  });

  it('a parentless sibling pair gets a line of each kind', () => {
    const l = layoutFamily(graph(['a', 'b', 'c', 'd', 'e', 'f'], [], [], 'a',
      [sibling('a', 'b', 'full'), sibling('c', 'd', 'half'), sibling('e', 'f', 'step')]));
    expect(l.siblingLines.map((s) => [s.aId, s.bId, s.kind])).toEqual([['a', 'b', 'full'], ['c', 'd', 'half'], ['e', 'f', 'step']]);
  });

  it('sibling link across generations does not throw', () => {
    const l = layoutFamily(graph(['a', 'm', 'b'], [link('a', 'm'), link('m', 'b')], [], 'a', [sibling('a', 'b')]));
    expect(l.people.map((p) => p.id).sort()).toEqual(['a', 'b', 'm']);
    expect(overlaps(l)).toBeNull();
    expect(l.siblingLines).toHaveLength(1);
    expect(l.siblingLines[0].d).toMatch(/^M/);
  });

  it('sibling triangle lays out', () => {
    const l = layoutFamily(graph(['a', 'b', 'c'], [], [], 'a', [sibling('a', 'b'), sibling('b', 'c'), sibling('a', 'c', 'step')]));
    expect(l.siblingLines).toHaveLength(3);
    expect(new Set(['a', 'b', 'c'].map((id) => person(l, id).y)).size).toBe(1);
    expect(overlaps(l)).toBeNull();
  });

  it('a sibling cycle with parent links and partners in the same cluster does not throw', () => {
    const l = layoutFamily(graph(['a', 'b', 'c'], [link('a', 'b'), link('b', 'c')], [partner('a', 'c')], 'a',
      [sibling('a', 'c'), sibling('c', 'a'), sibling('b', 'ghost'), sibling('a', 'a')]));
    expect(l.people).toHaveLength(3);
    expect(overlaps(l)).toBeNull();
    // links to people outside the graph or to oneself are not drawn; partners are still drawn as siblings
    expect(l.siblingLines.map((s) => [s.aId, s.bId])).toEqual([['a', 'c'], ['c', 'a']]);
  });

  it('a graph without sibling links lays out exactly as before', () => {
    const ids = ['p', 'q', 'x', 'y'];
    const links = [link('p', 'x'), link('q', 'y')];
    expect(layoutFamily(graph(ids, links, [], 'p', [sibling('x', 'ghost')])).people).toEqual(layoutFamily(graph(ids, links, [])).people);
  });

  it('the connector follows a dragged card', () => {
    const g = graph(['a', 'b'], [], [], 'a', [sibling('a', 'b')]);
    const before = layoutFamily(g).siblingLines[0].d;
    const moved = layoutFamily(g, new Map([['b', { x: 120, y: 80 }]]));
    expect(moved.siblingLines[0].d).not.toBe(before);
    expect(moved.siblingLines[0].d).toContain(String(person(moved, 'b').y));
  });

  it('siblingDash: full is solid, half dashed, step dotted', () => {
    expect(siblingDash('full')).toBeNull();
    expect(siblingDash('half')).toBe('6 4');
    expect(siblingDash('step')).toBe('2 3');
  });
});

describe('path helpers', () => {
  it('shifts absolute coordinates only', () => {
    expect(shiftPath('M10 20V30H40L5 6Q1 2 3 4', 100)).toBe('M110 20V30H140L105 6Q101 2 103 4');
  });
});

describe('outline (the list view)', () => {
  const g = graph(
    ['gran', 'mum', 'dad', 'alex', 'adopted'],
    [link('gran', 'mum'), link('mum', 'alex', 'biological', 0), link('dad', 'alex'), link('mum', 'adopted', 'adoptive', 1)],
    [partner('mum', 'dad', 'marriage', { end_reason: 'divorce' })]
  );
  const o = buildOutline(g);
  it('lists people with no parents at the top', () => {
    expect(o.map((i) => i.node.id)).toEqual(['gran', 'dad']);
  });
  it('nests children with their link kind and shows partners and parents', () => {
    const gran = o[0];
    expect(gran.children.map((c) => c.node.id)).toEqual(['mum']);
    const mum = gran.children[0];
    expect(mum.kindUnder).toBe('biological');
    expect(mum.partners.map((p) => p.text)).toEqual(['marriage, ended (divorce)']);
    expect(mum.children.map((c) => [c.node.id, c.kindUnder])).toEqual([['alex', 'biological'], ['adopted', 'adoptive']]);
    const alex = mum.children[0];
    expect(parentsText(alex.parents)).toBe('MUM (biological), DAD (biological)');
  });
  it('describes a person once and refers to them under their other parent', () => {
    const dad = o[1];
    expect(dad.children.map((c) => [c.node.id, c.reference])).toEqual([['alex', true]]);
    expect(dad.children[0].children).toEqual([]);
    const all = (items: typeof o): string[] => items.flatMap((i) => [...(i.reference ? [] : [i.node.id]), ...all(i.children)]);
    expect(all(o).sort()).toEqual(['adopted', 'alex', 'dad', 'gran', 'mum']);
  });
  it('lists a person\'s siblings by kind, from either end of the link, only when both are in the graph', () => {
    const sg = graph(['a', 'b', 'c'], [], [], 'a', [sibling('a', 'b', 'half'), sibling('c', 'a', 'step'), sibling('b', 'zz')]);
    const items = buildOutline(sg);
    const of = (id: string) => items.find((i) => i.node.id === id)!;
    expect(of('a').siblings.map((s) => [s.node.id, s.kind, s.text])).toEqual([['b', 'half', 'Half-sibling'], ['c', 'step', 'Step-sibling']]);
    expect(of('b').siblings.map((s) => [s.node.id, s.kind])).toEqual([['a', 'half']]);
    expect(of('c').siblings.map((s) => [s.node.id, s.kind])).toEqual([['a', 'step']]);
  });
  it('lists everyone even in a data cycle', () => {
    const c = buildOutline(graph(['a', 'b'], [link('a', 'b'), link('b', 'a')], []));
    const all = (items: typeof c): string[] => items.flatMap((i) => [i.node.id, ...all(i.children)]);
    expect(new Set(all(c))).toEqual(new Set(['a', 'b']));
  });
});

describe('labels', () => {
  it('formats life spans, initials and truncation', () => {
    expect(lifeSpan({ born: '412', died: '460' })).toBe('b. 412 – d. 460');
    expect(lifeSpan({ born: '412', died: null })).toBe('b. 412');
    expect(lifeSpan({ born: null, died: '460' })).toBe('d. 460');
    expect(lifeSpan({ born: null, died: null })).toBe('');
    expect(initials('Mira Voss')).toBe('MV');
    expect(initials('  ada ')).toBe('A');
    expect(initials('Ana Maria de la Cruz')).toBe('AC');
    expect(initials('')).toBe('?');
    expect(truncate('short', 10)).toBe('short');
    expect(truncate('a very long name indeed', 10)).toBe('a very lo…');
    expect(partnershipText({ kind: 'marriage', end_chapter_id: null, end_reason: null })).toBe('marriage');
    expect(partnershipText({ kind: 'betrothal', end_chapter_id: 'c', end_reason: null })).toBe('betrothal, ended');
    expect(linkKindLabel('step')).toBe('step');
    expect(exportFileName('Mira: of "Saltmarsh"', 'svg')).toBe('Mira of Saltmarsh family tree.svg');
    expect(exportFileName('///', 'png')).toBe('family tree.png');
  });
});

describe('standalone SVG export', () => {
  const vars: Record<string, string> = { '--fg': '#111111', '--muted': '#666', '--m-character': '#7a4fd6' };
  const resolve = (n: string) => vars[n];
  it('resolves CSS variables, with fallbacks', () => {
    expect(inlineCssVars('stroke="var(--fg)" fill="var( --muted )"', resolve)).toBe('stroke="#111111" fill="#666"');
    expect(inlineCssVars('style="fill: var(--nope, #abc)"', resolve)).toBe('style="fill: #abc"');
    expect(inlineCssVars('style="fill: var(--nope)"', resolve)).toBe('style="fill: currentColor"');
    expect(inlineCssVars('style="font: 13px var(--f)"', (n) => (n === '--f' ? '"Segoe UI", serif' : undefined))).toBe("style=\"font: 13px 'Segoe UI', serif\"");
    expect(inlineCssVars('style="stroke: color-mix(in srgb, var(--m-character) 30%, white)"', resolve)).toBe(
      'style="stroke: color-mix(in srgb, #7a4fd6 30%, white)"'
    );
  });
  it('produces a self-contained document', () => {
    const live = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" class="svelte-x" role="group"><g tabindex="0" role="link" aria-label="Mira, b. 1. Press Enter to open the wiki page, F to centre the tree on them" class="person svelte-x"><path d="M0 0" style="stroke: var(--fg)"/></g></svg>';
    const out = standaloneSvg(live, { width: 100.2, height: 50 }, { title: 'A & B tree', description: 'Family of <A>', background: '#fbfaf7', resolve });
    expect(out.startsWith('<?xml')).toBe(true);
    expect(out).toContain('width="101" height="50"');
    expect(out).toContain('<title id="tree-title">A &amp; B tree</title>');
    expect(out).toContain('Family of &lt;A&gt;');
    expect(out).toContain('fill="#fbfaf7"');
    expect(out).toContain('stroke: #111111');
    expect(out).not.toMatch(/var\(/);
    expect(out).not.toContain('tabindex');
    expect(out).toContain('aria-label="Mira, b. 1"');
    expect(out).not.toContain('role="link"');
    expect(out).not.toContain('svelte-x');
    expect(out.trim().endsWith('</svg>')).toBe(true);
    expect((out.match(/<svg\b/g) ?? []).length).toBe(1);
    expect(() => standaloneSvg('<div></div>', { width: 1, height: 1 }, { title: '', description: '', background: '#fff', resolve })).toThrow();
  });
});

describe('manual offsets on top of the computed layout', () => {
  const g = graph(['mum', 'dad', 'kid'], [link('mum', 'kid'), link('dad', 'kid')], [partner('mum', 'dad')]);
  const base = layoutFamily(g);

  it('no offsets, an empty map and zero offsets all give the computed layout', () => {
    expect(layoutFamily(g, new Map())).toEqual(base);
    expect(layoutFamily(g, new Map([['kid', { x: 0, y: 0 }]]))).toEqual(base);
    expect(base.x).toBe(0);
    expect(base.y).toBe(0);
  });

  it('adds the offset to one card and keeps the others and the computed position', () => {
    const l = layoutFamily(g, new Map([['kid', { x: 100, y: 30 }]]));
    expect(person(l, 'kid').x).toBe(person(base, 'kid').x + 100);
    expect(person(l, 'kid').y).toBe(person(base, 'kid').y + 30);
    expect(person(l, 'kid').bx).toBe(person(base, 'kid').x);
    expect(person(l, 'mum').x).toBe(person(base, 'mum').x);
  });

  it('re-routes the connector to the moved card', () => {
    const before = base.parentEdges[0].d;
    const l = layoutFamily(g, new Map([['kid', { x: 200, y: 0 }]]));
    expect(l.parentEdges[0].d).not.toBe(before);
    expect(l.parentEdges[0].d.endsWith(`H${cx(l, 'kid')}V${person(l, 'kid').y}`)).toBe(true);
  });

  it('moving one partner away turns their line into an arc and keeps the children hanging from it', () => {
    expect(base.partnerLines[0].adjacent).toBe(true);
    const l = layoutFamily(g, new Map([['dad', { x: 300, y: 0 }]]));
    expect(l.partnerLines[0].adjacent).toBe(false);
    expect(l.partnerLines[0].d).toContain('Q');
    expect(l.parentEdges[0].d.startsWith(`M${l.partnerLines[0].junction.x} ${l.partnerLines[0].junction.y}`)).toBe(true);
  });

  it('grows the drawing when a card is moved out of it, never leaving it outside the box', () => {
    const l = layoutFamily(g, new Map([['mum', { x: -500, y: -200 }], ['kid', { x: 400, y: 400 }]]));
    expect(l.x).toBeLessThan(0);
    expect(l.y).toBeLessThan(0);
    for (const p of l.people) {
      expect(p.x).toBeGreaterThanOrEqual(l.x);
      expect(p.y).toBeGreaterThanOrEqual(l.y);
      expect(p.x + p.w).toBeLessThanOrEqual(l.x + l.width);
      expect(p.y + p.h).toBeLessThanOrEqual(l.y + l.height);
    }
  });

  it('a card dragged above its parent still gets a plain line instead of a broken bus', () => {
    const l = layoutFamily(g, new Map([['kid', { x: 0, y: -400 }]]));
    expect(l.parentEdges[0].d).toMatch(/L/);
  });

  it('ignores offsets for people who are not in the tree and non-finite numbers', () => {
    const l = layoutFamily(g, new Map([['ghost', { x: 5, y: 5 }], ['kid', { x: Number.NaN, y: Infinity }]]));
    expect(l.people).toEqual(base.people);
  });

  it('a standalone svg can start left of and above the origin', () => {
    const out = standaloneSvg('<svg><g/></svg>', { x: -40.5, y: -10, width: 200, height: 100 }, { title: 't', description: 'd', background: '#fff', resolve: () => undefined });
    expect(out).toContain('viewBox="-41 -10 200 100"');
    expect(out).toContain('<rect x="-41" y="-10"');
  });
});

describe('layout of a big whole-family graph', () => {
  const build = () => {
    const ids = ['gp1', 'gp2', 'f', 'm', 'f2', 'au1', 'ap1', 'au2', 'ap2', 'au3', 'ap3', 'me', 'sis', 'hs', 'neph',
      'c1', 'c2', 'c3', 'c4', 'c5', 'c6'];
    const L: FamilyLink[] = [];
    for (const c of ['f', 'au1', 'au2', 'au3']) { L.push(link('gp1', c), link('gp2', c)); }
    for (const c of ['me', 'sis']) { L.push(link('f', c), link('m', c)); }
    L.push(link('f', 'hs'), link('f2', 'hs'));
    L.push(link('sis', 'neph'));
    [['au1', 'ap1', 'c1', 'c2'], ['au2', 'ap2', 'c3', 'c4'], ['au3', 'ap3', 'c5', 'c6']].forEach(([a, b, x, y]) => {
      L.push(link(a, x), link(b, x), link(a, y, y === 'c6' ? 'adoptive' : 'biological'), link(b, y, y === 'c6' ? 'adoptive' : 'biological'));
    });
    const P = [
      partner('gp1', 'gp2'), partner('f', 'm'), partner('f', 'f2', 'marriage', { end_reason: 'divorce' }),
      partner('au1', 'ap1'), partner('au2', 'ap2'), partner('au3', 'ap3')
    ];
    return graph(ids, L, P, 'me');
  };

  it('places everyone once, with no overlaps, a route per link and parents above children', () => {
    const g = build();
    const l = layoutFamily(g);
    expect(l.people.map((p) => p.id).sort()).toEqual(g.nodes.map((x) => x.id).sort());
    expect(overlaps(l)).toBeNull();
    const routed = new Set(l.parentEdges.flatMap((e) => e.ids));
    for (const k of g.links) expect(routed.has(k.id), `link ${k.parent_id}>${k.child_id}`).toBe(true);
    for (const e of l.parentEdges) expect(e.d.length).toBeGreaterThan(0);
    const partnerIds = new Set(l.partnerLines.flatMap((x) => x.ids));
    for (const p of g.partnerships) expect(partnerIds.has(p.id)).toBe(true);
    for (const k of g.links) expect(person(l, k.parent_id).y, `${k.parent_id}>${k.child_id}`).toBeLessThan(person(l, k.child_id).y);
    // partners share a row; siblings share a row
    for (const p of g.partnerships) expect(person(l, p.entry_a_id).y).toBe(person(l, p.entry_b_id).y);
    for (const grp of [['f', 'au1', 'au2', 'au3'], ['me', 'sis', 'hs'], ['c1', 'c2', 'c3', 'c4', 'c5', 'c6']])
      expect(new Set(grp.map((id) => person(l, id).y)).size).toBe(1);
    // cousins sit in the focus's own generation; the nephew one row below
    expect(person(l, 'c1').y).toBe(person(l, 'me').y);
    expect(person(l, 'neph').y).toBeGreaterThan(person(l, 'me').y);
  });

  it('keeps each family together: cousins of one parent sit closer to each other than to other cousins', () => {
    const l = layoutFamily(build());
    const span = (a: string, b: string) => Math.abs(cx(l, a) - cx(l, b));
    for (const [x, y] of [['c1', 'c2'], ['c3', 'c4'], ['c5', 'c6']]) {
      expect(span(x, y)).toBeLessThan(span(x, 'c3') + span(x, 'c5') + 1);
      expect(span(x, y)).toBeLessThan(CARD_W * 3);
    }
  });

  it('is deterministic', () => {
    const g = build();
    expect(layoutFamily(g)).toEqual(layoutFamily(g));
  });
});

describe('sibling kinds', () => {
  it('offers full, half and step with readable labels', () => {
    expect(SIBLING_KINDS).toEqual(['full', 'half', 'step']);
    expect(SIBLING_KINDS.map(siblingKindLabel)).toEqual(['Full sibling', 'Half-sibling', 'Step-sibling']);
  });
});

describe('summary counts', () => {
  it('reads as before without sibling links and adds them only when there are some', () => {
    expect(familyCountsText(graph(['a', 'b'], [link('a', 'b')], []))).toBe('2 people, 1 parent link, 0 partnerships');
    expect(familyCountsText(graph(['a'], [], [], 'a'))).toBe('1 person, 0 parent links, 0 partnerships');
    expect(familyCountsText(graph(['a', 'b'], [], [], 'a', [sibling('a', 'b')]))).toBe('2 people, 0 parent links, 0 partnerships, 1 sibling link');
    expect(familyCountsText(graph(['a', 'b', 'c'], [], [], 'a', [sibling('a', 'b'), sibling('b', 'c')]))).toContain(', 2 sibling links');
  });
});
