import { Extension } from '@tiptap/core';
import { Plugin, PluginKey, TextSelection, type EditorState } from '@tiptap/pm/state';
import { Decoration, DecorationSet, type EditorView } from '@tiptap/pm/view';
import type { Node as PMNode } from '@tiptap/pm/model';
import { closeHistory } from '@tiptap/pm/history';
import { DEFAULT_FIND_OPTIONS, findInString, type FindOptions } from '$lib/findReplace';
import { lockOf } from '$lib/findBarState.svelte';

/**
 * In-chapter find and replace. Matches are ProseMirror decorations (the document is never
 * touched until a replace). A match lives inside a single text node, so it never spans a
 * formatting boundary; a replacement keeps the matched node's marks.
 */
export interface FindMatch { from: number; to: number }
export interface FindState {
  query: string;
  replacement: string;
  options: FindOptions;
  matches: FindMatch[];
  current: number;
}
export interface FindApi {
  set(view: EditorView, patch: Partial<Pick<FindState, 'query' | 'replacement' | 'options'>>): void;
  state(view: EditorView): FindState;
  /** Makes match `index` the current one: selects it and scrolls it into view (does not move focus). */
  goTo(view: EditorView, index: number): void;
  next(view: EditorView): void;
  prev(view: EditorView): void;
  replaceCurrent(view: EditorView): void;
  replaceAll(view: EditorView): number;
  clear(view: EditorView): void;
}

interface PluginState extends FindState { decos: DecorationSet }
type Meta =
  | { patch: Partial<Pick<FindState, 'query' | 'replacement' | 'options'>> }
  | { current: number }
  | { afterPos: number };

export const findKey = new PluginKey<PluginState>('findReplace');

function computeMatches(doc: PMNode, query: string, options: FindOptions): FindMatch[] {
  const out: FindMatch[] = [];
  if (!query) return out;
  doc.descendants((node, pos) => {
    if (!node.isText || !node.text) return true;
    for (const m of findInString(node.text, query, options)) out.push({ from: pos + m.from, to: pos + m.to });
    return true;
  });
  return out;
}

/**
 * At most this many matches are highlighted: the ones around the current match (which always is). Building
 * decorations is what makes a common word slow (some 115 ms per keystroke for 30,000 matches in a 100,000-word
 * chapter, about 6 ms for 2,000); every match is still found, counted and reachable with Next / Previous.
 */
export const MAX_HIGHLIGHTS = 2000;

function decorate(doc: PMNode, matches: FindMatch[], current: number): DecorationSet {
  if (!matches.length) return DecorationSet.empty;
  let lo = 0;
  let hi = matches.length;
  if (hi > MAX_HIGHLIGHTS) {
    lo = Math.max(0, Math.min(current - MAX_HIGHLIGHTS / 2, matches.length - MAX_HIGHLIGHTS));
    hi = lo + MAX_HIGHLIGHTS;
  }
  const decos: Decoration[] = [];
  for (let i = lo; i < hi; i++)
    decos.push(Decoration.inline(matches[i].from, matches[i].to, { class: i === current ? 'find-match find-current' : 'find-match' }));
  return DecorationSet.create(doc, decos);
}

/** Recomputes the matches; `current` (clamped) or, given `afterPos`, the first match from there on. */
function rebuild(doc: PMNode, s: FindState, afterPos?: number): PluginState {
  const matches = computeMatches(doc, s.query, s.options);
  let current = matches.length ? Math.min(Math.max(s.current, 0), matches.length - 1) : 0;
  if (afterPos !== undefined && matches.length) {
    const i = matches.findIndex((m) => m.from >= afterPos);
    current = i < 0 ? 0 : i;
  }
  return { ...s, matches, current, decos: decorate(doc, matches, current) };
}

const EMPTY: PluginState = {
  query: '', replacement: '', options: DEFAULT_FIND_OPTIONS, matches: [], current: 0, decos: DecorationSet.empty
};

/** `isLocked`: while it returns true, transactions that change the document are rejected (the Find bar's replace lock). */
export function createFindPlugin(isLocked: () => boolean = () => false): { plugin: Plugin<PluginState>; api: FindApi } {
  const plugin = new Plugin<PluginState>({
    key: findKey,
    // setEditable(false) only stops typing; commands (toolbar buttons, shortcuts) would still edit, and be autosaved.
    filterTransaction: (tr) => !(tr.docChanged && isLocked()),
    state: {
      init: () => EMPTY,
      apply(tr, prev, _old, state) {
        const meta = tr.getMeta(findKey) as Meta | undefined;
        if (meta && 'patch' in meta) {
          const p = meta.patch;
          const queryChanged = p.query !== undefined && p.query !== prev.query;
          const optsChanged = p.options !== undefined;
          return rebuild(tr.doc, {
            query: p.query ?? prev.query,
            replacement: p.replacement ?? prev.replacement,
            options: p.options ?? prev.options,
            matches: prev.matches,
            current: queryChanged || optsChanged ? 0 : prev.current
          });
        }
        if (meta && 'current' in meta) return { ...prev, current: meta.current, decos: decorate(tr.doc, prev.matches, meta.current) };
        if (meta && 'afterPos' in meta) return rebuild(tr.doc, prev, meta.afterPos);
        void state;
        // nothing to find (the bar is closed or its Find field is empty): typing costs nothing here
        if (!tr.docChanged || !prev.query) return prev;
        return rebuild(tr.doc, prev);
      }
    },
    props: { decorations: (state) => findKey.getState(state)?.decos ?? DecorationSet.empty }
  });

  const get = (view: EditorView) => findKey.getState(view.state) ?? EMPTY;
  const noHistory = (view: EditorView) => view.state.tr.setMeta('addToHistory', false);

  function goTo(view: EditorView, index: number) {
    const s = get(view);
    const m = s.matches[index];
    if (!m) return;
    const tr = noHistory(view).setMeta(findKey, { current: index } satisfies Meta);
    tr.setSelection(TextSelection.create(tr.doc, m.from, m.to)).scrollIntoView();
    view.dispatch(tr);
  }

  const textAt = (state: EditorState, m: FindMatch) => state.doc.textBetween(m.from, m.to);

  return {
    plugin,
    api: {
      set(view, patch) {
        view.dispatch(noHistory(view).setMeta(findKey, { patch } satisfies Meta));
      },
      state(view) {
        const { query, replacement, options, matches, current } = get(view);
        return { query, replacement, options, matches, current };
      },
      goTo,
      next(view) {
        const s = get(view);
        if (s.matches.length) goTo(view, (s.current + 1) % s.matches.length);
      },
      prev(view) {
        const s = get(view);
        if (s.matches.length) goTo(view, (s.current - 1 + s.matches.length) % s.matches.length);
      },
      replaceCurrent(view) {
        const s = get(view);
        const m = s.matches[s.current];
        if (!m) return;
        if (textAt(view.state, m) === s.replacement) {
          goTo(view, (s.current + 1) % s.matches.length); // identical: nothing to change, just move on
          return;
        }
        // its own undo step: Ctrl/Cmd+Z undoes the replace, not the typing just before it
        const tr = closeHistory(view.state.tr);
        if (s.replacement === '') tr.delete(m.from, m.to);
        else tr.replaceWith(m.from, m.to, view.state.schema.text(s.replacement, view.state.doc.resolve(m.from).nodeAfter?.marks));
        tr.setMeta(findKey, { afterPos: m.from + s.replacement.length } satisfies Meta);
        view.dispatch(tr.scrollIntoView());
        const n = get(view);
        if (n.matches[n.current]) goTo(view, n.current);
      },
      replaceAll(view) {
        const s = get(view);
        const tr = closeHistory(view.state.tr); // one undo step of its own
        let count = 0;
        for (let i = s.matches.length - 1; i >= 0; i--) {
          const m = s.matches[i];
          if (textAt(view.state, m) === s.replacement) continue;
          if (s.replacement === '') tr.delete(m.from, m.to);
          else tr.replaceWith(m.from, m.to, view.state.schema.text(s.replacement, view.state.doc.resolve(m.from).nodeAfter?.marks));
          count++;
        }
        if (count) view.dispatch(tr);
        return count;
      },
      clear(view) {
        view.dispatch(noHistory(view).setMeta(findKey, { patch: { query: '' } } satisfies Meta));
      }
    }
  };
}

declare module '@tiptap/core' {
  interface Storage { findReplace: { api: FindApi | null } }
}

export const FindReplace = Extension.create<Record<string, never>, { api: FindApi | null }>({
  name: 'findReplace',
  addStorage() {
    return { api: null };
  },
  addProseMirrorPlugins() {
    const ed = this.editor;
    const { plugin, api } = createFindPlugin(() => !!lockOf(ed));
    this.storage.api = api;
    return [plugin];
  }
});
