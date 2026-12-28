// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import LocalAiSetup from './LocalAiSetup.svelte';
import type { AiStatus, ChatChoices, LocalAiApi, PullEvent } from './types';

const DOWNLOAD: AiStatus = { state: 'needs_setup', step: 'download_models', models: [{ role: 'embedding', size_bytes: 274_302_030 }, { role: 'chat', size_bytes: 2_497_293_316 }], total_bytes: 2_771_595_346, free_disk_bytes: 100e9 };

const CHOICES: ChatChoices = {
  models: [{ tag: 'qwen3:8b', size_bytes: 5_225_387_677, recommended: true }, { tag: 'llama3.1:8b', size_bytes: 4_920_000_000, recommended: false }],
  selected: 'qwen3:8b', custom: false, fell_back_from: null
};
const READY: AiStatus = { state: 'ready', embedding_id: 'abc' };

function fakeApi(statuses: AiStatus[], extra: Partial<LocalAiApi> = {}) {
  type Mocked = { [K in keyof LocalAiApi]: ReturnType<typeof vi.fn<LocalAiApi[K]>> };
  let i = 0;
  const api = {
    status: vi.fn(async () => statuses[Math.min(i++, statuses.length - 1)]),
    startOllama: vi.fn(async () => true),
    pull: vi.fn(async (_cb: (e: PullEvent) => void) => {}),
    cancelPull: vi.fn(async () => {}),
    openUrl: vi.fn(async () => {}),
    chatChoices: vi.fn(async () => CHOICES),
    setChatModel: vi.fn(async (_tag: string | null) => {}),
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
    // Ollama is not reachable (or not used), so there is no list to offer.
    await show(fakeApi([s as AiStatus], { chatChoices: vi.fn(async () => { throw { code: 'unavailable', message: 'no list' }; }) }));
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

describe('Advanced chat model picker on a computer under the memory floor', () => {
  const LOW: AiStatus = { state: 'unavailable', reason: 'too_little_memory', ram_gb: 4, needed_gb: 7 };
  const NONE_RECOMMENDED: ChatChoices = {
    models: [{ tag: 'llama3.1:8b', size_bytes: 4_920_000_000, recommended: false }, { tag: 'qwen3:8b', size_bytes: 5_225_387_677, recommended: false }],
    selected: '', custom: false, fell_back_from: null
  };
  const disclosure = () => [...document.querySelectorAll('details')].find((d) => /Advanced: choose the chat model/.test(d.querySelector('summary')?.textContent ?? '')) as HTMLDetailsElement | undefined;

  it('offers the installed models, with no recommendation and no restore button', async () => {
    const api = fakeApi([LOW], { chatChoices: vi.fn(async () => NONE_RECOMMENDED) });
    await show(api);
    expect(api.chatChoices).toHaveBeenCalled();
    const d = disclosure()!;
    expect(d).toBeDefined();
    d.open = true;
    expect(d.querySelectorAll('input[type="radio"]')).toHaveLength(2);
    expect([...d.querySelectorAll('input[type="radio"]')].some((r) => (r as HTMLInputElement).checked)).toBe(false);
    expect(text()).not.toMatch(/recommended for this computer/);
    expect(button(/Use the recommended model/)).toBeUndefined();
    expect(button(/^Use this model$/)!.disabled).toBe(true);
    expect(document.querySelector('[data-testid="unavailable"]')!.textContent).toMatch(/already have a chat model installed/);
    expect(text()).toMatch(/274 MB/);
  });

  it('chooses one, then moves on when the status changes', async () => {
    const api = fakeApi([LOW, READY], { chatChoices: vi.fn().mockResolvedValueOnce(NONE_RECOMMENDED).mockResolvedValue({ ...NONE_RECOMMENDED, selected: 'qwen3:8b', custom: true }) });
    await show(api);
    disclosure()!.open = true;
    ([...disclosure()!.querySelectorAll('input[type="radio"]')][1] as HTMLInputElement).click(); await settle();
    button(/^Use this model$/)!.click(); await settle();
    expect(api.setChatModel).toHaveBeenCalledWith('qwen3:8b');
    expect(document.querySelector('[data-testid="ready"]')).not.toBeNull();
  });

  it('says no chat model is chosen now, not that the recommended one is back, when a removed model leaves none', async () => {
    await show(fakeApi([LOW], { chatChoices: vi.fn(async () => ({ ...NONE_RECOMMENDED, fell_back_from: 'llama3.2:3b' })) }));
    const n = document.querySelector('[data-testid="fell-back"]')!.textContent!;
    expect(n).toContain('llama3.2:3b');
    expect(n).toMatch(/no longer installed/);
    expect(n).toMatch(/No chat model is chosen now/);
    expect(n).not.toMatch(/recommended/);
  });

  it('tells the user to reopen the page if Ollama is started later', async () => {
    await show(fakeApi([LOW]));
    expect(document.querySelector('[data-testid="unavailable"]')!.textContent).toMatch(/start Ollama after opening this page, reopen it/);
  });

  it('stays hidden, with no error banner, when the list cannot be read', async () => {
    await show(fakeApi([LOW], { chatChoices: vi.fn(async () => { throw { code: 'ollama_stopped', message: 'Ollama is not running.' }; }) }));
    expect(disclosure()).toBeUndefined();
    expect(document.querySelector('[role="alert"]')).toBeNull();
    expect(text()).toContain("Local AI isn't available");
    expect(text()).toMatch(/about 4 GB of memory/);
  });
});

describe('Advanced chat model picker', () => {
  const disclosure = () => [...document.querySelectorAll('details')].find((d) => /Advanced: choose the chat model/.test(d.querySelector('summary')?.textContent ?? '')) as HTMLDetailsElement | undefined;
  const radios = () => [...disclosure()!.querySelectorAll('input[type="radio"]')] as HTMLInputElement[];

  it('is closed by default and lists one radio per model with the selected one checked', async () => {
    await show(fakeApi([READY]));
    const d = disclosure()!;
    expect(d).toBeDefined();
    expect(d.open).toBe(false);
    d.open = true;
    expect(radios()).toHaveLength(2);
    expect(radios().map((r) => r.checked)).toEqual([true, false]);
    expect(text()).toContain('llama3.1:8b');
    expect(text()).toContain('recommended for this computer');
  });

  it('sets the chosen model once, then re-reads status and choices', async () => {
    const after: ChatChoices = { ...CHOICES, selected: 'llama3.1:8b', custom: true };
    const api = fakeApi([READY, READY], { chatChoices: vi.fn().mockResolvedValueOnce(CHOICES).mockResolvedValue(after) });
    await show(api);
    disclosure()!.open = true;
    radios()[1].click(); await settle();
    expect(api.setChatModel).not.toHaveBeenCalled(); // selecting only selects
    button(/^Use this model$/)!.click(); await settle();
    expect(api.setChatModel).toHaveBeenCalledTimes(1);
    expect(api.setChatModel).toHaveBeenCalledWith('llama3.1:8b');
    expect(api.status).toHaveBeenCalledTimes(2);
    expect(api.chatChoices).toHaveBeenCalledTimes(2);
    expect(radios().map((r) => r.checked)).toEqual([false, true]);
  });

  it('restores the recommendation with null, and the button is disabled unless custom', async () => {
    await show(fakeApi([READY]));
    expect(button(/Use the recommended model/)!.disabled).toBe(true);
    unmount(app!); app = undefined; document.body.innerHTML = '';
    const api = fakeApi([READY, READY], { chatChoices: vi.fn(async () => ({ ...CHOICES, selected: 'llama3.1:8b', custom: true })) });
    await show(api);
    const b = button(/Use the recommended model/)!;
    expect(b.disabled).toBe(false);
    b.click(); await settle();
    expect(api.setChatModel).toHaveBeenCalledWith(null);
  });

  it('says when the chosen model is gone and the recommendation is back in use', async () => {
    await show(fakeApi([READY], { chatChoices: vi.fn(async () => ({ ...CHOICES, fell_back_from: 'llama3.2:3b' })) }));
    const t = text();
    expect(t).toContain('llama3.2:3b');
    expect(t).toContain('no longer installed');
    expect(t).toContain('recommended');
  });

  it('still shows a selected model that the list omitted', async () => {
    await show(fakeApi([READY], { chatChoices: vi.fn(async () => ({ ...CHOICES, models: [CHOICES.models[1]], selected: 'qwen3:8b', custom: true })) }));
    disclosure()!.open = true;
    expect(radios()).toHaveLength(2);
    const sel = radios().find((r) => r.checked)!;
    expect(sel.value).toBe('qwen3:8b');
  });

  it.each([
    [{ state: 'needs_setup', step: 'install_ollama', download_url: 'u' }, false],
    [{ state: 'needs_setup', step: 'start_ollama', can_auto_start: true }, false],
    [{ state: 'needs_setup', step: 'update_ollama', found: '0.5.1', download_url: 'u' }, false],
    [{ state: 'unavailable', reason: 'port_in_use' }, false],
    [READY, true],
    [DOWNLOAD, true]
  ])('is shown only when the models can be listed: %o', async (s, present) => {
    const api = fakeApi([s as AiStatus]);
    await show(api);
    expect(disclosure() !== undefined).toBe(present);
    if (!present) expect(api.chatChoices).not.toHaveBeenCalled();
  });

  it('shows a failed change in the error banner and keeps the previous selection', async () => {
    const api = fakeApi([READY, READY], { setChatModel: vi.fn(async () => { throw { code: 'internal', message: 'That model is not installed.' }; }) });
    await show(api);
    disclosure()!.open = true;
    radios()[1].click(); await settle();
    button(/^Use this model$/)!.click(); await settle();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('That model is not installed.');
    expect(radios().map((r) => r.checked)).toEqual([true, false]);
  });
  it('shows the change failure, not an older download failure', async () => {
    const api = fakeApi([DOWNLOAD, DOWNLOAD, DOWNLOAD], {
      pull: vi.fn(async () => { throw { code: 'offline', message: 'Download failed earlier.' }; }),
      setChatModel: vi.fn(async () => { throw { code: 'internal', message: 'That model is not installed.' }; })
    });
    await show(api);
    button(/^Download$/)!.click(); await settle();
    expect(document.querySelector('[role="alert"]')!.textContent).toContain('Download failed earlier.');
    disclosure()!.open = true;
    radios()[1].click(); await settle();
    button(/^Use this model$/)!.click(); await settle();
    const alert = document.querySelector('[role="alert"]')!.textContent!;
    expect(alert).toContain('That model is not installed.');
    expect(alert).not.toContain('Download failed earlier.');
    expect(radios().map((r) => r.checked)).toEqual([true, false]);
  });

  it('commits only when the button is pressed, and the button is off while the selection is the model in use', async () => {
    const api = fakeApi([READY, READY]);
    await show(api);
    disclosure()!.open = true;
    expect(button(/^Use this model$/)!.disabled).toBe(true);
    radios()[1].click(); await settle();
    expect(api.setChatModel).not.toHaveBeenCalled();
    expect(radios()[1].disabled).toBe(false);
    expect(button(/^Use this model$/)!.disabled).toBe(false);
    radios()[0].click(); await settle();
    expect(button(/^Use this model$/)!.disabled).toBe(true);
  });

  it('ignores a second commit while one is running, keeps the radios enabled, and returns focus to the pressed button', async () => {
    let done!: () => void;
    const after: ChatChoices = { ...CHOICES, selected: 'llama3.1:8b', custom: true };
    const api = fakeApi([READY, READY], {
      chatChoices: vi.fn().mockResolvedValueOnce(CHOICES).mockResolvedValue(after),
      setChatModel: vi.fn(() => new Promise<void>((r) => { done = r; }))
    });
    await show(api);
    disclosure()!.open = true;
    radios()[1].click(); await settle();
    const b = button(/^Use this model$/)!;
    b.click(); await settle();
    expect(radios().every((r) => !r.disabled)).toBe(true);
    b.click(); button(/Use the recommended model/)!.click(); await settle();
    expect(api.setChatModel).toHaveBeenCalledTimes(1);
    done(); await settle();
    expect(button(/^Use this model$/)!.disabled).toBe(true);
    expect(document.activeElement).toBe(radios().find((r) => r.checked));
  });

  it('shows which model is in use and why', async () => {
    await show(fakeApi([READY]));
    expect(document.querySelector('[data-testid="in-use"]')!.textContent).toBe('In use: qwen3:8b (recommended for this computer)');
    unmount(app!); app = undefined; document.body.innerHTML = '';
    await show(fakeApi([READY], { chatChoices: vi.fn(async () => ({ ...CHOICES, selected: 'llama3.1:8b', custom: true })) }));
    expect(document.querySelector('[data-testid="in-use"]')!.textContent).toBe('In use: llama3.1:8b (your choice)');
  });

  it('chooses "none" (the recommendation) when the recommended radio is selected while a custom model is in use', async () => {
    const api = fakeApi([READY, READY], { chatChoices: vi.fn(async () => ({ ...CHOICES, selected: 'llama3.1:8b', custom: true })) });
    await show(api);
    disclosure()!.open = true;
    radios()[0].click(); await settle(); // qwen3:8b is the recommended one
    button(/^Use this model$/)!.click(); await settle();
    expect(api.setChatModel).toHaveBeenCalledWith(null);
  });

  it('shows the fall-back notice outside the closed disclosure', async () => {
    await show(fakeApi([READY], { chatChoices: vi.fn(async () => ({ ...CHOICES, fell_back_from: 'llama3.2:3b' })) }));
    const note = document.querySelector('[data-testid="fell-back"]')!;
    expect(note.textContent).toContain('llama3.2:3b');
    expect(disclosure()!.contains(note)).toBe(false);
  });

  it('keeps the Download label after a failed model change at the download step', async () => {
    const api = fakeApi([DOWNLOAD, DOWNLOAD], { setChatModel: vi.fn(async () => { throw { code: 'internal', message: 'That model is not installed.' }; }) });
    await show(api);
    disclosure()!.open = true;
    radios()[1].click(); await settle();
    button(/^Use this model$/)!.click(); await settle();
    expect(document.querySelector('[role="alert"]')).not.toBeNull();
    expect(button(/^Download$/)).toBeDefined();
    expect(button(/Resume download/)).toBeUndefined();
  });
});
