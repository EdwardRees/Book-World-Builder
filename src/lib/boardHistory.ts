// Undo and redo for one open board: a bounded, in-memory command stack. Commands are plain data (what an item looked
// like before and after), so the stack is pure and unit-tested; the page applies a command (or its inverse) through the
// adapter. Nothing is stored: the stack lives as long as the board is open.
import type { Box } from './boardResize';
import type { BoardColor, BoardItem, BoardLink, LinkDirection } from './types';

export const HISTORY_LIMIT = 100;

export type GeoBox = Box & { id: string };
/** The editable fields of an item other than its geometry; a key that is present was changed. */
export interface ItemPatch { id: string; text?: string | null; color?: BoardColor | null; z?: number; pinned?: boolean }
/** The editable fields of a connector; a key that is present was changed. */
export interface LinkPatch { id: string; label?: string | null; direction?: LinkDirection }

export type BoardCommand =
  /** Items moved and/or resized. */
  | { type: 'geometry'; label: string; before: GeoBox[]; after: GeoBox[] }
  /** Text, colour or stacking changed on one or more items. */
  | { type: 'patch'; label: string; before: ItemPatch[]; after: ItemPatch[] }
  /** A connector's label or arrowheads changed. */
  | { type: 'linkpatch'; label: string; before: LinkPatch; after: LinkPatch }
  /** Items and/or connectors were created (applying puts them back with their ids; undoing deletes them). */
  | { type: 'add'; label: string; items: BoardItem[]; links: BoardLink[] }
  /** Items and/or connectors were deleted (the connectors of deleted items are in `links`). */
  | { type: 'remove'; label: string; items: BoardItem[]; links: BoardLink[] };

/** The command that undoes `c` (and, inverted again, redoes it). */
export function invert(c: BoardCommand): BoardCommand {
  switch (c.type) {
    case 'geometry': return { ...c, before: c.after, after: c.before };
    case 'patch': return { ...c, before: c.after, after: c.before };
    case 'linkpatch': return { ...c, before: c.after, after: c.before };
    case 'add': return { ...c, type: 'remove' };
    case 'remove': return { ...c, type: 'add' };
  }
}

const sameSet = (a: { id: string }[], b: { id: string }[]) => a.length === b.length && a.every((x) => b.some((y) => y.id === x.id));
const sameKeys = (a: object, b: object) => {
  const ka = Object.keys(a).sort().join(), kb = Object.keys(b).sort().join();
  return ka === kb;
};

/**
 * When two consecutive commands are one gesture (a drag, a run of arrow-key nudges, typing), the merged command that
 * goes from where the first started to where the second ended; otherwise null.
 */
export function mergeCommands(prev: BoardCommand, next: BoardCommand): BoardCommand | null {
  if (prev.label !== next.label) return null;
  if (prev.type === 'geometry' && next.type === 'geometry' && sameSet(prev.before, next.before)) return { ...next, before: prev.before };
  if (prev.type === 'patch' && next.type === 'patch' && sameSet(prev.after, next.after) && prev.after.every((p) => sameKeys(p, next.after.find((n) => n.id === p.id)!))) {
    return { ...next, before: prev.before };
  }
  if (prev.type === 'linkpatch' && next.type === 'linkpatch' && prev.after.id === next.after.id && sameKeys(prev.after, next.after)) return { ...next, before: prev.before };
  return null;
}

/** True when applying the command would change nothing (a drag that ended where it began). */
export function isNoop(c: BoardCommand): boolean {
  const same = (a: object, b: object) => JSON.stringify(a) === JSON.stringify(b);
  switch (c.type) {
    case 'geometry': return c.before.every((b) => { const a = c.after.find((x) => x.id === b.id); return !!a && same(a, b); });
    case 'patch': return c.before.every((b) => { const a = c.after.find((x) => x.id === b.id); return !!a && same(a, b); });
    case 'linkpatch': return same(c.before, c.after);
    default: return false;
  }
}

export interface PushOptions {
  /** May be merged into the previous command when that one is still open (see `seal`). */
  coalesce?: boolean;
}

/**
 * The stack. `push` records a command (clearing what could be redone). With `coalesce`, consecutive mergeable commands
 * collapse into one step until `seal()` is called (end of a drag, a pause in typing or nudging) or something else is
 * pushed, undone or redone. At most `limit` steps are kept; the oldest go first.
 */
export function createHistory(limit = HISTORY_LIMIT) {
  let undos: BoardCommand[] = [];
  let redos: BoardCommand[] = [];
  let open = false;
  return {
    push(cmd: BoardCommand, opts: PushOptions = {}) {
      redos = [];
      const last = undos[undos.length - 1];
      const merged = opts.coalesce && open && last ? mergeCommands(last, cmd) : null;
      if (merged) undos[undos.length - 1] = merged;
      else {
        undos.push(cmd);
        if (undos.length > limit) undos = undos.slice(undos.length - limit);
      }
      open = !!opts.coalesce;
    },
    /** The next push starts a new step. */
    seal() { open = false; },
    /** Takes the latest step off the undo stack (to be applied inverted) and puts it on the redo stack. */
    undo(): BoardCommand | null {
      open = false;
      const c = undos.pop() ?? null;
      if (c) redos.push(c);
      return c;
    },
    /** Takes the latest undone step back (to be applied as it was). */
    redo(): BoardCommand | null {
      open = false;
      const c = redos.pop() ?? null;
      if (c) undos.push(c);
      return c;
    },
    /** Puts a step that failed to apply back where it was. */
    unundo(c: BoardCommand) { if (redos[redos.length - 1] === c) { redos.pop(); undos.push(c); } },
    unredo(c: BoardCommand) { if (undos[undos.length - 1] === c) { undos.pop(); redos.push(c); } },
    clear() { undos = []; redos = []; open = false; },
    canUndo: () => undos.length > 0,
    canRedo: () => redos.length > 0,
    undoLabel: () => undos[undos.length - 1]?.label ?? null,
    redoLabel: () => redos[redos.length - 1]?.label ?? null,
    size: () => undos.length
  };
}
export type History = ReturnType<typeof createHistory>;

/** The geometry of some items, to record before a change. */
export const geoOf = (items: BoardItem[], ids: string[]): GeoBox[] =>
  items.filter((i) => ids.includes(i.id)).map((i) => ({ id: i.id, x: i.x, y: i.y, width: i.width, height: i.height }));
