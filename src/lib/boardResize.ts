// Pure resize rules for board items: dragging a corner or edge handle, the Alt+arrow keyboard alternative, the minimum
// and maximum size and the proportion lock. All numbers are board units; a pointer drag is converted from screen pixels
// by the caller (dividing by the zoom), so zoom is respected here without knowing about it.
import { LARGE_STEP, MAX_COORD, MAX_SIZE, MIN_SIZE, SMALL_STEP, clamp } from './boards';

export type Handle = 'n' | 's' | 'e' | 'w' | 'ne' | 'nw' | 'se' | 'sw';
export const HANDLES: Handle[] = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'];

export interface Box { x: number; y: number; width: number; height: number }
export interface ResizeOptions {
  /** Keep the width-to-height proportion of the starting box. */
  lockAspect?: boolean;
  min?: number;
  max?: number;
}

export const HANDLE_LABEL: Record<Handle, string> = {
  n: 'top edge', s: 'bottom edge', e: 'right edge', w: 'left edge', ne: 'top right corner', nw: 'top left corner', se: 'bottom right corner', sw: 'bottom left corner'
};

const has = (h: Handle, c: 'n' | 's' | 'e' | 'w') => h.includes(c);

/**
 * The box after dragging `handle` by (dx, dy). The opposite edge or corner stays where it is. The size stays within
 * [min, max]; with `lockAspect` the starting proportion is kept (corners follow the larger relative change, an edge
 * scales the other dimension around the centre line).
 */
export function resizeBox(start: Box, handle: Handle, dx: number, dy: number, opts: ResizeOptions = {}): Box {
  const min = opts.min ?? MIN_SIZE, max = opts.max ?? MAX_SIZE;
  const left0 = start.x, top0 = start.y, right0 = start.x + start.width, bottom0 = start.y + start.height;
  let left = left0, right = right0, top = top0, bottom = bottom0;
  if (has(handle, 'w')) left += dx;
  if (has(handle, 'e')) right += dx;
  if (has(handle, 'n')) top += dy;
  if (has(handle, 's')) bottom += dy;

  const horizontal = has(handle, 'w') || has(handle, 'e');
  const vertical = has(handle, 'n') || has(handle, 's');

  if (opts.lockAspect && start.width > 0 && start.height > 0) {
    const sw = (right - left) / start.width, sh = (bottom - top) / start.height;
    // The scale that the drag asks for: both axes for a corner, only the dragged axis for an edge.
    let s = horizontal && vertical ? (Math.abs(sw - 1) >= Math.abs(sh - 1) ? sw : sh) : horizontal ? sw : sh;
    const lo = Math.max(min / start.width, min / start.height), hi = Math.min(max / start.width, max / start.height);
    s = clamp(s, lo, Math.max(lo, hi));
    const w = start.width * s, h = start.height * s;
    // Anchor: the opposite side of the dragged one; an undragged axis is centred.
    const x = has(handle, 'w') ? right0 - w : has(handle, 'e') ? left0 : left0 + (start.width - w) / 2;
    const y = has(handle, 'n') ? bottom0 - h : has(handle, 's') ? top0 : top0 + (start.height - h) / 2;
    return finish({ x, y, width: w, height: h });
  }

  if (has(handle, 'w')) left = clamp(left, right0 - max, right0 - min);
  if (has(handle, 'e')) right = clamp(right, left0 + min, left0 + max);
  if (has(handle, 'n')) top = clamp(top, bottom0 - max, bottom0 - min);
  if (has(handle, 's')) bottom = clamp(bottom, top0 + min, top0 + max);
  return finish({ x: left, y: top, width: right - left, height: bottom - top });
}

/** Whole numbers, and a position that stays inside the board's coordinate limits. */
function finish(b: Box): Box {
  return { x: clamp(Math.round(b.x), -MAX_COORD, MAX_COORD), y: clamp(Math.round(b.y), -MAX_COORD, MAX_COORD), width: Math.round(b.width), height: Math.round(b.height) };
}

/**
 * Alt+arrow: Right and Down make the item wider and taller, Left and Up narrower and shorter (Shift for the larger
 * step). The top-left corner stays where it is. Null for any other key.
 */
export function keyResize(key: string, shift: boolean, box: Box, opts: ResizeOptions = {}): Box | null {
  const s = shift ? LARGE_STEP : SMALL_STEP;
  switch (key) {
    case 'ArrowRight': return resizeBox(box, 'e', s, 0, opts);
    case 'ArrowLeft': return resizeBox(box, 'e', -s, 0, opts);
    case 'ArrowDown': return resizeBox(box, 's', 0, s, opts);
    case 'ArrowUp': return resizeBox(box, 's', 0, -s, opts);
    default: return null;
  }
}

export const sameBox = (a: Box, b: Box) => a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;

/** Spoken size, whole numbers. */
export const sizeSentence = (name: string, b: Pick<Box, 'width' | 'height'>) => `${name} resized to ${Math.round(b.width)} by ${Math.round(b.height)}`;

// ---- pointer drag on a handle ----

export interface ResizeHost {
  /** Current box of an item (null when it is gone). */
  box: (id: string) => Box | null;
  /** Pixels per board unit. */
  zoom: () => number;
  /** Whether to keep proportions for this item when Shift is not held (images). */
  lock: (id: string) => boolean;
  /** The box changed; `commit` is true on the last change of a drag. */
  resize: (id: string, box: Box, ev: { shiftKey: boolean; altKey: boolean }, commit: boolean) => void;
}

const THRESHOLD = 2;

/**
 * Pointer drag with capture on a resize handle. Hook `down` to the handle's pointerdown and `move`, `up` and `cancel`
 * to its pointermove, pointerup and pointercancel (the handle keeps the events through its pointer capture). Shift locks
 * the proportions. `adjust` lets the caller change the proposed box (snapping) before it is reported; it is not used while the proportions are locked.
 */
export function createResizeDrag(host: ResizeHost, adjust: (box: Box, handle: Handle, id: string, ev: { altKey: boolean }) => Box = (b) => b) {
  let g: { id: string; handle: Handle; pointer: number; sx: number; sy: number; start: Box; moved: boolean; last: Box; ev: { shiftKey: boolean; altKey: boolean } } | null = null;
  const at = (ev: { clientX: number; clientY: number; shiftKey: boolean; altKey: boolean }): Box => {
    const k = host.zoom() || 1;
    const lockAspect = ev.shiftKey || host.lock(g!.id);
    const b = resizeBox(g!.start, g!.handle, (ev.clientX - g!.sx) / k, (ev.clientY - g!.sy) / k, { lockAspect });
    return lockAspect ? b : adjust(b, g!.handle, g!.id, ev);
  };
  return {
    down(ev: PointerEvent, id: string, handle: Handle) {
      if (ev.button !== 0 || g) return;
      const start = host.box(id);
      if (!start) return;
      ev.stopPropagation(); // not a drag of the item, and not a pan
      (ev.currentTarget as Element | null)?.setPointerCapture?.(ev.pointerId);
      g = { id, handle, pointer: ev.pointerId, sx: ev.clientX, sy: ev.clientY, start, moved: false, last: start, ev };
    },
    move(ev: PointerEvent) {
      if (!g || ev.pointerId !== g.pointer) return;
      if (!g.moved && Math.hypot(ev.clientX - g.sx, ev.clientY - g.sy) < THRESHOLD) return;
      g.moved = true;
      g.ev = ev;
      g.last = at(ev);
      host.resize(g.id, g.last, ev, false);
    },
    up(ev: PointerEvent) {
      const d = g;
      if (!d || ev.pointerId !== d.pointer) return;
      g = null;
      if (d.moved) host.resize(d.id, d.last, ev, true);
    },
    cancel(ev?: PointerEvent) {
      const d = g;
      if (!d || (ev && ev.pointerId !== d.pointer)) return;
      g = null;
      if (d.moved) host.resize(d.id, d.last, d.ev, true);
    },
    active: () => g !== null
  };
}
