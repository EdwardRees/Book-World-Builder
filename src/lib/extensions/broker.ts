/**
 * One broker per extension channel. It is the only code that answers an extension's requests, and it is written to
 * trust nothing in them: the method name is looked up in a fixed table, parameters are checked by hand, the grant is
 * read live on every call, and size, rate and in-flight limits apply before any work is done.
 *
 * Identity is not in the message. The broker is created for one extension when its frame completes the handshake, and
 * `extId` comes from that binding, never from anything the frame sends.
 */

import { asParams, BrokerError, jsonSize, LIMITS, type ErrorCode, type Grant, type Outgoing } from './protocol';
import { METHODS, type Ctx, type Host, type Method, type ReadAdapter } from './methods';

export interface BrokerOptions {
  extId: string;
  data: ReadAdapter;
  host: Host;
  grants(): Grant[];
  /** Sends a message to the frame. */
  send(msg: Outgoing): void;
  /** Called once when the extension has broken the rules too often; the host closes the channel and tells the user. */
  onAbuse(): void;
  now?(): number;
  /** Test hook: a different method table. */
  methods?: Record<string, Method>;
}

export class Broker {
  private inFlight = 0;
  private recent: number[] = [];
  private strikes = 0;
  private closed = false;
  private readonly methods: Record<string, Method>;
  private readonly ctx: Ctx;

  constructor(private o: BrokerOptions) {
    this.methods = o.methods ?? METHODS;
    this.ctx = { extId: o.extId, data: o.data, host: o.host, grants: o.grants, emit: (name, data) => this.event(name, data) };
  }

  close(): void {
    this.closed = true;
  }

  /** Sends an event to the frame (changes, theme, visibility). Never throws. */
  event(name: string, data: unknown): void {
    if (this.closed) return;
    try {
      this.o.send({ t: 'evt', name, data });
    } catch {
      // The port is gone; the host will notice through the heartbeat.
    }
  }

  private reply(id: number, outcome: { ok: true; result: unknown } | { ok: false; code: ErrorCode; message: string }): void {
    if (this.closed) return;
    const msg: Outgoing = outcome.ok ? { t: 'res', id, ok: true, result: outcome.result ?? {} } : { t: 'res', id, ok: false, error: { code: outcome.code, message: outcome.message } };
    try {
      this.o.send(msg);
    } catch {
      // see event()
    }
  }

  private strike(): void {
    if (++this.strikes >= LIMITS.abuseStrikes && !this.closed) {
      this.closed = true;
      this.o.onAbuse();
    }
  }

  /** Handles one raw message from the frame. Always answers a well-formed request; ignores anything else. */
  async handle(raw: unknown): Promise<void> {
    if (this.closed) return;
    // Anything that is not a request with a numeric id cannot be answered, so it is dropped (and counted).
    if (typeof raw !== 'object' || raw === null || (raw as { t?: unknown }).t !== 'req' || typeof (raw as { id?: unknown }).id !== 'number' || !Number.isSafeInteger((raw as { id: number }).id)) {
      this.strike();
      return;
    }
    const { id, method, params } = raw as { id: number; method?: unknown; params?: unknown };

    const now = (this.o.now ?? Date.now)();
    this.recent = this.recent.filter((t) => now - t < 1000);
    if (this.recent.length >= LIMITS.perSecond || this.inFlight >= LIMITS.inFlight) {
      this.strike();
      return this.reply(id, { ok: false, code: 'rate_limited', message: 'Too many requests. Slow down.' });
    }
    this.recent.push(now);

    if (jsonSize(raw) > LIMITS.requestBytes) {
      this.strike();
      return this.reply(id, { ok: false, code: 'too_large', message: 'That request is too large.' });
    }
    // Own-property lookup only: a method named "constructor" or "__proto__" is simply unknown.
    const m = typeof method === 'string' && Object.hasOwn(this.methods, method) ? this.methods[method] : undefined;
    if (!m) {
      this.strike();
      return this.reply(id, { ok: false, code: 'unknown_method', message: 'That method does not exist.' });
    }
    if (m.perm && !this.o.grants().some((g) => g.permission === m.perm)) {
      this.strike();
      return this.reply(id, { ok: false, code: 'permission_denied', message: 'This extension does not have permission to do that.' });
    }

    this.inFlight++;
    try {
      const result = await m.run(this.ctx, asParams(params));
      if (jsonSize(result) > LIMITS.responseBytes) throw new BrokerError('too_large', 'The answer is too large; ask for less at a time.');
      this.reply(id, { ok: true, result });
    } catch (e) {
      if (e instanceof BrokerError) {
        this.reply(id, { ok: false, code: e.code, message: e.message });
      } else {
        // Never relay an internal error's text: it can hold paths or SQL. Rust's own errors carry a plain `message`.
        const msg = (e as { message?: unknown; code?: unknown } | null);
        const known = typeof msg?.code === 'string' && typeof msg?.message === 'string' && ['permission_denied', 'quota_exceeded', 'too_large', 'invalid_params', 'not_found', 'unavailable', 'cancelled', 'busy'].includes(msg.code);
        this.reply(id, known ? { ok: false, code: (msg!.code === 'quota_exceeded' || msg!.code === 'cancelled' || msg!.code === 'busy' ? 'unavailable' : msg!.code) as ErrorCode, message: String(msg!.message) } : { ok: false, code: 'internal', message: 'Something went wrong.' });
      }
    } finally {
      this.inFlight--;
    }
  }
}
