import { Node, mergeAttributes } from '@tiptap/core';
import { TextSelection, type EditorState, type Transaction } from '@tiptap/pm/state';
import type { Node as PMNode, ResolvedPos } from '@tiptap/pm/model';
import { afterTopBlock } from './letter';

export type ThreadSide = 'left' | 'right';

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    textThread: {
      /** Inserts a text thread with one empty message and puts the cursor in its sender line. */
      insertTextThread: () => ReturnType;
      /** Adds a message after the current one (on the opposite side, reusing that side's last sender). */
      addThreadMessage: () => ReturnType;
      /** Flips the current message between left and right. */
      switchThreadSide: () => ReturnType;
      /** Removes the current message (the last one removes the whole thread). */
      removeThreadMessage: () => ReturnType;
    };
  }
}

/**
 * A text-message thread (IDEA.md V1.5). Structure, all of it real text so mentions, spell-check,
 * search and word counts work without special cases:
 *
 *   textThread > textMessage{side} > textSender (one line of text) + textBody (inline content)
 *
 * Sides: a new message takes the opposite side of the one before it and reuses the sender last
 * seen on that side, so a two-person exchange only needs each name typed once. Each message's
 * side can be flipped, and its sender line edited, at any time.
 *
 * Keyboard: Mod-Alt-T inserts a thread. In a sender line Enter moves to the body; in a body Enter adds
 * a message (on an empty body it leaves the thread); Mod-Alt-S switches side; Backspace in an empty
 * body, or Mod-Alt-Backspace anywhere, removes the message.
 */
export const TextThread = Node.create({
  name: 'textThread',
  group: 'block',
  content: 'textMessage+',
  isolating: true,
  defining: true,
  parseHTML() {
    return [{ tag: 'div[data-text-thread]' }];
  },
  renderHTML({ HTMLAttributes }) {
    return ['div', mergeAttributes(HTMLAttributes, { 'data-text-thread': '', class: 'text-thread', role: 'group', 'aria-label': 'Text thread' }), 0];
  },
  addCommands() {
    return {
      insertTextThread:
        () => ({ state, dispatch }) => {
          const { $from } = state.selection;
          const top = $from.depth >= 1 ? $from.node(1) : null;
          const replace = !!top && top.isTextblock && top.content.size === 0;
          const thread = makeThread(state, 'left', '');
          if (!thread) return false;
          if (dispatch) {
            const at = replace ? $from.before(1) : afterTopBlock(state);
            const tr = state.tr;
            if (replace) tr.replaceWith(at, $from.after(1), thread);
            else tr.insert(at, thread);
            // thread > message > sender: the cursor goes just inside the sender
            tr.setSelection(TextSelection.create(tr.doc, at + 3));
            dispatch(tr.scrollIntoView());
          }
          return true;
        },
      addThreadMessage:
        () => ({ state, dispatch }) => {
          const ctx = threadContext(state.selection.$from);
          if (!ctx) return false;
          if (dispatch) dispatch(addMessage(state, ctx));
          return true;
        },
      switchThreadSide:
        () => ({ state, dispatch }) => {
          const ctx = threadContext(state.selection.$from);
          if (!ctx) return false;
          if (dispatch) {
            const side: ThreadSide = ctx.message.attrs.side === 'right' ? 'left' : 'right';
            dispatch(state.tr.setNodeMarkup(ctx.messagePos, undefined, { ...ctx.message.attrs, side }));
          }
          return true;
        },
      removeThreadMessage:
        () => ({ state, dispatch }) => {
          const ctx = threadContext(state.selection.$from);
          if (!ctx) return false;
          if (dispatch) dispatch(removeMessage(state, ctx));
          return true;
        }
    };
  },
  addKeyboardShortcuts() {
    const inThread = () => !!threadContext(this.editor.state.selection.$from);
    return {
      'Mod-Alt-t': () => this.editor.commands.insertTextThread(),
      'Mod-Alt-s': () => inThread() && this.editor.commands.switchThreadSide(),
      'Mod-Alt-Backspace': () => inThread() && this.editor.commands.removeThreadMessage(),
      Enter: ({ editor }) => {
        const { state, view } = editor;
        const ctx = threadContext(state.selection.$from);
        if (!ctx || !state.selection.empty) return false;
        if (ctx.part === 'sender') {
          // on to the body
          const bodyStart = ctx.messagePos + 1 + ctx.message.child(0).nodeSize + 1;
          view.dispatch(state.tr.setSelection(TextSelection.create(state.doc, bodyStart)).scrollIntoView());
          return true;
        }
        if (ctx.message.child(1).content.size === 0) {
          // empty body: leave the thread (drop this message unless it is the only one)
          if (ctx.thread.childCount === 1) return editor.commands.removeThreadMessage();
          const tr = state.tr.delete(ctx.messagePos, ctx.messagePos + ctx.message.nodeSize);
          const after = tr.mapping.map(ctx.threadPos + ctx.thread.nodeSize);
          tr.insert(after, state.schema.nodes.paragraph.create()).setSelection(TextSelection.create(tr.doc, after + 1));
          view.dispatch(tr.scrollIntoView());
          return true;
        }
        view.dispatch(addMessage(state, ctx));
        return true;
      },
      Backspace: ({ editor }) => {
        const { state } = editor;
        const ctx = threadContext(state.selection.$from);
        if (!ctx || !state.selection.empty) return false;
        const { $from } = state.selection;
        if (ctx.part === 'body' && ctx.message.child(1).content.size === 0 && $from.parentOffset === 0) {
          return editor.commands.removeThreadMessage();
        }
        // never merge a line backwards out of its message
        if ($from.parentOffset === 0) return true;
        return false;
      }
    };
  }
});

export const TextMessage = Node.create({
  name: 'textMessage',
  content: 'textSender textBody',
  isolating: true,
  defining: true,
  addAttributes() {
    return {
      side: {
        default: 'left',
        parseHTML: (el) => (el.getAttribute('data-side') === 'right' ? 'right' : 'left'),
        renderHTML: (a) => ({ 'data-side': a.side === 'right' ? 'right' : 'left' })
      }
    };
  },
  parseHTML() {
    return [{ tag: 'div[data-thread-message]' }];
  },
  renderHTML({ HTMLAttributes }) {
    return ['div', mergeAttributes(HTMLAttributes, { 'data-thread-message': '', class: 'thread-message' }), 0];
  }
});

export const TextSender = Node.create({
  name: 'textSender',
  content: 'text*',
  marks: '',
  defining: true,
  parseHTML() {
    return [{ tag: 'div[data-thread-sender]' }];
  },
  renderHTML({ HTMLAttributes }) {
    return ['div', mergeAttributes(HTMLAttributes, { 'data-thread-sender': '', class: 'thread-sender', 'data-placeholder': 'Sender' }), 0];
  }
});

export const TextBody = Node.create({
  name: 'textBody',
  content: 'inline*',
  defining: true,
  parseHTML() {
    return [{ tag: 'div[data-thread-body]' }];
  },
  renderHTML({ HTMLAttributes }) {
    return ['div', mergeAttributes(HTMLAttributes, { 'data-thread-body': '', class: 'thread-body', 'data-placeholder': 'Message' }), 0];
  }
});

/** The three nodes a text thread is made of; register all of them. */
export const TextThreadBlock = [TextThread, TextMessage, TextSender, TextBody];

interface ThreadCtx {
  thread: PMNode;
  threadPos: number;
  message: PMNode;
  messagePos: number;
  part: 'sender' | 'body';
}

function threadContext($pos: ResolvedPos): ThreadCtx | null {
  for (let d = $pos.depth; d >= 2; d--) {
    if ($pos.node(d).type.name === 'textMessage' && $pos.node(d - 1).type.name === 'textThread') {
      const part = $pos.depth > d && $pos.node(d + 1).type.name === 'textSender' ? 'sender' : 'body';
      return { thread: $pos.node(d - 1), threadPos: $pos.before(d - 1), message: $pos.node(d), messagePos: $pos.before(d), part };
    }
  }
  return null;
}

function makeMessage(state: EditorState, side: ThreadSide, sender: string): PMNode {
  const n = state.schema.nodes;
  return n.textMessage.create({ side }, [n.textSender.create(null, sender ? state.schema.text(sender) : null), n.textBody.create()]);
}

function makeThread(state: EditorState, side: ThreadSide, sender: string): PMNode | null {
  const t = state.schema.nodes.textThread;
  return t ? t.create(null, [makeMessage(state, side, sender)]) : null;
}

/** New message after the current one: opposite side, and the sender last seen on that side. */
function addMessage(state: EditorState, ctx: ThreadCtx): Transaction {
  const side: ThreadSide = ctx.message.attrs.side === 'right' ? 'left' : 'right';
  let sender = '';
  for (let i = ctx.thread.childCount - 1; i >= 0; i--) {
    const m = ctx.thread.child(i);
    if (m.attrs.side === side && m.child(0).textContent) { sender = m.child(0).textContent; break; }
  }
  const at = ctx.messagePos + ctx.message.nodeSize;
  const tr = state.tr.insert(at, makeMessage(state, side, sender));
  // a known sender: straight to the body; otherwise ask for the name first
  const target = sender ? at + 1 + sender.length + 2 + 1 : at + 2;
  return tr.setSelection(TextSelection.create(tr.doc, target)).scrollIntoView();
}

function removeMessage(state: EditorState, ctx: ThreadCtx): Transaction {
  const tr = state.tr;
  if (ctx.thread.childCount === 1) {
    const end = ctx.threadPos + ctx.thread.nodeSize;
    tr.replaceWith(ctx.threadPos, end, state.schema.nodes.paragraph.create());
    return tr.setSelection(TextSelection.create(tr.doc, ctx.threadPos + 1)).scrollIntoView();
  }
  tr.delete(ctx.messagePos, ctx.messagePos + ctx.message.nodeSize);
  // land at the end of the previous message's body, or in the sender line of the new first message
  const landing = ctx.messagePos === ctx.threadPos + 1 ? ctx.messagePos + 2 : ctx.messagePos - 2;
  return tr.setSelection(TextSelection.near(tr.doc.resolve(landing), -1)).scrollIntoView();
}
