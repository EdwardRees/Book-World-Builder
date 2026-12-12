// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { TextSelection } from '@tiptap/pm/state';
import { ParagraphFormat, formatToStyle, FORMAT_KEYS, paraDefaultsVars, stripNullFormat } from './extensions/paragraphFormat';
import type { ParaFormat } from '$lib/types';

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

function make(content: object | string) {
  editor = new Editor({
    element: document.createElement('div'),
    content,
    extensions: [StarterKit.configure({ heading: { levels: [1, 2, 3] } }), ParagraphFormat]
  });
  return editor;
}
function press(ed: Editor, key: string) {
  const { view } = ed;
  const ev = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
  return !!view.someProp('handleKeyDown', (f) => f(view, ev));
}
/** Cursor at the end of the n-th top-level block. */
function endOf(ed: Editor, index: number) {
  let pos = 0;
  ed.state.doc.forEach((n, offset, i) => { if (i === index) pos = offset + n.nodeSize - 1; });
  ed.view.dispatch(ed.state.tr.setSelection(TextSelection.create(ed.state.doc, pos)));
}
const fmtOf = (ed: Editor, index: number) => {
  const a = ed.state.doc.child(index).attrs as Record<string, unknown>;
  return Object.fromEntries(FORMAT_KEYS.map((k) => [k, a[k]]));
};
const allNull = Object.fromEntries(FORMAT_KEYS.map((k) => [k, null]));
const p = (text: string, attrs?: object) => ({ type: 'paragraph', ...(attrs ? { attrs } : {}), content: [{ type: 'text', text }] });

describe('formatToStyle', () => {
  it('renders_attrs_as_css', () => {
    expect(formatToStyle({ indentFirst: 36 })).toBe('text-indent: 36pt');
    expect(formatToStyle({ align: 'justify' })).toBe('text-align: justify');
    expect(formatToStyle({ lineHeight: 1.5 })).toBe('line-height: 1.5');
    expect(formatToStyle({ spaceBefore: 6, spaceAfter: 12 })).toBe('margin-top: 6pt; margin-bottom: 12pt');
    expect(formatToStyle({ indentLeft: 18, indentRight: 9 })).toBe('margin-left: 18pt; margin-right: 9pt');
  });
  it('renders explicit neutral values (they opt out of the book default)', () => {
    expect(formatToStyle({ indentFirst: 0, lineHeight: 1, align: 'left' })).toBe('text-indent: 0pt; line-height: 1; text-align: left');
  });
  it('is empty when nothing is set', () => {
    expect(formatToStyle({})).toBe('');
    expect(formatToStyle({ indentFirst: undefined, align: undefined })).toBe('');
  });
});

describe('formatToStyle sanitising (values from stored JSON skip parseHTML)', () => {
  const bad = (f: object) => f as unknown as ParaFormat;
  it('ignores string values for every numeric key', () => {
    for (const k of ['indentFirst', 'indentLeft', 'indentRight', 'spaceBefore', 'spaceAfter', 'lineHeight']) {
      expect(formatToStyle(bad({ [k]: '0pt; background:url(https://x/y)', align: 'left' }))).toBe('text-align: left');
      expect(formatToStyle(bad({ [k]: '12' }))).toBe('');
    }
  });
  it('ignores align values outside the whitelist', () => {
    expect(formatToStyle(bad({ align: 'left; position:fixed;inset:0', indentFirst: 18 }))).toBe('text-indent: 18pt');
    expect(formatToStyle(bad({ align: 'start' }))).toBe('');
  });
  it('ignores NaN and Infinity', () => {
    expect(formatToStyle({ indentFirst: NaN, spaceAfter: Infinity, lineHeight: -Infinity })).toBe('');
  });
  it('clamps out-of-range numbers', () => {
    expect(formatToStyle({ indentFirst: -500, indentLeft: -5, spaceAfter: 9999, lineHeight: 0.1 }))
      .toBe('text-indent: -360pt; margin-left: 0pt; margin-bottom: 720pt; line-height: 0.5');
    expect(formatToStyle({ indentFirst: 800, lineHeight: 20 })).toBe('text-indent: 720pt; line-height: 10');
  });
  it('paraDefaultsVars drops injected values', () => {
    expect(paraDefaultsVars(bad({ indentFirst: '1pt; color:red', align: 'left;x:y', lineHeight: 1.5 }))).toBe('--para-line-height: 1.5');
  });
  it('renderHTML drops injected node attrs', () => {
    const ed = make({ type: 'doc', content: [p('One', { indentFirst: '0pt; background:red', align: 'left; position:fixed' })] });
    expect(ed.view.dom.querySelector('p')!.hasAttribute('style')).toBe(false);
  });
});

describe('stripNullFormat', () => {
  it('editing an old chapter saves paragraphs without attrs', () => {
    const ed = make({ type: 'doc', content: [p('One'), { type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text: 'H' }] }] });
    endOf(ed, 0);
    press(ed, 'Enter');
    const json = stripNullFormat(ed.getJSON());
    expect(json.content!.map((n) => n.attrs)).toEqual([undefined, undefined, { level: 2 }, undefined]); // the last is StarterKit's trailing paragraph
    expect(JSON.stringify(json)).not.toContain('null');
  });
  it('keeps set values only', () => {
    const ed = make({ type: 'doc', content: [p('One', { indentFirst: 36 })] });
    const json = stripNullFormat(ed.getJSON());
    expect(json.content![0].attrs).toEqual({ indentFirst: 36 });
    ed.destroy();
    expect(stripNullFormat(make(json).getJSON()).content![0].attrs).toEqual({ indentFirst: 36 });
  });
  it('reaches nested paragraphs and leaves other nodes alone', () => {
    const json = stripNullFormat({ type: 'doc', content: [
      { type: 'blockquote', content: [{ type: 'paragraph', attrs: { indentFirst: null, align: 'right' } }] },
      { type: 'sceneBreak', attrs: { style: 'default', assetId: null } }
    ] });
    expect(json.content![0].content![0].attrs).toEqual({ align: 'right' });
    expect(json.content![1].attrs).toEqual({ style: 'default', assetId: null });
  });
});

describe('paraDefaultsVars', () => {
  it('maps the book default to CSS variables, empty when unset', () => {
    expect(paraDefaultsVars(null)).toBe('');
    expect(paraDefaultsVars({})).toBe('');
    expect(paraDefaultsVars({ indentFirst: 18, spaceAfter: 0, lineHeight: 1.5, align: 'justify' }))
      .toBe('--para-indent-first: 18pt; --para-space-after: 0pt; --para-line-height: 1.5; --para-align: justify');
  });
});

describe('ParagraphFormat extension', () => {
  it('renders_attrs_as_css in the editor DOM and HTML', () => {
    const ed = make({ type: 'doc', content: [p('One', { indentFirst: 36, align: 'justify', spaceAfter: 12 })] });
    const el = ed.view.dom.querySelector('p')!;
    expect(el.style.textIndent).toBe('36pt');
    expect(el.style.textAlign).toBe('justify');
    expect(el.style.marginBottom).toBe('12pt');
    expect(ed.getHTML()).toContain('text-indent: 36pt');
  });

  it('heading attrs render too', () => {
    const ed = make({ type: 'doc', content: [{ type: 'heading', attrs: { level: 2, align: 'center', spaceBefore: 24 }, content: [{ type: 'text', text: 'H' }] }] });
    const el = ed.view.dom.querySelector('h2')!;
    expect(el.style.textAlign).toBe('center');
    expect(el.style.marginTop).toBe('24pt');
  });

  it('parses_html_back', () => {
    const fmt = { indentFirst: 36, indentLeft: 18, indentRight: 9, spaceBefore: 6, spaceAfter: 12, lineHeight: 1.5, align: 'justify' };
    const ed = make({ type: 'doc', content: [p('One', fmt), p('Two', { indentFirst: 0 })] });
    const html = ed.getHTML();
    ed.destroy();
    const ed2 = make(html);
    expect(fmtOf(ed2, 0)).toEqual(fmt);
    expect(fmtOf(ed2, 1)).toEqual({ ...allNull, indentFirst: 0 });
  });

  it('parses pasted styles: px converts to pt, unknown units and aligns are ignored', () => {
    const ed = make('<p style="text-indent: 48px; margin-left: 2em; text-align: start">x</p>');
    expect(fmtOf(ed, 0)).toEqual({ ...allNull, indentFirst: 36 });
  });

  it('unset_attrs_render_no_style', () => {
    const ed = make({ type: 'doc', content: [p('One')] });
    expect(ed.view.dom.querySelector('p')!.hasAttribute('style')).toBe(false);
    expect(ed.getHTML()).toBe('<p>One</p>');
  });

  it('enter_copies_format_to_the_new_paragraph', () => {
    const fmt = { indentFirst: 36, spaceAfter: 12, lineHeight: 1.5, align: 'justify' };
    const ed = make({ type: 'doc', content: [p('One', fmt)] });
    endOf(ed, 0);
    expect(press(ed, 'Enter')).toBe(true);
    expect(ed.state.doc.childCount).toBe(2);
    expect(fmtOf(ed, 1)).toEqual({ ...allNull, ...fmt });
  });

  it('old_doc_without_attrs_unchanged (Enter adds no format)', () => {
    const ed = make({ type: 'doc', content: [p('One'), p('Two')] });
    expect(ed.getHTML()).toBe('<p>One</p><p>Two</p>');
    endOf(ed, 0);
    press(ed, 'Enter');
    expect(ed.state.doc.childCount).toBe(3);
    for (let i = 0; i < 3; i++) expect(fmtOf(ed, i)).toEqual(allNull);
    expect(ed.getHTML()).not.toContain('style');
  });

  it('Enter at the end of a heading gives a paragraph without the heading format', () => {
    const ed = make({ type: 'doc', content: [{ type: 'heading', attrs: { level: 2, align: 'center', spaceAfter: 24 }, content: [{ type: 'text', text: 'Title' }] }] });
    endOf(ed, 0);
    press(ed, 'Enter');
    expect(ed.state.doc.child(1).type.name).toBe('paragraph');
    expect(fmtOf(ed, 1)).toEqual(allNull);
  });

  it('setParagraphFormat_applies_to_selected_blocks', () => {
    const ed = make({ type: 'doc', content: [p('One', { spaceBefore: 6 }), { type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text: 'H' }] }, p('Three')] });
    // select from inside the first paragraph to inside the heading
    ed.view.dispatch(ed.state.tr.setSelection(TextSelection.create(ed.state.doc, 2, 7)));
    expect(ed.commands.setParagraphFormat({ indentFirst: 18, align: 'right' })).toBe(true);
    expect(fmtOf(ed, 0)).toEqual({ ...allNull, indentFirst: 18, align: 'right' }); // spaceBefore cleared: missing fields clear
    expect(fmtOf(ed, 1)).toEqual({ ...allNull, indentFirst: 18, align: 'right' });
    expect(fmtOf(ed, 2)).toEqual(allNull);
    expect(ed.state.doc.child(1).attrs.level).toBe(2);
  });

  it('updateParagraphFormat_merges_the_patch_onto_each_selected_block', () => {
    const ed = make({ type: 'doc', content: [p('One', { spaceAfter: 0 }), p('Two', { spaceAfter: 12, indentFirst: 9 }), p('Three', { spaceAfter: 24 })] });
    ed.view.dispatch(ed.state.tr.setSelection(TextSelection.create(ed.state.doc, 2, ed.state.doc.content.size - 2)));
    expect(ed.commands.updateParagraphFormat({ align: 'center' })).toBe(true);
    expect([0, 1, 2].map((i) => fmtOf(ed, i).spaceAfter)).toEqual([0, 12, 24]);
    expect([0, 1, 2].map((i) => fmtOf(ed, i).align)).toEqual(['center', 'center', 'center']);
    expect(fmtOf(ed, 1).indentFirst).toBe(9);
    expect(ed.commands.updateParagraphFormat({ spaceAfter: null })).toBe(true);
    expect([0, 1, 2].map((i) => fmtOf(ed, i).spaceAfter)).toEqual([null, null, null]);
    expect(fmtOf(ed, 1).indentFirst).toBe(9);
    expect(fmtOf(ed, 2).align).toBe('center');
  });
  it('updateParagraphFormat_clamps_and_drops_invalid_values', () => {
    const ed = make({ type: 'doc', content: [p('One', { indentLeft: 5 })] });
    ed.commands.updateParagraphFormat({ indentFirst: 99999, indentLeft: Infinity, align: 'bogus' });
    expect(fmtOf(ed, 0)).toMatchObject({ indentFirst: 720, indentLeft: null, align: null });
  });
});
