import { Extension } from '@tiptap/core';

declare module '@tiptap/core' {
  interface Storage { indent: { escaped: boolean } }
}

/**
 * Tab indents (lists: nest; elsewhere: indent attribute step). Shift-Tab reverses.
 * Escape releases the editor so the next Tab moves focus normally (no keyboard trap).
 */
export const Indent = Extension.create<{ enabled: () => boolean }>({
  name: 'indent',
  addOptions() {
    return { enabled: () => true };
  },
  addStorage() {
    return { escaped: false };
  },
  onUpdate() {
    this.storage.escaped = false; // typing re-engages Tab-indent
  },
  addKeyboardShortcuts() {
    const inList = () => this.editor.isActive('listItem');
    return {
      Escape: () => {
        this.storage.escaped = true;
        return false;
      },
      Tab: () => {
        if (!this.options.enabled() || this.storage.escaped) {
          this.storage.escaped = false;
          return false; // let the browser move focus
        }
        if (inList()) return this.editor.commands.sinkListItem('listItem') || true;
        return this.editor.commands.insertContent(' '); // em-space indent
      },
      'Shift-Tab': () => {
        if (!this.options.enabled() || this.storage.escaped) {
          this.storage.escaped = false;
          return false;
        }
        if (inList()) return this.editor.commands.liftListItem('listItem') || true;
        return outdent(this.editor);
      },
      'Alt-ArrowUp': () => moveBlock(this.editor, -1),
      'Alt-ArrowDown': () => moveBlock(this.editor, 1)
    };
  }
});

import type { Editor } from '@tiptap/core';

/** Swap the top-level block holding the selection with its neighbour. */
export function moveBlock(editor: Editor, dir: -1 | 1): boolean {
  const { state, view } = editor;
  const $from = state.selection.$from;
  if ($from.depth < 1) return false;
  const index = $from.index(0);
  const doc = state.doc;
  const target = index + dir;
  if (target < 0 || target >= doc.childCount) return true;
  const blocks: ReturnType<typeof doc.child>[] = [];
  doc.forEach((n) => blocks.push(n));
  [blocks[index], blocks[target]] = [blocks[target], blocks[index]];
  let offsetOfTarget = 0;
  for (let i = 0; i < target; i++) offsetOfTarget += blocks[i].nodeSize;
  const tr = state.tr.replaceWith(0, doc.content.size, blocks);
  const sel = (state.selection.constructor as any).near(tr.doc.resolve(offsetOfTarget + 1));
  view.dispatch(tr.setSelection(sel).scrollIntoView());
  return true;
}

const INDENT_CHAR = '\u2003';

/** Shift-Tab outside lists: remove one indent (em-space) from the start of the current paragraph, if any. */
function outdent(editor: Editor): boolean {
  const { $from } = editor.state.selection;
  const block = $from.parent;
  if (block.isTextblock && block.textContent.startsWith(INDENT_CHAR)) {
    const start = $from.start();
    editor.view.dispatch(editor.state.tr.delete(start, start + 1));
  }
  return true; // always handled: Shift-Tab never inserts anything
}
