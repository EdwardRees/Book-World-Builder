// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { NodeSelection } from '@tiptap/pm/state';

const api = vi.hoisted(() => ({ updateBookStyle: vi.fn(), getBookStyle: vi.fn(), getBookLayout: vi.fn() }));
vi.mock('$lib/data', () => ({ data: { ...api, getAsset: vi.fn(async () => ({ alt_text: '' })), listGlossary: vi.fn(async () => []) } }));
vi.mock('$lib/assets', () => ({ assetUrl: async (id: string) => `data:image/png;base64,${id}`, pickAndImport: vi.fn() }));
import Editor from './Editor.svelte';
import { bookStyle } from '$lib/stores/bookStyle.svelte';

beforeAll(() => {
  const rect = { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON() {} };
  const empty = Object.assign([] as unknown[], { item: () => null });
  Range.prototype.getBoundingClientRect = () => rect as DOMRect;
  Range.prototype.getClientRects = () => empty as unknown as DOMRectList;
  Element.prototype.getBoundingClientRect = () => rect as DOMRect;
  Element.prototype.scrollIntoView = () => {};
});

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; bookStyle.config = {}; api.updateBookStyle.mockReset(); });

const settle = async () => { for (let i = 0; i < 8; i++) { await tick(); await new Promise((r) => setTimeout(r, 0)); } flushSync(); };

async function render(attrs: Record<string, unknown>, config: Record<string, unknown> = {}, more: Record<string, unknown>[] = []) {
  bookStyle.config = config as never;
  const content = JSON.stringify({ type: 'doc', content: [{ type: 'sceneBreak', attrs: { style: 'default', ...attrs } }, ...more.map((m) => ({ type: 'sceneBreak', attrs: { style: 'default', ...m } }))] });
  const onchange = vi.fn();
  app = mount(Editor, { target: document.body, props: { content, onchange, spell: false } as never });
  await settle();
  const pm = document.querySelector('.ProseMirror') as HTMLElement & { editor: import('@tiptap/core').Editor };
  const ed = pm.editor;
  ed.view.dispatch(ed.state.tr.setSelection(NodeSelection.create(ed.state.doc, 0)));
  await settle();
  return { ed, onchange };
}
const field = (label: string) => [...document.querySelectorAll('.options label')].find((l) => l.textContent?.trim().startsWith(label))?.querySelector('input') as HTMLInputElement | undefined;
const button = (name: string) => [...document.querySelectorAll('.options button')].find((b) => b.textContent?.trim() === name) as HTMLButtonElement | undefined;
const type = async (input: HTMLInputElement, v: string) => { input.value = v; input.dispatchEvent(new Event('change', { bubbles: true })); await settle(); };
const ownSize = (ed: { getJSON: () => { content?: { attrs?: Record<string, unknown> }[] } }) => ed.getJSON().content![0].attrs!.size;

const ASSET = { scene_break: { style: 'asset', asset_id: 'orn' } };

describe('Editor ornament size fields', () => {
  it('shows labelled fields only when the effective style is the image ornament', async () => {
    await render({ style: '***' });
    expect(field('Size (% of text width)')).toBeUndefined();
    expect(field('Default size (%)')).toBeUndefined();
    document.body.innerHTML = '';
    if (app) unmount(app);
    await render({}, ASSET);
    expect(field('Size (% of text width)')).toBeDefined();
    expect(field('Default size (%)')).toBeDefined();
    expect(button('Use default size')).toBeDefined();
    expect(button('Standard size')).toBeDefined();
  });
  it('shows own size, with the effective default as placeholder; typing sets it; the button clears it', async () => {
    const { ed } = await render({ size: 35 }, { scene_break: { style: 'asset', asset_id: 'orn', size: 20 } });
    const f = field('Size (% of text width)')!;
    expect(f.value).toBe('35');
    expect(f.placeholder).toBe('20');
    await type(f, '50');
    expect(ownSize(ed)).toBe(50);
    button('Use default size')!.click();
    await settle();
    expect(ownSize(ed)).toBeNull();
  });
  it('rejects an out-of-range own size with an inline message and does not save', async () => {
    const { ed } = await render({ size: 35 }, ASSET);
    const f = field('Size (% of text width)')!;
    await type(f, '500');
    expect(ownSize(ed)).toBe(35);
    const err = document.querySelector('.options [role="alert"]')!;
    expect(err.textContent).toMatch(/10 to 100/);
    expect(f.getAttribute('aria-invalid')).toBe('true');
    await type(f, '60');
    expect(document.querySelector('.options [role="alert"]')).toBeNull();
    expect(ownSize(ed)).toBe(60);
  });
  it('the default size field and Standard size call bookStyle.setSceneBreakSize', async () => {
    api.updateBookStyle.mockImplementation(async (_id: string, patch: Record<string, unknown>) => patch);
    const spy = vi.spyOn(bookStyle, 'setSceneBreakSize').mockResolvedValue(undefined as never);
    try {
      await render({}, { scene_break: { style: 'asset', asset_id: 'orn', size: 20 } });
      const f = field('Default size (%)')!;
      expect(f.value).toBe('20');
      await type(f, '45');
      expect(spy).toHaveBeenLastCalledWith(45);
      await type(f, '5');
      expect(spy).toHaveBeenCalledTimes(1);
      expect(document.querySelector('.options [role="alert"]')!.textContent).toMatch(/10 to 100/);
      button('Standard size')!.click();
      await settle();
      expect(spy).toHaveBeenLastCalledWith(null);
    } finally { spy.mockRestore(); }
  });
  it('the editor ornament follows a change of the book default size', async () => {
    await render({}, { scene_break: { style: 'asset', asset_id: 'orn', size: 20 } });
    const img = () => document.querySelector('.ProseMirror .scene-break img') as HTMLImageElement;
    expect(img().style.width).toBe('20%');
    bookStyle.config = { scene_break: { style: 'asset', asset_id: 'orn', size: 70 } } as never;
    await settle();
    expect(img().style.width).toBe('70%');
  });
  it('a size field with unparsable text (badInput) shows the range error and saves nothing', async () => {
    const spy = vi.spyOn(bookStyle, 'setSceneBreakSize').mockResolvedValue(undefined as never);
    try {
      const { ed } = await render({ size: 35 }, { scene_break: { style: 'asset', asset_id: 'orn', size: 20 } });
      const bad = async (input: HTMLInputElement) => {
        Object.defineProperty(input, 'validity', { value: { badInput: true }, configurable: true });
        await type(input, ''); // what <input type=number> reports for text it cannot parse
      };
      await bad(field('Default size (%)')!);
      expect(spy).not.toHaveBeenCalled();
      expect(document.querySelector('.options [role="alert"]')!.textContent).toMatch(/10 to 100/);
      await bad(field('Size (% of text width)')!);
      expect(ownSize(ed)).toBe(35);
      expect(document.querySelectorAll('.options [role="alert"]').length).toBe(2);
    } finally { spy.mockRestore(); }
  });
  it('a rejected value does not outlive moving to another break with the same size', async () => {
    const { ed } = await render({ size: 35 }, ASSET, [{ size: 35 }]);
    const f = field('Size (% of text width)')!;
    await type(f, '500');
    await type(field('Default size (%)')!, '5');
    expect(document.querySelectorAll('.options [role="alert"]').length).toBe(2);
    expect(f.value).toBe('35'); // put back to the stored value
    const second = ed.state.doc.child(0).nodeSize;
    ed.view.dispatch(ed.state.tr.setSelection(NodeSelection.create(ed.state.doc, second)));
    await settle();
    expect(document.querySelectorAll('.options [role="alert"]').length).toBe(0);
    expect(field('Size (% of text width)')!.value).toBe('35');
  });
  it('a rejected default size is cleared when the default style changes', async () => {
    await render({}, ASSET);
    await type(field('Default size (%)')!, '5');
    expect(document.querySelector('.options [role="alert"]')).not.toBeNull();
    bookStyle.config = { scene_break: { style: 'asset', asset_id: 'other' } } as never;
    await settle();
    expect(document.querySelector('.options [role="alert"]')).toBeNull();
  });
});

describe('Editor ornament handle keys through the real editor', () => {
  const handle = () => document.querySelector('.ProseMirror .scene-break-handle') as HTMLElement;
  const key = (init: KeyboardEventInit) => { const e = new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init }); handle().dispatchEvent(e); return e; };
  const hasBreak = (ed: { getJSON: () => { content?: { type?: string }[] } }) => !!ed.getJSON().content?.some((n) => n.type === 'sceneBreak');
  it('Tab and Shift+Tab on the handle are left to the browser: no indent, no delete, not prevented', async () => {
    const { ed } = await render({ size: 35 }, ASSET);
    expect(handle()).not.toBeNull();
    for (const shiftKey of [false, true]) {
      const e = key({ key: 'Tab', shiftKey });
      expect(e.defaultPrevented).toBe(false);
      expect(hasBreak(ed)).toBe(true);
    }
  });
  it('Backspace on the handle reaches the editor and deletes the selected break', async () => {
    const { ed } = await render({ size: 35 }, ASSET);
    key({ key: 'Backspace' });
    expect(hasBreak(ed)).toBe(false);
  });
  it('Ctrl+Z after a keyboard resize undoes it', async () => {
    const { ed } = await render({ size: 35 }, ASSET);
    key({ key: 'ArrowRight' });
    expect(ownSize(ed)).toBe(36);
    key({ key: 'z', ctrlKey: true });
    key({ key: 'z', metaKey: true });
    expect(ownSize(ed)).toBe(35);
  });
});
