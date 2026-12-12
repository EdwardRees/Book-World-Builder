import { ORNAMENT_MAX, ORNAMENT_MIN } from '$lib/ornament';

/** A pointer move shorter than this (px) is a click, not a drag. */
const THRESHOLD = 3;
const clamp = (n: number) => Math.min(ORNAMENT_MAX, Math.max(ORNAMENT_MIN, Math.round(n)));

export interface OrnamentDragHost {
  /** The size now, in percent of the text width. */
  size: () => number;
  /** The text column width in px, the 100% reference. */
  textWidth: () => number;
  /** `commit` false is the live preview; true is the single final change. */
  set: (size: number, commit: boolean) => void;
}

/**
 * Drag the ornament's right-edge handle sideways to resize it. The ornament is centred, so it grows by dx on each side:
 * the size changes by 2 * dx / text width, in percentage points, and the handle follows the pointer.
 */
export function createOrnamentDrag(host: OrnamentDragHost) {
  let g: { pointer: number; sx: number; start: number; moved: boolean; last: number } | null = null;
  return {
    down(ev: PointerEvent) {
      if (ev.button !== 0 || g) return;
      ev.stopPropagation();
      (ev.currentTarget as Element | null)?.setPointerCapture?.(ev.pointerId);
      const start = host.size();
      g = { pointer: ev.pointerId, sx: ev.clientX, start, moved: false, last: start };
    },
    move(ev: PointerEvent) {
      if (!g || ev.pointerId !== g.pointer) return;
      const dx = ev.clientX - g.sx;
      if (!g.moved && Math.abs(dx) < THRESHOLD) return;
      g.moved = true;
      const w = host.textWidth();
      g.last = w > 0 ? clamp(g.start + ((2 * dx) / w) * 100) : g.start;
      host.set(g.last, false);
    },
    up(ev: PointerEvent) {
      const d = g;
      if (!d || ev.pointerId !== d.pointer) return;
      g = null;
      if (d.moved) host.set(d.last, true);
    },
    /** Esc (or the pointer being taken away): put the starting size back. */
    cancel() {
      const d = g;
      if (!d) return;
      g = null;
      if (d.moved) host.set(d.start, true);
    },
    active: () => g !== null
  };
}

/** The size a key press gives, or null for a key that does nothing. */
export function ornamentKey(key: string, shift: boolean, size: number): number | null {
  const step = shift ? 10 : 1;
  switch (key) {
    case 'ArrowRight': case 'ArrowUp': return clamp(size + step);
    case 'ArrowLeft': case 'ArrowDown': return clamp(size - step);
    case 'Home': return ORNAMENT_MIN;
    case 'End': return ORNAMENT_MAX;
    default: return null;
  }
}
