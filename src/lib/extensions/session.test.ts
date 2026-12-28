import { describe, expect, it } from 'vitest';
import { FrameSession, HEARTBEAT_MS, MAX_MISSES, type PortLike, type SessionState } from './session';

function setup() {
  const sent: unknown[] = [];
  const posted: { message: unknown; origin: string; transfer?: unknown[] }[] = [];
  const states: SessionState[] = [];
  const handled: unknown[] = [];
  const events: unknown[] = [];
  let tick: (() => void) | null = null;
  let abuse: () => void = () => {};
  let brokerClosed = false;
  const port: PortLike = { onmessage: null, postMessage: (m) => sent.push(m), close() {} };
  const win = { postMessage: (message: unknown, origin: string, transfer?: unknown[]) => posted.push({ message, origin, transfer }) };
  const s = new FrameSession({
    frameWindow: () => win,
    makeBroker: (_send, a) => {
      abuse = a;
      return { handle: async (r: unknown) => void handled.push(r), event: (n: string, d: unknown) => void events.push([n, d]), close: () => void (brokerClosed = true) } as never;
    },
    onState: (st) => states.push(st),
    createChannel: () => ({ port1: port, port2: 'PORT2' }),
    setInterval: (fn) => ((tick = fn), 1),
    clearInterval: () => (tick = null),
  });
  const hello = (over: Record<string, unknown> = {}) => s.onWindowMessage({ source: win, origin: 'null', data: { type: 'hello', apiVersion: 1 }, ...over });
  return { s, win, port, sent, posted, states, handled, events, hello, beat: () => tick?.(), abuse: () => abuse(), isClosed: () => brokerClosed, hasTimer: () => tick !== null };
}

describe('handshake', () => {
  it('accepts a hello from the frame window with origin null and transfers one port', () => {
    const t = setup();
    expect(t.hello()).toBe(true);
    expect(t.posted).toEqual([{ message: { type: 'welcome', hostApiVersion: 1 }, origin: '*', transfer: ['PORT2'] }]);
    expect(t.s.current).toBe('running');
  });

  it.each([
    ['another window', { source: {} }],
    ['a real origin', { origin: 'https://evil.example' }],
    ['no origin string', { origin: '' }],
    ['null data', { data: null }],
    ['wrong type', { data: { type: 'hi', apiVersion: 1 } }],
    ['missing version', { data: { type: 'hello' } }],
    ['string version', { data: { type: 'hello', apiVersion: '1' } }],
    ['zero version', { data: { type: 'hello', apiVersion: 0 } }],
  ])('ignores a hello from %s', (_n, over) => {
    const t = setup();
    expect(t.hello(over)).toBe(false);
    expect(t.posted).toHaveLength(0);
    expect(t.s.current).toBe('waiting');
  });

  it('a second hello from the frame means it reloaded: the old port and broker are dropped and a new one is made', () => {
    const t = setup();
    t.hello();
    expect(t.hello()).toBe(true);
    expect(t.posted).toHaveLength(2);
    expect(t.isClosed()).toBe(true);
    expect(t.s.current).toBe('running');
  });

  it('a repeated hello with the same nonce is ignored, a new nonce means a reload', () => {
    const t = setup();
    const h = (nonce: string) => t.hello({ data: { type: 'hello', apiVersion: 1, nonce } });
    expect(h('n1')).toBe(true);
    expect(h('n1')).toBe(false);
    expect(t.posted).toHaveLength(1);
    expect(h('n2')).toBe(true);
    expect(t.posted).toHaveLength(2);
  });

  it('a hello from anyone else cannot replace a running session', () => {
    const t = setup();
    t.hello();
    expect(t.hello({ source: {} })).toBe(false);
    expect(t.hello({ origin: 'https://evil.example' })).toBe(false);
    expect(t.posted).toHaveLength(1);
  });

  it('does nothing if the frame is detached', () => {
    const t = setup();
    const s2 = new FrameSession({ frameWindow: () => null, onState() {} } as never);
    expect(s2.onWindowMessage({ source: t.win, origin: 'null', data: { type: 'hello', apiVersion: 1 } })).toBe(false);
  });
});

describe('traffic', () => {
  it('sends port messages to the broker, but never a pong', () => {
    const t = setup();
    t.hello();
    t.port.onmessage!({ data: { t: 'req', id: 1, method: 'books.list' } });
    t.port.onmessage!({ data: { t: 'pong', n: 0 } });
    expect(t.handled).toEqual([{ t: 'req', id: 1, method: 'books.list' }]);
  });

  it('delivers events only while the frame is answering', () => {
    const t = setup();
    t.hello();
    t.s.event('changes', {});
    expect(t.events).toHaveLength(1);
    for (let i = 0; i <= MAX_MISSES; i++) t.beat();
    expect(t.s.current).toBe('unresponsive');
    t.s.event('changes', {});
    expect(t.events).toHaveLength(1);
  });
});

describe('heartbeat', () => {
  it('pings on the interval and stays running while pongs come back', () => {
    const t = setup();
    t.hello();
    for (let n = 1; n <= 6; n++) {
      t.beat();
      expect(t.sent.at(-1)).toEqual({ t: 'ping', n });
      t.port.onmessage!({ data: { t: 'pong', n } });
    }
    expect(t.s.current).toBe('running');
    expect(HEARTBEAT_MS).toBe(5000);
  });

  it('marks the frame unresponsive after three missed pings, and recovers on a pong', () => {
    const t = setup();
    t.hello();
    for (let i = 0; i < MAX_MISSES; i++) t.beat();
    expect(t.s.current).toBe('running');
    t.beat();
    expect(t.s.current).toBe('unresponsive');
    t.port.onmessage!({ data: { t: 'pong', n: 4 } });
    expect(t.s.current).toBe('running');
  });

  it('ignores a pong for a ping that was never sent', () => {
    const t = setup();
    t.hello();
    t.beat();
    t.port.onmessage!({ data: { t: 'pong', n: 99 } });
    t.beat();
    t.beat();
    t.beat();
    expect(t.s.current).toBe('unresponsive');
  });
});

describe('lifecycle', () => {
  it('abuse from the broker closes the session', () => {
    const t = setup();
    t.hello();
    t.abuse();
    expect(t.s.current).toBe('closed');
    expect(t.isClosed()).toBe(true);
    expect(t.hasTimer()).toBe(false);
  });

  it('a reload drops the port and the broker and waits for a new hello', () => {
    const t = setup();
    t.hello();
    t.s.reset();
    expect(t.s.current).toBe('waiting');
    expect(t.port.onmessage).toBeNull();
    expect(t.isClosed()).toBe(true);
    expect(t.hello()).toBe(true);
    expect(t.posted).toHaveLength(2);
  });

  it('a closed session never accepts another hello', () => {
    const t = setup();
    t.hello();
    t.s.close();
    expect(t.hello()).toBe(false);
  });
});
