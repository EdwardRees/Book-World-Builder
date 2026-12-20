/**
 * Family tree layout and helpers (IDEA.md 4.9.1). Pure TypeScript, no DOM: the route draws what this computes.
 *
 * Layout strategy (see the step 14 notes): a plain tree can't hold multiple parents or partners, so the
 * layered DAG layout of dagre does the hard parts (generations, crossing reduction, spacing), but each
 * group of partners is first merged into ONE wide node ("partner cluster": the people in a row, ordered so
 * partners are neighbours; a person with several partners sits between them). That guarantees partners side
 * by side on the same generation row, and children are placed under the cluster that parents them. Edges
 * from parents to children are then routed here as a family-tree bus: down from the partnership's
 * junction (or from a single parent's card), across, down into the child.
 */
import dagre from '@dagrejs/dagre';
import type { Graph as DagreGraph, Point as DagrePoint } from '@dagrejs/dagre';
import type { EndReason, FamilyGraph, FamilyLink, FamilyLinkKind, FamilyNode, Partnership, PartnershipKind, SiblingKind, SiblingLink } from './types';

export const CARD_W = 172;
export const CARD_H = 64;
const PARTNER_GAP = 48;
const NODE_SEP = 40;
const RANK_SEP = 84;
const MARGIN = 24;
/** How far a non-adjacent partner link dips below the cards. */
const ARC_DROP = 34;
/** How far a sibling connector rises above the cards it joins. */
const SIBLING_RISE = 14;

// ---------------------------------------------------------------
// Labels
// ---------------------------------------------------------------

const LINK_LABEL: Record<FamilyLinkKind, string> = {
  biological: 'biological', adoptive: 'adoptive', step: 'step', foster: 'foster', guardian: 'guardian'
};
export const LINK_KINDS: FamilyLinkKind[] = ['biological', 'adoptive', 'step', 'foster', 'guardian'];
export const PARTNER_KINDS: PartnershipKind[] = ['marriage', 'partnership', 'betrothal', 'other'];
export const END_REASONS: EndReason[] = ['divorce', 'death', 'separation', 'annulment', 'other'];

export const linkKindLabel = (k: FamilyLinkKind) => LINK_LABEL[k] ?? k;
export const partnerKindLabel = (k: PartnershipKind) => (k === 'partnership' ? 'partnership' : k);
/** Non-biological links are drawn dashed. */
export const isDashed = (k: FamilyLinkKind) => k !== 'biological';
/** Sibling connectors: full siblings solid, half siblings dashed, step-siblings dotted (an SVG stroke-dasharray, or null for solid). */
export const siblingDash = (k: SiblingKind): string | null => (k === 'half' ? '6 4' : k === 'step' ? '2 3' : null);

export const SIBLING_KINDS: SiblingKind[] = ['full', 'half', 'step'];
export const siblingKindLabel = (k: SiblingKind): string => (k === 'half' ? 'Half-sibling' : k === 'step' ? 'Step-sibling' : 'Full sibling');

/** "marriage, ended (divorce)" / "betrothal" */
export function partnershipText(p: { kind: PartnershipKind; end_chapter_id: string | null; end_reason: EndReason | null }): string {
  const ended = p.end_chapter_id !== null || p.end_reason !== null;
  return ended ? `${p.kind}, ended${p.end_reason ? ` (${p.end_reason})` : ''}` : p.kind;
}

/** "b. 412 AR – d. 460 AR", "b. 412 AR", "d. 460 AR" or "" */
export function lifeSpan(n: { born: string | null; died: string | null }): string {
  if (n.born && n.died) return `b. ${n.born} – d. ${n.died}`;
  if (n.born) return `b. ${n.born}`;
  if (n.died) return `d. ${n.died}`;
  return '';
}

/** Up to two initials for a name without an image. */
export function initials(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return '?';
  const first = [...words[0]][0] ?? '?';
  const last = words.length > 1 ? ([...words[words.length - 1]][0] ?? '') : '';
  return (first + last).toUpperCase();
}

/** Shortens text to at most `max` characters with an ellipsis. */
export function truncate(text: string, max: number): string {
  const chars = [...text];
  return chars.length <= max ? text : chars.slice(0, Math.max(1, max - 1)).join('').trimEnd() + '…';
}

// ---------------------------------------------------------------
// Partner clusters
// ---------------------------------------------------------------

/**
 * Groups people connected by partnerships and orders each group in a row so partners are neighbours.
 * A person with several partners goes between them. Pure: the same input gives the same order.
 */
export function partnerClusters(ids: string[], partnerships: Pick<Partnership, 'entry_a_id' | 'entry_b_id'>[]): string[][] {
  const known = new Set(ids);
  const adj = new Map<string, string[]>(ids.map((i) => [i, []]));
  for (const p of partnerships) {
    if (!known.has(p.entry_a_id) || !known.has(p.entry_b_id) || p.entry_a_id === p.entry_b_id) continue;
    const a = adj.get(p.entry_a_id)!, b = adj.get(p.entry_b_id)!;
    if (!a.includes(p.entry_b_id)) a.push(p.entry_b_id);
    if (!b.includes(p.entry_a_id)) b.push(p.entry_a_id);
  }
  const seen = new Set<string>();
  const out: string[][] = [];
  for (const start of ids) {
    if (seen.has(start)) continue;
    // the connected component, in discovery order
    const comp: string[] = [];
    const queue = [start];
    seen.add(start);
    while (queue.length) {
      const x = queue.shift()!;
      comp.push(x);
      for (const y of adj.get(x)!) if (!seen.has(y)) { seen.add(y); queue.push(y); }
    }
    out.push(orderRow(comp, adj));
  }
  return out;
}

function orderRow(comp: string[], adj: Map<string, string[]>): string[] {
  if (comp.length <= 2) return comp;
  // The hub (most partners, first in order) goes in the middle with its partners alternating either side;
  // anyone further out is attached beyond the partner they belong to.
  const hub = comp.reduce((best, x) => (adj.get(x)!.length > adj.get(best)!.length ? x : best), comp[0]);
  const row: string[] = [hub];
  const placed = new Set(row);
  const neighbours = adj.get(hub)!.filter((x) => comp.includes(x));
  neighbours.forEach((n, i) => {
    placed.add(n);
    if (i % 2 === 0) row.push(n); else row.unshift(n);
  });
  let grew = true;
  while (placed.size < comp.length && grew) {
    grew = false;
    for (const x of comp) {
      if (placed.has(x)) continue;
      const via = adj.get(x)!.find((y) => placed.has(y));
      if (via === undefined) continue;
      const at = row.indexOf(via);
      if (at === 0) row.unshift(x); else row.push(x);
      placed.add(x);
      grew = true;
    }
  }
  return row;
}

// ---------------------------------------------------------------
// Layout
// ---------------------------------------------------------------

/** `x`/`y` are where the card is drawn; `bx`/`by` are where the automatic layout put it (they differ by the manual offset). */
export interface PlacedPerson { id: string; node: FamilyNode; x: number; y: number; w: number; h: number; bx: number; by: number }

/** A manual offset added to a card's computed position. */
export interface Offset { x: number; y: number }

export interface PartnerLine {
  /** Partnership ids drawn by this line (several when the same pair married more than once). */
  ids: string[];
  aId: string; bId: string;
  kind: PartnershipKind;
  ended: boolean;
  endReason: EndReason | null;
  /** SVG path of the line(s) between the two cards. */
  d: string;
  /** Where children hang from, and where the "ended" slash is drawn. */
  junction: { x: number; y: number };
  adjacent: boolean;
}

export interface ParentEdge {
  /** Link ids this edge draws (two when both parents' links are the same kind and hang from one junction). */
  ids: string[];
  parentIds: string[];
  childId: string;
  kind: FamilyLinkKind;
  d: string;
  dashed: boolean;
  /** Where the kind label sits (just above the child's card). */
  label: { x: number; y: number } | null;
}

export interface SiblingLine {
  /** The sibling link drawn. */
  id: string;
  aId: string; bId: string;
  kind: SiblingKind;
  /** SVG path: up from each card and across above them. */
  d: string;
}

export interface FamilyLayout {
  /** Top-left of the drawing and its size: (0, 0) unless a card was moved above or left of the computed layout. */
  x: number;
  y: number;
  width: number;
  height: number;
  people: PlacedPerson[];
  partnerLines: PartnerLine[];
  parentEdges: ParentEdge[];
  siblingLines: SiblingLine[];
}

const pairKey = (a: string, b: string) => (a < b ? `${a}|${b}` : `${b}|${a}`);

const EMPTY_LAYOUT: FamilyLayout = { x: 0, y: 0, width: 0, height: 0, people: [], partnerLines: [], parentEdges: [], siblingLines: [] };

/** The expensive part of a layout (dagre), kept so a drag only re-routes the connectors (see `routeFamily`). */
export interface FamilyBase {
  nodes: Map<string, FamilyNode>;
  partnerships: Partnership[];
  links: FamilyLink[];
  siblings: SiblingLink[];
  /** The sibling links that get a connector: those whose two people share no parent among the shown links (the shared parent's connectors already join the rest). */
  drawnSiblings: SiblingLink[];
  /** Computed card positions, already shifted to start at the margin. */
  people: Map<string, PlacedPerson>;
  g: DagreGraph;
  unitName: (u: number) => string;
  unitOf: Map<string, number>;
  /** How far the computed layout was shifted right (applied to dagre's own edge points too). */
  shiftX: number;
  /** How far the computed layout was shifted up (only when sibling ranking left an empty row on top). */
  shiftY: number;
}

/** Lays out a family graph, with optional manual offsets per person. Everything that isn't in the graph's node list is ignored. */
export function layoutFamily(graph: FamilyGraph, offsets?: ReadonlyMap<string, Offset>): FamilyLayout {
  return routeFamily(baseFamilyLayout(graph), offsets);
}

/** Runs dagre: the automatic position of every card. Null for a graph with no people. */
export function baseFamilyLayout(graph: FamilyGraph): FamilyBase | null {
  const nodes = new Map(graph.nodes.map((n) => [n.id, n]));
  const ids = graph.nodes.map((n) => n.id);
  const partnerships = graph.partnerships.filter((p) => nodes.has(p.entry_a_id) && nodes.has(p.entry_b_id) && p.entry_a_id !== p.entry_b_id);
  const links = graph.links.filter((l) => nodes.has(l.parent_id) && nodes.has(l.child_id) && l.parent_id !== l.child_id);
  const siblings = (graph.sibling_links ?? []).filter((s) => nodes.has(s.entry_a_id) && nodes.has(s.entry_b_id) && s.entry_a_id !== s.entry_b_id);
  if (ids.length === 0) return null;

  // ---- units: one dagre node per partner cluster ----
  const clusters = partnerClusters(ids, partnerships);
  const unitOf = new Map<string, number>();
  clusters.forEach((c, u) => c.forEach((id) => unitOf.set(id, u)));
  const unitName = (u: number) => `u${u}`;
  const unitW = (u: number) => clusters[u].length * CARD_W + (clusters[u].length - 1) * PARTNER_GAP;

  const g = new dagre.graphlib.Graph();
  g.setGraph({ rankdir: 'TB', nodesep: NODE_SEP, ranksep: RANK_SEP, marginx: MARGIN, marginy: MARGIN, acyclicer: 'greedy' });
  g.setDefaultEdgeLabel(() => ({}));
  // Units enter in order of their first person's position in the node list (the focus graph sorts by name).
  clusters.forEach((_, u) => g.setNode(unitName(u), { width: unitW(u), height: CARD_H }));
  // Edges enter in sibling order (child_order, then the order the rows came in) so ties keep that order.
  const ordered = [...links].sort((a, b) => (a.child_order ?? Infinity) - (b.child_order ?? Infinity));
  const weight = new Map<string, number>();
  // dagre lays tied siblings out in reverse insertion order, so they go in last-to-first.
  for (const l of [...ordered].reverse()) {
    const pu = unitOf.get(l.parent_id)!, cu = unitOf.get(l.child_id)!;
    if (pu === cu) continue;
    const key = `${pu}>${cu}`;
    weight.set(key, (weight.get(key) ?? 0) + 1);
    g.setEdge(unitName(pu), unitName(cu), { weight: weight.get(key)!, minlen: 1 });
  }
  // Siblings who share no parent here get a zero-size stand-in parent so dagre ranks them on one row. A link
  // dagre can't honour (across generations, inside a cycle) just loosens that pull; the connector is still drawn.
  const parentsOf = new Map<string, Set<string>>();
  for (const l of links) (parentsOf.get(l.child_id) ?? parentsOf.set(l.child_id, new Set()).get(l.child_id)!).add(l.parent_id);
  const sharesParent = (s: SiblingLink) => {
    const pa = parentsOf.get(s.entry_a_id), pb = parentsOf.get(s.entry_b_id);
    return !!pa && !!pb && [...pa].some((p) => pb.has(p));
  };
  const drawnSiblings = siblings.filter((s) => !sharesParent(s));
  let virtual = 0;
  for (const s of drawnSiblings) {
    const ua = unitOf.get(s.entry_a_id)!, ub = unitOf.get(s.entry_b_id)!;
    if (ua === ub) continue;
    const v = `s${virtual++}`;
    g.setNode(v, { width: 0, height: 0 });
    g.setEdge(v, unitName(ua), { weight: 1, minlen: 1 });
    g.setEdge(v, unitName(ub), { weight: 1, minlen: 1 });
  }
  dagre.layout(g);

  // ---- people ----
  const people = new Map<string, PlacedPerson>();
  clusters.forEach((members, u) => {
    const un = g.node(unitName(u));
    const left = un.x - unitW(u) / 2;
    members.forEach((id, i) => {
      const x = left + i * (CARD_W + PARTNER_GAP), y = un.y - CARD_H / 2;
      people.set(id, { id, node: nodes.get(id)!, x, y, w: CARD_W, h: CARD_H, bx: x, by: y });
    });
  });
  // Shift so the drawing starts at the margin (dagre already includes it; this guards the arcs).
  const minX = Math.min(...[...people.values()].map((p) => p.x));
  const shiftX = minX < MARGIN ? MARGIN - minX : 0;
  if (shiftX) for (const p of people.values()) { p.x += shiftX; p.bx += shiftX; }
  // A stand-in sibling parent can sit on a row of its own above everyone: close that gap.
  const minY = Math.min(...[...people.values()].map((p) => p.y));
  const shiftY = virtual && minY > MARGIN ? MARGIN - minY : 0;
  if (shiftY) for (const p of people.values()) { p.y += shiftY; p.by += shiftY; }
  return { nodes, partnerships, links, siblings, drawnSiblings, people, g, unitName, unitOf, shiftX, shiftY };
}

/**
 * Adds the manual offsets to the computed card positions and draws the partnership lines and parent-to-child
 * connectors from the resulting positions, so connectors follow moved cards. Cheap enough to run on every pointer
 * move; the base is not changed.
 */
export function routeFamily(base: FamilyBase | null, offsets?: ReadonlyMap<string, Offset>): FamilyLayout {
  if (!base) return EMPTY_LAYOUT;
  const { partnerships, links, drawnSiblings, g, unitName, unitOf, shiftX, shiftY } = base;
  const people = new Map<string, PlacedPerson>();
  const shifted = new Set<string>();
  for (const [id, p] of base.people) {
    const o = offsets?.get(id);
    const ox = o && Number.isFinite(o.x) ? o.x : 0, oy = o && Number.isFinite(o.y) ? o.y : 0;
    if (ox || oy) shifted.add(id);
    people.set(id, { ...p, x: p.bx + ox, y: p.by + oy });
  }

  // ---- partnership lines (one per pair; remarriage of the same pair shares the line) ----
  const lines = new Map<string, PartnerLine>();
  for (const p of partnerships) {
    const key = pairKey(p.entry_a_id, p.entry_b_id);
    const ended = p.end_chapter_id !== null || p.end_reason !== null;
    const prev = lines.get(key);
    if (prev) {
      prev.ids.push(p.id);
      // a line is "ended" only when every partnership of the pair has ended; show the live one's kind
      if (!ended && prev.ended) { prev.ended = false; prev.endReason = null; prev.kind = p.kind; }
      else if (ended && prev.ended) { prev.endReason = p.end_reason ?? prev.endReason; }
      continue;
    }
    lines.set(key, {
      ids: [p.id], aId: p.entry_a_id, bId: p.entry_b_id, kind: p.kind, ended, endReason: p.end_reason,
      d: '', junction: { x: 0, y: 0 }, adjacent: true
    });
  }
  for (const line of lines.values()) {
    const a = people.get(line.aId)!, b = people.get(line.bId)!;
    const [l, r] = a.x <= b.x ? [a, b] : [b, a];
    const cy = l.y + CARD_H / 2;
    line.adjacent = Math.abs(r.x - l.x - (CARD_W + PARTNER_GAP)) < 1 && Math.abs(r.y - l.y) < 1;
    if (line.adjacent) {
      const x1 = l.x + CARD_W, x2 = r.x;
      line.junction = { x: (x1 + x2) / 2, y: cy };
      line.d = line.kind === 'marriage'
        ? `M${x1} ${cy - 3}H${x2}M${x1} ${cy + 3}H${x2}`
        : `M${x1} ${cy}H${x2}`;
    } else {
      // partners with someone between them, or a partner moved off the row: a shallow arc under the cards
      const x1 = l.x + CARD_W / 2, x2 = r.x + CARD_W / 2, y1 = l.y + CARD_H, y2 = r.y + CARD_H, bottom = Math.max(y1, y2);
      // the middle of the curve, where children hang from and the "ended" slash sits
      line.junction = { x: (x1 + x2) / 2, y: 0.25 * y1 + 0.5 * (bottom + ARC_DROP) + 0.25 * y2 };
      line.d = `M${x1} ${y1}Q${(x1 + x2) / 2} ${bottom + ARC_DROP} ${x2} ${y2}`;
    }
  }

  // ---- parent -> child edges ----
  const byChild = new Map<string, FamilyLink[]>();
  for (const l of links) (byChild.get(l.child_id) ?? byChild.set(l.child_id, []).get(l.child_id)!).push(l);
  const edges: ParentEdge[] = [];
  for (const [childId, ls] of byChild) {
    const child = people.get(childId)!;
    const used = new Set<string>();
    // two parents of the same kind who are partners share one drop from their junction
    for (let i = 0; i < ls.length; i++) {
      for (let j = i + 1; j < ls.length; j++) {
        if (used.has(ls[i].id) || used.has(ls[j].id) || ls[i].kind !== ls[j].kind) continue;
        const line = lines.get(pairKey(ls[i].parent_id, ls[j].parent_id));
        if (!line) continue;
        used.add(ls[i].id); used.add(ls[j].id);
        // children hang from the lower of the two partners' cards, so the drop never starts above a card
        const rowBottom = Math.max(people.get(ls[i].parent_id)!.y, people.get(ls[j].parent_id)!.y) + CARD_H;
        const rerouted = [ls[i].parent_id, ls[j].parent_id, childId].some((id) => shifted.has(id));
        edges.push(makeEdge(g, unitName, unitOf, [ls[i], ls[j]], line.junction, rowBottom, child, line.junction.y, shiftX, shiftY, rerouted));
      }
    }
    for (const l of ls) {
      if (used.has(l.id)) continue;
      const p = people.get(l.parent_id)!;
      const rerouted = shifted.has(l.parent_id) || shifted.has(childId);
      edges.push(makeEdge(g, unitName, unitOf, [l], { x: p.x + CARD_W / 2, y: p.y + CARD_H }, p.y + CARD_H, child, p.y + CARD_H, shiftX, shiftY, rerouted));
    }
  }

  // ---- sibling connectors: up from each card (inset toward the other, clear of the parent drop) and across ----
  // Siblings who share a shown parent are already joined by that parent's connectors and get none.
  const siblingLines: SiblingLine[] = drawnSiblings.map((s) => {
    const a = people.get(s.entry_a_id)!, b = people.get(s.entry_b_id)!;
    const [l, r] = a.x <= b.x ? [a, b] : [b, a];
    const x1 = l.x + (CARD_W * 3) / 4, x2 = r.x + CARD_W / 4, top = Math.min(l.y, r.y) - SIBLING_RISE;
    const d = l === a ? `M${x1} ${l.y}V${top}H${x2}V${r.y}` : `M${x2} ${r.y}V${top}H${x1}V${l.y}`;
    return { id: s.id, aId: s.entry_a_id, bId: s.entry_b_id, kind: s.kind, d };
  });

  const all = [...people.values()];
  const hasArc = [...lines.values()].some((l) => !l.adjacent);
  const x0 = Math.min(0, Math.min(...all.map((p) => p.x)) - MARGIN), y0 = Math.min(0, Math.min(...all.map((p) => p.y)) - MARGIN);
  const right = Math.max(...all.map((p) => p.x + p.w)) + MARGIN;
  const bottom = Math.max(...all.map((p) => p.y + p.h)) + MARGIN + (hasArc ? ARC_DROP : 0);
  return {
    x: x0, y: y0, width: right - x0, height: bottom - y0,
    people: all, partnerLines: [...lines.values()], parentEdges: edges, siblingLines
  };
}

function makeEdge(
  g: DagreGraph, unitName: (u: number) => string, unitOf: Map<string, number>, ls: FamilyLink[],
  from: { x: number; y: number }, rowBottom: number, child: PlacedPerson, startY: number, shiftX: number, shiftY: number, rerouted: boolean
): ParentEdge {
  const tx = child.x + CARD_W / 2, ty = child.y;
  const kind = ls[0].kind;
  let d: string;
  const gap = ty - rowBottom;
  if (gap < 8) {
    // not below its parent (data oddities, or a card dragged above its parent): a plain line is the honest fallback
    d = `M${from.x} ${startY}L${tx} ${ty}`;
  } else if (gap > RANK_SEP * 1.6 && !rerouted) {
    // skips a generation: follow the layout's own route around the cards in between
    const pts = g.edge(unitName(unitOf.get(ls[0].parent_id)!), unitName(unitOf.get(ls[0].child_id)!))?.points;
    const mid = (pts ?? []).slice(1, -1);
    d = `M${from.x} ${startY}` + mid.map((p: DagrePoint) => `L${p.x + shiftX} ${p.y + shiftY}`).join('') + `L${tx} ${ty}`;
    if (!mid.length) d = busPath(from.x, startY, rowBottom, tx, ty);
  } else {
    d = busPath(from.x, startY, rowBottom, tx, ty);
  }
  return {
    ids: ls.map((l) => l.id), parentIds: ls.map((l) => l.parent_id), childId: ls[0].child_id, kind, d, dashed: isDashed(kind),
    label: isDashed(kind) ? { x: tx + 6, y: ty - 8 } : null
  };
}

/** Down from the parents, across at a shared height just under their row, down into the child. */
function busPath(sx: number, sy: number, rowBottom: number, tx: number, ty: number): string {
  const by = rowBottom + (ty - rowBottom) / 2;
  return sx === tx ? `M${sx} ${sy}V${ty}` : `M${sx} ${sy}V${by}H${tx}V${ty}`;
}

/** Moves every absolute coordinate pair of a simple path (M/L/H/V/Q commands) right by dx. */
export function shiftPath(d: string, dx: number): string {
  return d.replace(/([MLHVQ])([^MLHVQ]*)/g, (_, cmd: string, rest: string) => {
    const nums = rest.trim().split(/[\s,]+/).filter(Boolean).map(Number);
    if (cmd === 'V') return `V${nums.join(' ')}`;
    if (cmd === 'H') return `H${nums.map((n) => n + dx).join(' ')}`;
    return cmd + nums.map((n, i) => (i % 2 === 0 ? n + dx : n)).join(' ');
  });
}

// ---------------------------------------------------------------
// Outline (the accessible list alternative)
// ---------------------------------------------------------------

export interface OutlineParent { node: FamilyNode; kind: FamilyLinkKind }
export interface OutlinePartner { node: FamilyNode; kind: PartnershipKind; ended: boolean; endReason: EndReason | null; text: string }
export interface OutlineSibling { node: FamilyNode; kind: SiblingKind; text: string }
export interface OutlineItem {
  node: FamilyNode;
  /** Link kind to the person this item is listed under (null for top-level people). */
  kindUnder: FamilyLinkKind | null;
  parents: OutlineParent[];
  partners: OutlinePartner[];
  siblings: OutlineSibling[];
  /** Children listed under this person. A child already listed elsewhere appears again as a reference. */
  children: OutlineItem[];
  /** True when this person is already described in full elsewhere in the outline. */
  reference: boolean;
}

/**
 * The same tree as nested data: top-level people are those with no parents in the graph (the oldest
 * generation, plus in-laws whose own parents aren't shown); each lists their partners and parents and
 * nests their children. A person with two parents is described in full under the first parent reached and
 * listed again as a short reference under the other.
 */
export function buildOutline(graph: FamilyGraph): OutlineItem[] {
  const nodes = new Map(graph.nodes.map((n) => [n.id, n]));
  const links = graph.links.filter((l) => nodes.has(l.parent_id) && nodes.has(l.child_id));
  const partnerships = graph.partnerships.filter((p) => nodes.has(p.entry_a_id) && nodes.has(p.entry_b_id));
  const parentsOf = (id: string) => links.filter((l) => l.child_id === id);
  const childLinks = (id: string) => [...links.filter((l) => l.parent_id === id)].sort((a, b) => (a.child_order ?? Infinity) - (b.child_order ?? Infinity));
  const partnersOf = (id: string): OutlinePartner[] =>
    partnerships.filter((p) => p.entry_a_id === id || p.entry_b_id === id).map((p) => ({
      node: nodes.get(p.entry_a_id === id ? p.entry_b_id : p.entry_a_id)!,
      kind: p.kind, ended: p.end_chapter_id !== null || p.end_reason !== null, endReason: p.end_reason, text: partnershipText(p)
    })).sort((a, b) => Number(a.ended) - Number(b.ended));

  const siblingLinks = (graph.sibling_links ?? []).filter((s) => nodes.has(s.entry_a_id) && nodes.has(s.entry_b_id));
  const siblingsOf = (id: string): OutlineSibling[] =>
    siblingLinks.filter((s) => s.entry_a_id === id || s.entry_b_id === id).map((s) => ({
      node: nodes.get(s.entry_a_id === id ? s.entry_b_id : s.entry_a_id)!, kind: s.kind, text: siblingKindLabel(s.kind)
    }));

  const described = new Set<string>();
  const item = (id: string, kindUnder: FamilyLinkKind | null, depth: number): OutlineItem => {
    const node = nodes.get(id)!;
    const reference = described.has(id);
    if (reference) return { node, kindUnder, parents: [], partners: [], siblings: [], children: [], reference };
    described.add(id);
    return {
      node, kindUnder, reference,
      parents: parentsOf(id).map((l) => ({ node: nodes.get(l.parent_id)!, kind: l.kind })),
      partners: partnersOf(id),
      siblings: siblingsOf(id),
      children: depth > 40 ? [] : childLinks(id).map((l) => item(l.child_id, l.kind, depth + 1))
    };
  };

  // Parentless people who have children come first (the family's founders), then in-laws without their own tree.
  const roots = graph.nodes.filter((n) => parentsOf(n.id).length === 0).sort((a, b) => Number(childLinks(b.id).length > 0) - Number(childLinks(a.id).length > 0));
  // Start from the focus's oldest ancestors first, then anyone else without parents (A-Z as given).
  const out = roots.map((n) => item(n.id, null, 0));
  // Anything not reached from a root (only possible in a cycle) is still listed.
  for (const n of graph.nodes) if (!described.has(n.id)) out.push(item(n.id, null, 0));
  return out;
}

/** The counts in the screen-reader summary. Sibling links are mentioned only when there are some. */
export function familyCountsText(graph: FamilyGraph): string {
  const n = (count: number, one: string, many: string) => `${count} ${count === 1 ? one : many}`;
  const siblings = graph.sibling_links?.length ?? 0;
  return `${n(graph.nodes.length, 'person', 'people')}, ${n(graph.links.length, 'parent link', 'parent links')}, ${n(graph.partnerships.length, 'partnership', 'partnerships')}${siblings ? `, ${n(siblings, 'sibling link', 'sibling links')}` : ''}`;
}

/** One-line description of a person's parents, for outlines and labels: "Mira (biological), Joss (step)". */
export function parentsText(parents: OutlineParent[]): string {
  return parents.map((p) => `${p.node.name} (${linkKindLabel(p.kind)})`).join(', ');
}

// ---------------------------------------------------------------
// Export: a self-contained SVG
// ---------------------------------------------------------------

/**
 * Replaces every `var(--name)` (and `var(--name, fallback)`) in SVG markup with its resolved value, so the
 * file doesn't depend on the app's stylesheet. `resolve` returns the computed value for a variable name, or
 * undefined if unknown (the fallback, or `currentColor`, is used then).
 */
export function inlineCssVars(markup: string, resolve: (name: string) => string | undefined): string {
  return markup.replace(/var\(\s*(--[\w-]+)\s*(?:,\s*([^)]*))?\)/g, (_, name: string, fallback?: string) => {
    const v = resolve(name)?.trim();
    // double quotes in a font stack would break out of an attribute
    return v ? v.replace(/"/g, "'") : (fallback?.trim() || 'currentColor');
  });
}

const escapeXml = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/**
 * Turns the serialized markup of the on-screen tree into a standalone SVG document: variables resolved,
 * an opaque background, an explicit size, a title and description, and nothing interactive left over.
 */
export function standaloneSvg(
  markup: string, size: { width: number; height: number; x?: number; y?: number }, opts: { title: string; description: string; background: string; resolve: (name: string) => string | undefined }
): string {
  let body = inlineCssVars(markup, opts.resolve);
  body = body.replace(/\s(?:tabindex|data-[\w-]+|class)="[^"]*"/g, '');
  // the app's keyboard hints and link role mean nothing in a static image
  body = body.replace(/\srole="link"/g, '').replace(/\. Press Enter to open[^"]*"/g, '"');
  const open = body.match(/<svg\b[^>]*>/);
  if (!open) throw new Error('No SVG to export');
  const inner = body.slice(open.index! + open[0].length, body.lastIndexOf('</svg>'));
  const { width, height } = size;
  // The drawing may start left of or above (0, 0) when cards were dragged out of the computed layout.
  const x = Math.floor(size.x ?? 0), y = Math.floor(size.y ?? 0);
  return (
    `<?xml version="1.0" encoding="UTF-8"?>\n` +
    `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${Math.ceil(width)}" height="${Math.ceil(height)}" ` +
    `viewBox="${x} ${y} ${Math.ceil(width)} ${Math.ceil(height)}" role="img" aria-labelledby="tree-title tree-desc">\n` +
    `<title id="tree-title">${escapeXml(opts.title)}</title>\n<desc id="tree-desc">${escapeXml(opts.description)}</desc>\n` +
    `<rect x="${x}" y="${y}" width="${Math.ceil(width)}" height="${Math.ceil(height)}" fill="${escapeXml(opts.background)}"/>` +
    inner + `\n</svg>\n`
  );
}

/** A file name for an exported tree: the focus's name, safe for any file system. */
export function exportFileName(name: string, ext: 'svg' | 'png'): string {
  const base = name.replace(/[\\/:*?"<>|\u0000-\u001f]/g, ' ').replace(/\s+/g, ' ').trim();
  return `${base ? base + ' ' : ''}family tree.${ext}`;
}
