import { describe, expect, it } from 'vitest';
import { connect } from './sdk/inkally-ext.js';
import { Broker } from './broker';
import { FrameSession, type ChannelLike } from './session';
import type { ReadAdapter } from './methods';

/**
 * The real SDK, the real FrameSession and the real Broker, joined by real MessageChannels. Only the iframe boundary is
 * faked: window.postMessage between "frame" and "host" is wired by hand, and the data and host services are stubs.
 */
function wire(grants: unknown[]) {
  const frameListeners: ((e: unknown) => void)[] = [];
  const hostWin = { postMessage: (m: unknown) => void queueMicrotask(() => session.onWindowMessage({ source: frameWin, origin: 'null', data: m })) };
  const frameWin: { postMessage(m: unknown, o: string, t?: unknown[]): void } = {
    postMessage: (m, _o, transfer) => void queueMicrotask(() => frameListeners.forEach((l) => l({ source: hostWin, data: m, ports: transfer })) ),
  };
  (globalThis as unknown as Record<string, unknown>).addEventListener = (_t: string, fn: (e: unknown) => void) => frameListeners.push(fn);
  (globalThis as unknown as Record<string, unknown>).removeEventListener = (_t: string, fn: unknown) => { const i = frameListeners.indexOf(fn as never); if (i >= 0) frameListeners.splice(i, 1); };

  const data = { listShelf: async () => [{ world_id: 'w1', name: 'Ashfall', is_series: false, books: [{ book_id: 'b1', title: 'Book', world_id: 'w1' }] }] } as unknown as ReadAdapter;
  const session: FrameSession = new FrameSession({
    frameWindow: () => frameWin,
    makeBroker: (send, abuse) => new Broker({ extId: 'com.example.x', data, host: {} as never, grants: () => grants as never, send, onAbuse: abuse }),
    onState: () => {},
    createChannel: () => new MessageChannel() as unknown as ChannelLike,
    setInterval: (fn, ms) => setInterval(fn, ms),
    clearInterval: (h) => clearInterval(h as never),
  });
  return { session, hostWin };
}

describe('SDK against the real session and broker', () => {
  it('connects, reads books through the port, and gets a plain error for what it may not do', async () => {
    const { session, hostWin } = wire([{ permission: 'book.read', scope: { kind: 'all' } }]);
    const ink = await connect({ target: hostWin, timeoutMs: 2000 });
    const out = (await ink.call('books.list')) as { books: { bookId: string }[] };
    expect(out.books.map((b) => b.bookId)).toEqual(['b1']);
    await expect(ink.call('ai.status')).rejects.toMatchObject({ code: 'permission_denied' });
    await expect(ink.call('not.a.method')).rejects.toMatchObject({ code: 'unknown_method' });
    await expect(ink.call('constructor')).rejects.toMatchObject({ code: 'unknown_method' });
    session.close();
  });

  it('receives events the host sends', async () => {
    const { session, hostWin } = wire([]);
    const ink = await connect({ target: hostWin, timeoutMs: 2000 });
    const got = new Promise((r) => ink.on('changes', r));
    session.event('changes', { kinds: ['chapter'] });
    expect(await got).toEqual({ kinds: ['chapter'] });
    session.close();
  });
});
