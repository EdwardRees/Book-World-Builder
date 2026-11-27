import { describe, expect, it } from 'vitest';
import {
  chapterOptionLabel, computeLayout, edgeGeometry, edgeSentence, edgeText, filterGraph, kindLabel, NODE_SHAPE,
  parallelIndex, presentTypes, shapePath, sliderAsOf, spanText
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

describe('layout', () => {
  it('is deterministic, finite and settled', () => {
    const a = computeLayout(graph), b = computeLayout(graph);
    expect(a.nodes.map((x) => [x.x, x.y])).toEqual(b.nodes.map((x) => [x.x, x.y]));
    for (const p of a.nodes) { expect(Number.isFinite(p.x)).toBe(true); expect(Number.isFinite(p.y)).toBe(true); }
    expect(new Set(a.nodes.map((x) => `${Math.round(x.x)},${Math.round(x.y)}`)).size).toBe(4);
  });
  it('handles an empty graph and resolves links to node objects', () => {
    expect(computeLayout({ nodes: [], edges: [] }).nodes).toEqual([]);
    const l = computeLayout(graph);
    expect(typeof l.links[0].source).toBe('object');
  });
  it('keeps a pinned node exactly where it was saved while the others settle around it', () => {
    const auto = computeLayout(graph);
    const pins = new Map([['b', { x: 700, y: 50 }]]);
    const pinned = computeLayout(graph, 900, 600, pins);
    const b = pinned.nodes.find((x) => x.id === 'b')!;
    expect([b.x, b.y, b.fx, b.fy]).toEqual([700, 50, 700, 50]);
    expect(pinned.nodes.find((x) => x.id === 'a')!.fx).toBeUndefined();
    // a neighbour of the pinned node moved to make room
    const a0 = auto.nodes.find((x) => x.id === 'a')!, a1 = pinned.nodes.find((x) => x.id === 'a')!;
    expect(Math.hypot(a0.x - a1.x, a0.y - a1.y)).toBeGreaterThan(1);
    for (const p of pinned.nodes) { expect(Number.isFinite(p.x)).toBe(true); expect(Number.isFinite(p.y)).toBe(true); }
  });
  it('ignores pins for nodes that are not in the graph, and releasing them gives the automatic layout again', () => {
    const auto = computeLayout(graph);
    expect(computeLayout(graph, 900, 600, new Map([['zz', { x: 1, y: 1 }]])).nodes.map((x) => [x.x, x.y])).toEqual(auto.nodes.map((x) => [x.x, x.y]));
    expect(computeLayout(graph, 900, 600, new Map()).nodes.map((x) => [x.x, x.y])).toEqual(auto.nodes.map((x) => [x.x, x.y]));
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
