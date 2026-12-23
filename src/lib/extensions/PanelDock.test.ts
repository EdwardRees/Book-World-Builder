// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import type { ExtensionInfo } from './types';

const mocks = vi.hoisted(() => ({ infos: [] as unknown[], invoke: null as unknown, path: { pathname: '/write' } }));
vi.mock('$app/state', () => ({ page: { url: mocks.path } }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...a: unknown[]) => (mocks.invoke as (...x: unknown[]) => unknown)(...a) }));
vi.mock('./instance', () => ({
  getRuntime: async () => ({
    onChange: () => {},
    badges: new Map([['a.x', '3']]),
    refresh: async () => {},
    enabled: () => (mocks.infos as ExtensionInfo[]).filter((i) => i.enabled),
    brokerFor: () => () => ({}),
    track: () => () => {},
  }),
}));
vi.mock('./host-frame.svelte', async () => ({ default: (await import('./__fixtures__/FakeFrame.svelte')).default }));

import PanelDock from './PanelDock.svelte';

const ext = (id: string, over: Partial<ExtensionInfo> = {}, surfaces: { id: string; type: 'panel' | 'page'; title: string }[] = [{ id: 'p', type: 'panel', title: 'Ask' }]): ExtensionInfo =>
  ({ id, name: id, version: '1.0.0', pending_version: null, enabled: true, source: 'file', last_error: null, grants: [{ permission: 'ui', scope: { kind: 'all' } }],
    manifest: { id, name: id, version: '1.0.0', description: '', author: '', api_version: 1, min_app_version: null, entry: 'index.html', permissions: [], contributes: { surfaces: surfaces.map((s) => ({ ...s, icon: 'puzzle' })), settings: [] } }, ...over }) as ExtensionInfo;

let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 12; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const tabs = () => [...document.querySelectorAll('.tab')] as HTMLButtonElement[];
const frames = () => [...document.querySelectorAll('[data-fake-frame]')] as HTMLElement[];
const show = async () => { app = mount(PanelDock, { target: document.body }); await settle(); };

afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; mocks.infos = []; });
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
    expect(frames()).toHaveLength(0);
    tabs()[0].click();
    await settle();
    expect(frames()).toHaveLength(1);
    expect(frames()[0].getAttribute('data-src')).toBe('ext://localhost/a.x/1.0.0/');
    expect(frames()[0].getAttribute('data-hidden')).toBe('false');
  });

  it('closing hides the same frame instead of destroying it, and reopening reuses it', async () => {
    mocks.infos = [ext('a.x')];
    await show();
    tabs()[0].click();
    await settle();
    const first = frames()[0];
    tabs()[0].click();
    await settle();
    expect(frames()).toHaveLength(1);
    expect(frames()[0]).toBe(first);
    expect(first.getAttribute('data-hidden')).toBe('true');
    tabs()[0].click();
    await settle();
    expect(frames()[0]).toBe(first);
    expect(first.getAttribute('data-hidden')).toBe('false');
  });

  it('keeps one panel open at a time, with both frames alive', async () => {
    mocks.infos = [ext('a.x'), ext('b.x')];
    await show();
    tabs()[0].click();
    await settle();
    tabs()[1].click();
    await settle();
    expect(frames()).toHaveLength(2);
    expect(frames().map((f) => f.getAttribute('data-hidden'))).toEqual(['true', 'false']);
  });
});
