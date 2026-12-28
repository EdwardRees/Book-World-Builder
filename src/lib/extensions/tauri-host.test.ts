import { describe, expect, it, vi, beforeEach } from 'vitest';

const calls: { cmd: string; args: Record<string, unknown> }[] = [];
let release: (() => void)[] = [];
vi.mock('@tauri-apps/api/core', () => ({
  Channel: class {
    onmessage: (m: unknown) => void = () => {};
  },
  invoke: (cmd: string, args: Record<string, unknown>) => {
    calls.push({ cmd, args });
    if (cmd === 'ai_chat') return new Promise<void>((r) => release.push(r));
    return Promise.resolve(null);
  },
}));

import { createTauriHost } from './tauri-host';

const ui = { openChapter() {}, openEntry() {}, openSettings() {}, openPage() {}, setBadge() {}, notify() {} };

beforeEach(() => {
  calls.length = 0;
  release = [];
});

describe('tauri host chat ids', () => {
  it('gives each extension request its own host id, so ids from different extensions never collide', async () => {
    const h = createTauriHost(ui);
    const a = h.ai.chat('a.x', 1, [], {}, () => {});
    const b = h.ai.chat('b.x', 1, [], {}, () => {});
    await Promise.resolve();
    await new Promise((r) => setTimeout(r, 0));
    const ids = calls.filter((c) => c.cmd === 'ai_chat').map((c) => c.args.requestId);
    expect(new Set(ids).size).toBe(2);
    release.forEach((r) => r());
    await Promise.all([a, b]);
  });

  it('cannot cancel another extensions request, and cancels its own', async () => {
    const h = createTauriHost(ui);
    const a = h.ai.chat('a.x', 7, [], {}, () => {});
    await new Promise((r) => setTimeout(r, 0));
    await h.ai.cancelChat('b.x', 7);
    expect(calls.some((c) => c.cmd === 'ai_cancel_chat')).toBe(false);
    await h.ai.cancelChat('a.x', 7);
    expect(calls.filter((c) => c.cmd === 'ai_cancel_chat')).toHaveLength(1);
    release.forEach((r) => r());
    await a;
  });

  it('refuses a request id that is still running for the same extension', async () => {
    const h = createTauriHost(ui);
    const a = h.ai.chat('a.x', 3, [], {}, () => {});
    await new Promise((r) => setTimeout(r, 0));
    await expect(h.ai.chat('a.x', 3, [], {}, () => {})).rejects.toMatchObject({ code: 'invalid_params' });
    release.forEach((r) => r());
    await a;
  });
});
