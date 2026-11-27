// Pure selection rules for boards: shift/ctrl-click, the marquee, select all, pruning after deletes and moving a group.
// A selection is a plain array of item ids (no duplicates, in the order they were added); nothing here touches the DOM.
import { MAX_COORD, clamp, itemTitle, readingOrder } from './boards';
import type { Rect } from './boards';
import type { Box } from './boardResize';
import type { BoardItem } from './types';

export const sameIds = (a: string[], b: string[]) => a.length === b.length && a.every((id, i) => id === b[i]);

export const toggleId = (ids: string[], id: string): string[] => (ids.includes(id) ? ids.filter((x) => x !== id) : [...ids, id]);
export const addId = (ids: string[], id: string): string[] => (ids.includes(id) ? ids : [...ids, id]);

/** A click on an item: it alone, or (with Shift/Ctrl/Cmd) added to or removed from the selection. */
export const clickSelection = (ids: string[], id: string, additive: boolean): string[] => (additive ? toggleId(ids, id) : [id]);

/**
 * What a press on an item will drag. Pressing a selected item keeps the whole selection (so a group moves together);
 * pressing an unselected one selects only it, or adds it with a modifier. Pressing a selected item with a modifier
 * removes it, and there is nothing to drag.
 */
export function pressSelection(ids: string[], id: string, additive: boolean): { selection: string[]; drag: string[] } {
  if (additive) {
    const selection = toggleId(ids, id);
    return { selection, drag: selection.includes(id) ? selection : [] };
  }
  if (ids.includes(id)) return { selection: ids, drag: ids };
  return { selection: [id], drag: [id] };
}

/** Ids of the items that overlap the rectangle (touching counts). */
export function idsInRect(items: Pick<BoardItem, 'id' | 'x' | 'y' | 'width' | 'height'>[], r: Rect): string[] {
  return readingOrder(items)
    .filter((i) => i.x < r.x + r.w && i.x + i.width > r.x && i.y < r.y + r.h && i.y + i.height > r.y)
    .map((i) => i.id);
}

/** The rectangle between two points, whichever way the drag went. */
export function rectFromPoints(ax: number, ay: number, bx: number, by: number): Rect {
  return { x: Math.min(ax, bx), y: Math.min(ay, by), w: Math.abs(ax - bx), h: Math.abs(ay - by) };
}

/** The selection while a marquee is open: just what it covers, or what it covers added to the selection from before. */
export function marqueeSelection(base: string[], hit: string[], additive: boolean): string[] {
  if (!additive) return hit;
  const seen = new Set(base);
  return [...base, ...hit.filter((id) => !seen.has(id))];
}

/** Every item, in reading order (Select all). */
export const allIds = (items: Pick<BoardItem, 'id' | 'x' | 'y'>[]): string[] => readingOrder(items).map((i) => i.id);

/** Drops ids that no longer exist (after a delete or undo). Returns the same array when nothing changed. */
export function pruneSelection(ids: string[], items: Pick<BoardItem, 'id'>[]): string[] {
  const have = new Set(items.map((i) => i.id));
  const kept = ids.filter((id) => have.has(id));
  return kept.length === ids.length ? ids : kept;
}

export function selectionBounds(items: BoardItem[], ids: string[]): Rect | null {
  const set = new Set(ids);
  const mine = items.filter((i) => set.has(i.id));
  if (!mine.length) return null;
  const x1 = Math.min(...mine.map((i) => i.x)), y1 = Math.min(...mine.map((i) => i.y));
  const x2 = Math.max(...mine.map((i) => i.x + i.width)), y2 = Math.max(...mine.map((i) => i.y + i.height));
  return { x: x1, y: y1, w: x2 - x1, h: y2 - y1 };
}

/** The boxes shifted by (dx, dy), each kept inside the board's coordinate limits. */
export const moveBoxes = (boxes: (Box & { id: string })[], dx: number, dy: number): (Box & { id: string })[] =>
  boxes.map((b) => ({ ...b, x: clamp(b.x + dx, -MAX_COORD, MAX_COORD), y: clamp(b.y + dy, -MAX_COORD, MAX_COORD) }));

/** Spoken summary of the selection. */
export function describeSelection(items: BoardItem[], ids: string[]): string {
  if (ids.length === 0) return 'Nothing selected';
  if (ids.length === 1) {
    const i = items.find((x) => x.id === ids[0]);
    return `${i ? itemTitle(i) : 'Item'} selected`;
  }
  return `${ids.length} items selected`;
}

/** Number of items: "1 item", "3 items". */
export const countItems = (n: number) => `${n} ${n === 1 ? 'item' : 'items'}`;
