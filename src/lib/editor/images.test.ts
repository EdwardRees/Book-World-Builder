// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { Editor } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { NodeSelection } from '@tiptap/pm/state';
import { Image } from './extensions/image';
import { SceneBreak, effectiveChoice, type SceneBreakChoice } from './extensions/sceneBreak';

beforeAll(() => {
  const rect = { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON() {} };
  const empty = Object.assign([] as unknown[], { item: () => null });
  Range.prototype.getBoundingClientRect = () => rect as DOMRect;
  Range.prototype.getClientRects = () => empty as unknown as DOMRectList;
  Element.prototype.scrollIntoView = () => {};
});

let editor: Editor | undefined;
afterEach(() => { editor?.destroy(); editor = undefined; });

const resolveSrc = vi.fn((id: string) => Promise.resolve(`data:image/png;base64,${id}`));
function make(content: object, def: () => SceneBreakChoice = () => ({ style: '***', assetId: null })) {
  editor = new Editor({
    element: document.createElement('div'),
    content,
    extensions: [
      StarterKit.configure({ heading: { levels: [1, 2, 3] } }),
      SceneBreak.configure({ getDefault: def, resolveSrc }),
      Image.configure({ resolveSrc, resolveAlt: (id) => Promise.resolve(id === 'described' ? 'From asset' : '') })
    ]
  });
  return editor;
}
const doc = (...c: object[]) => ({ type: 'doc', content: c });
const para = (t: string) => ({ type: 'paragraph', content: [{ type: 'text', text: t }] });
const flush = () => new Promise((r) => setTimeout(r, 0));

describe('image node', () => {
  it('stores the asset id (not a path or URL) and survives a JSON round trip', async () => {
    const ed = make(doc(para('a'), { type: 'image', attrs: { assetId: 'asset-1', alt: 'A door', caption: 'The door' } }));
    const json = ed.getJSON();
    expect(json.content![1]).toEqual({ type: 'image', attrs: { assetId: 'asset-1', alt: 'A door', caption: 'The door' } });
    expect(JSON.stringify(json)).not.toMatch(/data:|file:|\/Users/);
    const again = make(json);
    expect(again.getJSON()).toEqual(json);
  });

  it('insertImage adds a block with empty alt', () => {
    const ed = make(doc(para('hello')));
    ed.chain().focus('end').insertImage({ assetId: 'x' }).run();
    const imgs = ed.getJSON().content!.filter((n) => n.type === 'image');
    expect(imgs).toHaveLength(1);
    expect(imgs[0].attrs).toMatchObject({ assetId: 'x', alt: '', caption: '' });
  });

  it('renders through the resolver and flags missing alt text', async () => {
    const ed = make(doc({ type: 'image', attrs: { assetId: 'abc', alt: '', caption: 'Cap' } }));
    await flush();
    const fig = ed.view.dom.querySelector('figure.wf-image') as HTMLElement;
    expect(resolveSrc).toHaveBeenCalledWith('abc');
    expect(fig.querySelector('img')!.getAttribute('src')).toBe('data:image/png;base64,abc');
    expect(fig.classList.contains('no-alt')).toBe(true);
    expect(fig.querySelector('figcaption')!.textContent).toBe('Cap');
  });

  it('uses the asset alt text when the image has none, and updateAttributes edits alt', async () => {
    const ed = make(doc({ type: 'image', attrs: { assetId: 'described', alt: '', caption: '' } }));
    await flush();
    const fig = () => ed.view.dom.querySelector('figure.wf-image') as HTMLElement;
    expect(fig().querySelector('img')!.alt).toBe('From asset');
    expect(fig().classList.contains('no-alt')).toBe(false);

    ed.view.dispatch(ed.state.tr.setSelection(NodeSelection.create(ed.state.doc, 0)));
    ed.chain().updateAttributes('image', { alt: 'Own text' }).run();
    expect(ed.getJSON().content![0].attrs!.alt).toBe('Own text');
    expect(fig().querySelector('img')!.alt).toBe('Own text');
  });

  it('marks images whose asset cannot load as broken', async () => {
    resolveSrc.mockImplementationOnce(() => Promise.reject(new Error('gone')));
    const ed = make(doc({ type: 'image', attrs: { assetId: 'gone', alt: 'x', caption: '' } }));
    await flush();
    expect(ed.view.dom.querySelector('figure')!.classList.contains('broken')).toBe(true);
  });
});

describe('scene break styles', () => {
  it('effectiveChoice resolves default, explicit styles and asset fallback', () => {
    const def: SceneBreakChoice = { style: 'fleuron', assetId: null };
    expect(effectiveChoice({ style: 'default' }, def)).toEqual({ style: 'fleuron', assetId: null });
    expect(effectiveChoice({}, def).style).toBe('fleuron');
    expect(effectiveChoice({ style: '***' }, def)).toEqual({ style: '***', assetId: null });
    expect(effectiveChoice({ style: 'asset', assetId: 'a1' }, def)).toEqual({ style: 'asset', assetId: 'a1' });
    expect(effectiveChoice({ style: 'asset', assetId: null }, def).style).toBe('***');
    expect(effectiveChoice({ style: 'default' }, { style: 'asset', assetId: null }).style).toBe('***');
    expect(effectiveChoice({ style: 'bogus' }, def).style).toBe('***');
  });

  it('keeps imported scene breaks (explicit *** or default) working', () => {
    const ed = make(doc(para('a'), { type: 'sceneBreak', attrs: { style: '***' } }, { type: 'sceneBreak' }, para('b')));
    const els = ed.view.dom.querySelectorAll('.scene-break');
    expect(els).toHaveLength(2);
    expect([...els].map((e) => e.textContent)).toEqual(['* * *', '* * *']);
  });

  it('insertSceneBreak follows the book default; setSceneBreakStyle overrides the selected one', async () => {
    let def: SceneBreakChoice = { style: 'fleuron', assetId: null };
    const ed = make(doc(para('hello')), () => def);
    ed.chain().focus('end').insertSceneBreak().run();
    const sb = () => ed.getJSON().content!.find((n) => n.type === 'sceneBreak')!;
    expect(sb().attrs!.style).toBe('default');
    expect(ed.view.dom.querySelector('.scene-break')!.textContent).toBe('❦');

    // changing the book default re-renders nodes that follow it
    def = { style: '***', assetId: null };
    ed.storage.sceneBreak.refresh();
    expect(ed.view.dom.querySelector('.scene-break')!.textContent).toBe('* * *');

    let pos = -1;
    ed.state.doc.descendants((n, p) => { if (n.type.name === 'sceneBreak') pos = p; });
    ed.view.dispatch(ed.state.tr.setSelection(NodeSelection.create(ed.state.doc, pos)));
    ed.chain().setSceneBreakStyle({ style: 'fleuron' }).run();
    expect(sb().attrs).toEqual({ style: 'fleuron', assetId: null, size: null });
    expect(ed.view.dom.querySelector('.scene-break')!.textContent).toBe('❦');

    ed.chain().setSceneBreakStyle({ style: 'asset', assetId: 'orn' }).run();
    await flush();
    expect(sb().attrs).toEqual({ style: 'asset', assetId: 'orn', size: null });
    const img = ed.view.dom.querySelector('.scene-break img') as HTMLImageElement;
    expect(img.getAttribute('src')).toBe('data:image/png;base64,orn');
    expect(img.alt).toBe(''); // decorative
  });

  it('an asset ornament that fails to load falls back to ***', async () => {
    resolveSrc.mockImplementationOnce(() => Promise.reject(new Error('gone')));
    const ed = make(doc({ type: 'sceneBreak', attrs: { style: 'asset', assetId: 'missing' } }));
    await flush();
    expect(ed.view.dom.querySelector('.scene-break')!.textContent).toBe('* * *');
    expect(ed.view.dom.querySelector('.scene-break img')).toBeNull();
  });
});
