// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { WikiLink, findOpenLink, type SuggestUi } from './extensions/wikilink';
import { extractLinks } from '$lib/wiki/links';
import type { WikiTarget } from '$lib/wiki/suggest';

beforeAll(() => {
  const rect = { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON() {} };
  const empty = Object.assign([] as unknown[], { item: () => null });
  Range.prototype.getBoundingClientRect = () => rect as DOMRect;
  Range.prototype.getClientRects = () => empty as unknown as DOMRectList;
  Element.prototype.scrollIntoView = () => {};
  // jsdom can't lay out text, so ProseMirror's caret coordinates are stubbed
  (document as unknown as { elementFromPoint: () => null }).elementFromPoint = () => null;
});

let editor: Editor | undefined;
afterEach(() => { editor?.destroy(); editor = undefined; });

const targets: WikiTarget[] = [
  { entryId: 'mira', name: 'Mira Cole', text: 'Mira Cole', type: 'character' },
  { entryId: 'mira', name: 'Mira Cole', text: 'the Ferrywoman', type: 'character' },
  { entryId: 'harbour', name: 'Old Harbour', text: 'Old Harbour', type: 'place' }
];

function make(opts: { enabled?: boolean; content?: object } = {}) {
  const ui: { last: SuggestUi | null } = { last: null };
  editor = new Editor({
    element: document.createElement('div'),
    content: opts.content ?? { type: 'doc', content: [{ type: 'paragraph' }] },
    extensions: [
      StarterKit.configure({ heading: { levels: [1, 2, 3] } }),
      WikiLink.configure({ enabled: () => opts.enabled ?? true, getTargets: () => targets, onSuggest: (u) => (ui.last = u), listId: 'wl' })
    ]
  });
  // coordsAtPos needs layout; return a fixed caret box
  editor.view.coordsAtPos = () => ({ left: 10, right: 11, top: 20, bottom: 40 });
  return { ed: editor, ui };
}

function type(ed: Editor, text: string) {
  const { view } = ed;
  for (const ch of text) {
    const { from, to } = view.state.selection;
    const handled = view.someProp('handleTextInput', (f) => f(view, from, to, ch, () => view.state.tr.insertText(ch, from, to)));
    if (!handled) view.dispatch(view.state.tr.insertText(ch, from, to));
  }
}
function press(ed: Editor, key: string, mods: { shift?: boolean } = {}) {
  const { view } = ed;
  const ev = new KeyboardEvent('keydown', { key, shiftKey: !!mods.shift, bubbles: true, cancelable: true });
  return !!view.someProp('handleKeyDown', (f) => f(view, ev));
}
const json = (ed: Editor) => ed.getJSON();
const linkNodes = (ed: Editor) => extractLinks(ed.getJSON() as never);

describe('wikiLink node', () => {
  it('is an inline atom with target and entryId, and survives a JSON round trip', () => {
    const doc = { type: 'doc', content: [{ type: 'paragraph', content: [
      { type: 'text', text: 'See ' }, { type: 'wikiLink', attrs: { target: 'Mira Cole', entryId: 'mira' } }, { type: 'text', text: '.' }] }] };
    const { ed } = make({ content: doc });
    expect(json(ed)).toEqual(doc);
    expect(ed.getText()).toContain('[[Mira Cole]]');
  });

  it('is kept in the schema even when the [[ behaviour is off (bodies must not lose links)', () => {
    const doc = { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'wikiLink', attrs: { target: 'X', entryId: null } }] }] };
    const { ed } = make({ enabled: false, content: doc });
    expect(json(ed)).toEqual(doc);
  });

  it('renders as a span with data attributes the static renderer and parser agree on', () => {
    const { ed } = make({ content: { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'wikiLink', attrs: { target: 'Mira Cole', entryId: 'mira' } }] }] } });
    const el = ed.view.dom.querySelector('[data-wikilink]')!;
    expect(el.getAttribute('data-wikilink')).toBe('Mira Cole');
    expect(el.getAttribute('data-entry-id')).toBe('mira');
    expect(el.textContent).toBe('[[Mira Cole]]');
    expect(el.classList.contains('wikilink-broken')).toBe(false);
  });

  it('marks links to nothing as broken', () => {
    const { ed } = make({ content: { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'wikiLink', attrs: { target: 'Nobody', entryId: null } }] }] } });
    expect(ed.view.dom.querySelector('.wikilink-broken')).not.toBeNull();
  });
});

describe('typing [[ ]]', () => {
  it('turns a fully typed [[name]] into a resolved link node', () => {
    const { ed } = make();
    type(ed, 'Hi [[the ferrywoman]]');
    expect(json(ed).content![0].content).toEqual([
      { type: 'text', text: 'Hi ' },
      { type: 'wikiLink', attrs: { target: 'the ferrywoman', entryId: 'mira' } }
    ]);
    expect(linkNodes(ed)).toEqual([{ target: 'the ferrywoman', entryId: 'mira' }]);
  });

  it('keeps an unresolved name as a link with no entry id', () => {
    const { ed } = make();
    type(ed, '[[ Nobody  Here ]]');
    expect(linkNodes(ed)).toEqual([{ target: 'Nobody Here', entryId: null }]);
  });

  it('leaves [[text]] alone when links are off (the backend still reads it)', () => {
    const { ed } = make({ enabled: false });
    type(ed, '[[Mira Cole]]');
    expect(ed.getText()).toBe('[[Mira Cole]]');
    expect(linkNodes(ed)).toEqual([{ target: 'Mira Cole', entryId: null }]);
  });
});

describe('suggestion list', () => {
  it('opens on [[, filters as you type and closes when the brackets are gone', () => {
    const { ed, ui } = make();
    type(ed, 'x [[');
    expect(ui.last).not.toBeNull();
    expect(ui.last!.items.length).toBe(3);
    expect(ed.view.dom.getAttribute('aria-expanded')).toBe('true');
    expect(ed.view.dom.getAttribute('aria-controls')).toBe('wl');
    expect(ed.view.dom.getAttribute('aria-activedescendant')).toBe('wl-opt-0');
    type(ed, 'fer');
    expect(ui.last!.items.map((i) => i.text)).toEqual(['the Ferrywoman', 'fer']);
    expect(findOpenLink(ed.state)!.query).toBe('fer');
    ed.commands.deleteRange({ from: ed.state.selection.from - 5, to: ed.state.selection.from });
    expect(ui.last).toBeNull();
    expect(ed.view.dom.getAttribute('aria-expanded')).toBe('false');
  });

  it('moves with the arrow keys (wrapping) and inserts the active item on Enter', () => {
    const { ed, ui } = make();
    type(ed, 'See [[');
    expect(press(ed, 'ArrowDown')).toBe(true);
    expect(ui.last!.active).toBe(1);
    expect(ed.view.dom.getAttribute('aria-activedescendant')).toBe('wl-opt-1');
    expect(press(ed, 'ArrowUp')).toBe(true);
    expect(press(ed, 'ArrowUp')).toBe(true); // wraps to the last
    expect(ui.last!.active).toBe(ui.last!.items.length - 1);
    expect(press(ed, 'ArrowDown')).toBe(true);
    expect(press(ed, 'ArrowDown')).toBe(true); // second row: the ferrywoman alias (sorted: Mira Cole, Old Harbour, the Ferrywoman)
    expect(press(ed, 'Enter')).toBe(true);
    const kids = json(ed).content![0].content!;
    expect(kids[0]).toEqual({ type: 'text', text: 'See ' });
    expect(kids[1].type).toBe('wikiLink');
    expect((kids[1] as { attrs?: { entryId?: string | null } }).attrs?.entryId).not.toBeNull();
    expect(ui.last).toBeNull();
  });

  it('inserts with Tab, and by mouse through pick()', () => {
    const { ed, ui } = make();
    type(ed, '[[old');
    expect(press(ed, 'Tab')).toBe(true);
    expect(linkNodes(ed)).toEqual([{ target: 'Old Harbour', entryId: 'harbour' }]);
    type(ed, ' and [[mira');
    ui.last!.pick(0);
    expect(linkNodes(ed).map((l) => l.target)).toEqual(['Old Harbour', 'Mira Cole']);
  });

  it('offers the typed text for an entry that does not exist, as a broken link', () => {
    const { ed, ui } = make();
    type(ed, '[[Brand New');
    const last = ui.last!.items[ui.last!.items.length - 1];
    expect(last).toMatchObject({ text: 'Brand New', entryId: null });
    ui.last!.pick(ui.last!.items.length - 1);
    expect(linkNodes(ed)).toEqual([{ target: 'Brand New', entryId: null }]);
  });

  it('Escape dismisses it until the next [[', () => {
    const { ed, ui } = make();
    type(ed, '[[mi');
    expect(press(ed, 'Escape')).toBe(true);
    expect(ui.last).toBeNull();
    type(ed, 'r');
    expect(ui.last).toBeNull(); // stays closed while editing the same link
    type(ed, ' ]] [[');
    expect(ui.last).not.toBeNull(); // a new [[ reopens
  });

  it('does nothing when links are off', () => {
    const { ed, ui } = make({ enabled: false });
    type(ed, '[[mi');
    expect(ui.last).toBeNull();
    expect(press(ed, 'ArrowDown')).toBe(false);
  });
});
