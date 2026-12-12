import type { TipTapNode } from '$lib/types';

export interface FindOptions { caseSensitive: boolean; wholeWord: boolean }
export const DEFAULT_FIND_OPTIONS: FindOptions = { caseSensitive: false, wholeWord: false };

export interface FindRange { from: number; to: number }

const WORD_CHAR = /[\p{L}\p{N}\p{M}]/u;

function codePointBefore(text: string, i: number): string {
  if (i <= 0) return '';
  const lo = text.charCodeAt(i - 1);
  if (lo >= 0xdc00 && lo <= 0xdfff && i >= 2) {
    const hi = text.charCodeAt(i - 2);
    if (hi >= 0xd800 && hi <= 0xdbff) return text.slice(i - 2, i);
  }
  return text[i - 1];
}

function codePointAt(text: string, i: number): string {
  if (i >= text.length) return '';
  return String.fromCodePoint(text.codePointAt(i)!);
}

/** Lower-case per code point, with a map from folded offsets back to offsets in the original text. */
function fold(text: string): { folded: string; map: number[] } {
  let folded = '';
  const map: number[] = [];
  for (let i = 0; i < text.length; ) {
    const cp = String.fromCodePoint(text.codePointAt(i)!);
    const lower = cp.toLowerCase();
    for (let k = 0; k < lower.length; k++) map.push(i);
    folded += lower;
    i += cp.length;
  }
  map.push(text.length);
  return { folded, map };
}

/**
 * The fast path for `fold`: the whole string lower-cased natively, when that is exactly what `fold` would give
 * with every offset unchanged (null otherwise, so the caller folds per code point and maps offsets).
 * Whole-string lower-casing differs from per-code-point lower-casing only for the context-sensitive final sigma
 * (capital sigma, U+03A3), and no character's lower case is shorter than the character, so an unchanged length
 * means every character kept its length (only a few, such as 'İ', grow).
 */
function lowerSameOffsets(text: string): string | null {
  if (text.includes('\u03A3')) return null;
  const lower = text.toLowerCase();
  return lower.length === text.length ? lower : null;
}

/** Non-overlapping matches, left to right, as UTF-16 offsets into `text`. */
export function findInString(text: string, query: string, opts: FindOptions): FindRange[] {
  if (!query || !text) return [];
  let hay = text;
  let needle = query;
  let map: number[] | null = null;
  if (!opts.caseSensitive) {
    needle = query.toLowerCase();
    if (!needle) return [];
    const fast = lowerSameOffsets(text);
    if (fast !== null) hay = fast;
    else {
      const f = fold(text);
      hay = f.folded;
      if (hay.length !== text.length) map = f.map;
    }
  }
  const out: FindRange[] = [];
  let pos = 0;
  while (pos <= hay.length - needle.length) {
    const f = hay.indexOf(needle, pos);
    if (f < 0) break;
    const e = f + needle.length;
    let from = f;
    let to = e;
    let aligned = true;
    if (map) {
      from = map[f];
      to = map[e];
      // A match must start and end on original code point boundaries.
      aligned = (f === 0 || map[f - 1] !== map[f]) && (e === hay.length || map[e - 1] !== map[e]) && from < to;
    }
    if (!aligned) { pos = f + 1; continue; }
    if (opts.wholeWord && (WORD_CHAR.test(codePointBefore(text, from)) || WORD_CHAR.test(codePointAt(text, to)))) {
      pos = f + 1;
      continue;
    }
    out.push({ from, to });
    pos = e;
  }
  return out;
}

/**
 * Counts the matches in a document. Given a `replacement`, counts only the matches a replace would change
 * (as `replaceInDoc` does: a match whose text already equals the replacement is skipped).
 */
export function countInDoc(doc: TipTapNode, query: string, opts: FindOptions, replacement?: string): number {
  if (!query) return 0;
  let n = 0;
  const walk = (node: TipTapNode) => {
    if (node.type === 'text') {
      const text = node.text ?? '';
      const found = findInString(text, query, opts);
      n += replacement === undefined ? found.length : found.filter((m) => text.slice(m.from, m.to) !== replacement).length;
    }
    node.content?.forEach(walk);
  };
  walk(doc);
  return n;
}

export function replaceInDoc(doc: TipTapNode, query: string, replacement: string, opts: FindOptions): { doc: TipTapNode; count: number } {
  let count = 0;
  if (!query) return { doc, count };
  const rewrite = (node: TipTapNode): TipTapNode | null => {
    if (node.type === 'text') {
      const text = node.text ?? '';
      let out = '';
      let last = 0;
      let changed = false;
      for (const m of findInString(text, query, opts)) {
        if (text.slice(m.from, m.to) === replacement) continue;
        out += text.slice(last, m.from) + replacement;
        last = m.to;
        count++;
        changed = true;
      }
      if (!changed) return node;
      out += text.slice(last);
      return out === '' ? null : { ...node, text: out };
    }
    if (!node.content) return node;
    let changed = false;
    const content: TipTapNode[] = [];
    for (const child of node.content) {
      const next = rewrite(child);
      if (next !== child) changed = true;
      if (next) content.push(next);
    }
    return changed ? { ...node, content } : node;
  };
  return { doc: rewrite(doc) ?? doc, count };
}
