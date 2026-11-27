import { forceCenter, forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY } from 'd3-force';
import type { SimulationLinkDatum, SimulationNodeDatum } from 'd3-force';
import { chapterRefLabel } from './world';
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

export interface LayoutNode extends SimulationNodeDatum { id: string; x: number; y: number }
export interface LayoutLink extends SimulationLinkDatum<LayoutNode> { id: string }

export interface Layout { nodes: LayoutNode[]; links: LayoutLink[] }

/**
 * Builds force-layout input from graph data. Node order follows the input, so results are reproducible. A pinned
 * node starts at its saved position with `fx`/`fy` set, so the simulation never moves it (d3's own way to pin).
 */
export function layoutInput(g: Graph, pins?: ReadonlyMap<string, { x: number; y: number }>): { nodes: LayoutNode[]; links: LayoutLink[] } {
  return {
    nodes: g.nodes.map((n) => {
      const p = pins?.get(n.id);
      return p ? { id: n.id, x: p.x, y: p.y, fx: p.x, fy: p.y } : { id: n.id, x: 0, y: 0 };
    }),
    links: g.edges.map((e) => ({ id: e.id, source: e.from, target: e.to }))
  };
}

export function makeSimulation(nodes: LayoutNode[], links: LayoutLink[], width: number, height: number) {
  return forceSimulation<LayoutNode>(nodes)
    .force('link', forceLink<LayoutNode, LayoutLink>(links).id((n) => n.id).distance(110).strength(0.6))
    .force('charge', forceManyBody().strength(-380))
    .force('collide', forceCollide(34))
    .force('center', forceCenter(width / 2, height / 2))
    .force('x', forceX(width / 2).strength(0.06))
    .force('y', forceY(height / 2).strength(0.06))
    .stop();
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
