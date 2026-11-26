/** Pure helpers for the places index: the visible rows of a collapsible tree and its keyboard rules. */
import type { PlaceTreeNode } from '$lib/types';

export interface TreeRow {
  node: PlaceTreeNode;
  /** 1 for top-level places. */
  level: number;
  parentId: string | null;
  hasChildren: boolean;
  expanded: boolean;
  /** Position among its siblings (1-based) and how many siblings there are. */
  posinset: number;
  setsize: number;
}

/** The rows currently visible: every node whose ancestors are all expanded, in reading order. */
export function visibleRows(roots: PlaceTreeNode[], expanded: ReadonlySet<string>): TreeRow[] {
  const out: TreeRow[] = [];
  const walk = (nodes: PlaceTreeNode[], level: number, parentId: string | null) => {
    nodes.forEach((node, i) => {
      const open = node.children.length > 0 && expanded.has(node.id);
      out.push({ node, level, parentId, hasChildren: node.children.length > 0, expanded: open, posinset: i + 1, setsize: nodes.length });
      if (open) walk(node.children, level + 1, node.id);
    });
  };
  walk(roots, 1, null);
  return out;
}

/** Ids of every place that has places inside it. */
export function branchIds(roots: PlaceTreeNode[]): string[] {
  const ids: string[] = [];
  const walk = (nodes: PlaceTreeNode[]) => nodes.forEach((n) => { if (n.children.length) { ids.push(n.id); walk(n.children); } });
  walk(roots);
  return ids;
}

export interface KeyOutcome {
  /** The row that should have focus afterwards. */
  focus: string;
  /** Expand (true) or collapse (false) this place. */
  toggle?: { id: string; expand: boolean };
  /** Follow the focused place's link. */
  activate?: boolean;
}

/**
 * The WAI-ARIA tree keyboard model: Up/Down move through visible rows; Right opens a closed branch or
 * steps into an open one; Left closes an open branch or steps out to the parent; Home/End jump to the first
 * and last rows; Enter follows the link. Returns null for keys the tree doesn't handle.
 */
export function treeKey(rows: TreeRow[], focusId: string, key: string): KeyOutcome | null {
  const i = rows.findIndex((r) => r.node.id === focusId);
  if (i < 0) return rows.length ? { focus: rows[0].node.id } : null;
  const row = rows[i];
  switch (key) {
    case 'ArrowDown': return i < rows.length - 1 ? { focus: rows[i + 1].node.id } : { focus: focusId };
    case 'ArrowUp': return i > 0 ? { focus: rows[i - 1].node.id } : { focus: focusId };
    case 'Home': return { focus: rows[0].node.id };
    case 'End': return { focus: rows[rows.length - 1].node.id };
    case 'ArrowRight':
      if (!row.hasChildren) return { focus: focusId };
      return row.expanded ? { focus: rows[i + 1].node.id } : { focus: focusId, toggle: { id: focusId, expand: true } };
    case 'ArrowLeft':
      if (row.hasChildren && row.expanded) return { focus: focusId, toggle: { id: focusId, expand: false } };
      return row.parentId ? { focus: row.parentId } : { focus: focusId };
    case 'Enter': return { focus: focusId, activate: true };
    default: return null;
  }
}
