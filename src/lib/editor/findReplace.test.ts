// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { FindReplace, findKey, MAX_HIGHLIGHTS } from './extensions/findReplace';
import { DEFAULT_FIND_OPTIONS } from '$lib/findReplace';
import { lockEditor, unlockEditor } from '$lib/findBarState.svelte';

beforeAll(() => {
  const rect = { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON() {} };
  Range.prototype.getBoundingClientRect = () => rect as DOMRect;
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
});
let editor: Editor | undefined;
afterEach(() => { editor?.destroy(); });

const doc = { type: 'doc', content: [
  { type: 'paragraph', content: [{ type: 'text', text: 'The cat sat. Cat!' }] },
  { type: 'paragraph', content: [{ type: 'text', text: 'A cat.' }] }
] };

function make(content: object = doc) {
  editor = new Editor({ element: document.createElement('div'), content, extensions: [StarterKit, FindReplace] });
  return { ed: editor, api: editor.storage.findReplace.api!, view: editor.view };
}
const ranges = (ed: Editor) => ed.storage.findReplace.api!.state(ed.view).matches.map((m: { from: number; to: number }) => [m.from, m.to]);
const decoClasses = (ed: Editor) => (findKey.getState(ed.state)!.decos.find() as unknown as { type: { attrs: { class: string } } }[]).map((d) => d.type.attrs.class);

describe('find/replace extension', () => {
  it('finds matches across paragraphs at exact positions', () => {
    const { ed, api, view } = make();
    api.set(view, { query: 'cat' });
    expect(ranges(ed)).toEqual([[5, 8], [14, 17], [22, 25]]);
    expect(decoClasses(ed).filter((c) => c.includes('find-match'))).toHaveLength(3);
    expect(decoClasses(ed).filter((c) => c.includes('find-current'))).toHaveLength(1);
  });

  it('case and whole-word options change the match set', () => {
    const { ed, api, view } = make({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'cat concat Cat cat' }] }] });
    api.set(view, { query: 'cat' });
    expect(ranges(ed)).toHaveLength(4);
    api.set(view, { options: { ...DEFAULT_FIND_OPTIONS, caseSensitive: true } });
    expect(ranges(ed)).toHaveLength(3);
    api.set(view, { options: { caseSensitive: false, wholeWord: true } });
    expect(ranges(ed)).toHaveLength(3);
    api.set(view, { options: { caseSensitive: true, wholeWord: true } });
    expect(ranges(ed)).toEqual([[1, 4], [16, 19]]);
  });

  it('goTo selects a given match', () => {
    const { ed, api, view } = make();
    api.set(view, { query: 'cat' });
    api.goTo(view, 2);
    expect(api.state(view).current).toBe(2);
    expect([ed.state.selection.from, ed.state.selection.to]).toEqual([22, 25]);
    api.goTo(view, 9);
    expect(api.state(view).current).toBe(2);
  });

  it('next and prev wrap, update current and select the match', () => {
    const { ed, api, view } = make();
    api.set(view, { query: 'cat' });
    expect(api.state(view).current).toBe(0);
    api.next(view);
    expect(api.state(view).current).toBe(1);
    expect([ed.state.selection.from, ed.state.selection.to]).toEqual([14, 17]);
    api.next(view); api.next(view);
    expect(api.state(view).current).toBe(0);
    api.prev(view);
    expect(api.state(view).current).toBe(2);
    expect([ed.state.selection.from, ed.state.selection.to]).toEqual([22, 25]);
  });

  it('replaceCurrent keeps marks, advances, and shifts later matches', () => {
    const { ed, api, view } = make({ type: 'doc', content: [{ type: 'paragraph', content: [
      { type: 'text', text: 'a ' }, { type: 'text', text: 'cat', marks: [{ type: 'bold' }] }, { type: 'text', text: ' and cat' }
    ] }] });
    api.set(view, { query: 'cat', replacement: 'tiger' });
    expect(ranges(ed)).toEqual([[3, 6], [11, 14]]);
    api.replaceCurrent(view);
    expect(ed.getHTML()).toContain('<strong>tiger</strong>');
    expect(ed.getText()).toBe('a tiger and cat');
    expect(ranges(ed)).toEqual([[13, 16]]);
    expect(api.state(view).current).toBe(0);
    api.replaceCurrent(view);
    expect(ed.getText()).toBe('a tiger and tiger');
    expect(ranges(ed)).toEqual([]);
  });

  it('replaceCurrent with a replacement containing the query does not rematch its own output', () => {
    const { ed, api, view } = make();
    api.set(view, { query: 'cat', replacement: 'cats' });
    api.replaceCurrent(view);
    expect(ed.state.doc.textBetween(1, 19)).toBe('The cats sat. Cat!');
    expect(api.state(view).matches[api.state(view).current].from).toBe(15);
  });

  it('replaceAll is one undo step, returns the count, and does not loop', () => {
    const { ed, api, view } = make();
    api.set(view, { query: 'cat', replacement: 'cats' });
    expect(api.replaceAll(view)).toBe(3);
    expect(ed.getText({ blockSeparator: '|' })).toBe('The cats sat. cats!|A cats.');
    ed.commands.undo();
    expect(ed.getText({ blockSeparator: '|' })).toBe('The cat sat. Cat!|A cat.');
  });

  it('replaceAll with an empty replacement deletes; an identical replacement is skipped and uncounted', () => {
    const { ed, api, view } = make();
    api.set(view, { query: 'cat', replacement: '' });
    expect(api.replaceAll(view)).toBe(3);
    expect(ed.getText({ blockSeparator: '|' })).toBe('The  sat. !|A .');
    ed.commands.undo();
    api.set(view, { query: 'cat', replacement: 'cat', options: { caseSensitive: false, wholeWord: false } });
    expect(api.replaceAll(view)).toBe(1); // 'Cat' differs from 'cat'; two exact 'cat' skipped
    expect(ed.getText({ blockSeparator: '|' })).toBe('The cat sat. cat!|A cat.');
  });

  it('decorations never appear in HTML or JSON, and an empty query clears them', () => {
    const { ed, api, view } = make();
    const before = ed.getJSON();
    api.set(view, { query: 'cat' });
    expect(ed.getHTML()).not.toContain('find-');
    expect(ed.getJSON()).toEqual(before);
    api.set(view, { query: '' });
    expect(ranges(ed)).toEqual([]);
    expect(decoClasses(ed)).toEqual([]);
  });

  it('typing recomputes matches', () => {
    const { ed, api, view } = make();
    api.set(view, { query: 'cat' });
    ed.commands.insertContentAt(ed.state.doc.content.size - 1, ' cat');
    expect(ranges(ed)).toHaveLength(4);
  });

  it('clear removes decorations and the query', () => {
    const { ed, api, view } = make();
    api.set(view, { query: 'cat' });
    api.clear(view);
    expect(decoClasses(ed)).toEqual([]);
    expect(api.state(view).query).toBe('');
  });

  it('decoration-only transactions are not added to history', () => {
    const { ed, api, view } = make();
    api.set(view, { query: 'cat' });
    api.next(view);
    expect(ed.can().undo()).toBe(false);
  });

  it('rejects document changes while the Find bar holds a lock, but still moves between matches', () => {
    const { ed, api, view } = make();
    api.set(view, { query: 'cat', replacement: 'dog' });
    lockEditor(ed, 'scanning');
    ed.commands.setTextSelection({ from: 5, to: 8 });
    ed.commands.toggleBold();
    ed.commands.insertContent('x');
    api.replaceAll(view);
    expect(ed.getText({ blockSeparator: '|' })).toBe('The cat sat. Cat!|A cat.');
    expect(ed.getHTML()).not.toContain('<strong>');
    api.next(view);
    expect(api.state(view).current).toBe(1);
    unlockEditor(ed);
    ed.commands.insertContentAt(1, 'x');
    expect(ed.getText({ blockSeparator: '|' })).toBe('xThe cat sat. Cat!|A cat.');
  });

  it('typing with no query leaves the find state untouched (no rescan)', () => {
    const { ed } = make();
    const before = findKey.getState(ed.state);
    ed.commands.insertContentAt(1, 'cat ');
    expect(findKey.getState(ed.state)).toBe(before);
  });

  it(`highlights at most ${MAX_HIGHLIGHTS} matches, always including the current one, but finds them all`, () => {
    const n = MAX_HIGHLIGHTS + 500;
    const { ed, api, view } = make({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'cat '.repeat(n) }] }] });
    api.set(view, { query: 'cat' });
    expect(api.state(view).matches).toHaveLength(n);
    expect(decoClasses(ed)).toHaveLength(MAX_HIGHLIGHTS);
    api.goTo(view, n - 1);
    expect(decoClasses(ed)).toHaveLength(MAX_HIGHLIGHTS);
    const current = (findKey.getState(ed.state)!.decos.find() as unknown as { from: number; type: { attrs: { class: string } } }[]).filter((d) => d.type.attrs.class.includes('find-current'));
    expect(current.map((d) => d.from)).toEqual([api.state(view).matches[n - 1].from]);
  });

  it('undo after typing then Replace all undoes only the replace, keeping the typing', () => {
    const { ed, api, view } = make();
    api.set(view, { query: 'cat', replacement: 'dog' });
    ed.commands.insertContentAt(ed.state.doc.content.size - 1, ' cat'); // right next to a match, within the grouping delay
    expect(api.replaceAll(view)).toBe(4);
    ed.commands.undo();
    expect(ed.getText({ blockSeparator: '|' })).toBe('The cat sat. Cat!|A cat. cat');
  });

  it('undo after typing then Replace undoes only that replace', () => {
    const { ed, api, view } = make();
    api.set(view, { query: 'cat', replacement: 'dog' });
    ed.commands.insertContentAt(ed.state.doc.content.size - 1, ' cat');
    api.goTo(view, 3);
    api.replaceCurrent(view);
    expect(ed.getText({ blockSeparator: '|' })).toBe('The cat sat. Cat!|A cat. dog');
    ed.commands.undo();
    expect(ed.getText({ blockSeparator: '|' })).toBe('The cat sat. Cat!|A cat. cat');
  });
});
