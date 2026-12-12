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
