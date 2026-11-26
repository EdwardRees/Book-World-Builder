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
import type { EndReason, FamilyGraph, FamilyLink, FamilyLinkKind, FamilyNode, Partnership, PartnershipKind } from './types';

export const CARD_W = 172;
export const CARD_H = 64;
const PARTNER_GAP = 48;
const NODE_SEP = 40;
const RANK_SEP = 84;
const MARGIN = 24;
/** How far a non-adjacent partner link dips below the cards. */
const ARC_DROP = 34;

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

export interface PlacedPerson { id: string; node: FamilyNode; x: number; y: number; w: number; h: number }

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

export interface FamilyLayout {
  width: number;
  height: number;
  people: PlacedPerson[];
  partnerLines: PartnerLine[];
  parentEdges: ParentEdge[];
}

const pairKey = (a: string, b: string) => (a < b ? `${a}|${b}` : `${b}|${a}`);

/** Lays out a family graph. Everything that isn't in the graph's node list is ignored. */
export function layoutFamily(graph: FamilyGraph): FamilyLayout {
  const nodes = new Map(graph.nodes.map((n) => [n.id, n]));
  const ids = graph.nodes.map((n) => n.id);
  const partnerships = graph.partnerships.filter((p) => nodes.has(p.entry_a_id) && nodes.has(p.entry_b_id) && p.entry_a_id !== p.entry_b_id);
  const links = graph.links.filter((l) => nodes.has(l.parent_id) && nodes.has(l.child_id) && l.parent_id !== l.child_id);
  if (ids.length === 0) return { width: 0, height: 0, people: [], partnerLines: [], parentEdges: [] };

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
  dagre.layout(g);

  // ---- people ----
  const people = new Map<string, PlacedPerson>();
  clusters.forEach((members, u) => {
    const un = g.node(unitName(u));
    const left = un.x - unitW(u) / 2;
    members.forEach((id, i) => {
      people.set(id, { id, node: nodes.get(id)!, x: left + i * (CARD_W + PARTNER_GAP), y: un.y - CARD_H / 2, w: CARD_W, h: CARD_H });
    });
  });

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
    line.adjacent = Math.abs(r.x - l.x - (CARD_W + PARTNER_GAP)) < 1;
    if (line.adjacent) {
      const x1 = l.x + CARD_W, x2 = r.x;
      line.junction = { x: (x1 + x2) / 2, y: cy };
      line.d = line.kind === 'marriage'
        ? `M${x1} ${cy - 3}H${x2}M${x1} ${cy + 3}H${x2}`
        : `M${x1} ${cy}H${x2}`;
    } else {
      // partners with someone between them: a shallow arc under the row
      const x1 = l.x + CARD_W / 2, x2 = r.x + CARD_W / 2, bottom = l.y + CARD_H;
      line.junction = { x: (x1 + x2) / 2, y: bottom + ARC_DROP / 2 };
      line.d = `M${x1} ${bottom}Q${(x1 + x2) / 2} ${bottom + ARC_DROP} ${x2} ${bottom}`;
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
        const rowBottom = people.get(ls[i].parent_id)!.y + CARD_H;
        edges.push(makeEdge(g, unitName, unitOf, [ls[i], ls[j]], line.junction, rowBottom, child, line.junction.y));
      }
    }
    for (const l of ls) {
      if (used.has(l.id)) continue;
      const p = people.get(l.parent_id)!;
      edges.push(makeEdge(g, unitName, unitOf, [l], { x: p.x + CARD_W / 2, y: p.y + CARD_H }, p.y + CARD_H, child, p.y + CARD_H));
    }
  }

  const all = [...people.values()];
  const width = Math.max(...all.map((p) => p.x + p.w)) + MARGIN;
  const hasArc = [...lines.values()].some((l) => !l.adjacent);
  const height = Math.max(...all.map((p) => p.y + p.h)) + MARGIN + (hasArc ? ARC_DROP : 0);
  const minX = Math.min(...all.map((p) => p.x));
  // Shift so the drawing starts at the margin (dagre already includes it; this guards the arcs).
  const dx = minX < MARGIN ? MARGIN - minX : 0;
  if (dx) {
    for (const p of all) p.x += dx;
    for (const l of lines.values()) { l.d = shiftPath(l.d, dx); l.junction.x += dx; }
    for (const e of edges) { e.d = shiftPath(e.d, dx); if (e.label) e.label.x += dx; }
  }
  return {
    width: width + dx, height,
    people: all, partnerLines: [...lines.values()], parentEdges: edges
  };
}

function makeEdge(
  g: DagreGraph, unitName: (u: number) => string, unitOf: Map<string, number>, ls: FamilyLink[],
  from: { x: number; y: number }, rowBottom: number, child: PlacedPerson, startY: number
): ParentEdge {
  const tx = child.x + CARD_W / 2, ty = child.y;
  const kind = ls[0].kind;
  let d: string;
  const gap = ty - rowBottom;
  if (gap < 8) {
    // not below its parent (data oddities): a plain line is the honest fallback
    d = `M${from.x} ${startY}L${tx} ${ty}`;
  } else if (gap > RANK_SEP * 1.6) {
    // skips a generation: follow the layout's own route around the cards in between
    const pts = g.edge(unitName(unitOf.get(ls[0].parent_id)!), unitName(unitOf.get(ls[0].child_id)!))?.points;
    const mid = (pts ?? []).slice(1, -1);
    d = `M${from.x} ${startY}` + mid.map((p: DagrePoint) => `L${p.x} ${p.y}`).join('') + `L${tx} ${ty}`;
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
export interface OutlineItem {
  node: FamilyNode;
  /** Link kind to the person this item is listed under (null for top-level people). */
  kindUnder: FamilyLinkKind | null;
  parents: OutlineParent[];
  partners: OutlinePartner[];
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

  const described = new Set<string>();
  const item = (id: string, kindUnder: FamilyLinkKind | null, depth: number): OutlineItem => {
    const node = nodes.get(id)!;
    const reference = described.has(id);
    if (reference) return { node, kindUnder, parents: [], partners: [], children: [], reference };
    described.add(id);
    return {
      node, kindUnder, reference,
      parents: parentsOf(id).map((l) => ({ node: nodes.get(l.parent_id)!, kind: l.kind })),
      partners: partnersOf(id),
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
  markup: string, size: { width: number; height: number }, opts: { title: string; description: string; background: string; resolve: (name: string) => string | undefined }
): string {
  let body = inlineCssVars(markup, opts.resolve);
  body = body.replace(/\s(?:tabindex|data-[\w-]+|class)="[^"]*"/g, '');
  // the app's keyboard hints and link role mean nothing in a static image
  body = body.replace(/\srole="link"/g, '').replace(/\. Press Enter to open[^"]*"/g, '"');
  const open = body.match(/<svg\b[^>]*>/);
  if (!open) throw new Error('No SVG to export');
  const inner = body.slice(open.index! + open[0].length, body.lastIndexOf('</svg>'));
  const { width, height } = size;
  return (
    `<?xml version="1.0" encoding="UTF-8"?>\n` +
    `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${Math.ceil(width)}" height="${Math.ceil(height)}" ` +
    `viewBox="0 0 ${Math.ceil(width)} ${Math.ceil(height)}" role="img" aria-labelledby="tree-title tree-desc">\n` +
    `<title id="tree-title">${escapeXml(opts.title)}</title>\n<desc id="tree-desc">${escapeXml(opts.description)}</desc>\n` +
    `<rect width="100%" height="100%" fill="${escapeXml(opts.background)}"/>` +
    inner + `\n</svg>\n`
  );
}

/** A file name for an exported tree: the focus's name, safe for any file system. */
export function exportFileName(name: string, ext: 'svg' | 'png'): string {
  const base = name.replace(/[\\/:*?"<>|\u0000-\u001f]/g, ' ').replace(/\s+/g, ' ').trim();
  return `${base ? base + ' ' : ''}family tree.${ext}`;
}
