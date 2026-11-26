import { InputRule, Node, mergeAttributes } from '@tiptap/core';
import { Plugin, PluginKey, type EditorState } from '@tiptap/pm/state';
import { Decoration, DecorationSet, type EditorView } from '@tiptap/pm/view';
import { normalizeTarget } from '$lib/wiki/links';
import { resolveTargetText, suggestItems, type SuggestItem, type WikiTarget } from '$lib/wiki/suggest';

/**
 * Wiki links (IDEA.md 4.9). A link is stored as an inline atom node
 *   { type: 'wikiLink', attrs: { target: 'the Ferrywoman', entryId: '<id>' | null } }
 * rather than a mark on text, because the link text is data (the thing resolved against names, aliases and
 * slugs), not formatting: an atom can't be half-edited into a different target, serialises to one small JSON
 * object the Rust side can read without reassembling text runs, and is trivial to render as a link in the
 * static export. `entryId` is only a hint that survives renames; the backend re-resolves `target`.
 * Plain `[[text]]` typed into a body without this extension is recognised by the backend too.
 *
 * Typing `[[` opens a suggestion list over entry names and aliases (Arrow keys, Enter or Tab to choose,
 * Escape to dismiss); typing `[[text]]` in full turns into a link. The editor input stays the focused
 * element throughout: the list is announced through aria-activedescendant on it.
 *
 * Both behaviours are off unless `enabled()` is true, so chapter editors keep the node in their schema
 * (a body must never lose its links when loaded) without growing a `[[` trigger.
 */
export interface SuggestUi {
  query: string;
  items: SuggestItem[];
  active: number;
  /** Viewport coordinates of the caret. */
  left: number;
  top: number;
  bottom: number;
  /** Id prefix for the options: option i has id `${listId}-opt-${i}`. */
  listId: string;
  pick: (index: number) => void;
}

export interface WikiLinkOptions {
  enabled: () => boolean;
  getTargets: () => WikiTarget[];
  /** The list to show (null hides it). */
  onSuggest: (ui: SuggestUi | null) => void;
  listId: string;
}

export const wikiSuggestKey = new PluginKey<SuggestState>('wikiLinkSuggest');

interface SuggestState {
  match: { from: number; to: number; query: string } | null;
  active: number;
  /** `from` of a match the author dismissed with Escape; it stays closed until the match goes away. */
  dismissedFrom: number | null;
}

/** The `[[query` the caret sits right after, if any. */
export function findOpenLink(state: EditorState): { from: number; to: number; query: string } | null {
  const sel = state.selection;
  if (!sel.empty || !sel.$from.parent.isTextblock) return null;
  const before = sel.$from.parent.textBetween(0, sel.$from.parentOffset, undefined, '￼');
  const m = /\[\[([^[\]\n]*)$/.exec(before);
  if (!m) return null;
  return { from: sel.from - m[0].length, to: sel.from, query: m[1] };
}

export const WikiLink = Node.create<WikiLinkOptions>({
  name: 'wikiLink',
  group: 'inline',
  inline: true,
  atom: true,
  selectable: true,
  // before the other extensions' key handlers, so Escape/Enter/Tab reach the open list first
  priority: 1000,

  addOptions() {
    return { enabled: () => false, getTargets: () => [], onSuggest: () => {}, listId: 'wikilink-suggest' };
  },

  addAttributes() {
    return {
      target: { default: '', parseHTML: (el) => el.getAttribute('data-wikilink') ?? '', renderHTML: () => ({}) },
      entryId: { default: null, parseHTML: (el) => el.getAttribute('data-entry-id'), renderHTML: () => ({}) }
    };
  },

  parseHTML() {
    return [{ tag: 'span[data-wikilink]' }, { tag: 'a[data-wikilink]' }];
  },

  renderHTML({ node, HTMLAttributes }) {
    return [
      'span',
      mergeAttributes(HTMLAttributes, {
        class: 'wikilink',
        'data-wikilink': node.attrs.target,
        ...(node.attrs.entryId ? { 'data-entry-id': node.attrs.entryId } : {})
      }),
      `[[${node.attrs.target}]]`
    ];
  },

  renderText({ node }) {
    return `[[${node.attrs.target}]]`;
  },

  addInputRules() {
    const type = this.type;
    const opts = this.options;
    return [
      new InputRule({
        find: /\[\[([^[\]\n]+)\]\]$/,
        handler: ({ state, range, match }) => {
          if (!opts.enabled()) return null;
          const target = normalizeTarget(match[1]);
          if (!target) return null;
          const entryId = resolveTargetText(opts.getTargets(), target);
          state.tr.replaceWith(range.from, range.to, type.create({ target, entryId }));
        }
      })
    ];
  },

  addProseMirrorPlugins() {
    const opts = this.options;
    const type = this.type;

    const itemsFor = (s: SuggestState) => (s.match ? suggestItems(opts.getTargets(), s.match.query) : []);
    const isOpen = (s: SuggestState | undefined): s is SuggestState & { match: NonNullable<SuggestState['match']> } =>
      !!s && !!s.match && s.dismissedFrom !== s.match.from && opts.enabled();

    function insert(view: EditorView, index: number) {
      const s = wikiSuggestKey.getState(view.state);
      if (!isOpen(s)) return;
      const item = itemsFor(s)[index];
      if (!item) return;
      const node = type.create({ target: item.text, entryId: item.entryId });
      view.dispatch(view.state.tr.replaceWith(s.match.from, s.match.to, node).scrollIntoView());
      view.focus();
    }

    return [
      new Plugin<SuggestState>({
        key: wikiSuggestKey,
        state: {
          init: () => ({ match: null, active: 0, dismissedFrom: null }),
          apply(tr, prev, _old, state) {
            const match = findOpenLink(state);
            const meta = tr.getMeta(wikiSuggestKey) as Partial<SuggestState> | undefined;
            let dismissedFrom = meta?.dismissedFrom !== undefined ? meta.dismissedFrom : prev.dismissedFrom;
            if (!match || (dismissedFrom !== null && dismissedFrom !== match.from)) dismissedFrom = null;
            const sameSpot = match && prev.match && match.from === prev.match.from && match.query === prev.match.query;
            const active = meta?.active !== undefined ? meta.active : sameSpot ? prev.active : 0;
            return { match, active, dismissedFrom };
          }
        },
        props: {
          handleKeyDown(view, e) {
            const s = wikiSuggestKey.getState(view.state);
            if (!isOpen(s)) return false;
            const n = itemsFor(s).length;
            if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
              if (n === 0) return false;
              const next = (s.active + (e.key === 'ArrowDown' ? 1 : n - 1)) % n;
              view.dispatch(view.state.tr.setMeta(wikiSuggestKey, { active: next }));
              return true;
            }
            if ((e.key === 'Enter' || e.key === 'Tab') && n > 0 && !e.shiftKey) {
              insert(view, Math.min(s.active, n - 1));
              return true;
            }
            if (e.key === 'Escape') {
              view.dispatch(view.state.tr.setMeta(wikiSuggestKey, { dismissedFrom: s.match.from }));
              return true;
            }
            return false;
          },
          // Broken links look different (dashed, with a "?") even inside the editor.
          decorations(state) {
            if (!opts.enabled()) return null;
            const targets = opts.getTargets();
            const ids = new Set(targets.map((t) => t.entryId));
            const decos: Decoration[] = [];
            state.doc.descendants((node, pos) => {
              if (node.type !== type) return true;
              const ok = (node.attrs.entryId && ids.has(node.attrs.entryId)) || resolveTargetText(targets, node.attrs.target);
              if (!ok) decos.push(Decoration.node(pos, pos + node.nodeSize, { class: 'wikilink-broken', title: 'No entry with this name yet' }));
              return false;
            });
            return decos.length ? DecorationSet.create(state.doc, decos) : null;
          }
        },
        view(view) {
          const dom = view.dom;
          let shown = false;
          const sync = () => {
            const s = wikiSuggestKey.getState(view.state);
            if (!isOpen(s)) {
              if (shown) {
                shown = false;
                opts.onSuggest(null);
                dom.setAttribute('aria-expanded', 'false');
                dom.removeAttribute('aria-controls');
                dom.removeAttribute('aria-activedescendant');
              }
              return;
            }
            const items = itemsFor(s);
            const active = Math.min(s.active, Math.max(0, items.length - 1));
            const c = view.coordsAtPos(s.match.to);
            shown = true;
            dom.setAttribute('aria-haspopup', 'listbox');
            dom.setAttribute('aria-expanded', 'true');
            dom.setAttribute('aria-controls', opts.listId);
            if (items.length) dom.setAttribute('aria-activedescendant', `${opts.listId}-opt-${active}`);
            else dom.removeAttribute('aria-activedescendant');
            opts.onSuggest({
              query: s.match.query, items, active, left: c.left, top: c.top, bottom: c.bottom,
              listId: opts.listId, pick: (i) => insert(view, i)
            });
          };
          return {
            update: sync,
            destroy() {
              if (shown) opts.onSuggest(null);
            }
          };
        }
      })
    ];
  }
});

/** Asks every open editor view to redraw broken-link marks (call after the list of targets changes). */
export function refreshWikiLinks(view: EditorView) {
  view.dispatch(view.state.tr.setMeta('wikilink-refresh', true));
}
