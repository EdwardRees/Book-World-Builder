// @vitest-environment jsdom
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';

vi.mock('$lib/data', () => ({ data: { getAsset: vi.fn(async () => ({ alt_text: '' })), listGlossary: vi.fn(async () => []) } }));
vi.mock('$lib/assets', () => ({ assetUrl: async () => '', pickAndImport: vi.fn() }));
import Editor from './Editor.svelte';
import { findBar, lockEditor, resetFindBar, unlockEditor } from '$lib/findBarState.svelte';

beforeAll(() => {
  const rect = { x: 0, y: 0, width: 0, height: 0, top: 0, left: 0, right: 0, bottom: 0, toJSON() {} };
  Range.prototype.getBoundingClientRect = () => rect as DOMRect;
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
  Element.prototype.getBoundingClientRect = () => rect as DOMRect;
  Element.prototype.scrollIntoView = () => {};
});

let app: ReturnType<typeof mount> | undefined;
beforeEach(() => resetFindBar());
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const settle = async () => { for (let i = 0; i < 6; i++) { await tick(); await new Promise((r) => setTimeout(r, 0)); } flushSync(); };
const content = JSON.stringify({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'The cat sat.' }] }] });

async function render(props: Record<string, unknown>) {
  app = mount(Editor, { target: document.body, props: { content, onchange: vi.fn(), spell: false, ...props } as never });
  await settle();
}
const ctrlF = () => { const e = new KeyboardEvent('keydown', { key: 'f', ctrlKey: true, bubbles: true, cancelable: true }); window.dispatchEvent(e); return e; };

describe('Editor find', () => {
  it('Ctrl+F opens the bar and focuses Find when the find prop is set', async () => {
    await render({ find: true });
    expect(document.querySelector('[role="search"]')).toBeNull();
    const e = ctrlF(); await settle();
    expect(e.defaultPrevented).toBe(true);
    expect(document.querySelector('[role="search"]')).not.toBeNull();
    expect(document.activeElement).toBe(document.querySelector('input[aria-label="Find"]'));
  });

  it('leaves the browser alone and has no Find button without the prop', async () => {
    await render({ compact: true });
    const e = ctrlF(); await settle();
    expect(e.defaultPrevented).toBe(false);
    expect(document.querySelector('[role="search"]')).toBeNull();
    expect(document.querySelector('button[aria-label="Find and replace"]')).toBeNull();
  });

  it('the toolbar Find button opens the bar; Escape closes it and returns focus to the editor', async () => {
    await render({ find: true });
    document.querySelector<HTMLButtonElement>('button[aria-label="Find and replace"]')!.click(); await settle();
    const input = document.querySelector<HTMLInputElement>('input[aria-label="Find"]')!;
    input.value = 'cat'; input.dispatchEvent(new Event('input', { bubbles: true })); await settle();
    expect(document.querySelector('[role="status"]')!.textContent).toContain('1 of 1');
    expect(document.querySelectorAll('.find-match')).toHaveLength(1);
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); await settle();
    expect(findBar.open).toBe(false);
    expect(document.querySelector('[role="search"]')).toBeNull();
    expect(document.querySelectorAll('.find-match')).toHaveLength(0);
    await vi.waitFor(() => expect(document.activeElement).toBe(document.querySelector('.ProseMirror'))); // TipTap focuses on the next frame
  });

  it('prefills Find from a one-line selection', async () => {
    await render({ find: true });
    const ed = (document.querySelector('.ProseMirror') as HTMLElement & { editor: import('@tiptap/core').Editor }).editor;
    ed.commands.setTextSelection({ from: 5, to: 8 });
    ctrlF(); await settle();
    expect(document.querySelector<HTMLInputElement>('input[aria-label="Find"]')!.value).toBe('cat');
  });

  it('keeps the browser find for Ctrl+F inside another text field, but not from the page body', async () => {
    await render({ find: true });
    const other = document.createElement('input');
    document.body.appendChild(other);
    const e = new KeyboardEvent('keydown', { key: 'f', ctrlKey: true, bubbles: true, cancelable: true });
    other.dispatchEvent(e); await settle();
    expect(e.defaultPrevented).toBe(false);
    expect(document.querySelector('[role="search"]')).toBeNull();
    ctrlF(); await settle();
    expect(document.querySelector('[role="search"]')).not.toBeNull();
  });

  it('disables the editing toolbar buttons while the editor is locked, but not Find', async () => {
    await render({ find: true });
    const ed = (document.querySelector('.ProseMirror') as HTMLElement & { editor: import('@tiptap/core').Editor }).editor;
    const btn = (label: string) => document.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!;
    expect(btn('Bold').disabled).toBe(false);
    lockEditor(ed, 'replacing'); await settle();
    for (const l of ['Bold', 'Italic', 'Heading', 'Scene break', 'Insert image', 'Move block up (Alt+Up)']) expect(btn(l).disabled).toBe(true);
    expect(btn('Find and replace').disabled).toBe(false);
    unlockEditor(ed); await settle();
    expect(btn('Bold').disabled).toBe(false);
  });

  it('Ctrl+F works on a layout where the F key types another letter', async () => {
    await render({ find: true });
    const e = new KeyboardEvent('keydown', { key: 'а', code: 'KeyF', ctrlKey: true, bubbles: true, cancelable: true });
    window.dispatchEvent(e); await settle();
    expect(e.defaultPrevented).toBe(true);
    expect(document.querySelector('[role="search"]')).not.toBeNull();
  });
});
