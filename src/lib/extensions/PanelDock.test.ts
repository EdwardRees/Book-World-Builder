// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { ExtensionInfo } from './types';

const mocks = vi.hoisted(() => ({ infos: [] as unknown[], invoke: null as unknown, path: { pathname: '/write' } }));
vi.mock('$app/state', () => ({ page: { url: mocks.path } }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...a: unknown[]) => (mocks.invoke as (...x: unknown[]) => unknown)(...a) }));
vi.mock('./instance', () => ({
  getRuntime: async () => ({
    subscribe: () => () => {},
    badges: new Map([['a.x', '3']]),
    refresh: async () => {},
    enabled: () => (mocks.infos as ExtensionInfo[]).filter((i) => i.enabled),
    brokerFor: () => () => ({}),
    track: () => () => {},
  }),
}));
vi.mock('./host-frame.svelte', async () => ({ default: (await import('./__fixtures__/FakeFrame.svelte')).default }));

import PanelDock from './PanelDock.svelte';
import FrameLayer from './FrameLayer.svelte';
import { frames } from './frames.svelte';

const ext = (id: string, over: Partial<ExtensionInfo> = {}, surfaces: { id: string; type: 'panel' | 'page'; title: string }[] = [{ id: 'p', type: 'panel', title: 'Ask' }]): ExtensionInfo =>
  ({ id, name: id, version: '1.0.0', pending_version: null, enabled: true, source: 'file', last_error: null, grants: [{ permission: 'ui', scope: { kind: 'all' } }],
    manifest: { id, name: id, version: '1.0.0', description: '', author: '', api_version: 1, min_app_version: null, entry: 'index.html', permissions: [], contributes: { surfaces: surfaces.map((s) => ({ ...s, icon: 'puzzle' })), settings: [] } }, ...over }) as ExtensionInfo;

let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 12; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const tabs = () => [...document.querySelectorAll('.tab')] as HTMLButtonElement[];
const fakeFrames = () => [...document.querySelectorAll('[data-fake-frame]')] as HTMLElement[];
let layer: ReturnType<typeof mount> | undefined;
const show = async () => { app = mount(PanelDock, { target: document.body }); layer = mount(FrameLayer, { target: document.body }); await settle(); };

afterEach(() => { if (app) unmount(app); if (layer) unmount(layer); layer = undefined; frames.reset(); app = undefined; document.body.innerHTML = ''; mocks.infos = []; });
mocks.invoke = async (cmd: string, args: { id: string }) => (cmd === 'ext_frame_url' ? `ext://localhost/${args.id}/1.0.0/` : null);
globalThis.ResizeObserver ??= class { observe() {} disconnect() {} unobserve() {} } as never;

describe('panel dock', () => {
  it('shows nothing when no extension has a panel', async () => {
    mocks.infos = [ext('a.x', {}, [{ id: 'pg', type: 'page', title: 'Page' }])];
    await show();
    expect(tabs()).toHaveLength(0);
  });

  it('lists panels only for enabled extensions that may show UI', async () => {
    mocks.infos = [ext('a.x'), ext('b.x', { enabled: false }), ext('c.x', { grants: [] })];
    await show();
    expect(tabs().map((t) => t.textContent!.trim())).toEqual(['Ask 3']);
  });

  it('opens a panel without creating a frame until it is first opened', async () => {
    mocks.infos = [ext('a.x')];
    await show();
    expect(fakeFrames()).toHaveLength(0);
    tabs()[0].click();
    await settle();
    expect(fakeFrames()).toHaveLength(1);
    expect(fakeFrames()[0].getAttribute('data-src')).toBe('ext://localhost/a.x/1.0.0/');
    expect(fakeFrames()[0].getAttribute('data-hidden')).toBe('false');
  });

  it('closing hides the same frame instead of destroying it, and reopening reuses it', async () => {
    mocks.infos = [ext('a.x')];
    await show();
    tabs()[0].click();
    await settle();
    const first = fakeFrames()[0];
    tabs()[0].click();
    await settle();
    expect(fakeFrames()).toHaveLength(1);
    expect(fakeFrames()[0]).toBe(first);
    expect(first.getAttribute('data-hidden')).toBe('true');
    tabs()[0].click();
    await settle();
    expect(fakeFrames()[0]).toBe(first);
    expect(first.getAttribute('data-hidden')).toBe('false');
  });

  it('keeps one panel open at a time, with both frames alive', async () => {
    mocks.infos = [ext('a.x'), ext('b.x')];
    await show();
    tabs()[0].click();
    await settle();
    tabs()[1].click();
    await settle();
    expect(fakeFrames()).toHaveLength(2);
    expect(fakeFrames().map((f) => f.getAttribute('data-hidden'))).toEqual(['true', 'false']);
  });
});

describe('frame layer', () => {
  it('shows a frame only while something claims a place for it, and never recreates it', async () => {
    mocks.infos = [ext('a.x', {}, [{ id: 'pg', type: 'page', title: 'Page' }])];
    await show();
    const el = document.createElement('div');
    document.body.append(el);
    frames.ensure('a.x/pg', 'ext://localhost/a.x/1.0.0/');
    await settle();
    const node = fakeFrames()[0];
    expect(node.getAttribute('data-hidden')).toBe('true');
    frames.show('a.x/pg', el);
    await settle();
    expect(fakeFrames()[0]).toBe(node);
    expect(node.getAttribute('data-hidden')).toBe('false');
    frames.hide('a.x/pg', el);
    await settle();
    expect(fakeFrames()[0]).toBe(node);
    expect(node.getAttribute('data-hidden')).toBe('true');
  });

  it('a later claim is not undone by an earlier one letting go', async () => {
    const a = document.createElement('div'), b = document.createElement('div');
    frames.show('k', a);
    frames.show('k', b);
    frames.hide('k', a);
    expect(frames.slots['k']).toBe(b);
    frames.hide('k', b);
    expect(frames.slots['k']).toBeNull();
  });

  it('destroys a frame whose extension is switched off, and makes none for one that may not show UI', async () => {
    mocks.infos = [ext('a.x', {}, [{ id: 'pg', type: 'page', title: 'Page' }]), ext('b.x', { grants: [] }, [{ id: 'pg', type: 'page', title: 'Page' }])];
    await show();
    frames.ensure('a.x/pg', 'ext://localhost/a.x/1.0.0/');
    frames.ensure('b.x/pg', 'ext://localhost/b.x/1.0.0/');
    await settle();
    expect(fakeFrames().map((f) => f.getAttribute('data-src'))).toEqual(['ext://localhost/a.x/1.0.0/']);
  });
});
