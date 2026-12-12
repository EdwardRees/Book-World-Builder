// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { NodeSelection } from '@tiptap/pm/state';
import { flushSync, mount, tick, unmount } from 'svelte';
import { Matcher } from '$lib/mentions';

vi.mock('$lib/data', () => ({ data: { getAsset: vi.fn(async () => ({ alt_text: '' })) } }));
vi.mock('$lib/assets', () => ({ assetUrl: async (id: string) => `data:image/png;base64,${id}` }));
import ReadView from './ReadView.svelte';
import { bookStyle } from '$lib/stores/bookStyle.svelte';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; bookStyle.config = {}; });

const settle = async () => { for (let i = 0; i < 8; i++) { await tick(); await new Promise((r) => setTimeout(r, 0)); } flushSync(); };
const render = async (attrs: Record<string, unknown>) => {
  const content = JSON.stringify({ type: 'doc', content: [{ type: 'sceneBreak', attrs: { style: 'asset', assetId: 'orn', ...attrs } }] });
  app = mount(ReadView, { target: document.body, props: { content, mentions: { matcher: new Matcher([]), entries: new Map(), enabled: false, filterEntryId: null }, onmention: vi.fn() } as never });
  await settle();
  return document.querySelector('.reader .scene-break img') as HTMLImageElement | null;
};

describe('ReadView ornament size', () => {
  it('applies the break own size', async () => {
    expect((await render({ size: 40 }))!.style.width).toBe('40%');
  });
  it('applies the book default size', async () => {
    bookStyle.config = { scene_break: { style: 'asset', asset_id: 'orn', size: 30 } } as never;
    expect((await render({}))!.style.width).toBe('30%');
  });
  it('without a size leaves the existing class rules alone', async () => {
    const img = await render({});
    expect(img!.getAttribute('style')).toBeNull();
    expect(img!.className).toBe('scene-break-img');
  });
  it('a selected break in the read-only page shows no resize handle', async () => {
    await render({ size: 40 });
    const ed = (document.querySelector('.reader .ProseMirror') as HTMLElement & { editor: import('@tiptap/core').Editor }).editor;
    ed.view.dispatch(ed.state.tr.setSelection(NodeSelection.create(ed.state.doc, 0)));
    await settle();
    expect(document.querySelector('.scene-break-handle')).toBeNull();
  });
});
