/**
 * Wiki link parsing (pure). Must agree with `commands/links.rs`; both are tested against
 * `src/lib/wikilinks-parity.json`.
 *
 * In an entry body a link is an inline `wikiLink` node (`attrs: { target, entryId }`) or plain `[[text]]`
 * inside a text node. The node's `target` is the canonical text; `entryId` is only a hint that survives renames.
 */
import type { TipTapNode } from '$lib/types';

export interface LinkRef { target: string; entryId: string | null }

/** Trims and collapses whitespace runs. */
export function normalizeTarget(s: string): string {
  return s.split(/\s+/).filter(Boolean).join(' ');
}

/** Plain-text `[[target]]` occurrences, left to right; blank targets are skipped. */
export function scanTextLinks(text: string): string[] {
  const out: string[] = [];
  for (const m of text.matchAll(/\[\[([^[\]\n]+)\]\]/g)) {
    const t = normalizeTarget(m[1]);
    if (t) out.push(t);
  }
  return out;
}

/** A piece of text split around its `[[links]]`: plain runs and link targets, in order. */
export type TextPart = { text: string } | { link: string; raw: string };

export function splitTextLinks(text: string): TextPart[] {
  const parts: TextPart[] = [];
  let last = 0;
  for (const m of text.matchAll(/\[\[([^[\]\n]+)\]\]/g)) {
    const t = normalizeTarget(m[1]);
    if (!t) continue;
    const at = m.index ?? 0;
    if (at > last) parts.push({ text: text.slice(last, at) });
    parts.push({ link: t, raw: m[0] });
    last = at + m[0].length;
  }
  if (last < text.length) parts.push({ text: text.slice(last) });
  return parts;
}

/** Every link in a TipTap document, in order (duplicates kept). */
export function extractLinks(doc: TipTapNode): LinkRef[] {
  const out: LinkRef[] = [];
  const walk = (node: TipTapNode) => {
    const kids = node.content;
    if (!kids) return;
    let buf = '';
    const flush = () => {
      for (const target of scanTextLinks(buf)) out.push({ target, entryId: null });
      buf = '';
    };
    for (const c of kids) {
      if (c.type === 'text') buf += c.text ?? '';
      else if (c.type === 'wikiLink') {
        flush();
        const target = normalizeTarget(String(c.attrs?.target ?? ''));
        if (target) out.push({ target, entryId: typeof c.attrs?.entryId === 'string' ? c.attrs.entryId : null });
      } else {
        flush();
        walk(c);
      }
    }
    flush();
  };
  walk(doc);
  return out;
}

/** What a link resolves to, for display and previews. */
export interface ResolvedLink { id: string; name: string; slug: string; type: string; summary: string | null }
