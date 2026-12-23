// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { ExtensionInfo } from './types';

const mocks = vi.hoisted(() => ({ infos: [] as unknown[], url: new URL('http://x/extensions/view?id=a.x&surface=pg'), on: true }));
vi.mock('$app/state', () => ({ page: { url: mocks.url } }));
vi.mock('$lib/stores/settings.svelte', () => ({ settings: { get extensions() { return mocks.on; } } }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: async (_c: string, a: { id: string }) => `ext://localhost/${a.id}/1.0.0/` }));
vi.mock('./api', () => ({ extensionsApi: { setEnabled: async () => ({}) } }));
vi.mock('./instance', () => ({
  getRuntime: async () => ({ subscribe: () => () => {}, refresh: async () => {}, enabled: () => (mocks.infos as ExtensionInfo[]).filter((i) => i.enabled), brokerFor: () => () => ({}), track: () => () => {}, badges: new Map() }),
}));
vi.mock('./host-frame.svelte', async () => ({ default: (await import('./__fixtures__/FakeFrame.svelte')).default }));

import ExtensionView from './ExtensionView.svelte';
import FrameLayer from './FrameLayer.svelte';
import { frames } from './frames.svelte';

const ext = (over: Partial<ExtensionInfo> = {}, type: 'page' | 'panel' = 'page'): ExtensionInfo =>
  ({ id: 'a.x', name: 'A', version: '1.0.0', pending_version: null, enabled: true, source: 'file', last_error: null, grants: [{ permission: 'ui', scope: { kind: 'all' } }],
    manifest: { id: 'a.x', name: 'A', version: '1.0.0', description: '', author: '', api_version: 1, min_app_version: null, entry: 'index.html', permissions: [], contributes: { surfaces: [{ id: 'pg', type, title: 'Page', icon: 'puzzle' }], settings: [] } }, ...over }) as ExtensionInfo;

let view: ReturnType<typeof mount> | undefined;
let layer: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 12; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const fake = () => [...document.querySelectorAll('[data-fake-frame]')] as HTMLElement[];
const text = () => document.body.textContent!.replace(/\s+/g, ' ');
afterEach(() => { if (view) unmount(view); if (layer) unmount(layer); view = layer = undefined; frames.reset(); document.body.innerHTML = ''; mocks.infos = []; mocks.on = true; });
globalThis.ResizeObserver ??= class { observe() {} disconnect() {} unobserve() {} } as never;

describe('extension page', () => {
  it('keeps the same frame alive when you leave the page and shows it again on return', async () => {
    mocks.infos = [ext()];
    layer = mount(FrameLayer, { target: document.body });
    view = mount(ExtensionView, { target: document.body });
    await settle();
    expect(fake()).toHaveLength(1);
    const node = fake()[0];
    expect(node.getAttribute('data-hidden')).toBe('false');

    unmount(view);
    await settle();
    expect(fake()[0]).toBe(node);
    expect(node.getAttribute('data-hidden')).toBe('true');

    view = mount(ExtensionView, { target: document.body });
    await settle();
    expect(fake()).toHaveLength(1);
    expect(fake()[0]).toBe(node);
    expect(node.getAttribute('data-hidden')).toBe('false');
  });

  it('refuses a panel surface, a missing extension and a switched-off feature, and makes no frame', async () => {
    mocks.infos = [ext({}, 'panel')];
    view = mount(ExtensionView, { target: document.body });
    await settle();
    expect(text()).toContain('no such page');
    unmount(view);
    mocks.infos = [];
    view = mount(ExtensionView, { target: document.body });
    await settle();
    expect(text()).toContain('not installed or is switched off');
    unmount(view);
    mocks.on = false;
    view = mount(ExtensionView, { target: document.body });
    await settle();
    expect(text()).toContain('Extensions are switched off');
    expect(fake()).toHaveLength(0);
    expect(frames.alive).toEqual([]);
  });
});
