// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
const store = vi.hoisted(() => ({ extensions: true, setExtensions: async (_v: boolean) => {} }));
vi.mock('$lib/stores/settings.svelte', () => ({ settings: store }));
import ExtensionsPage from './ExtensionsPage.svelte';
import type { ExtensionInfo, ExtensionsApi, Manifest, StagePreview } from './types';

const manifest = (over: Partial<Manifest> = {}): Manifest => ({
  id: 'com.example.qa', name: 'World Q&A', version: '1.0.0', description: 'Ask your world.', author: 'Example', api_version: 1, min_app_version: null, entry: 'index.html',
  permissions: [{ permission: 'book.read', scope: 'chosen' }, { permission: 'ai', scope: 'all' }],
  contributes: { surfaces: [], settings: [] }, ...over,
});
const info = (over: Partial<ExtensionInfo> = {}): ExtensionInfo => ({ id: 'com.example.qa', name: 'World Q&A', version: '1.0.0', pending_version: null, enabled: false, source: 'file', last_error: null, manifest: manifest(), grants: [], ...over });

function fakeApi(over: Partial<ExtensionsApi> = {}) {
  let installed: ExtensionInfo[] = [];
  const preview: StagePreview = { token: 't1', manifest: manifest(), installed_version: null, dev: false, asks_for_more: false };
  const api = {
    list: vi.fn(async () => installed),
    pickFile: vi.fn(async () => '/tmp/qa.zip'),
    pickFolder: vi.fn(async () => '/tmp/src'),
    stage: vi.fn(async () => preview),
    stageDir: vi.fn(async () => ({ ...preview, dev: true })),
    confirm: vi.fn(async (_t: string, grants, enable: boolean) => { installed = [info({ enabled: enable, grants })]; return { info: installed[0], outcome: 'installed' as const, reset_settings: [] }; }),
    cancel: vi.fn(async () => {}),
    setGrants: vi.fn(async (_id: string, grants) => { installed = [{ ...installed[0], grants }]; return installed[0]; }),
    setEnabled: vi.fn(async (_id: string, on: boolean) => { installed = [{ ...installed[0], enabled: on }]; return installed[0]; }),
    remove: vi.fn(async () => { installed = []; }),
    settings: vi.fn(async () => ({})),
    setSetting: vi.fn(async (_i: string, _k: string, v: unknown) => v),
    resetSettings: vi.fn(async () => {}),
    worlds: vi.fn(async () => [{ id: 'w1', name: 'Ashfall' }, { id: 'w2', name: 'Tidewater' }]),
    ...over,
  };
  return { api: api as unknown as ExtensionsApi & typeof api, seed: (x: ExtensionInfo[]) => (installed = x) };
}

let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 10; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const text = () => document.body.textContent!.replace(/\s+/g, ' ');
const button = (label: RegExp) => [...document.querySelectorAll('button')].find((b) => label.test(b.textContent!)) as HTMLButtonElement | undefined;
const box = (label: RegExp) => [...document.querySelectorAll('label')].find((l) => label.test(l.textContent!))!.querySelector('input') as HTMLInputElement;
const show = async (api: ExtensionsApi) => { app = mount(ExtensionsPage, { target: document.body, props: { api } }); await settle(); };
afterEach(() => { store.extensions = true; if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

describe('Extensions page', () => {
  it('shows only a way to turn extensions on while they are off, and loads nothing', async () => {
    store.extensions = false;
    const { api } = fakeApi();
    await show(api);
    expect(text()).toContain('Extensions are switched off');
    expect(button(/Turn on extensions/)).toBeTruthy();
    expect(button(/Install from file/)).toBeUndefined();
    expect(api.list).not.toHaveBeenCalled();
  });

  it('says so when nothing is installed', async () => {
    await show(fakeApi().api);
    expect(text()).toContain('No extensions are installed.');
  });

  it('shows what an extension asks for and will not install until books are chosen', async () => {
    const { api } = fakeApi();
    await show(api);
    button(/Install from file/)!.click();
    await settle();
    expect(text()).toContain('Install World Q&A?');
    expect(text()).toContain('Read the books you choose');
    expect(button(/^Install$/)!.disabled).toBe(true);
    box(/Ashfall/).click();
    await settle();
    expect(button(/^Install$/)!.disabled).toBe(false);
  });

  it('installs with exactly the approved grants, then lists the extension as on', async () => {
    const { api } = fakeApi();
    await show(api);
    button(/Install from file/)!.click();
    await settle();
    box(/Ashfall/).click();
    box(/AI model/).click(); // decline AI
    await settle();
    button(/^Install$/)!.click();
    await settle();
    expect(api.confirm).toHaveBeenCalledWith('t1', [{ permission: 'book.read', scope: { kind: 'chosen', worlds: ['w1'] } }], true);
    expect(text()).toContain('World Q&A 1.0.0 is installed');
    expect(text()).toContain('Read the books you choose: Ashfall');
    expect(text()).not.toContain('AI model'); // the AI grant was declined, so it is not listed
  });

  it('cancelling the prompt discards the staged package', async () => {
    const { api } = fakeApi();
    await show(api);
    button(/Install from file/)!.click();
    await settle();
    button(/^Cancel$/)!.click();
    await settle();
    expect(api.cancel).toHaveBeenCalledWith('t1');
    expect(api.confirm).not.toHaveBeenCalled();
  });

  it('shows a plain message when the file is not an extension, and installs nothing', async () => {
    const { api } = fakeApi({ stage: vi.fn(async () => { throw { code: 'invalid_package', message: 'That file is not an InkAlly extension.' }; }) });
    await show(api);
    button(/Install from file/)!.click();
    await settle();
    expect(document.querySelector('[role=alert]')!.textContent).toContain('not an InkAlly extension');
    expect(api.confirm).not.toHaveBeenCalled();
  });

  it('does nothing when the file picker is cancelled', async () => {
    const { api } = fakeApi({ pickFile: vi.fn(async () => null) });
    await show(api);
    button(/Install from file/)!.click();
    await settle();
    expect(api.stage).not.toHaveBeenCalled();
  });

  it('switches an extension on and off', async () => {
    const f = fakeApi();
    f.seed([info()]);
    await show(f.api);
    box(/Off/).click();
    await settle();
    expect(f.api.setEnabled).toHaveBeenCalledWith('com.example.qa', true);
    expect(text()).toContain('On');
  });

  it('asks before removing, and passes the keep-data choice', async () => {
    const f = fakeApi();
    f.seed([info()]);
    await show(f.api);
    button(/Remove…/)!.click();
    await settle();
    expect(f.api.remove).not.toHaveBeenCalled();
    box(/Keep the data/).click();
    button(/^Remove$/)!.click();
    await settle();
    expect(f.api.remove).toHaveBeenCalledWith('com.example.qa', true);
    expect(text()).toContain('No extensions are installed.');
  });

  it('loads a folder as a developer extension and says so, before and after', async () => {
    const { api } = fakeApi({ confirm: vi.fn(async (_t, grants, enable) => ({ info: info({ enabled: enable, grants, source: 'dev' }), outcome: 'installed' as const, reset_settings: [] })) });
    await show(api);
    button(/Load unpacked/)!.click();
    await settle();
    expect(api.pickFolder).toHaveBeenCalled();
    expect(api.stageDir).toHaveBeenCalledWith('/tmp/src');
    expect(api.stage).not.toHaveBeenCalled();
    expect(text()).toContain('developer extension');
    expect(text()).toContain('not been checked or signed');
    box(/Ashfall/).click();
    await settle();
    button(/^Install$/)!.click();
    await settle();
    expect(api.confirm).toHaveBeenCalled();
  });

  it('edits permissions after install: shows what is granted, saves only what is ticked, and can drop books', async () => {
    const f = fakeApi();
    f.seed([info({ enabled: true, grants: [{ permission: 'book.read', scope: { kind: 'chosen', worlds: ['w1'] } }, { permission: 'ai', scope: { kind: 'all' } }] })]);
    await show(f.api);
    button(/Permissions…/)!.click();
    await settle();
    expect(box(/Ashfall/).checked).toBe(true);
    expect(box(/Tidewater/).checked).toBe(false);
    box(/AI model/).click();
    box(/Tidewater/).click();
    await settle();
    button(/^Save$/)!.click();
    await settle();
    expect(f.api.setGrants).toHaveBeenCalledWith('com.example.qa', [{ permission: 'book.read', scope: { kind: 'chosen', worlds: ['w1', 'w2'] } }]);
    expect(text()).toContain('Permissions for World Q&A were saved.');
    expect(text()).not.toContain('AI model that runs');
  });

  it('will not save a book permission with no books chosen', async () => {
    const f = fakeApi();
    f.seed([info({ enabled: true, grants: [{ permission: 'book.read', scope: { kind: 'chosen', worlds: ['w1'] } }] })]);
    await show(f.api);
    button(/Permissions…/)!.click();
    await settle();
    box(/Ashfall/).click();
    await settle();
    expect(button(/^Save$/)!.disabled).toBe(true);
  });

  it('warns when an update is waiting for approval', async () => {
    const f = fakeApi();
    f.seed([info({ pending_version: '2.0.0' })]);
    await show(f.api);
    expect(text()).toContain('Version 2.0.0 is waiting for your approval.');
  });
});
