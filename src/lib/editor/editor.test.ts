// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { Indent } from './extensions/indent';
import { SmallCaps } from './extensions/smallCaps';
import { SceneBreak } from './extensions/sceneBreak';
import { ProtectedTypography } from './extensions/protectedTypography';

// jsdom has no layout; ProseMirror's scrollIntoView / coordsAtPos need these.
beforeAll(() => {
  const rect = { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON() {} };
  const empty = Object.assign([] as unknown[], { item: () => null });
  Range.prototype.getBoundingClientRect = () => rect as DOMRect;
  Range.prototype.getClientRects = () => empty as unknown as DOMRectList;
  Element.prototype.scrollIntoView = () => {};
});

let editor: Editor | undefined;
afterEach(() => { editor?.destroy(); editor = undefined; });

function make(opts: { content?: object; terms?: string[]; tabIndent?: boolean } = {}) {
  const terms = opts.terms ?? [];
  editor = new Editor({
    element: document.createElement('div'),
    content: opts.content ?? { type: 'doc', content: [{ type: 'paragraph' }] },
    extensions: [
      StarterKit.configure({ heading: { levels: [1, 2, 3] } }),
      ProtectedTypography.configure({ getProtectedTerms: () => terms }),
      SmallCaps,
      SceneBreak,
      Indent.configure({ enabled: () => opts.tabIndent ?? true })
    ]
  });
  return editor;
}

/** Types text the way the browser does: through ProseMirror's handleTextInput (so input rules run). */
function type(ed: Editor, text: string) {
  const { view } = ed;
  for (const ch of text) {
    const { from, to } = view.state.selection;
    const handled = view.someProp('handleTextInput', (f) => f(view, from, to, ch, () => view.state.tr.insertText(ch, from, to)));
    if (!handled) view.dispatch(view.state.tr.insertText(ch, from, to));
  }
}
function press(ed: Editor, key: string, mods: { shift?: boolean; alt?: boolean } = {}) {
  const { view } = ed;
  const ev = new KeyboardEvent('keydown', { key, shiftKey: !!mods.shift, altKey: !!mods.alt, bubbles: true, cancelable: true });
  return !!view.someProp('handleKeyDown', (f) => f(view, ev));
}
const para = (t: string) => ({ type: 'paragraph', content: [{ type: 'text', text: t }] });
const blockTexts = (ed: Editor) => ed.state.doc.children.map((n) => n.textContent);
/** Block type names, ignoring the empty paragraph StarterKit's trailing-node rule appends after lists/quotes. */
const types = (ed: Editor) => {
  const kids = ed.state.doc.children;
  const last = kids[kids.length - 1];
  const trimmed = kids.length > 1 && last.type.name === 'paragraph' && last.content.size === 0 ? kids.slice(0, -1) : kids;
  return trimmed.map((n) => n.type.name);
};
const posOf = (ed: Editor, text: string) => {
  let found = -1;
  ed.state.doc.descendants((n, pos) => { if (found < 0 && n.isText && n.text === text) found = pos + 1; });
  return found;
};

describe('markdown input rules (IDEA 4.3)', () => {
  it('"- " and "* " start a bullet list', () => {
    for (const marker of ['- ', '* ']) {
      const ed = make();
      type(ed, marker + 'item');
      expect(types(ed)).toEqual(['bulletList']);
      expect(ed.state.doc.textContent).toBe('item');
      ed.destroy();
    }
  });
  it('"1. " starts an ordered list', () => {
    const ed = make();
    type(ed, '1. first');
    expect(types(ed)).toEqual(['orderedList']);
  });
  it('"# " starts a heading and "> " a quote', () => {
    let ed = make();
    type(ed, '## Title');
    expect(ed.state.doc.firstChild?.type.name).toBe('heading');
    expect(ed.state.doc.firstChild?.attrs.level).toBe(2);
    ed.destroy();
    ed = make();
    type(ed, '> said');
    expect(types(ed)).toEqual(['blockquote']);
  });
  it('**bold** and _italic_ become marks', () => {
    const ed = make();
    type(ed, 'a **bold** and _ital_ b');
    const marks: Record<string, string[]> = {};
    ed.state.doc.descendants((n) => { if (n.isText) marks[n.text!] = n.marks.map((m) => m.type.name); });
    expect(marks['bold']).toEqual(['bold']);
    expect(marks['ital']).toEqual(['italic']);
    expect(ed.getText()).toBe('a bold and ital b');
  });
});

describe('Tab behavior (IDEA 4.3)', () => {
  const list = { type: 'doc', content: [{ type: 'bulletList', content: [
    { type: 'listItem', content: [para('one')] },
    { type: 'listItem', content: [para('two')] }
  ] }] };

  function inSecondItem(ed: Editor) {
    ed.commands.setTextSelection(posOf(ed, 'two'));
  }
  it('Tab nests a list item and Shift-Tab lifts it back', () => {
    const ed = make({ content: list });
    inSecondItem(ed);
    expect(press(ed, 'Tab')).toBe(true);
    expect(ed.getJSON().content![0].content).toHaveLength(1); // "two" now lives inside "one"
    expect(JSON.stringify(ed.getJSON())).toContain('"bulletList"');
    expect((ed.getJSON() as { content: any[] }).content[0].content[0].content).toHaveLength(2);
    expect(press(ed, 'Tab', { shift: true })).toBe(true);
    expect(ed.getJSON().content![0].content).toHaveLength(2);
  });

  it('Tab outside a list inserts an indent', () => {
    const ed = make({ content: { type: 'doc', content: [para('Hello')] } });
    ed.commands.setTextSelection(1);
    expect(press(ed, 'Tab')).toBe(true);
    expect(blockTexts(ed)[0]).toBe(' Hello');
  });

  it('Shift-Tab outside a list removes one indent from the paragraph start', () => {
    const ed = make({ content: { type: 'doc', content: [para('\u2003\u2003Hello')] } });
    ed.commands.setTextSelection(5);
    expect(press(ed, 'Tab', { shift: true })).toBe(true);
    expect(blockTexts(ed)[0]).toBe('\u2003Hello');
    press(ed, 'Tab', { shift: true });
    press(ed, 'Tab', { shift: true }); // nothing left to remove
    expect(blockTexts(ed)[0]).toBe('Hello');
  });

  it('Esc then Tab is not captured (focus can leave); typing re-engages indent', () => {
    const ed = make({ content: { type: 'doc', content: [para('Hello')] } });
    ed.commands.setTextSelection(1);
    press(ed, 'Escape');
    expect(press(ed, 'Tab')).toBe(false);
    expect(press(ed, 'Tab', { shift: true })).toBe(true); // the escape flag was consumed by the Tab above
    press(ed, 'Escape');
    type(ed, 'x'); // typing -> onUpdate resets the flag
    expect(press(ed, 'Tab')).toBe(true);
  });

  it('Tab is never captured when the setting is off', () => {
    const ed = make({ tabIndent: false, content: { type: 'doc', content: [para('Hello')] } });
    expect(press(ed, 'Tab')).toBe(false);
    expect(press(ed, 'Tab', { shift: true })).toBe(false);
    expect(blockTexts(ed)[0]).toBe('Hello');
  });
});

describe('Alt+Up / Alt+Down move blocks (IDEA 4.2)', () => {
  const three = { type: 'doc', content: [para('A'), para('B'), para('C')] };

  it('moves the block holding the cursor and keeps the cursor in it', () => {
    const ed = make({ content: three });
    ed.commands.setTextSelection(4); // inside "B"
    expect(press(ed, 'ArrowUp', { alt: true })).toBe(true);
    expect(blockTexts(ed)).toEqual(['B', 'A', 'C']);
    expect(ed.state.selection.$from.parent.textContent).toBe('B');
    expect(press(ed, 'ArrowDown', { alt: true })).toBe(true);
    expect(press(ed, 'ArrowDown', { alt: true })).toBe(true);
    expect(blockTexts(ed)).toEqual(['A', 'C', 'B']);
    expect(ed.state.selection.$from.parent.textContent).toBe('B');
  });

  it('is a no-op (but handled) at the ends and moves whole lists as one block', () => {
    const ed = make({ content: three });
    ed.commands.setTextSelection(1);
    expect(press(ed, 'ArrowUp', { alt: true })).toBe(true);
    expect(blockTexts(ed)).toEqual(['A', 'B', 'C']);
    const withList = { type: 'doc', content: [para('Intro'), { type: 'bulletList', content: [
      { type: 'listItem', content: [para('x')] }, { type: 'listItem', content: [para('y')] }] }] };
    const e2 = make({ content: withList });
    e2.commands.setTextSelection(posOf(e2, 'y'));
    press(e2, 'ArrowUp', { alt: true });
    expect(types(e2)).toEqual(['bulletList', 'paragraph']);
    expect(e2.state.doc.firstChild!.childCount).toBe(2);
  });

  it('produces an update transaction so the chapter autosaves', () => {
    const ed = make({ content: three });
    let updates = 0;
    ed.on('update', () => updates++);
    ed.commands.setTextSelection(4);
    press(ed, 'ArrowDown', { alt: true });
    expect(updates).toBe(1);
  });
});

describe('protected typography', () => {
  it('curls quotes normally', () => {
    const ed = make();
    type(ed, 'He said "hi" and it\'s ok... fine -- yes');
    expect(ed.getText()).toBe('He said “hi” and it’s ok… fine — yes');
  });
  it('keeps straight characters inside protected terms', () => {
    const ed = make({ terms: ["D'Arcy", 'Al--Mira'] });
    type(ed, "D'Arcy said it's Al--Mira's -- right");
    expect(ed.getText()).toBe("D'Arcy said it’s Al--Mira’s — right");
  });
});
