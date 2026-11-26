import { Extension } from '@tiptap/core';
import { Plugin, PluginKey, type EditorState } from '@tiptap/pm/state';
import { Decoration, DecorationSet, type EditorView } from '@tiptap/pm/view';
import type { Node as PMNode } from '@tiptap/pm/model';
import { Matcher, type Match } from '$lib/mentions';
import type { EntryType } from '$lib/types';

/**
 * Live mention highlights (IDEA.md 4.6). Everything here is a ProseMirror
 * decoration: the document, and so the saved text, is never modified.
 *
 * Rendering rules:
 *  - a match credited to an entry gets `.mention` + `data-type`, plus
 *    `data-entry-id`, tabindex=0 and role=button so it can be activated with
 *    Enter/Space (handled by the reading view)
 *  - a match that is only ambiguous gets `.mention-ambiguous` (dashed outline,
 *    a title naming the candidates) and is not interactive; it never opens a panel
 *  - when `filterEntryId` is set only that entry's mentions are drawn
 */
export interface MentionEntryInfo { name: string; type: EntryType }

export interface MentionConfig {
  matcher: Matcher | null;
  entries: ReadonlyMap<string, MentionEntryInfo>;
  enabled: boolean;
  filterEntryId: string | null;
}

export const emptyMentionConfig: MentionConfig = { matcher: null, entries: new Map(), enabled: true, filterEntryId: null };

export const mentionsKey = new PluginKey<{ config: MentionConfig; decos: DecorationSet }>('mentions');

export interface DocMatch { from: number; to: number; match: Match }

/**
 * Scans every textblock separately, so a multi-word alias can never span two
 * paragraphs. Inline leaves (hard breaks) count as "\n", which also stops
 * matches, and keeps string offsets equal to document offsets.
 */
export function findDocMatches(doc: PMNode, matcher: Matcher): DocMatch[] {
  const out: DocMatch[] = [];
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;
    const text = node.textBetween(0, node.content.size, undefined, '\n');
    for (const m of matcher.scan(text)) out.push({ from: pos + 1 + m.start, to: pos + 1 + m.end, match: m });
    return false;
  });
  return out;
}

export function buildDecorations(doc: PMNode, cfg: MentionConfig): DecorationSet {
  if (!cfg.enabled || !cfg.matcher || cfg.matcher.isEmpty) return DecorationSet.empty;
  const decos: Decoration[] = [];
  for (const { from, to, match } of findDocMatches(doc, cfg.matcher)) {
    if (match.entryIds.length > 0) {
      if (cfg.filterEntryId && !match.entryIds.includes(cfg.filterEntryId)) continue;
      const id = cfg.filterEntryId ?? match.entryIds[0];
      const info = cfg.entries.get(id);
      decos.push(
        Decoration.inline(from, to, {
          class: 'mention',
          'data-type': info?.type ?? 'other',
          'data-entry-id': id,
          tabindex: '0',
          role: 'button',
          title: info ? `${info.name} (${info.type})` : ''
        })
      );
    } else if (!cfg.filterEntryId) {
      const names = match.candidates.map((c) => cfg.entries.get(c)?.name ?? c).join(', ');
      decos.push(Decoration.inline(from, to, { class: 'mention-ambiguous', title: `Ambiguous name: could be ${names}` }));
    }
  }
  return DecorationSet.create(doc, decos);
}

/** Pushes a new config into a mounted editor view. */
export function setMentionConfig(view: EditorView, cfg: MentionConfig) {
  view.dispatch(view.state.tr.setMeta(mentionsKey, cfg));
}

export const Mentions = Extension.create({
  name: 'mentions',
  addProseMirrorPlugins() {
    return [
      new Plugin({
        key: mentionsKey,
        state: {
          init: (_, state: EditorState) => ({ config: emptyMentionConfig, decos: buildDecorations(state.doc, emptyMentionConfig) }),
          apply(tr, prev) {
            const meta = tr.getMeta(mentionsKey) as MentionConfig | undefined;
            if (!meta && !tr.docChanged) return prev;
            const config = meta ?? prev.config;
            return { config, decos: buildDecorations(tr.doc, config) };
          }
        },
        props: {
          decorations: (state) => mentionsKey.getState(state)?.decos ?? DecorationSet.empty
        }
      })
    ];
  }
});
