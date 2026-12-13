import { Extension } from '@tiptap/core';
import { Plugin, PluginKey } from '@tiptap/pm/state';
import { Decoration, DecorationSet, type EditorView } from '@tiptap/pm/view';
import type { Node as PMNode } from '@tiptap/pm/model';

/**
 * Dictionary spell-check (IDEA.md 4.12). Misspellings are ProseMirror decorations (a wavy
 * underline, so it is not colour alone); the document text is never touched. Words are checked
 * by the Rust Hunspell-compatible checker through `options.check`, in batches, debounced, and
 * only words not seen before are sent: a result cache keyed by word means a keystroke in a
 * 5,000-word chapter re-sends at most the one new word, and rebuilding decorations is a pure
 * in-memory pass.
 */
export interface SpellWord { from: number; to: number; word: string }
/** `click`: opened by a plain click, so it must not take focus from the editor. */
export type SpellMenuSource = 'click' | 'contextmenu' | 'keyboard';
/** x/y is the anchor: the left edge and the bottom of the word (the cursor for a right-click). */
export interface SpellMenuInfo extends SpellWord { x: number; y: number; source: SpellMenuSource }
export interface SpellCheckResult { supported: boolean; misspelled: string[] }

export interface SpellOptions {
  check: (words: string[]) => Promise<SpellCheckResult>;
  enabled: () => boolean;
  /** Open the suggestion menu (context menu or Mod-.). */
  onMenu: (info: SpellMenuInfo) => void;
  /** Called with false when no dictionary exists for the language (the app can fall back). */
  onSupport?: (supported: boolean) => void;
  /** Called at most once per editor, the first time any word is underlined. */
  onFirstFlag?: () => void;
  /** The range of a click-opened (non-focused) menu that is currently showing, if any. */
  clickMenu?: () => { from: number; to: number } | null;
  /** The click-opened menu should close (typing, edit or selection move). */
  onDismiss?: () => void;
  /** ArrowDown in the editor while a click-opened menu shows: move focus into it. */
  onFocusMenu?: () => void;
  debounceMs?: number;
}

export interface SpellApi {
  /** Forget all results (glossary / settings changed) and rescan. */
  reset(view: EditorView): void;
  /** Stop flagging a word for this editor session. */
  ignore(view: EditorView, word: string): void;
}

const WORD = /\p{L}[\p{L}\p{M}]*(?:['’]\p{L}[\p{L}\p{M}]*)*/gu;
const DIGIT = /\p{N}/u;

/** Checkable words in a string: letters joined by inner apostrophes; hyphens split; words touching digits are skipped. */
export function findWords(text: string): { start: number; end: number; word: string }[] {
  const out: { start: number; end: number; word: string }[] = [];
  for (const m of text.matchAll(WORD)) {
    const start = m.index!;
    const end = start + m[0].length;
    if (DIGIT.test(text[start - 1] ?? '') || DIGIT.test(text[end] ?? '')) continue;
    if (m[0].length < 2) continue;
    out.push({ start, end, word: m[0].replace(/’/g, "'") });
  }
  return out;
}

/** Every word in the document with document positions; textblocks are scanned separately. */
export function docWords(doc: PMNode): SpellWord[] {
  const out: SpellWord[] = [];
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;
    const text = node.textBetween(0, node.content.size, undefined, '￼');
    for (const w of findWords(text)) out.push({ from: pos + 1 + w.start, to: pos + 1 + w.end, word: w.word });
    return false;
  });
  return out;
}

const CACHE_LIMIT = 30000;
/** A word the caret is in is not flagged until this long after the last edit. */
export const TYPING_PAUSE_MS = 1000;
export const spellKey = new PluginKey<{ decos: DecorationSet }>('spellcheck');

export function createSpellPlugin(opts: SpellOptions): { plugin: Plugin; api: SpellApi } {
  const cache = new Map<string, boolean>(); // word -> misspelled
  const ignored = new Set<string>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pauseTimer: ReturnType<typeof setTimeout> | undefined;
  let lastEdit = 0;
  let destroyed = false;
  let supported = true;
  let firstFlagged = false;

  const wordAtCursor = (view: EditorView): SpellWord | null => {
    const { selection, doc } = view.state;
    if (!selection.empty || !opts.enabled() || !supported) return null;
    const w = docWords(doc).find((x) => selection.from >= x.from && selection.from <= x.to);
    return w && cache.get(w.word) && !ignored.has(w.word.toLowerCase()) ? w : null;
  };

  function build(view: EditorView): DecorationSet {
    const { doc, selection } = view.state;
    const typing = Date.now() - lastEdit < TYPING_PAUSE_MS;
    const decos: Decoration[] = [];
    for (const w of docWords(doc)) {
      if (!cache.get(w.word) || ignored.has(w.word.toLowerCase())) continue;
      // Do not flag the word still being typed.
      if (typing && selection.empty && selection.from >= w.from && selection.from <= w.to) continue;
      decos.push(Decoration.inline(w.from, w.to, { class: 'spell-error' }));
    }
    return DecorationSet.create(doc, decos);
  }

  async function run(view: EditorView) {
    if (destroyed) return;
    let decos = DecorationSet.empty;
    if (opts.enabled()) {
      const unknown = [...new Set(docWords(view.state.doc).map((w) => w.word))].filter((w) => !cache.has(w));
      if (unknown.length) {
        try {
          const r = await opts.check(unknown);
          if (destroyed) return;
          if (supported !== r.supported) {
            supported = r.supported;
            opts.onSupport?.(supported);
          }
          if (cache.size > CACHE_LIMIT) cache.clear();
          const bad = new Set(r.misspelled);
          for (const w of unknown) cache.set(w, r.supported && bad.has(w));
        } catch {
          return; // dictionary unavailable: leave the document unmarked, retry on the next edit
        }
      }
      if (supported) {
        decos = build(view);
        if (!firstFlagged && decos.find().length > 0) {
          firstFlagged = true;
          opts.onFirstFlag?.();
        }
      }
    }
    if (!destroyed) view.dispatch(view.state.tr.setMeta(spellKey, { decos }).setMeta('addToHistory', false));
  }

  const schedule = (view: EditorView, delay = opts.debounceMs ?? 350) => {
    clearTimeout(timer);
    timer = setTimeout(() => void run(view), delay);
  };

  const plugin = new Plugin<{ decos: DecorationSet }>({
    key: spellKey,
    state: {
      init: () => ({ decos: DecorationSet.empty }),
      apply(tr, prev) {
        const meta = tr.getMeta(spellKey) as { decos: DecorationSet } | undefined;
        if (meta) return { decos: meta.decos };
        return tr.docChanged ? { decos: prev.decos.map(tr.mapping, tr.doc) } : prev;
      }
    },
    props: {
      decorations: (state) => spellKey.getState(state)?.decos ?? DecorationSet.empty,
      handleDOMEvents: {
        contextmenu(view, event) {
          const e = event as MouseEvent;
          const hit = view.posAtCoords({ left: e.clientX, top: e.clientY });
          if (!hit) return false;
          const d = spellKey.getState(view.state)?.decos.find(hit.pos, hit.pos)[0];
          if (!d) return false;
          e.preventDefault();
          opts.onMenu({ from: d.from, to: d.to, word: view.state.doc.textBetween(d.from, d.to), x: e.clientX, y: e.clientY, source: 'contextmenu' });
          return true;
        }
      },
      handleClick(view, pos, event) {
        if (event.shiftKey || event.ctrlKey || event.altKey || event.metaKey || !view.state.selection.empty) return false;
        // Strictly inside the word: a click at either edge (or after a line-ending word) just places the caret.
        const d = spellKey.getState(view.state)?.decos.find(pos, pos).find((x) => x.from < pos && pos < x.to);
        if (d) {
          const c = view.coordsAtPos(d.from);
          opts.onMenu({ from: d.from, to: d.to, word: view.state.doc.textBetween(d.from, d.to), x: c.left, y: c.bottom, source: 'click' });
        }
        return false; // let the caret land in the word
      },
      handleKeyDown(view, event) {
        if (opts.clickMenu?.()) {
          if (event.key === 'ArrowDown') { event.preventDefault(); opts.onFocusMenu?.(); return true; }
          if (!['Shift', 'Control', 'Alt', 'Meta'].includes(event.key)) opts.onDismiss?.();
        }
        if ((event.metaKey || event.ctrlKey) && !event.altKey && !event.shiftKey && event.key === '.') {
          const w = wordAtCursor(view);
          if (!w) return false;
          event.preventDefault();
          const c = view.coordsAtPos(w.from);
          opts.onMenu({ ...w, x: c.left, y: c.bottom, source: 'keyboard' });
          return true;
        }
        return false;
      }
    },
    view(view) {
      schedule(view, 50);
      return {
        update(v, prev) {
          const cm = opts.clickMenu?.();
          if (cm && (prev.doc !== v.state.doc || v.state.selection.from < cm.from || v.state.selection.from > cm.to || !v.state.selection.empty)) opts.onDismiss?.();
          if (prev.doc !== v.state.doc) {
            lastEdit = Date.now();
            clearTimeout(pauseTimer);
            // Once typing pauses, re-run so the word under the caret gets flagged (cache hits make it cheap).
            pauseTimer = setTimeout(() => void run(v), TYPING_PAUSE_MS + 50);
            schedule(v);
          } else if (!prev.selection.eq(v.state.selection)) schedule(v);
        },
        destroy() {
          destroyed = true;
          clearTimeout(timer);
          clearTimeout(pauseTimer);
        }
      };
    }
  });

  return {
    plugin,
    api: {
      reset(view) {
        cache.clear();
        supported = true;
        schedule(view, 0);
      },
      ignore(view, word) {
        ignored.add(word.toLowerCase());
        schedule(view, 0);
      }
    }
  };
}

declare module '@tiptap/core' {
  interface Storage { spellcheck: { api: SpellApi | null } }
}

export const Spellcheck = Extension.create<SpellOptions, { api: SpellApi | null }>({
  name: 'spellcheck',
  addStorage() {
    return { api: null };
  },
  addProseMirrorPlugins() {
    const { plugin, api } = createSpellPlugin(this.options);
    this.storage.api = api;
    return [plugin];
  }
});
