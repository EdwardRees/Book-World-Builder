import { Node, mergeAttributes } from '@tiptap/core';
import { TextSelection } from '@tiptap/pm/state';

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    letter: {
      /** Wraps the selected paragraphs in a letter (or, in an empty paragraph, starts one). */
      insertLetter: () => ReturnType;
    };
  }
}

/**
 * A letter: a run of ordinary paragraphs (so bold, italic, small caps and everything else inline
 * work, and mentions, spell-check and word counts see the text) shown as an indented, set-apart block.
 * Salutation and sign-off are just paragraphs; there are no attributes to keep in step.
 *
 * Keyboard: Mod-Alt-L inserts one; Enter on an empty last paragraph leaves it; Backspace at the very
 * start of the letter lifts that paragraph out.
 */
export const Letter = Node.create({
  name: 'letter',
  group: 'block',
  content: 'paragraph+',
  defining: true,
  parseHTML() {
    return [{ tag: 'div[data-letter]' }];
  },
  renderHTML({ HTMLAttributes }) {
    return ['div', mergeAttributes(HTMLAttributes, { 'data-letter': '', class: 'letter', role: 'group', 'aria-label': 'Letter' }), 0];
  },
  addCommands() {
    return {
      insertLetter:
        () => ({ state, chain, commands }) => {
          if (state.selection.$from.parent.type.name === 'paragraph' || !state.selection.empty) {
            if (commands.wrapIn(this.name)) return true;
          }
          return chain().insertContentAt(afterTopBlock(state), { type: this.name, content: [{ type: 'paragraph' }] }).run();
        }
    };
  },
  addKeyboardShortcuts() {
    return {
      'Mod-Alt-l': () => this.editor.commands.insertLetter(),
      Enter: ({ editor }) => {
        const { state, view } = editor;
        const { $from, empty } = state.selection;
        if (!empty || $from.parent.type.name !== 'paragraph' || $from.parent.content.size > 0) return false;
        const letter = $from.node(-1);
        if (letter?.type.name !== this.name || letter.childCount < 2 || $from.index(-1) !== letter.childCount - 1) return false;
        // delete the empty last paragraph and start a normal paragraph after the letter
        const letterEnd = $from.after(-1);
        const tr = state.tr.delete($from.before(), $from.after());
        const after = tr.mapping.map(letterEnd);
        const para = state.schema.nodes.paragraph.create();
        tr.insert(after, para).setSelection(TextSelection.create(tr.doc, after + 1));
        view.dispatch(tr.scrollIntoView());
        return true;
      }
    };
  }
});

/** Position just after the top-level block holding the cursor. */
export function afterTopBlock(state: { selection: { $from: { depth: number; after(d: number): number } }; doc: { content: { size: number } } }): number {
  const { $from } = state.selection;
  return $from.depth >= 1 ? $from.after(1) : state.doc.content.size;
}
