// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { NodeSelection } from '@tiptap/pm/state';
import { SceneBreak, type SceneBreakChoice } from './extensions/sceneBreak';

beforeAll(() => {
  const rect = { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON() {} };
  const empty = Object.assign([] as unknown[], { item: () => null });
  Range.prototype.getBoundingClientRect = () => rect as DOMRect;
  Range.prototype.getClientRects = () => empty as unknown as DOMRectList;
  Element.prototype.scrollIntoView = () => {};
});

let editor: Editor | undefined;
afterEach(() => { editor?.destroy(); editor = undefined; });

const resolveSrc = (id: string) => Promise.resolve(`data:image/png;base64,${id}`);
const flush = () => new Promise((r) => setTimeout(r, 0));
const IMG: SceneBreakChoice = { style: 'asset', assetId: 'orn', size: null };
function make(node: object, def: () => SceneBreakChoice = () => IMG) {
  editor = new Editor({
    element: document.createElement('div'),
    content: { type: 'doc', content: [node] },
    extensions: [StarterKit, SceneBreak.configure({ getDefault: def, resolveSrc })]
  });
  return editor;
}
const brk = (attrs: object) => ({ type: 'sceneBreak', attrs: { style: 'default', ...attrs } });
const img = (ed: Editor) => ed.view.dom.querySelector('.scene-break img') as HTMLImageElement | null;

describe('scene break node view size', () => {
  it('applies the break own size as a percent width', async () => {
    const ed = make(brk({ size: 40 }));
    await flush();
    expect(img(ed)!.style.width).toBe('40%');
    expect(img(ed)!.className).toBe('scene-break-img sized');
  });
  it('falls back to the book default size', async () => {
    const ed = make(brk({}), () => ({ ...IMG, size: 25 }));
    await flush();
    expect(img(ed)!.style.width).toBe('25%');
  });
  it('own size beats the default', async () => {
    const ed = make(brk({ size: 60 }), () => ({ ...IMG, size: 25 }));
    await flush();
    expect(img(ed)!.style.width).toBe('60%');
  });
  it('ignores a corrupt own size (uses default) and leaves no size style when there is none', async () => {
    const ed = make(brk({ size: 500 }), () => ({ ...IMG, size: 30 }));
    await flush();
    expect(img(ed)!.style.width).toBe('30%');
    ed.destroy();
    const plain = make(brk({ size: 'x' }));
    await flush();
    expect(img(plain)!.getAttribute('style')).toBeNull();
    expect(img(plain)!.className).toBe('scene-break-img');
  });
  it('re-renders when the book default size changes', async () => {
    let def: SceneBreakChoice = { ...IMG, size: 25 };
    const ed = make(brk({}), () => def);
    await flush();
    def = { ...IMG, size: 50 };
    ed.storage.sceneBreak.refresh();
    await flush();
    expect(img(ed)!.style.width).toBe('50%');
  });
  it('a glyph break has no image', async () => {
    const ed = make(brk({ style: 'fleuron', size: 40 }));
    await flush();
    expect(img(ed)).toBeNull();
  });
});

describe('setSceneBreakSize command', () => {
  function select(ed: Editor) {
    let pos = -1;
    ed.state.doc.descendants((n, p) => { if (n.type.name === 'sceneBreak') pos = p; });
    ed.view.dispatch(ed.state.tr.setSelection(NodeSelection.create(ed.state.doc, pos)));
  }
  const size = (ed: Editor) => ed.getJSON().content!.find((n) => n.type === 'sceneBreak')!.attrs!.size;
  it('sets, clears, and rejects invalid values', async () => {
    const ed = make(brk({}));
    select(ed);
    ed.chain().setSceneBreakSize(40).run();
    expect(size(ed)).toBe(40);
    ed.chain().setSceneBreakSize(150).run();
    expect(size(ed)).toBeNull();
    ed.chain().setSceneBreakSize(40).run();
    ed.chain().setSceneBreakSize('x' as never).run();
    expect(size(ed)).toBeNull();
    ed.chain().setSceneBreakSize(40).run();
    ed.chain().setSceneBreakSize(null).run();
    expect(size(ed)).toBeNull();
  });
});

describe('ornament drag handle', () => {
  function select(ed: Editor) {
    let pos = -1;
    ed.state.doc.descendants((n, p) => { if (n.type.name === 'sceneBreak') pos = p; });
    ed.view.dispatch(ed.state.tr.setSelection(NodeSelection.create(ed.state.doc, pos)));
  }
  const size = (ed: Editor) => ed.getJSON().content!.find((n) => n.type === 'sceneBreak')!.attrs!.size;
  const handle = (ed: Editor) => ed.view.dom.querySelector('.scene-break-handle') as HTMLElement | null;
  const key = (el: HTMLElement, k: string, shiftKey = false) => el.dispatchEvent(new KeyboardEvent('keydown', { key: k, shiftKey, bubbles: true, cancelable: true }));

  it('shows only while selected, with aria attributes', async () => {
    const ed = make(brk({ size: 40 }));
    ed.commands.insertContentAt(0, { type: 'paragraph', content: [{ type: 'text', text: 'hi' }] });
    await flush();
    expect(handle(ed)).toBeNull();
    select(ed);
    const h = handle(ed)!;
    expect(h.getAttribute('role')).toBe('slider');
    expect(h.tabIndex).toBe(0);
    expect(h.getAttribute('aria-label')).toBe('Ornament size, percent of text width');
    expect(h.getAttribute('aria-valuemin')).toBe('10');
    expect(h.getAttribute('aria-valuemax')).toBe('100');
    expect(h.getAttribute('aria-valuenow')).toBe('40');
    ed.commands.setTextSelection(1);
    expect(handle(ed)).toBeNull();
  });
  it('is absent for glyph breaks', async () => {
    const ed = make(brk({ style: 'fleuron' }));
    await flush();
    select(ed);
    expect(handle(ed)).toBeNull();
  });
  it('ArrowRight raises the size by 1; each committed key is a document change', async () => {
    const ed = make(brk({ size: 40 }));
    await flush();
    select(ed);
    let docTr = 0;
    ed.on('transaction', ({ transaction }) => { if (transaction.docChanged) docTr++; });
    key(handle(ed)!, 'ArrowRight');
    expect(size(ed)).toBe(41);
    expect(docTr).toBe(1);
    expect(handle(ed)!.getAttribute('aria-valuenow')).toBe('41');
    key(handle(ed)!, 'End');
    expect(size(ed)).toBe(100);
    expect(docTr).toBe(2); // one transaction per committed key
    ed.commands.undo(); // history joins edits made within its group delay, so both fast keys undo together
    expect(size(ed)).toBe(40);
  });
  it('uses the default size when none is set, and announces on commit', async () => {
    const said: number[] = [];
    editor = new Editor({
      element: document.createElement('div'),
      content: { type: 'doc', content: [brk({})] },
      extensions: [StarterKit, SceneBreak.configure({ getDefault: () => ({ ...IMG, size: 30 }), resolveSrc, announce: (n: number) => said.push(n) })]
    });
    await flush();
    select(editor);
    expect(handle(editor)!.getAttribute('aria-valuenow')).toBe('30');
    key(handle(editor)!, 'ArrowRight', true);
    expect(size(editor)).toBe(40);
    expect(said).toEqual([40]);
  });

  // Layout the node view measures: a 600px column with the picture 23% wide.
  function measure(ed: Editor) {
    const dom = ed.view.dom.querySelector('.scene-break') as HTMLElement;
    Object.defineProperty(dom, 'clientWidth', { value: 600, configurable: true });
    Object.defineProperty(img(ed)!, 'offsetWidth', { value: 138, configurable: true });
    return dom;
  }
  const ptr = (type: string, x: number) => Object.assign(new MouseEvent(type, { clientX: x, button: 0, bubbles: true, cancelable: true }), { pointerId: 1 });
  const dispatchedDocChanges = (ed: Editor) => { const c = { n: 0 }; ed.on('transaction', ({ transaction }) => { if (transaction.docChanged) c.n++; }); return c; };

  it('cancelling (Esc) or dragging back to the start of an unset size writes nothing', async () => {
    const ed = make(brk({}), () => ({ ...IMG, size: null }));
    await flush();
    select(ed);
    const dom = measure(ed);
    handle(ed)!.dispatchEvent(ptr('pointerdown', 0)); // start measured as 23
    handle(ed)!.dispatchEvent(ptr('pointermove', 60));
    expect(img(ed)!.style.width).toBe('43%');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    const c = dispatchedDocChanges(ed);
    handle(ed)!.dispatchEvent(ptr('pointerup', 60));
    expect(c.n).toBe(0);
    expect(size(ed)).toBeNull();
    expect(img(ed)!.classList.contains('sized')).toBe(false);
    expect(img(ed)!.getAttribute('style')).toBeNull();
    // drag out and back to exactly the start
    handle(ed)!.dispatchEvent(ptr('pointerdown', 0));
    handle(ed)!.dispatchEvent(ptr('pointermove', 60));
    handle(ed)!.dispatchEvent(ptr('pointermove', 0));
    handle(ed)!.dispatchEvent(ptr('pointermove', 1));
    handle(ed)!.dispatchEvent(ptr('pointermove', 0));
    handle(ed)!.dispatchEvent(ptr('pointerup', 0));
    expect(c.n).toBe(0);
    expect(size(ed)).toBeNull();
    expect(dom).toBeTruthy();
  });
  it('a real drag commits one transaction', async () => {
    const ed = make(brk({ size: 40 }));
    await flush();
    select(ed);
    measure(ed);
    const c = dispatchedDocChanges(ed);
    handle(ed)!.dispatchEvent(ptr('pointerdown', 0));
    handle(ed)!.dispatchEvent(ptr('pointermove', 30));
    handle(ed)!.dispatchEvent(ptr('pointermove', 60));
    expect(c.n).toBe(0);
    handle(ed)!.dispatchEvent(ptr('pointerup', 60));
    expect(c.n).toBe(1);
    expect(size(ed)).toBe(60);
  });
  it('stopEvent keeps editor keys (undo, delete, Esc) for ProseMirror but takes the handle keys, Tab and pointers', async () => {
    const ed = make(brk({ size: 40 }));
    await flush();
    select(ed);
    const spec = (ed.view as unknown as { docView: { children: Array<{ spec: { stopEvent: (e: Event) => boolean } }> } }).docView.children[0].spec;
    const k = (type: string, init: KeyboardEventInit) => { const e = new KeyboardEvent(type, { bubbles: true, ...init }); handle(ed)!.dispatchEvent(e); return e; };
    const stop = (e: Event) => spec.stopEvent(e);
    expect(stop(k('keydown', { key: 'ArrowRight' }))).toBe(true);
    expect(stop(k('keydown', { key: 'z', ctrlKey: true }))).toBe(false);
    expect(stop(k('keydown', { key: 'z', metaKey: true }))).toBe(false);
    expect(stop(k('keydown', { key: 'Escape' }))).toBe(false);
    const pd = ptr('pointerdown', 0);
    handle(ed)!.dispatchEvent(pd);
    expect(stop(pd)).toBe(true);
    expect(stop(k('keydown', { key: 'Tab' }))).toBe(true); // focus moves; ProseMirror's keymap must not see it
    expect(stop(k('keydown', { key: 'Tab', shiftKey: true }))).toBe(true);
    expect(stop(k('keydown', { key: 'Backspace' }))).toBe(false); // (that it then deletes is checked through the real editor)
  });
  it('re-measures the standard size when the picture loads', async () => {
    const ed = make(brk({}), () => ({ ...IMG, size: null }));
    await flush();
    select(ed);
    expect(handle(ed)!.hasAttribute('aria-valuenow')).toBe(false);
    measure(ed);
    img(ed)!.dispatchEvent(new Event('load'));
    expect(handle(ed)!.getAttribute('aria-valuenow')).toBe('23');
  });
});

describe('data-size attribute', () => {
  const parsed = (html: string) => {
    const ed = make({ type: 'paragraph' });
    ed.commands.setContent(html);
    return ed.getJSON().content!.find((n) => n.type === 'sceneBreak')!.attrs!.size;
  };
  it.each([['x'], ['500'], ['12.5'], ['']])('parses data-size=%j as no size', (v) => {
    expect(parsed(`<div data-scene-break data-size="${v}"></div>`)).toBeNull();
  });
  it('parses a valid one and renders it back', () => {
    expect(parsed('<div data-scene-break data-size="40"></div>')).toBe(40);
    expect(editor!.getHTML()).toContain('data-size="40"');
    editor!.commands.setContent('<div data-scene-break></div>');
    expect(editor!.getHTML()).not.toContain('data-size');
  });
});

describe('ornament picture cap and handle position', () => {
  const natural = (ed: Editor, w: number, h: number) => {
    Object.defineProperty(img(ed)!, 'naturalWidth', { value: w, configurable: true });
    Object.defineProperty(img(ed)!, 'naturalHeight', { value: h, configurable: true });
    img(ed)!.dispatchEvent(new Event('load'));
  };
  it('once the picture loads, a sized one is capped to a third of the text height times its aspect', async () => {
    const ed = make(brk({ size: 100 }));
    await flush();
    natural(ed, 100, 400);
    expect(img(ed)!.style.maxWidth).toBe('calc(var(--page-text-h, 100vh) / 3 * 0.25)');
  });
  it('an unsized picture gets no max-width, and clearing the size removes it', async () => {
    const ed = make(brk({}), () => ({ ...IMG, size: null }));
    await flush();
    natural(ed, 100, 400);
    expect(img(ed)!.style.maxWidth).toBe('');
    ed.destroy();
    const sized = make(brk({ size: 50 }));
    await flush();
    natural(sized, 100, 400);
    expect(img(sized)!.style.maxWidth).not.toBe('');
    let pos = -1;
    sized.state.doc.descendants((n, p) => { if (n.type.name === 'sceneBreak') pos = p; });
    sized.view.dispatch(sized.state.tr.setSelection(NodeSelection.create(sized.state.doc, pos)));
    sized.chain().setSceneBreakSize(null).run();
    expect(img(sized)!.style.maxWidth).toBe('');
  });
  it('the handle sits at the picture edge as rendered, not at the stored percent', async () => {
    const ed = make(brk({ size: 100 }));
    await flush();
    let pos = -1;
    ed.state.doc.descendants((n, p) => { if (n.type.name === 'sceneBreak') pos = p; });
    ed.view.dispatch(ed.state.tr.setSelection(NodeSelection.create(ed.state.doc, pos)));
    Object.defineProperty(img(ed)!, 'offsetWidth', { value: 40, configurable: true });
    img(ed)!.dispatchEvent(new Event('load'));
    expect((ed.view.dom.querySelector('.scene-break-handle') as HTMLElement).style.left).toBe('calc(50% + 20px)');
  });
});
