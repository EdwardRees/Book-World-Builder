// Pure snapping rules for dragging and resizing board items: an optional grid, and alignment guides that pull an edge
// or the centre of what is being dragged onto the edges and centres of other items when they are a few pixels apart.
// All numbers are board units; the caller converts the pixel threshold with the zoom. Nothing here touches the DOM.
import { MAX_SIZE, MIN_SIZE, clamp } from './boards';
import type { Handle, Box } from './boardResize';

export interface SnapSettings {
  /** Snap the top-left corner (or the dragged edge) to a grid. */
  grid: boolean;
  gridSize: number;
  /** Snap to the edges and centres of other items, and draw a guide line. */
  guides: boolean;
}

export const DEFAULT_SNAP: SnapSettings = { grid: false, gridSize: 20, guides: true };
export const MIN_GRID = 5;
export const MAX_GRID = 200;
/** How close (in screen pixels) an edge must be to be pulled onto a guide. */
export const SNAP_PIXELS = 6;

export interface Guide {
  axis: 'x' | 'y';
  /** The coordinate of the line (x for a vertical guide, y for a horizontal one). */
  pos: number;
  /** The extent of the line along the other axis. */
  from: number;
  to: number;
}

export const isSnapping = (s: SnapSettings) => s.grid || s.guides;

/** Settings from untrusted storage: anything that is not valid falls back to the default for that field. */
export function parseSnap(raw: unknown): SnapSettings {
  const o = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>;
  const size = typeof o.gridSize === 'number' && Number.isFinite(o.gridSize) ? Math.round(o.gridSize) : DEFAULT_SNAP.gridSize;
  return {
    grid: typeof o.grid === 'boolean' ? o.grid : DEFAULT_SNAP.grid,
    guides: typeof o.guides === 'boolean' ? o.guides : DEFAULT_SNAP.guides,
    gridSize: clamp(size, MIN_GRID, MAX_GRID)
  };
}

const left = (b: Box) => b.x, right = (b: Box) => b.x + b.width, midX = (b: Box) => b.x + b.width / 2;
const top = (b: Box) => b.y, bottom = (b: Box) => b.y + b.height, midY = (b: Box) => b.y + b.height / 2;

/** The nearest target to any candidate within `threshold`: how far to move (target minus candidate), or null. */
export function nearest(candidates: number[], targets: number[], threshold: number): number | null {
  let best: number | null = null;
  for (const c of candidates) {
    for (const t of targets) {
      const d = t - c;
      if (Math.abs(d) <= threshold && (best === null || Math.abs(d) < Math.abs(best))) best = d;
    }
  }
  return best;
}

/** Distance to the nearest grid line (for one coordinate). */
export const toGrid = (v: number, size: number) => Math.round(v / size) * size - v;

/** Lines where an edge or centre of `box` lines up with one of `others` (within half a unit), with their extent. */
export function guidesFor(box: Box, others: Box[]): Guide[] {
  const out: Guide[] = [];
  const eps = 0.5;
  const add = (axis: 'x' | 'y', mine: number[], theirs: (o: Box) => number[], span: (b: Box) => [number, number]) => {
    const seen = new Set<number>();
    for (const m of mine) {
      if (seen.has(m)) continue;
      const hit = others.filter((o) => theirs(o).some((t) => Math.abs(t - m) <= eps));
      if (!hit.length) continue;
      seen.add(m);
      const spans = [span(box), ...hit.map(span)];
      out.push({ axis, pos: m, from: Math.min(...spans.map((s) => s[0])), to: Math.max(...spans.map((s) => s[1])) });
    }
  };
  add('x', [left(box), midX(box), right(box)], (o) => [left(o), midX(o), right(o)], (b) => [top(b), bottom(b)]);
  add('y', [top(box), midY(box), bottom(box)], (o) => [top(o), midY(o), bottom(o)], (b) => [left(b), right(b)]);
  return out;
}

/**
 * Where a dragged box lands: the offset to add to its position and the guides to draw. Alignment guides (an edge or the
 * centre within `threshold` of another item's) win over the grid; with the grid on and nothing to align to, the top-left
 * corner snaps to the nearest grid line. Returns a zero offset when snapping is off.
 */
export function snapMove(box: Box, others: Box[], s: SnapSettings, threshold: number): { dx: number; dy: number; guides: Guide[] } {
  let dx = 0, dy = 0;
  if (s.guides) {
    const gx = nearest([left(box), midX(box), right(box)], others.flatMap((o) => [left(o), midX(o), right(o)]), threshold);
    const gy = nearest([top(box), midY(box), bottom(box)], others.flatMap((o) => [top(o), midY(o), bottom(o)]), threshold);
    if (gx !== null) dx = gx;
    if (gy !== null) dy = gy;
    if (s.grid) {
      if (gx === null) dx = toGrid(box.x, s.gridSize);
      if (gy === null) dy = toGrid(box.y, s.gridSize);
    }
  } else if (s.grid) {
    dx = toGrid(box.x, s.gridSize);
    dy = toGrid(box.y, s.gridSize);
  }
  const snapped = { ...box, x: box.x + dx, y: box.y + dy };
  return { dx, dy, guides: s.guides ? guidesFor(snapped, others) : [] };
}

/**
 * A resized box with the dragged edges pulled onto guides or the grid (the opposite edges stay where they are). Not
 * applied when it would break the size limits.
 */
export function snapResize(box: Box, handle: Handle, others: Box[], s: SnapSettings, threshold: number): { box: Box; guides: Guide[] } {
  let { x, y, width, height } = box;
  const moves = (c: 'n' | 's' | 'e' | 'w') => handle.includes(c);
  const edge = (value: number, targets: number[], gridValue: number | null): number => {
    const g = s.guides ? nearest([value], targets, threshold) : null;
    if (g !== null) return value + g;
    return gridValue !== null ? value + toGrid(value, gridValue) : value;
  };
  const gridSize = s.grid ? s.gridSize : null;
  const xs = others.flatMap((o) => [left(o), midX(o), right(o)]), ys = others.flatMap((o) => [top(o), midY(o), bottom(o)]);
  const ok = (v: number) => v >= MIN_SIZE && v <= MAX_SIZE;
  if (moves('w')) { const nx = edge(x, xs, gridSize); const w = x + width - nx; if (ok(w)) { x = nx; width = w; } }
  if (moves('e')) { const r = edge(x + width, xs, gridSize); const w = r - x; if (ok(w)) width = w; }
  if (moves('n')) { const ny = edge(y, ys, gridSize); const h = y + height - ny; if (ok(h)) { y = ny; height = h; } }
  if (moves('s')) { const b = edge(y + height, ys, gridSize); const h = b - y; if (ok(h)) height = h; }
  const out = { x, y, width, height };
  return { box: out, guides: s.guides ? guidesFor(out, others) : [] };
}
