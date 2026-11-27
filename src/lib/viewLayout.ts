// Pure helpers shared by the draggable relationship graph and family tree: saved positions, keyboard steps, fitting the
// view, the announcement text, the debounced saver and the pointer drag controller. No Svelte and no data layer, so the
// rules can be tested on their own. Pan/zoom maths and the debouncing come from `./boards` (the board canvas).
import { MAX_COORD, MIN_ZOOM, arrowDelta, clamp, clampView, createMoveQueue, nudge } from './boards';
import type { Rect, Size, View } from './boards';
import type { NodePosition } from './types';

export interface Pos { x: number; y: number }

/** Saved rows as a map by node key; rows with a non-finite or out-of-range number are dropped. */
export function positionMap(list: NodePosition[]): Map<string, Pos> {
  const m = new Map<string, Pos>();
  for (const p of list) {
    if (Number.isFinite(p.x) && Number.isFinite(p.y) && Math.abs(p.x) <= MAX_COORD && Math.abs(p.y) <= MAX_COORD) m.set(p.node_key, { x: p.x, y: p.y });
  }
  return m;
}

/** The map as rows, in key order. */
export const toPositions = (m: Map<string, Pos>): NodePosition[] =>
  [...m.entries()].sort(([a], [b]) => a.localeCompare(b)).map(([node_key, p]) => ({ node_key, x: p.x, y: p.y }));

/** Spoken position: whole numbers, so the announcement stays short. */
export const moveSentence = (name: string, x: number, y: number) => `${name} moved to ${Math.round(x)}, ${Math.round(y)}`;

/** New position after an arrow key (Shift for the large step), or null for any other key. Stays within the limits. */
export function keyMove(key: string, shift: boolean, from: Pos): Pos | null {
  const d = arrowDelta(key, shift);
  if (!d) return null;
  const [x, y] = nudge(from.x, from.y, d[0], d[1]);
  return { x, y };
}

/** A view that shows `rect` with a margin (never zoomed in beyond `maxZoom`); an empty or unsized stage gets the default. */
export function fitRect(rect: Rect | null, size: Size, margin = 32, maxZoom = 1.5): View {
  if (!rect || rect.w <= 0 || rect.h <= 0 || size.width <= 0 || size.height <= 0) return { zoom: 1, cx: rect ? rect.x + rect.w / 2 : 0, cy: rect ? rect.y + rect.h / 2 : 0 };
  const zoom = clamp(Math.min((size.width - 2 * margin) / rect.w, (size.height - 2 * margin) / rect.h), MIN_ZOOM, maxZoom);
  return clampView({ zoom, cx: rect.x + rect.w / 2, cy: rect.y + rect.h / 2 });
}

/** Bounding box of points (with a radius around each), or null when there are none. */
export function pointsBounds(points: Pos[], pad = 0): Rect | null {
  if (!points.length) return null;
  const xs = points.map((p) => p.x), ys = points.map((p) => p.y);
  const x1 = Math.min(...xs) - pad, y1 = Math.min(...ys) - pad;
  return { x: x1, y: y1, w: Math.max(...xs) + pad - x1, h: Math.max(...ys) + pad - y1 };
}

/**
 * Collects positions while someone drags or nudges and sends them in one batch after a quiet moment (the same
 * queue the boards use: only the latest position of each node is sent, a failed send is retried on the next flush).
 */
export function createLayoutSaver(send: (positions: NodePosition[]) => Promise<void>, ms = 400, onError: (e: unknown) => void = () => {}) {
  return createMoveQueue((moves) => send(moves.map((m) => ({ node_key: m.id, x: m.x, y: m.y }))), ms, onError);
}

// ---- pointer drag ----

export interface DragHost {
  /** Current position of a node (null when it is gone). */
  pos: (id: string) => Pos | null;
  /** Pixels per world unit. */
  zoom: () => number;
  /** A node moved; `commit` is true on the last move of a drag. */
  move: (id: string, x: number, y: number, commit: boolean) => void;
  /** Pressed and released without moving. */
  click: (id: string) => void;
}

const THRESHOLD = 4;

/**
 * Pointer drag with capture for one node at a time. Hook `down` to the node's pointerdown and `move`, `up` and
 * `cancel` to its pointermove, pointerup and pointercancel: the node keeps receiving events because it holds the
 * pointer capture. Moving less than a few pixels counts as a click. The drag works in world units, so zoom is respected.
 */
export function createNodeDrag(host: DragHost) {
  let g: { id: string; pointer: number; sx: number; sy: number; ox: number; oy: number; moved: boolean; last: Pos } | null = null;
  const at = (ev: { clientX: number; clientY: number }): Pos => {
    const k = host.zoom() || 1;
    const [x, y] = nudge(g!.ox, g!.oy, (ev.clientX - g!.sx) / k, (ev.clientY - g!.sy) / k);
    return { x, y };
  };
  return {
    down(ev: PointerEvent, id: string) {
      if (ev.button !== 0 || g) return;
      const p = host.pos(id);
      if (!p) return;
      ev.stopPropagation(); // keep the stage from panning
      (ev.currentTarget as Element | null)?.setPointerCapture?.(ev.pointerId);
      g = { id, pointer: ev.pointerId, sx: ev.clientX, sy: ev.clientY, ox: p.x, oy: p.y, moved: false, last: p };
    },
    move(ev: PointerEvent) {
      if (!g || ev.pointerId !== g.pointer) return;
      if (!g.moved && Math.hypot(ev.clientX - g.sx, ev.clientY - g.sy) < THRESHOLD) return;
      g.moved = true;
      g.last = at(ev);
      host.move(g.id, g.last.x, g.last.y, false);
    },
    up(ev: PointerEvent) {
      const d = g;
      if (!d || ev.pointerId !== d.pointer) return;
      g = null;
      if (d.moved) host.move(d.id, d.last.x, d.last.y, true);
      else host.click(d.id);
    },
    /** The pointer was taken away (a gesture, a system dialog): keep where the node got to. */
    cancel(ev?: PointerEvent) {
      const d = g;
      if (!d || (ev && ev.pointerId !== d.pointer)) return;
      g = null;
      if (d.moved) host.move(d.id, d.last.x, d.last.y, true);
    },
    active: () => g !== null
  };
}
