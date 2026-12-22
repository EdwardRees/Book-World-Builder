// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import LocalAiSetup from './LocalAiSetup.svelte';
import type { AiStatus, LocalAiApi, PullEvent } from './types';

const DOWNLOAD: AiStatus = { state: 'needs_setup', step: 'download_models', models: [{ role: 'embedding', size_bytes: 274_302_030 }, { role: 'chat', size_bytes: 2_497_293_316 }], total_bytes: 2_771_595_346, free_disk_bytes: 100e9 };

function fakeApi(statuses: AiStatus[], extra: Partial<LocalAiApi> = {}) {
  type Mocked = { [K in keyof LocalAiApi]: ReturnType<typeof vi.fn<LocalAiApi[K]>> };
  let i = 0;
  const api = {
    status: vi.fn(async () => statuses[Math.min(i++, statuses.length - 1)]),
    startOllama: vi.fn(async () => true),
    pull: vi.fn(async (_cb: (e: PullEvent) => void) => {}),
    cancelPull: vi.fn(async () => {}),
    openUrl: vi.fn(async () => {}),
    ...extra
  };
  return api as unknown as Mocked;
}

let app: ReturnType<typeof mount> | undefined;
const settle = async () => { for (let i = 0; i < 10; i++) { await tick(); await Promise.resolve(); } flushSync(); };
const text = () => document.body.textContent!.replace(/\s+/g, ' ');
const button = (label: RegExp) => [...document.querySelectorAll('button')].find((b) => label.test(b.textContent!)) as HTMLButtonElement | undefined;
const show = async (api: LocalAiApi) => { app = mount(LocalAiSetup, { target: document.body, props: { api } }); await settle(); };

beforeEach(() => vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] }));
afterEach(() => { vi.useRealTimers(); if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

describe('Local AI setup screen', () => {
  it('offers one Download Ollama button when Ollama is missing, and opens the official page', async () => {
    const api = fakeApi([{ state: 'needs_setup', step: 'install_ollama', download_url: 'https://ollama.com/download' }]);
    await show(api);
    expect(text()).toContain('Step 1 of 2');
    button(/Download Ollama/)!.click();
    expect(api.openUrl).toHaveBeenCalledWith('https://ollama.com/download');
    expect(document.querySelectorAll('button')).toHaveLength(1);
  });

  it('keeps checking by itself and moves to the next step when Ollama appears', async () => {
    const api = fakeApi([
      { state: 'needs_setup', step: 'install_ollama', download_url: 'u' },
      { state: 'needs_setup', step: 'install_ollama', download_url: 'u' },
      DOWNLOAD
    ]);
    await show(api);
    expect(text()).toContain('Step 1 of 2');
    vi.advanceTimersByTime(2000); await settle();
    vi.advanceTimersByTime(2000); await settle();
    expect(text()).toContain('Step 2 of 2');
    expect(api.status).toHaveBeenCalledTimes(3);
    vi.advanceTimersByTime(10_000); await settle();
    expect(api.status).toHaveBeenCalledTimes(3); // no polling once nothing outside the app is awaited
  });

  it('tries to open an installed Ollama once, on its own', async () => {
    const api = fakeApi([{ state: 'needs_setup', step: 'start_ollama', can_auto_start: true }]);
    await show(api);
    expect(api.startOllama).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(6000); await settle();
    expect(api.startOllama).toHaveBeenCalledTimes(1);
    button(/Try to open it again/)!.click();
    expect(api.startOllama).toHaveBeenCalledTimes(2);
  });

  it('asks for an update when Ollama is too old', async () => {
    await show(fakeApi([{ state: 'needs_setup', step: 'update_ollama', found: '0.5.1', download_url: 'u' }]));
    expect(text()).toContain('version 0.5.1');
  });

  it('shows what the download is and blocks it when the disk is too full', async () => {
    await show(fakeApi([{ ...DOWNLOAD, free_disk_bytes: 1e9 } as AiStatus]));
    expect(text()).toContain('2.8 GB');
    expect(text()).toContain('only 1.0 GB is free');
    expect(button(/^Download$/)!.disabled).toBe(true);
  });

  it('shows one progress bar with plain-language phases, then moves to Ready', async () => {
    let finish!: () => void;
    let emit!: (e: PullEvent) => void;
    const api = fakeApi([DOWNLOAD, { state: 'ready', embedding_id: 'abc' }], {
      pull: vi.fn((cb: (e: PullEvent) => void) => { emit = cb; return new Promise<void>((r) => { finish = r; }); })
    });
    await show(api);
    button(/^Download$/)!.click(); await settle();
    emit({ kind: 'progress', role: 'chat', phase: 'downloading', completed: 1, total: 2, overall_completed: 1_385_797_673, overall_total: 2_771_595_346 });
    await settle();
    const bar = document.querySelector('progress') as HTMLProgressElement;
    expect(bar.value).toBe(50);
    expect(text()).toContain('Downloading the answering model…');
    expect(text()).toContain('1.4 GB of 2.8 GB');
    expect(text()).not.toMatch(/qwen|nomic|ollama pull/i);
    finish(); await settle();
    expect(document.querySelector('[data-testid="ready"]')).not.toBeNull();
    expect(text()).toContain('Local AI is ready');
  });

  it('pauses by cancelling and offers to resume', async () => {
    let reject!: (e: unknown) => void;
    const api = fakeApi([DOWNLOAD, DOWNLOAD], { pull: vi.fn(() => new Promise<void>((_, r) => { reject = r; })) });
    await show(api);
    button(/^Download$/)!.click(); await settle();
    button(/Pause/)!.click();
    expect(api.cancelPull).toHaveBeenCalled();
    reject({ code: 'cancelled', message: 'Cancelled.' }); await settle();
    expect(text()).toContain('Paused');
    expect(button(/Resume download/)).toBeDefined();
    expect(document.querySelector('[role="alert"]')).toBeNull(); // pausing is not an error
  });

  it('explains a failed download in plain words, with details tucked away and a way to resume', async () => {
    const api = fakeApi([DOWNLOAD, DOWNLOAD], { pull: vi.fn(async () => { throw { code: 'offline', message: "Couldn't download. Check that you're online.", detail: 'dial tcp: no such host' }; }) });
    await show(api);
    button(/^Download$/)!.click(); await settle();
    const alert = document.querySelector('[role="alert"]')!;
    expect(alert.textContent).toContain("Couldn't download");
    expect(alert.querySelector('details code')!.textContent).toBe('dial tcp: no such host');
    expect(button(/Resume download/)).toBeDefined();
  });

  it.each([
    [{ state: 'unavailable', reason: 'too_little_memory', ram_gb: 4, needed_gb: 7 }, /about 4 GB of memory.*at least 7 GB/],
    [{ state: 'unavailable', reason: 'remote_endpoint' }, /another computer/],
    [{ state: 'unavailable', reason: 'port_in_use' }, /Another program/]
  ])('says plainly when local AI cannot work here: %o', async (s, re) => {
    await show(fakeApi([s as AiStatus]));
    expect(document.querySelector('[data-testid="unavailable"]')).not.toBeNull();
    expect(text()).toMatch(re);
    expect(text()).toContain("Local AI isn't available");
    expect(document.querySelectorAll('button')).toHaveLength(0);
  });

  it('shows a status failure instead of hanging', async () => {
    await show(fakeApi([], { status: vi.fn(async () => { throw { code: 'internal', message: 'Unexpected problem.' }; }) }));
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('Unexpected problem.');
  });

  it('stops checking when the screen is left', async () => {
    const api = fakeApi([{ state: 'needs_setup', step: 'install_ollama', download_url: 'u' }]);
    await show(api);
    unmount(app!); app = undefined;
    const calls = api.status.mock.calls.length;
    vi.advanceTimersByTime(20_000); await settle();
    expect(api.status.mock.calls.length).toBe(calls);
  });
});
