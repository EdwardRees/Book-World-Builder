// Pure helpers for canvas boards (IDEA.md V1.5). Items live in "board units" (one unit is one pixel at zoom 1).
// The view is a zoom factor plus the board point shown at the centre of the canvas. Nothing here touches the
// DOM or the data layer, so the geometry, keyboard rules and debouncing can be tested on their own.
import type { BoardColor, BoardItem, BoardItemKind, BoardLink, BoardRecord, ItemMove, LinkDirection } from './types';

export const MIN_ZOOM = 0.1;
export const MAX_ZOOM = 4;
export const SMALL_STEP = 10;
export const LARGE_STEP = 50;
export const MIN_SIZE = 40;
export const MAX_SIZE = 2000;
export const MAX_COORD = 100_000;
export const BOARD_COLORS: BoardColor[] = ['yellow', 'green', 'blue', 'pink', 'orange', 'purple', 'gray', 'white'];

/** Fixed pastel fills (all dark text on them reads well); an unknown name falls back to plain white. */
export const COLOR_CSS: Record<BoardColor, string> = {
  yellow: '#fff3a8', green: '#cdeccb', blue: '#cfe3fa', pink: '#fad2e1', orange: '#fcd9b0', purple: '#e0d4f5',
  gray: '#e3e3e3', white: '#ffffff'
};
export const safeColor = (c: string | null | undefined): string => (c && c in COLOR_CSS ? COLOR_CSS[c as BoardColor] : '#ffffff');

export interface View { zoom: number; cx: number; cy: number }
export interface Size { width: number; height: number }
export interface Rect { x: number; y: number; w: number; h: number }

export const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const finite = (v: number, fallback: number) => (Number.isFinite(v) ? v : fallback);

export const clampView = (v: View): View => ({
  zoom: clamp(finite(v.zoom, 1), MIN_ZOOM, MAX_ZOOM),
  cx: clamp(finite(v.cx, 0), -MAX_COORD, MAX_COORD),
  cy: clamp(finite(v.cy, 0), -MAX_COORD, MAX_COORD)
});

export const viewOf = (b: Pick<BoardRecord, 'view_cx' | 'view_cy' | 'view_zoom'>): View =>
  clampView({ zoom: b.view_zoom, cx: b.view_cx, cy: b.view_cy });

/** CSS transform (origin top-left) that puts the view centre in the middle of a canvas of `size`. */
export const viewTransform = (v: View, size: Size) =>
  `translate(${size.width / 2 - v.cx * v.zoom}px, ${size.height / 2 - v.cy * v.zoom}px) scale(${v.zoom})`;

/** Offset within the canvas (pixels from its top-left) -> board point. */
export const screenToBoard = (v: View, size: Size, sx: number, sy: number): [number, number] =>
  [v.cx + (sx - size.width / 2) / v.zoom, v.cy + (sy - size.height / 2) / v.zoom];

export const boardToScreen = (v: View, size: Size, bx: number, by: number): [number, number] =>
  [size.width / 2 + (bx - v.cx) * v.zoom, size.height / 2 + (by - v.cy) * v.zoom];

/** Zooms by `factor` keeping the board point under the canvas offset (`sx`, `sy`) fixed; default anchor is the centre. */
export function zoomAt(v: View, size: Size, factor: number, sx = size.width / 2, sy = size.height / 2): View {
  const zoom = clamp(v.zoom * factor, MIN_ZOOM, MAX_ZOOM);
  const [bx, by] = screenToBoard(v, size, sx, sy);
  return clampView({ zoom, cx: bx - (sx - size.width / 2) / zoom, cy: by - (sy - size.height / 2) / zoom });
}

/** Pans so the content follows a drag of (dx, dy) screen pixels. */
export const panByPixels = (v: View, dx: number, dy: number): View => clampView({ ...v, cx: v.cx - dx / v.zoom, cy: v.cy - dy / v.zoom });

/** Pans by a fraction of the visible window (keyboard): positive x goes right, positive y goes down. */
export const panByFraction = (v: View, size: Size, fx: number, fy: number): View =>
  clampView({ ...v, cx: v.cx + (fx * size.width) / v.zoom, cy: v.cy + (fy * size.height) / v.zoom });

/** The visible window in board units. */
export const visibleRect = (v: View, size: Size): Rect => {
  const w = size.width / v.zoom, h = size.height / v.zoom;
  return { x: v.cx - w / 2, y: v.cy - h / 2, w, h };
};

export function boundsOf(items: Pick<BoardItem, 'x' | 'y' | 'width' | 'height'>[]): Rect | null {
  if (!items.length) return null;
  const x1 = Math.min(...items.map((i) => i.x)), y1 = Math.min(...items.map((i) => i.y));
  const x2 = Math.max(...items.map((i) => i.x + i.width)), y2 = Math.max(...items.map((i) => i.y + i.height));
  return { x: x1, y: y1, w: x2 - x1, h: y2 - y1 };
}

/** A view that shows every item with a margin; the default view of an empty board. */
export function fitView(items: Pick<BoardItem, 'x' | 'y' | 'width' | 'height'>[], size: Size, margin = 40): View {
  const b = boundsOf(items);
  if (!b || size.width <= 0 || size.height <= 0) return { zoom: 1, cx: 0, cy: 0 };
  const zoom = clamp(Math.min((size.width - 2 * margin) / b.w, (size.height - 2 * margin) / b.h), MIN_ZOOM, 1);
  return clampView({ zoom, cx: b.x + b.w / 2, cy: b.y + b.h / 2 });
}

/** Arrow keys -> board-unit delta (Shift for the large step); null for any other key. */
export function arrowDelta(key: string, shift: boolean): [number, number] | null {
  const s = shift ? LARGE_STEP : SMALL_STEP;
  switch (key) {
    case 'ArrowLeft': return [-s, 0];
    case 'ArrowRight': return [s, 0];
    case 'ArrowUp': return [0, -s];
    case 'ArrowDown': return [0, s];
    default: return null;
  }
}

/** Position after a nudge, kept inside the board's coordinate limits. */
export const nudge = (x: number, y: number, dx: number, dy: number): [number, number] =>
  [clamp(x + dx, -MAX_COORD, MAX_COORD), clamp(y + dy, -MAX_COORD, MAX_COORD)];

export const clampSize = (v: number) => clamp(finite(v, MIN_SIZE), MIN_SIZE, MAX_SIZE);

/** Parses what someone typed in a number field; null when it is not a finite number. */
export function parseNumber(s: string): number | null {
  if (s.trim() === '') return null;
  const n = Number(s);
  return Number.isFinite(n) ? n : null;
}

export const DEFAULT_SIZE: Record<BoardItemKind, Size> = {
  note: { width: 200, height: 160 }, entry: { width: 240, height: 120 }, image: { width: 240, height: 180 }
};

/** Top-left position that centres a new item on the view centre, shifted a little per existing item so they never stack exactly. */
export function placeNew(v: View, kind: BoardItemKind, existing: number): [number, number] {
  const s = DEFAULT_SIZE[kind], off = (existing % 6) * 24;
  return [Math.round(v.cx - s.width / 2 + off), Math.round(v.cy - s.height / 2 + off)];
}

export const nextFront = (items: Pick<BoardItem, 'z'>[]) => items.reduce((m, i) => Math.max(m, i.z), -1) + 1;

/** Reading order: top to bottom, then left to right. Used for the list view and for choosing the first focus stop. */
export const readingOrder = <T extends Pick<BoardItem, 'id' | 'x' | 'y'>>(items: T[]): T[] =>
  [...items].sort((a, b) => a.y - b.y || a.x - b.x || a.id.localeCompare(b.id));

const firstLine = (s: string | null, max = 60) => {
  const line = (s ?? '').split('\n').map((l) => l.trim()).find(Boolean) ?? '';
  return line.length > max ? `${line.slice(0, max - 1)}…` : line;
};

export const KIND_LABEL: Record<BoardItemKind, string> = { note: 'Note', entry: 'Entry card', image: 'Image' };

/** A short name for an item, used in labels, the list view and the "Connect to" menu. */
export function itemTitle(i: BoardItem): string {
  if (i.kind === 'entry') return i.entry_name ?? 'Entry';
  if (i.kind === 'image') return firstLine(i.text) || i.asset_alt || 'Image';
  return firstLine(i.text) || 'Empty note';
}

/** Spoken description of an item, including its type. */
export function itemLabel(i: BoardItem, links: BoardLink[], selected: boolean): string {
  const n = links.filter((l) => l.from_item_id === i.id || l.to_item_id === i.id).length;
  const type = i.kind === 'entry' && i.entry_type ? `Entry card, ${i.entry_type}` : KIND_LABEL[i.kind];
  return `${type}: ${itemTitle(i)}${n ? `, ${n} ${n === 1 ? 'connection' : 'connections'}` : ''}${i.pinned ? ', pinned' : ''}${selected ? ', selected' : ''}`;
}

/** The two ends of a connector: the line between the item centres, clipped to each item's edge. */
export function linkEndpoints(a: Rect, b: Rect): { x1: number; y1: number; x2: number; y2: number } {
  const ca = { x: a.x + a.w / 2, y: a.y + a.h / 2 }, cb = { x: b.x + b.w / 2, y: b.y + b.h / 2 };
  const clip = (r: Rect, from: { x: number; y: number }, to: { x: number; y: number }) => {
    const dx = to.x - from.x, dy = to.y - from.y;
    if (dx === 0 && dy === 0) return from;
    const t = Math.min(dx === 0 ? Infinity : r.w / 2 / Math.abs(dx), dy === 0 ? Infinity : r.h / 2 / Math.abs(dy));
    return { x: from.x + dx * Math.min(t, 1), y: from.y + dy * Math.min(t, 1) };
  };
  const p1 = clip(a, ca, cb), p2 = clip(b, cb, ca);
  return { x1: p1.x, y1: p1.y, x2: p2.x, y2: p2.y };
}

export const itemRect = (i: Pick<BoardItem, 'x' | 'y' | 'width' | 'height'>): Rect => ({ x: i.x, y: i.y, w: i.width, h: i.height });

/** Items that can still be connected to `id` (not itself, not already connected in either direction). */
export function connectTargets(id: string, items: BoardItem[], links: BoardLink[]): BoardItem[] {
  const taken = new Set(links.flatMap((l) => (l.from_item_id === id ? [l.to_item_id] : l.to_item_id === id ? [l.from_item_id] : [])));
  return readingOrder(items.filter((i) => i.id !== id && !taken.has(i.id)));
}

export const LINK_DIRECTIONS: LinkDirection[] = ['none', 'forward', 'back', 'both'];
/** A connector from an older save, or a mock, has no direction: it is a plain line. */
export const directionOf = (l: Pick<BoardLink, 'direction'>): LinkDirection => (l.direction && LINK_DIRECTIONS.includes(l.direction) ? l.direction : 'none');
const ARROW_SYMBOL: Record<LinkDirection, string> = { none: '—', forward: '→', back: '←', both: '↔' };

/** Text of a connector for the list view and the inspector: the arrow shows which way the arrowheads point (a plain line is a dash). */
export function describeLink(l: BoardLink, items: BoardItem[]): string {
  const name = (id: string) => { const i = items.find((x) => x.id === id); return i ? itemTitle(i) : 'Deleted item'; };
  return `${name(l.from_item_id)} ${ARROW_SYMBOL[directionOf(l)]} ${name(l.to_item_id)}${l.label ? ` (${l.label})` : ''}`;
}

/** The choices for a connector's arrowheads, named by the items they point at (so they read the same from either end). */
export function directionChoices(fromName: string, toName: string): { value: LinkDirection; label: string }[] {
  return [
    { value: 'none', label: 'No arrowheads' },
    { value: 'forward', label: `Arrow towards ${toName}` },
    { value: 'back', label: `Arrow towards ${fromName}` },
    { value: 'both', label: 'Arrows at both ends' }
  ];
}

/** Spoken arrowheads of a connector, for the change announcement. */
export function directionSentence(d: LinkDirection, fromName: string, toName: string): string {
  switch (d) {
    case 'forward': return `Arrow towards ${toName}`;
    case 'back': return `Arrow towards ${fromName}`;
    case 'both': return 'Arrows at both ends';
    default: return 'No arrowheads';
  }
}

/**
 * Arrowhead triangles for a connector (as SVG `points`): one at the `to` end for forward, one at the `from` end for
 * back, both for both. `size` is the head length in board units (the caller scales it with the zoom so the head stays
 * the same size on screen). A connector too short to hold a head gets none.
 */
export function arrowheads(ep: { x1: number; y1: number; x2: number; y2: number }, direction: LinkDirection, size: number): string[] {
  const len = Math.hypot(ep.x2 - ep.x1, ep.y2 - ep.y1);
  if (direction === 'none' || len < size * 1.5) return [];
  const head = (tx: number, ty: number, fx: number, fy: number) => {
    const ux = (tx - fx) / len, uy = (ty - fy) / len; // unit vector pointing at the tip
    const bx = tx - ux * size, by = ty - uy * size; // middle of the base
    const w = size * 0.45;
    const f = (n: number) => Math.round(n * 100) / 100;
    return `${f(tx)},${f(ty)} ${f(bx - uy * w)},${f(by + ux * w)} ${f(bx + uy * w)},${f(by - ux * w)}`;
  };
  const out: string[] = [];
  if (direction === 'forward' || direction === 'both') out.push(head(ep.x2, ep.y2, ep.x1, ep.y1));
  if (direction === 'back' || direction === 'both') out.push(head(ep.x1, ep.y1, ep.x2, ep.y2));
  return out;
}

// ---- debouncing ----

export interface Debounced<A extends unknown[]> {
  call: (...a: A) => void;
  /** Runs any pending call now and resolves when it has finished. */
  flush: () => Promise<void>;
  cancel: () => void;
  pending: () => boolean;
}

/**
 * Calls `fn` once `ms` after the last `call`. `flush` runs it immediately if something is waiting (and rejects if it
 * fails). A failure of the timed call goes to `onError`, so it is never an unhandled rejection.
 */
export function debounced<A extends unknown[]>(fn: (...a: A) => Promise<void> | void, ms: number, onError: (e: unknown) => void = () => {}): Debounced<A> {
  let timer: ReturnType<typeof setTimeout> | null = null;
  let last: A | null = null;
  const run = async () => {
    if (timer) clearTimeout(timer);
    timer = null;
    const a = last;
    last = null;
    if (a) await fn(...a);
  };
  return {
    call: (...a) => { last = a; if (timer) clearTimeout(timer); timer = setTimeout(() => { run().catch(onError); }, ms); },
    flush: run,
    cancel: () => { if (timer) clearTimeout(timer); timer = null; last = null; },
    pending: () => last !== null
  };
}

/**
 * Collects item positions (and sizes, for a resize) while someone drags, resizes or nudges and sends them as one
 * batch after `ms` of quiet. Only the latest position of each item is sent; a size that is still waiting is kept when
 * a later plain move of the same item replaces the entry. A failed send keeps everything so the next flush retries.
 */
export function createMoveQueue(send: (moves: ItemMove[]) => Promise<void>, ms = 400, onError: (e: unknown) => void = () => {}) {
  const pending = new Map<string, ItemMove>();
  const d = debounced(async () => {
    if (!pending.size) return;
    const batch = [...pending.values()];
    await send(batch); // on failure the positions stay queued for the next flush
    for (const m of batch) if (pending.get(m.id) === m) pending.delete(m.id);
  }, ms, onError);
  return {
    set(id: string, x: number, y: number, width?: number, height?: number) {
      const prev = pending.get(id);
      const size = width !== undefined && height !== undefined ? { width, height } : prev && prev.width !== undefined ? { width: prev.width, height: prev.height } : {};
      pending.set(id, { id, x, y, ...size });
      d.call();
    },
    forget(id: string) { pending.delete(id); },
    flush: d.flush,
    cancel() { d.cancel(); pending.clear(); },
    size: () => pending.size
  };
}
