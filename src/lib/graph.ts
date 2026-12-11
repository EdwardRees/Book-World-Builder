import { forceCenter, forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY } from 'd3-force';
import type { SimulationLinkDatum, SimulationNodeDatum } from 'd3-force';
import { ENTRY_TYPES, chapterRefLabel } from './world';
import type { EdgeSource, EntryType, Graph, GraphEdge, GraphNode, WorldChapter } from './types';

/** "servant_of" -> "servant of" */
export const kindLabel = (kind: string) => kind.replace(/_/g, ' ');

/** The text shown for an edge: its label if it has one, else the humanised kind. */
export const edgeText = (e: { kind: string; label: string | null }) => e.label?.trim() || kindLabel(e.kind);

/** Chapter label for pickers; the book title is added only when the world has several books. */
export function chapterOptionLabel(c: WorldChapter, multiBook: boolean): string {
  const ref = chapterRefLabel(c);
  return multiBook ? `${c.book_title}: ${ref}` : ref;
}
export const isMultiBook = (chapters: WorldChapter[]) => new Set(chapters.map((c) => c.book_id)).size > 1;

/** Human range such as "from Chapter 2 to the end" for a start/end chapter pair. */
export function spanText(
  start: string | null, end: string | null, byId: Map<string, WorldChapter>, multiBook = false
): string {
  const name = (id: string | null) => {
    const c = id ? byId.get(id) : undefined;
    return c ? chapterOptionLabel(c, multiBook) : null;
  };
  const s = name(start), e = name(end);
  if (!s && !e) return 'Whole story';
  if (s && !e) return `From ${s}`;
  if (!s && e) return `Until ${e}`;
  return s === e ? `Only ${s}` : `${s} to ${e}`;
}

/** Slider value 0 = whole story; 1..N = the chapter at that story-order index + 1. */
export function sliderAsOf(chapters: WorldChapter[], value: number): { id: string | null; label: string } {
  if (value <= 0 || chapters.length === 0) return { id: null, label: 'Whole story' };
  const c = chapters[Math.min(value, chapters.length) - 1];
  return { id: c.id, label: `As of ${chapterOptionLabel(c, isMultiBook(chapters))}` };
}

// ---- Filtering ----

export interface GraphFilter { types: Set<EntryType>; sources: Set<EdgeSource> }

/** Applies the type and source filters. A node survives if its type is shown and some visible edge touches it. */
export function filterGraph(g: Graph, f: GraphFilter): Graph {
  const typeOf = new Map(g.nodes.map((n) => [n.id, n.type]));
  const edges = g.edges.filter(
    (e) => f.sources.has(e.source) && f.types.has(typeOf.get(e.from)!) && f.types.has(typeOf.get(e.to)!)
  );
  const degree = new Map<string, number>();
  for (const e of edges) {
    degree.set(e.from, (degree.get(e.from) ?? 0) + 1);
    degree.set(e.to, (degree.get(e.to) ?? 0) + 1);
  }
  const nodes = g.nodes.filter((n) => degree.has(n.id)).map((n) => ({ ...n, degree: degree.get(n.id)! }));
  return { nodes, edges };
}

/** Entry types that occur in the graph, in the order given. */
export function presentTypes(g: Graph, order: EntryType[]): EntryType[] {
  const seen = new Set(g.nodes.map((n) => n.type));
  return order.filter((t) => seen.has(t));
}

// ---- Node appearance (never colour alone: each type also has its own shape) ----

export type Shape = 'circle' | 'square' | 'diamond' | 'triangle' | 'hexagon' | 'star' | 'cross' | 'pentagon' | 'ring';
export const NODE_SHAPE: Record<EntryType, Shape> = {
  character: 'circle', faction: 'square', family: 'diamond', place: 'triangle', item: 'hexagon',
  event: 'star', concept: 'pentagon', system: 'cross', other: 'ring'
};
export const NODE_COLOR_VAR: Record<EntryType, string> = {
  character: '--m-character', faction: '--m-group', family: '--m-group', place: '--m-place',
  item: '--m-thing', event: '--m-thing', concept: '--m-ambiguous', system: '--m-ambiguous', other: '--m-ambiguous'
};

const poly = (n: number, r: number, rot = -Math.PI / 2, inner?: number) => {
  const pts: string[] = [];
  const count = inner ? n * 2 : n;
  for (let i = 0; i < count; i++) {
    const rad = inner && i % 2 ? inner : r;
    const a = rot + (i * 2 * Math.PI) / count;
    pts.push(`${(Math.cos(a) * rad).toFixed(2)},${(Math.sin(a) * rad).toFixed(2)}`);
  }
  return 'M' + pts.join('L') + 'Z';
};

/** SVG path (centred on 0,0) for a node shape of radius r. */
export function shapePath(shape: Shape, r: number): string {
  switch (shape) {
    case 'circle':
    case 'ring': return `M${-r},0a${r},${r} 0 1,0 ${2 * r},0a${r},${r} 0 1,0 ${-2 * r},0Z`;
    case 'square': return `M${-r * 0.85},${-r * 0.85}h${r * 1.7}v${r * 1.7}h${-r * 1.7}Z`;
    case 'diamond': return poly(4, r * 1.15);
    case 'triangle': return poly(3, r * 1.2);
    case 'hexagon': return poly(6, r, 0);
    case 'pentagon': return poly(5, r);
    case 'star': return poly(5, r * 1.2, -Math.PI / 2, r * 0.55);
    case 'cross': { const a = r * 0.4, b = r; return `M${-a},${-b}h${2 * a}v${b - a}h${b - a}v${2 * a}h${-(b - a)}v${b - a}h${-2 * a}v${-(b - a)}h${-(b - a)}v${-2 * a}h${b - a}Z`; }
  }
}

export const nodeRadius = (degree: number) => 12 + Math.min(10, Math.sqrt(degree) * 3);

// ---- Layout ----

export interface LayoutNode extends SimulationNodeDatum { id: string; x: number; y: number; r?: number }
export interface LayoutLink extends SimulationLinkDatum<LayoutNode> { id: string }

export interface Layout { nodes: LayoutNode[]; links: LayoutLink[] }

export interface LayoutOptions { groupByType?: boolean; types?: Map<string, EntryType>; attempts?: number }

/** Estimated pixel width of a node's name label. */
export const labelWidth = (name: string) => Math.min(160, name.length * 7);

/** The layout's centre never moves, so saved pins keep their place relative to their neighbours whatever the node count. */
export const CENTER = { x: 450, y: 300 } as const;

/** Spread of the layout: fixed up to 20 nodes, then growing with the square root of the count, capped at 4x. Only the spread scales, never the centre. */
export function layoutSize(nodeCount: number): { width: number; height: number } {
  const k = Math.min(4, Math.max(1, Math.sqrt(nodeCount / 20)));
  return { width: 900 * k, height: 600 * k };
}

/**
 * One type sits at the centre; several are spaced evenly on a circle round it (radius from `width`/`height`).
 * They are placed in ENTRY_TYPES order, whatever order `types` comes in, so an anchor does not jump when a filter hides other types.
 */
export function typeAnchors(types: EntryType[], width: number, height: number): Map<EntryType, { x: number; y: number }> {
  const out = new Map<EntryType, { x: number; y: number }>();
  const ordered = ENTRY_TYPES.map((t) => t.type).filter((t) => types.includes(t));
  if (ordered.length === 1) return out.set(ordered[0], { x: CENTER.x, y: CENTER.y });
  const rad = 0.3 * Math.min(width, height);
  ordered.forEach((t, i) => {
    const a = -Math.PI / 2 + (i * 2 * Math.PI) / ordered.length;
    out.set(t, { x: CENTER.x + Math.cos(a) * rad, y: CENTER.y + Math.sin(a) * rad });
  });
  return out;
}

/** Number of pairs of straight edges that properly cross. Edges sharing an endpoint and self-loops never count. */
export function countCrossings(
  nodes: { id: string; x: number; y: number }[], links: { source: string; target: string }[]
): number {
  const pos = new Map(nodes.map((n) => [n.id, n]));
  const segs = links
    .filter((l) => l.source !== l.target && pos.has(l.source) && pos.has(l.target))
    .map((l) => ({ s: l.source, t: l.target, a: pos.get(l.source)!, b: pos.get(l.target)! }));
  const orient = (p: { x: number; y: number }, q: { x: number; y: number }, r: { x: number; y: number }) =>
    Math.sign((q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x));
  let count = 0;
  for (let i = 0; i < segs.length; i++) {
    for (let j = i + 1; j < segs.length; j++) {
      const u = segs[i], v = segs[j];
      if (u.s === v.s || u.s === v.t || u.t === v.s || u.t === v.t) continue;
      const d1 = orient(u.a, u.b, v.a), d2 = orient(u.a, u.b, v.b), d3 = orient(v.a, v.b, u.a), d4 = orient(v.a, v.b, u.b);
      if (d1 * d2 < 0 && d3 * d4 < 0) count++;
    }
  }
  return count;
}

/**
 * Builds force-layout input from graph data. Node order follows the input, so results are reproducible. A pinned
 * node starts at its saved position with `fx`/`fy` set, so the simulation never moves it (d3's own way to pin).
 * Each node gets a collision radius `r` that leaves room for part of its label (names sit below the node).
 */
export function layoutInput(g: Graph, pins?: ReadonlyMap<string, { x: number; y: number }>): { nodes: LayoutNode[]; links: LayoutLink[] } {
  return {
    nodes: g.nodes.map((n) => {
      const p = pins?.get(n.id);
      const r = nodeRadius(n.degree) + (Math.min(labelWidth(n.name), 160) / 2) * 0.6 + 6;
      return p ? { id: n.id, x: p.x, y: p.y, fx: p.x, fy: p.y, r } : { id: n.id, x: 0, y: 0, r };
    }),
    links: g.edges.map((e) => ({ id: e.id, source: e.from, target: e.to }))
  };
}

/**
 * Gives each node that is not in `placed` a starting position, so new nodes do not all begin stacked at the origin:
 * next to its first already-placed neighbour, or near the layout centre when it has none. Each new node steps along
 * a golden-angle spiral by its index among the new nodes (radius 30 growing 12 a step, capped at 100), so starts are
 * distinct and within 120 of the anchor. Deterministic; placed nodes are not touched.
 */
export function seedNewNodes(nodes: LayoutNode[], links: LayoutLink[], placed: ReadonlySet<string>): void {
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const idOf = (e: LayoutNode | string | number | undefined) => (typeof e === 'object' ? e.id : String(e));
  const neighbour = new Map<string, string>();
  for (const l of links) {
    const a = idOf(l.source), b = idOf(l.target);
    if (placed.has(a) && !placed.has(b) && !neighbour.has(b)) neighbour.set(b, a);
    if (placed.has(b) && !placed.has(a) && !neighbour.has(a)) neighbour.set(a, b);
  }
  let k = 0;
  for (const n of nodes) {
    if (placed.has(n.id)) continue;
    const anchor = byId.get(neighbour.get(n.id) ?? '') ?? CENTER;
    const angle = k * 2.399963229728653; // the golden angle
    const radius = Math.min(100, 30 + 12 * k);
    n.x = anchor.x + Math.cos(angle) * radius;
    n.y = anchor.y + Math.sin(angle) * radius;
    k++;
  }
}

export function makeSimulation(
  nodes: LayoutNode[], links: LayoutLink[], width: number, height: number,
  opts?: { types?: Map<string, EntryType>; groupByType?: boolean }
) {
  const scale = opts ? Math.max(1, Math.sqrt(nodes.length / 20)) : 1;
  const sim = forceSimulation<LayoutNode>(nodes)
    .force('link', forceLink<LayoutNode, LayoutLink>(links).id((n) => n.id).distance(110 * scale).strength(0.6))
    .force('charge', forceManyBody().strength(-380 * scale))
    .force('collide', forceCollide<LayoutNode>(opts ? (n) => n.r ?? 34 : 34))
    .force('center', forceCenter(CENTER.x, CENTER.y));
  if (opts?.groupByType && opts.types) {
    const types = opts.types;
    const order = [...new Set(nodes.map((n) => types.get(n.id)).filter((t): t is EntryType => !!t))];
    const anchors = typeAnchors(order, width, height);
    const at = (n: LayoutNode) => anchors.get(types.get(n.id)!) ?? CENTER;
    sim.force('x', forceX<LayoutNode>((n) => at(n).x).strength(0.12))
      .force('y', forceY<LayoutNode>((n) => at(n).y).strength(0.12));
  } else {
    sim.force('x', forceX(CENTER.x).strength(0.06)).force('y', forceY(CENTER.y).strength(0.06));
  }
  return sim.stop();
}

/**
 * Runs the simulation to rest synchronously and returns final positions. d3-force starts nodes on a
 * fixed phyllotaxis spiral and uses a seeded random source, so the same graph always gives the same layout
 * and nothing keeps moving afterwards.
 */
export function computeLayout(g: Graph, width = 900, height = 600, pins?: ReadonlyMap<string, { x: number; y: number }>): Layout {
  const { nodes, links } = layoutInput(g, pins);
  const sim = makeSimulation(nodes, links, width, height);
  const ticks = Math.ceil(Math.log(sim.alphaMin()) / Math.log(1 - sim.alphaDecay()));
  for (let i = 0; i < ticks; i++) sim.tick();
  return { nodes, links };
}

/**
 * How many starting arrangements bestLayout tries: a fixed work budget (about 600 nodes plus edges in all), so a big
 * graph is not made slower to open for a small gain. 1 to 6; small graphs get all six, a graph of 300 nodes and 600 edges gets one.
 */
export const attemptBudget = (nodeCount: number, edgeCount: number) =>
  Math.min(6, Math.max(1, Math.floor(600 / Math.max(1, nodeCount + edgeCount))));

/** One settled layout from starting arrangement `k` of `attempts`: the ring is turned by 2*pi*k/attempts. Deterministic. */
export function layoutAttempt(
  g: Graph, width: number, height: number, pins: ReadonlyMap<string, { x: number; y: number }> | undefined,
  opts: LayoutOptions, k: number, attempts: number
): Layout {
  const types = opts.types ?? new Map(g.nodes.map((n) => [n.id, n.type] as const));
  const n = g.nodes.length;
  const ring = 0.25 * Math.min(width, height);
  const { nodes, links } = layoutInput(g, pins);
  nodes.forEach((node, i) => {
    if (node.fx != null) return;
    const a = (2 * Math.PI * i) / n + (2 * Math.PI * k) / attempts;
    node.x = CENTER.x + Math.cos(a) * ring;
    node.y = CENTER.y + Math.sin(a) * ring;
  });
  const sim = makeSimulation(nodes, links, width, height, { types, groupByType: opts.groupByType });
  const ticks = Math.ceil(Math.log(sim.alphaMin()) / Math.log(1 - sim.alphaDecay()));
  for (let i = 0; i < ticks; i++) sim.tick();
  return { nodes, links };
}

/**
 * Runs the simulation to rest from several starting arrangements (the starting ring turned by a different angle each
 * time) and keeps the layout with the fewest edge crossings, then fewest node overlaps, then the earliest attempt.
 * The number of attempts is `attemptBudget` unless `opts.attempts` is given (never more than the node count). With one
 * attempt nothing is scored. Deterministic.
 */
export function bestLayout(
  g: Graph, width: number, height: number, pins?: ReadonlyMap<string, { x: number; y: number }>, opts: LayoutOptions = {}
): Layout {
  const n = g.nodes.length;
  const wanted = opts.attempts !== undefined ? Math.max(1, Math.floor(opts.attempts)) : attemptBudget(n, g.edges.length);
  const attempts = Math.min(wanted, Math.max(1, n));
  if (attempts === 1) return layoutAttempt(g, width, height, pins, opts, 0, 1);
  const idOf = (e: LayoutNode | string | number | undefined) => (typeof e === 'object' ? e.id : String(e));
  let best: Layout | null = null;
  let bestScore: [number, number] = [Infinity, Infinity];
  for (let k = 0; k < attempts; k++) {
    const layout = layoutAttempt(g, width, height, pins, opts, k, attempts);
    const { nodes, links } = layout;
    const crossings = countCrossings(nodes, links.map((l) => ({ source: idOf(l.source), target: idOf(l.target) })));
    let overlaps = 0;
    if (!best || crossings <= bestScore[0]) {
      for (let i = 0; i < n; i++) for (let j = i + 1; j < n; j++) {
        if (Math.hypot(nodes[i].x - nodes[j].x, nodes[i].y - nodes[j].y) < (nodes[i].r ?? 0) + (nodes[j].r ?? 0)) overlaps++;
      }
    }
    if (!best || crossings < bestScore[0] || (crossings === bestScore[0] && overlaps < bestScore[1])) {
      best = layout;
      bestScore = [crossings, overlaps];
    }
  }
  return best!;
}

// ---- Edge geometry ----

export interface EdgeGeometry { path: string; labelX: number; labelY: number }

/**
 * Edge path between two node centres, trimmed to the node outlines so arrowheads touch the shape.
 * `index`/`count` fan out parallel edges between the same pair as separate curves.
 */
export function edgeGeometry(
  a: { x: number; y: number }, b: { x: number; y: number }, ra: number, rb: number, index = 0, count = 1
): EdgeGeometry {
  const dx = b.x - a.x, dy = b.y - a.y;
  const len = Math.hypot(dx, dy) || 1;
  const nx = -dy / len, ny = dx / len;
  const off = (index - (count - 1) / 2) * 34;
  const cx = (a.x + b.x) / 2 + nx * off * 2, cy = (a.y + b.y) / 2 + ny * off * 2;
  const unit = (px: number, py: number, qx: number, qy: number) => {
    const l = Math.hypot(qx - px, qy - py) || 1;
    return [(qx - px) / l, (qy - py) / l];
  };
  const [ux, uy] = unit(a.x, a.y, cx, cy);
  const [vx, vy] = unit(b.x, b.y, cx, cy);
  const sx = a.x + ux * (ra + 2), sy = a.y + uy * (ra + 2);
  const ex = b.x + vx * (rb + 3), ey = b.y + vy * (rb + 3);
  return {
    path: `M${sx.toFixed(1)},${sy.toFixed(1)}Q${cx.toFixed(1)},${cy.toFixed(1)} ${ex.toFixed(1)},${ey.toFixed(1)}`,
    labelX: 0.25 * sx + 0.5 * cx + 0.25 * ex,
    labelY: 0.25 * sy + 0.5 * cy + 0.25 * ey
  };
}

/** Position of each edge among edges joining the same unordered pair. */
export function parallelIndex(edges: GraphEdge[]): Map<string, { index: number; count: number }> {
  const groups = new Map<string, GraphEdge[]>();
  for (const e of edges) {
    const key = [e.from, e.to].sort().join('|');
    (groups.get(key) ?? groups.set(key, []).get(key)!).push(e);
  }
  const out = new Map<string, { index: number; count: number }>();
  for (const list of groups.values()) list.forEach((e, i) => out.set(e.id, { index: i, count: list.length }));
  return out;
}

/** One-sentence description of an edge for the list view and screen readers. */
export function edgeSentence(e: GraphEdge, nodes: Map<string, GraphNode>): string {
  const from = nodes.get(e.from)?.name ?? '?', to = nodes.get(e.to)?.name ?? '?';
  return `${from} ${e.directional ? '→' : '—'} ${to}: ${edgeText(e)}${e.source === 'membership' ? ' (membership)' : ''}`;
}

/** The entry, its direct neighbours, and the edges touching it; null when there is nothing to focus. */
export function focusSets(g: Graph, id: string | null): { nodes: Set<string>; edges: Set<string> } | null {
  if (id === null || !g.nodes.some((n) => n.id === id)) return null;
  const nodes = new Set([id]), edges = new Set<string>();
  for (const e of g.edges) {
    if (e.from !== id && e.to !== id) continue;
    edges.add(e.id);
    nodes.add(e.from);
    nodes.add(e.to);
  }
  return { nodes, edges };
}
