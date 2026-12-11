import { describe, expect, it } from 'vitest';
import {
  attemptBudget, bestLayout, layoutAttempt, chapterOptionLabel, countCrossings, edgeGeometry, edgeSentence, edgeText, filterGraph, focusSets, kindLabel, NODE_SHAPE,
  labelWidth, layoutInput, CENTER, seedNewNodes, layoutSize, parallelIndex, presentTypes, shapePath, sliderAsOf, spanText, typeAnchors
} from './graph';
import { ENTRY_TYPES } from './world';
import type { EntryType, Graph, GraphEdge, GraphNode, WorldChapter } from './types';

const n = (id: string, type: EntryType = 'character'): GraphNode => ({ id, name: id.toUpperCase(), type, degree: 0 });
const e = (id: string, from: string, to: string, source: GraphEdge['source'] = 'relationship', over: Partial<GraphEdge> = {}): GraphEdge => ({
  id, source, from, to, kind: 'ally', label: null, directional: false, start_chapter_id: null, end_chapter_id: null, ...over
});
const ch = (id: string, book: string, pos: number): WorldChapter => ({
  id, book_id: book, book_title: `Book ${book}`, kind: 'chapter', number_label: String(pos), title: `T${pos}`, position: pos
});

const graph: Graph = {
  nodes: [n('a'), n('b'), n('g', 'faction'), n('p', 'place')],
  edges: [e('r1', 'a', 'b'), e('m1', 'a', 'g', 'membership', { kind: 'member_of', label: 'Captain', directional: true }), e('r2', 'g', 'p', 'relationship', { kind: 'based_in', directional: true })]
};

describe('labels', () => {
  it('humanises kinds and prefers labels', () => {
    expect(kindLabel('servant_of')).toBe('servant of');
    expect(edgeText({ kind: 'servant_of', label: null })).toBe('servant of');
    expect(edgeText({ kind: 'ally', label: ' old friends ' })).toBe('old friends');
  });
  it('describes edges', () => {
    const nodes = new Map(graph.nodes.map((x) => [x.id, x]));
    expect(edgeSentence(graph.edges[0], nodes)).toBe('A — B: ally');
    expect(edgeSentence(graph.edges[1], nodes)).toBe('A → G: Captain (membership)');
  });
});

describe('chapters and the slider', () => {
  const one = [ch('c1', '1', 1), ch('c2', '1', 2)];
  const two = [ch('c0', '0', 1), ...one];
  it('adds the book title only for multi-book worlds', () => {
    expect(chapterOptionLabel(one[0], false)).toBe('Chapter 1. T1');
    expect(chapterOptionLabel(two[0], true)).toBe('Book 0: Chapter 1. T1');
  });
  it('maps slider values to chapters, 0 meaning the whole story', () => {
    expect(sliderAsOf(two, 0)).toEqual({ id: null, label: 'Whole story' });
    expect(sliderAsOf(two, 1).id).toBe('c0');
    expect(sliderAsOf(two, 3)).toEqual({ id: 'c2', label: 'As of Book 1: Chapter 2. T2' });
    expect(sliderAsOf(two, 99).id).toBe('c2');
    expect(sliderAsOf([], 4).id).toBeNull();
  });
  it('words spans', () => {
    const by = new Map(one.map((c) => [c.id, c]));
    expect(spanText(null, null, by)).toBe('Whole story');
    expect(spanText('c1', null, by)).toBe('From Chapter 1. T1');
    expect(spanText(null, 'c2', by)).toBe('Until Chapter 2. T2');
    expect(spanText('c1', 'c2', by)).toBe('Chapter 1. T1 to Chapter 2. T2');
    expect(spanText('c1', 'c1', by)).toBe('Only Chapter 1. T1');
  });
});

describe('filterGraph', () => {
  const all = { types: new Set<EntryType>(['character', 'faction', 'place']), sources: new Set(['relationship', 'membership'] as const) };
  it('passes everything through and recomputes degree', () => {
    const f = filterGraph(graph, all);
    expect(f.edges).toHaveLength(3);
    expect(f.nodes.find((x) => x.id === 'a')!.degree).toBe(2);
  });
  it('filters by source and drops nodes left without edges', () => {
    const f = filterGraph(graph, { ...all, sources: new Set(['membership'] as const) });
    expect(f.edges.map((x) => x.id)).toEqual(['m1']);
    expect(f.nodes.map((x) => x.id)).toEqual(['a', 'g']);
  });
  it('filters by type, removing edges to hidden types', () => {
    const f = filterGraph(graph, { ...all, types: new Set<EntryType>(['character', 'faction']) });
    expect(f.edges.map((x) => x.id)).toEqual(['r1', 'm1']);
    expect(f.nodes.map((x) => x.id)).toEqual(['a', 'b', 'g']);
  });
  it('lists present types in canonical order', () => {
    expect(presentTypes(graph, ENTRY_TYPES.map((t) => t.type))).toEqual(['character', 'faction', 'place']);
  });
});

describe('appearance', () => {
  it('gives every entry type its own shape', () => {
    const shapes = new Set(Object.values(NODE_SHAPE));
    expect(shapes.size).toBe(ENTRY_TYPES.length);
    for (const s of shapes) expect(shapePath(s, 14)).toMatch(/^M/);
  });
});

const ONE = { attempts: 1 };
describe('layout', () => {
  it('is deterministic, finite and settled', () => {
    const a = bestLayout(graph, 900, 600, undefined, ONE), b = bestLayout(graph, 900, 600, undefined, ONE);
    expect(a.nodes.map((x) => [x.x, x.y])).toEqual(b.nodes.map((x) => [x.x, x.y]));
    for (const p of a.nodes) { expect(Number.isFinite(p.x)).toBe(true); expect(Number.isFinite(p.y)).toBe(true); }
    expect(new Set(a.nodes.map((x) => `${Math.round(x.x)},${Math.round(x.y)}`)).size).toBe(4);
  });
  it('handles an empty graph and resolves links to node objects', () => {
    expect(bestLayout({ nodes: [], edges: [] }, 900, 600, undefined, ONE).nodes).toEqual([]);
    const l = bestLayout(graph, 900, 600, undefined, ONE);
    expect(typeof l.links[0].source).toBe('object');
  });
  it('keeps a pinned node exactly where it was saved while the others settle around it', () => {
    const auto = bestLayout(graph, 900, 600, undefined, ONE);
    const pins = new Map([['b', { x: 700, y: 50 }]]);
    const pinned = bestLayout(graph, 900, 600, pins, ONE);
    const b = pinned.nodes.find((x) => x.id === 'b')!;
    expect([b.x, b.y, b.fx, b.fy]).toEqual([700, 50, 700, 50]);
    expect(pinned.nodes.find((x) => x.id === 'a')!.fx).toBeUndefined();
    // a neighbour of the pinned node moved to make room
    const a0 = auto.nodes.find((x) => x.id === 'a')!, a1 = pinned.nodes.find((x) => x.id === 'a')!;
    expect(Math.hypot(a0.x - a1.x, a0.y - a1.y)).toBeGreaterThan(1);
    for (const p of pinned.nodes) { expect(Number.isFinite(p.x)).toBe(true); expect(Number.isFinite(p.y)).toBe(true); }
  });
  it('ignores pins for nodes that are not in the graph, and releasing them gives the automatic layout again', () => {
    const auto = bestLayout(graph, 900, 600, undefined, ONE);
    expect(bestLayout(graph, 900, 600, new Map([['zz', { x: 1, y: 1 }]]), ONE).nodes.map((x) => [x.x, x.y])).toEqual(auto.nodes.map((x) => [x.x, x.y]));
    expect(bestLayout(graph, 900, 600, new Map(), ONE).nodes.map((x) => [x.x, x.y])).toEqual(auto.nodes.map((x) => [x.x, x.y]));
  });
});

describe('edge geometry', () => {
  it('ends outside the target node so arrowheads are visible', () => {
    const g = edgeGeometry({ x: 0, y: 0 }, { x: 100, y: 0 }, 10, 10);
    expect(g.path).toBe('M12.0,0.0Q50.0,0.0 87.0,0.0');
    expect(g.labelY).toBe(0);
  });
  it('fans out parallel edges', () => {
    const edges = [e('x', 'a', 'b'), e('y', 'b', 'a'), e('z', 'a', 'c')];
    const p = parallelIndex(edges);
    expect(p.get('x')).toEqual({ index: 0, count: 2 });
    expect(p.get('y')).toEqual({ index: 1, count: 2 });
    expect(p.get('z')).toEqual({ index: 0, count: 1 });
    const g0 = edgeGeometry({ x: 0, y: 0 }, { x: 100, y: 0 }, 10, 10, 0, 2);
    const g1 = edgeGeometry({ x: 0, y: 0 }, { x: 100, y: 0 }, 10, 10, 1, 2);
    expect(g0.labelY).not.toBe(g1.labelY);
  });
});

describe('layout helpers', () => {
  const named = (id: string, name: string): GraphNode => ({ id, name, type: 'character', degree: 1 });
  it('estimates label width', () => {
    expect(labelWidth('')).toBe(0);
    expect(labelWidth('Mira')).toBe(28);
    expect(labelWidth('x'.repeat(100))).toBe(160);
  });
  it('sizes the canvas by node count', () => {
    expect(layoutSize(5)).toEqual({ width: 900, height: 600 });
    expect(layoutSize(80).width).toBe(1800);
    expect(layoutSize(100000).width).toBe(3600);
  });
  it('places type anchors', () => {
    expect(typeAnchors(['character'], 900, 600).get('character')).toEqual({ x: 450, y: 300 });
    const a = typeAnchors(['character', 'place'], 900, 600);
    const p = a.get('character')!, q = a.get('place')!;
    expect(Math.hypot(p.x - q.x, p.y - q.y)).toBeCloseTo(2 * 0.3 * 600);
  });
  it('keeps type anchors in ENTRY_TYPES order and on the fixed centre, whatever order or subset is given', () => {
    const a = typeAnchors(['place', 'character'], 900, 600), b = typeAnchors(['character', 'place'], 1800, 1200);
    expect(a.get('character')!.y).toBeLessThan(300); // character first: top of the ring
    expect(a.get('place')!.y).toBeGreaterThan(300);
    expect(a.get('character')!.x).toBeCloseTo(450);
    expect(b.get('place')!.x).toBeCloseTo(450);
    const all = typeAnchors(ENTRY_TYPES.map((t) => t.type), 900, 600);
    const sub = typeAnchors(['place', 'other', 'character'], 900, 600);
    const angle = (p: { x: number; y: number }) => (Math.atan2(p.y - 300, p.x - 450) + Math.PI / 2 + 2 * Math.PI) % (2 * Math.PI);
    expect(angle(sub.get('character')!)).toBeLessThan(angle(sub.get('place')!));
    expect(angle(sub.get('place')!)).toBeLessThan(angle(sub.get('other')!));
    expect(all.size).toBe(9);
  });
  it('counts crossings', () => {
    const pts = [{ id: 'a', x: 0, y: 0 }, { id: 'b', x: 10, y: 10 }, { id: 'c', x: 0, y: 10 }, { id: 'd', x: 10, y: 0 }];
    expect(countCrossings(pts, [{ source: 'a', target: 'b' }, { source: 'c', target: 'd' }])).toBe(1);
    expect(countCrossings(pts, [{ source: 'a', target: 'b' }, { source: 'a', target: 'd' }])).toBe(0);
    expect(countCrossings(pts, [{ source: 'a', target: 'a' }, { source: 'c', target: 'd' }])).toBe(0);
    expect(countCrossings(pts, [])).toBe(0);
  });
  it('gives longer names a larger collision radius, capped', () => {
    const g: Graph = { nodes: [named('a', 'Al'), named('b', 'Alexandria of the Long Name'), named('c', 'x'.repeat(100)), named('d', 'y'.repeat(200))], edges: [] };
    const r = layoutInput(g).nodes.map((x) => x.r!);
    expect(r[1]).toBeGreaterThan(r[0]);
    expect(r[2]).toBe(r[3]);
  });
  describe('bestLayout', () => {
    const sq: Graph = {
      nodes: ['a', 'b', 'c', 'd'].map((id) => named(id, id)),
      edges: [e('1', 'a', 'b'), e('2', 'b', 'c'), e('3', 'c', 'd'), e('4', 'd', 'a'), e('5', 'a', 'c'), e('6', 'b', 'd')]
    };
    const endId = (end: unknown): string => (typeof end === 'object' && end !== null ? (end as { id: string }).id : String(end));
    const cross = (l: ReturnType<typeof bestLayout>) =>
      countCrossings(l.nodes, l.links.map((k) => ({ source: endId(k.source), target: endId(k.target) })));
    const crossOf = (l: ReturnType<typeof bestLayout>) => cross(l);
    // 12 nodes, 24 edges: the six starting rotations settle to different crossing counts (12,12,12,11,12,12).
    const busy: Graph = (() => {
      const N = 12;
      const nodes = Array.from({ length: N }, (_, i) => ({ ...named(`n${i}`, `n${i}`), degree: 3 }));
      const edges = nodes.flatMap((x, i) => [e(`a${i}`, x.id, `n${(i + 1) % N}`), e(`b${i}`, x.id, `n${(i * 3 + 2) % N}`)]);
      return { nodes, edges };
    })();
    const opts = { groupByType: true };
    it('is deterministic', () => {
      const best = bestLayout(sq, 900, 600);
      const again = bestLayout(sq, 900, 600);
      expect(again.nodes.map((x) => [x.x, x.y])).toEqual(best.nodes.map((x) => [x.x, x.y]));
    });
    it('attempts differ, and the chosen layout has the fewest crossings of them (strictly fewer than the first)', () => {
      const A = attemptBudget(busy.nodes.length, busy.edges.length);
      expect(A).toBe(6);
      const each = Array.from({ length: A }, (_, k) => layoutAttempt(busy, 900, 600, undefined, opts, k, A));
      const counts = each.map(crossOf);
      expect(new Set(counts).size).toBeGreaterThan(1); // fails if every attempt scores the same
      expect(new Set(each.map((l) => l.nodes[0].x.toFixed(3) + l.nodes[0].y.toFixed(3))).size).toBeGreaterThan(1);
      const best = bestLayout(busy, 900, 600, undefined, opts);
      expect(crossOf(best)).toBe(Math.min(...counts));
      expect(crossOf(best)).toBeLessThan(counts[0]);
    });
    it('an explicit attempt count is honoured but never exceeds the node count', () => {
      const one = bestLayout(busy, 900, 600, undefined, { ...opts, attempts: 1 });
      expect(one.nodes.map((x) => [x.x, x.y])).toEqual(layoutAttempt(busy, 900, 600, undefined, opts, 0, 1).nodes.map((x) => [x.x, x.y]));
      const two: Graph = { nodes: [named('a', 'a'), named('b', 'b')], edges: [e('1', 'a', 'b')] };
      expect(() => bestLayout(two, 900, 600, undefined, { attempts: 50 })).not.toThrow();
    });
    it('has a work budget that shrinks as the graph grows', () => {
      expect(attemptBudget(10, 10)).toBe(6);
      expect(attemptBudget(60, 80)).toBe(4);
      expect(attemptBudget(100, 200)).toBe(2);
      expect(attemptBudget(300, 600)).toBe(1);
      expect(attemptBudget(5000, 9000)).toBe(1);
      expect(attemptBudget(0, 0)).toBe(6);
    });
    it('copes with a self-loop and with parallel edges', () => {
      const loop: Graph = { nodes: sq.nodes, edges: [...sq.edges, e('l', 'a', 'a')] };
      const par: Graph = { nodes: sq.nodes, edges: [...sq.edges, e('p1', 'a', 'b'), e('p2', 'b', 'a')] };
      for (const g of [loop, par]) {
        const l = bestLayout(g, 900, 600);
        expect(l.nodes).toHaveLength(4);
        l.nodes.forEach((x) => { expect(Number.isFinite(x.x)).toBe(true); expect(Number.isFinite(x.y)).toBe(true); });
        expect(crossOf(l)).toBeLessThanOrEqual(crossOf(layoutAttempt(g, 900, 600, undefined, {}, 0, attemptBudget(4, g.edges.length))));
      }
    });
    it('keeps the layout centred on (450, 300) however many nodes there are', () => {
      const N = 80;
      const nodes = Array.from({ length: N }, (_, i) => named(`n${i}`, `n${i}`));
      const edges = nodes.map((x, i) => e(`e${i}`, x.id, nodes[(i + 1) % N].id));
      const { width, height } = layoutSize(N);
      const l = bestLayout({ nodes, edges }, width, height);
      const cx = l.nodes.reduce((t, x) => t + x.x, 0) / N, cy = l.nodes.reduce((t, x) => t + x.y, 0) / N;
      expect(Math.abs(cx - 450)).toBeLessThan(40);
      expect(Math.abs(cy - 300)).toBeLessThan(40);
    });
    it('keeps pins exactly', () => {
      const pins = new Map(sq.nodes.map((x, i) => [x.id, { x: 100 + i * 50, y: 80 + i * 20 }]));
      const l = bestLayout(sq, 900, 600, pins);
      l.nodes.forEach((x) => expect(pins.get(x.id)).toEqual({ x: x.x, y: x.y }));
    });
    it('handles empty and single-node graphs', () => {
      expect(bestLayout({ nodes: [], edges: [] }, 900, 600).nodes).toEqual([]);
      expect(() => bestLayout({ nodes: [named('a', 'a')], edges: [] }, 900, 600)).not.toThrow();
    });
    it('copes with more than 300 nodes', () => {
      const nodes = Array.from({ length: 301 }, (_, i) => named(`n${i}`, `n${i}`));
      const edges = nodes.slice(1).map((x, i) => e(`e${i}`, nodes[i].id, x.id));
      expect(attemptBudget(301, 300)).toBe(1); // one attempt: nothing is scored
      expect(bestLayout({ nodes, edges }, 900, 600).nodes).toHaveLength(301);
    });
  });
});

describe('focusSets', () => {
  const g: Graph = { nodes: ['a', 'b', 'c', 'd'].map((id) => n(id)), edges: [e('ab', 'a', 'b'), e('bc', 'b', 'c'), e('cd', 'c', 'd')] };
  it('is null without a usable id', () => {
    expect(focusSets(g, null)).toBeNull();
    expect(focusSets(g, 'zzz')).toBeNull();
  });
  it('holds the entry, its neighbours, and the edges touching it', () => {
    const f = focusSets(g, 'b')!;
    expect([...f.nodes].sort()).toEqual(['a', 'b', 'c']);
    expect([...f.edges].sort()).toEqual(['ab', 'bc']);
  });
  it('counts a self-loop without adding a node', () => {
    const f = focusSets({ nodes: g.nodes, edges: [...g.edges, e('bb', 'b', 'b')] }, 'b')!;
    expect([...f.nodes].sort()).toEqual(['a', 'b', 'c']);
    expect(f.edges.has('bb')).toBe(true);
  });
});

describe('seedNewNodes', () => {
  const lay = (ids: string[], edges: GraphEdge[], placedPos: Record<string, [number, number]>) => {
    const g: Graph = { nodes: ids.map((i) => n(i)), edges };
    const { nodes, links } = layoutInput(g);
    for (const nd of nodes) if (placedPos[nd.id]) [nd.x, nd.y] = placedPos[nd.id];
    return { nodes, links, placed: new Set(Object.keys(placedPos)) };
  };
  const dist = (a: { x: number; y: number }, b: { x: number; y: number }) => Math.hypot(a.x - b.x, a.y - b.y);
  const distinct = (ns: { x: number; y: number }[]) => new Set(ns.map((p) => `${p.x.toFixed(3)},${p.y.toFixed(3)}`)).size === ns.length;

  it('starts new nodes distinct and near a placed neighbour, or near the centre when they have none', () => {
    const { nodes, links, placed } = lay(['p', 'q', 'n1', 'n2', 'n3', 'f1', 'f2', 'f3'],
      [e('e1', 'p', 'n1'), e('e2', 'n2', 'p'), e('e3', 'p', 'n3')], { p: [200, 100], q: [700, 500] });
    seedNewNodes(nodes, links, placed);
    const by = (id: string) => nodes.find((x) => x.id === id)!;
    const linked = ['n1', 'n2', 'n3'].map(by);
    expect(distinct(linked)).toBe(true);
    for (const nd of linked) expect(dist(nd, by('p'))).toBeLessThanOrEqual(120);
    const loose = ['f1', 'f2', 'f3'].map(by);
    expect(distinct(loose)).toBe(true);
    for (const nd of loose) expect(dist(nd, CENTER)).toBeLessThanOrEqual(120);
    expect(distinct(nodes)).toBe(true);
    expect(by('p')).toMatchObject({ x: 200, y: 100 }); // placed nodes do not move
  });
  it('is deterministic', () => {
    const a = lay(['p', 'n1', 'n2'], [e('e1', 'p', 'n1')], { p: [10, 20] });
    const b = lay(['p', 'n1', 'n2'], [e('e1', 'p', 'n1')], { p: [10, 20] });
    seedNewNodes(a.nodes, a.links, a.placed);
    seedNewNodes(b.nodes, b.links, b.placed);
    expect(a.nodes.map((x) => [x.x, x.y])).toEqual(b.nodes.map((x) => [x.x, x.y]));
  });
});
