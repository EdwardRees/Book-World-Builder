// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { Letter } from './extensions/letter';
import { TextThreadBlock } from './extensions/textThread';
import { findDocMatches } from './extensions/mentions';
import { docWords } from './extensions/spellcheck';
import { Matcher } from '$lib/mentions';

beforeAll(() => {
  const rect = { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON() {} };
  const empty = Object.assign([] as unknown[], { item: () => null });
  Range.prototype.getBoundingClientRect = () => rect as DOMRect;
  Range.prototype.getClientRects = () => empty as unknown as DOMRectList;
  Element.prototype.scrollIntoView = () => {};
});

let editor: Editor | undefined;
afterEach(() => { editor?.destroy(); editor = undefined; });

const t = (text: string) => ({ type: 'text', text });
const para = (s: string) => ({ type: 'paragraph', content: [t(s)] });
const msg = (side: string, who: string, body: string) => ({
  type: 'textMessage', attrs: { side },
  content: [{ type: 'textSender', content: who ? [t(who)] : [] }, { type: 'textBody', content: body ? [t(body)] : [] }]
});

function make(content: object = { type: 'doc', content: [{ type: 'paragraph' }] }) {
  editor = new Editor({
    element: document.createElement('div'),
    content,
    extensions: [StarterKit.configure({ heading: { levels: [1, 2, 3] } }), Letter, ...TextThreadBlock]
  });
  return editor;
}
function key(ed: Editor, k: string) {
  const ev = new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true });
  return !!ed.view.someProp('handleKeyDown', (f) => f(ed.view, ev));
}
function typeText(ed: Editor, s: string) {
  const { from, to } = ed.state.selection;
  ed.view.dispatch(ed.state.tr.insertText(s, from, to));
}
/** The document JSON without the empty paragraph StarterKit's trailing-node rule appends after a block. */
const json = (ed: Editor) => {
  const d = ed.getJSON();
  const last = d.content![d.content!.length - 1];
  return d.content!.length > 1 && last.type === 'paragraph' && !last.content ? { ...d, content: d.content!.slice(0, -1) } : d;
};
type J = { type?: string; attrs?: Record<string, any>; content?: J[]; text?: string };
const thread = (ed: Editor) => (ed.getJSON() as J).content!.find((n) => n.type === 'textThread')!;
const summary = (ed: Editor) =>
  thread(ed).content!.map((m) => [m.attrs!.side, m.content![0].content?.[0]?.text ?? '', m.content![1].content?.[0]?.text ?? '']);

const letterDoc = { type: 'doc', content: [para('Before'), { type: 'letter', content: [para('Dear Mara,'), para('Yours, J.')] }, para('After')] };
const threadDoc = { type: 'doc', content: [{ type: 'textThread', content: [msg('left', 'Mara', 'On my way'), msg('right', 'Jonas', 'Ok')] }] };

describe('letter', () => {
  it('keeps its paragraphs in the JSON and parses back from its HTML', () => {
    const ed = make(letterDoc);
    expect(json(ed)).toEqual(letterDoc);
    const html = ed.getHTML();
    expect(html).toContain('<div data-letter="" class="letter" role="group" aria-label="Letter"><p>Dear Mara,</p>');
    ed.commands.setContent(html);
    expect(json(ed)).toEqual(letterDoc);
  });

  it('wraps the current paragraph, and Enter on an empty last paragraph leaves the letter', () => {
    const ed = make({ type: 'doc', content: [para('Dear Mara,')] });
    ed.commands.setTextSelection(3);
    expect(ed.commands.insertLetter()).toBe(true);
    expect(ed.getJSON().content![0].type).toBe('letter');
    ed.commands.setTextSelection(ed.state.doc.firstChild!.nodeSize - 2);
    key(ed, 'Enter'); // new paragraph inside the letter
    expect(ed.state.doc.firstChild!.childCount).toBe(2);
    key(ed, 'Enter'); // empty last paragraph: out
    const kids = ed.state.doc.children.map((n) => n.type.name);
    expect(kids.slice(0, 2)).toEqual(['letter', 'paragraph']);
    expect(ed.state.doc.firstChild!.childCount).toBe(1);
    expect(ed.state.selection.$from.node(1).type.name).toBe('paragraph');
  });

  it('inserts an empty letter in an empty document and takes inline marks', () => {
    const ed = make();
    ed.commands.insertLetter();
    expect(ed.getJSON().content![0].type).toBe('letter');
    typeText(ed, 'Hi');
    ed.chain().selectAll().toggleBold().run();
    expect(ed.getHTML()).toContain('<strong>Hi</strong>');
  });
});

describe('text thread', () => {
  it('round-trips through JSON and HTML', () => {
    const ed = make(threadDoc);
    expect(json(ed)).toEqual(threadDoc);
    const html = ed.getHTML();
    expect(html).toContain('data-text-thread');
    expect(html).toContain('data-side="right"');
    ed.commands.setContent(html);
    expect(json(ed)).toEqual(threadDoc);
  });

  it('inserts with the cursor in the sender line, and Enter walks sender -> body -> next message', () => {
    const ed = make();
    expect(ed.commands.insertTextThread()).toBe(true);
    expect(ed.state.selection.$from.parent.type.name).toBe('textSender');
    typeText(ed, 'Mara');
    key(ed, 'Enter');
    expect(ed.state.selection.$from.parent.type.name).toBe('textBody');
    typeText(ed, 'Hi');
    key(ed, 'Enter'); // new message: opposite side, nobody known on it yet -> sender line
    expect(ed.state.selection.$from.parent.type.name).toBe('textSender');
    typeText(ed, 'Jonas');
    key(ed, 'Enter');
    typeText(ed, 'Hello');
    key(ed, 'Enter'); // back to the left side: Mara is reused and the cursor goes to the body
    expect(ed.state.selection.$from.parent.type.name).toBe('textBody');
    typeText(ed, 'Bye');
    expect(summary(ed)).toEqual([['left', 'Mara', 'Hi'], ['right', 'Jonas', 'Hello'], ['left', 'Mara', 'Bye']]);
  });

  it('switches side and removes messages from the keyboard', () => {
    const ed = make(threadDoc);
    ed.commands.setTextSelection(4); // inside the first sender
    expect(ed.commands.switchThreadSide()).toBe(true);
    expect(summary(ed)[0][0]).toBe('right');
    expect(ed.commands.removeThreadMessage()).toBe(true);
    expect(summary(ed)).toEqual([['right', 'Jonas', 'Ok']]);
    // the cursor is in the lone message's sender; Enter -> body, Enter -> a new left message with no known sender
    key(ed, 'Enter');
    key(ed, 'Enter');
    expect(summary(ed).length).toBe(2);
    expect(ed.state.selection.$from.parent.type.name).toBe('textSender');
    // removing the last remaining message removes the thread
    ed.commands.removeThreadMessage();
    ed.commands.removeThreadMessage();
    expect(ed.state.doc.children.some((n) => n.type.name === 'textThread')).toBe(false);
  });

  it('Backspace in an empty body removes the message; Enter on an empty body leaves the thread', () => {
    const ed = make({ type: 'doc', content: [{ type: 'textThread', content: [msg('left', 'Mara', 'Hi'), msg('right', 'Jonas', '')] }] });
    // cursor into Jonas's empty body
    let bodyPos = -1;
    ed.state.doc.descendants((n, pos) => { if (n.type.name === 'textBody' && !n.content.size) bodyPos = pos + 1; });
    ed.commands.setTextSelection(bodyPos);
    key(ed, 'Backspace');
    expect(summary(ed)).toEqual([['left', 'Mara', 'Hi']]);
    expect(ed.state.selection.$from.parent.type.name).toBe('textBody');
    expect(ed.state.selection.$from.parent.textContent).toBe('Hi');
    key(ed, 'Enter'); // new empty message
    key(ed, 'Enter'); // sender -> body
    key(ed, 'Enter'); // empty body: out of the thread
    expect(summary(ed).length).toBe(1);
    expect(ed.state.selection.$from.node(1).type.name).toBe('paragraph');
  });

  it('Backspace at the start of a sender never merges lines out of the message', () => {
    const ed = make(threadDoc);
    ed.commands.setTextSelection(3);
    key(ed, 'Backspace');
    expect(json(ed)).toEqual(threadDoc);
  });
});

describe('text inside custom blocks is seen by the text features', () => {
  const doc = {
    type: 'doc',
    content: [
      { type: 'letter', content: [para('Dear Mara Quillon,')] },
      { type: 'textThread', content: [msg('left', 'Jonas', 'Mara is lost')] }
    ]
  };
  it('mention scanning finds names in letters, senders and bodies', () => {
    const ed = make(doc);
    const matcher = new Matcher([{ entryId: 'm', alias: 'Mara', caseSensitive: false, ambiguous: false }, { entryId: 'j', alias: 'Jonas', caseSensitive: false, ambiguous: false }]);
    const found = findDocMatches(ed.state.doc, matcher).map((d) => ed.state.doc.textBetween(d.from, d.to));
    expect(found).toEqual(['Mara', 'Jonas', 'Mara']);
  });
  it('spell-check collects the words', () => {
    const ed = make(doc);
    expect(docWords(ed.state.doc).map((w) => w.word)).toEqual(['Dear', 'Mara', 'Quillon', 'Jonas', 'Mara', 'is', 'lost']);
  });
});
