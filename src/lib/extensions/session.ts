/**
 * One extension frame's connection to the host: the handshake, the port, and the heartbeat. Pure logic with its
 * browser pieces injected, so the rules are tested without a browser; `host-frame.svelte` supplies the real ones.
 *
 * The rules (spike-verified): a `hello` is accepted only from the frame's own window with origin "null" (a later one means the frame reloaded and gets a fresh port); the host then
 * transfers one end of a fresh MessageChannel and from then on the window `message` channel is ignored. The broker is
 * created at that moment, bound to the extension id this session was built for, so identity never comes from a message.
 */
import type { Broker } from './broker';
import type { Outgoing } from './protocol';

export const HOST_API_VERSION = 1;
export const HEARTBEAT_MS = 5000;
export const MAX_MISSES = 3;

export type SessionState = 'waiting' | 'running' | 'unresponsive' | 'closed';

export interface PortLike {
  onmessage: ((e: { data: unknown }) => void) | null;
  postMessage(m: unknown): void;
  close(): void;
}
export interface ChannelLike {
  port1: PortLike;
  port2: unknown;
}
export interface FrameWindowLike {
  postMessage(message: unknown, targetOrigin: string, transfer?: unknown[]): void;
}

export interface SessionOptions {
  /** The frame's window, read each time (it is null while the frame is detached). */
  frameWindow(): FrameWindowLike | null;
  /** Builds the broker for this extension once the handshake succeeds; `send` writes to the port. */
  makeBroker(send: (m: Outgoing) => void, abuse: () => void): Broker;
  onState(state: SessionState): void;
  createChannel(): ChannelLike;
  setInterval(fn: () => void, ms: number): unknown;
  clearInterval(handle: unknown): void;
}

export class FrameSession {
  private state: SessionState = 'waiting';
  private port: PortLike | null = null;
  private broker: Broker | null = null;
  private timer: unknown = null;
  private pings = 0;
  private lastPong = 0;
  private misses = 0;
  private nonce: string | null = null;

  constructor(private o: SessionOptions) {}

  get current(): SessionState {
    return this.state;
  }

  private set(s: SessionState) {
    if (this.state === s) return;
    this.state = s;
    this.o.onState(s);
  }

  /** Feed every window `message` event here. Returns true if it was a valid hello that started the session. */
  onWindowMessage(e: { source: unknown; origin: string; data: unknown }): boolean {
    if (this.state === 'closed') return false;
    const win = this.o.frameWindow();
    if (!win || e.source !== win || e.origin !== 'null') return false;
    const d = e.data as { type?: unknown; apiVersion?: unknown; nonce?: unknown } | null;
    if (typeof d !== 'object' || d === null || d.type !== 'hello' || !Number.isSafeInteger(d.apiVersion) || (d.apiVersion as number) < 1) return false;

    // The SDK repeats its hello until it is welcomed; a repeat with the same nonce is not a reload.
    const nonce = typeof d.nonce === 'string' && d.nonce.length <= 64 ? d.nonce : null;
    if (this.state !== 'waiting' && nonce !== null && nonce === this.nonce) return false;
    // A hello while connected means the frame reloaded. It can only come from the same window, so the same extension
    // gets a fresh port and the old one is dropped.
    if (this.state !== 'waiting') this.teardown();
    const ch = this.o.createChannel();
    this.nonce = nonce;
    this.port = ch.port1;
    this.broker = this.o.makeBroker(
      (m) => ch.port1.postMessage(m),
      () => this.close(),
    );
    ch.port1.onmessage = (ev) => this.onPort(ev.data);
    win.postMessage({ type: 'welcome', hostApiVersion: HOST_API_VERSION }, '*', [ch.port2]);
    this.lastPong = this.pings;
    this.timer = this.o.setInterval(() => this.beat(), HEARTBEAT_MS);
    this.set('running');
    return true;
  }

  private onPort(raw: unknown) {
    const m = raw as { t?: unknown; n?: unknown } | null;
    if (typeof m === 'object' && m !== null && m.t === 'pong') {
      if (typeof m.n === 'number' && m.n > this.lastPong && m.n <= this.pings) this.lastPong = m.n;
      this.misses = 0;
      if (this.state === 'unresponsive') this.set('running');
      return;
    }
    void this.broker?.handle(raw);
  }

  private beat() {
    if (this.state === 'closed' || !this.port) return;
    if (this.pings > this.lastPong) {
      if (++this.misses >= MAX_MISSES) this.set('unresponsive');
    }
    this.pings++;
    try {
      this.port.postMessage({ t: 'ping', n: this.pings });
    } catch {
      this.misses = MAX_MISSES;
      this.set('unresponsive');
    }
  }

  /** Sends an event to the frame, only while it is answering. */
  event(name: string, data: unknown): void {
    if (this.state === 'running') this.broker?.event(name, data);
  }

  /** The frame navigated or reloaded: drop the old connection and wait for a new hello. */
  reset(): void {
    this.teardown();
    this.state = 'waiting';
    this.o.onState('waiting');
  }

  close(): void {
    this.teardown();
    this.set('closed');
  }

  private teardown() {
    if (this.timer !== null) this.o.clearInterval(this.timer);
    this.timer = null;
    this.broker?.close();
    this.broker = null;
    if (this.port) {
      this.port.onmessage = null;
      try {
        this.port.close();
      } catch {
        // already closed
      }
    }
    this.port = null;
    this.pings = 0;
    this.lastPong = 0;
    this.misses = 0;
    this.nonce = null;
  }
}
