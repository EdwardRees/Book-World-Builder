/** The message handler behind the web worker, free of any Worker API so tests can drive it directly. */

/** The wasm-bindgen exports of the core (see WEB.md). */
export interface WasmCore {
  open(bytes: Uint8Array): void;
  dispatch(name: string, argsJson: string): string;
  /** `dispatch` for the file commands: the picked file's bytes in, the built file's bytes out (see WEB.md). Any other command runs as `dispatch`. */
  dispatch_bytes(name: string, argsJson: string, input: Uint8Array): WasmReply;
  export_db(): Uint8Array;
  /** Installs the OPFS storage. Rejects with "UNAVAILABLE: ..." (no OPFS here) or "BUSY: ..." (files held by another worker). */
  opfs_init(): Promise<void>;
  open_persistent(name: string): void;
  is_persistent(): boolean;
  restore_db(bytes: Uint8Array): void;
  /** TEMPORARY: the database kept under the old name (WorldForge), or empty when there is none. */
  legacy_db(): Uint8Array;
}

/** What `dispatch_bytes` answers: the result as JSON and the file it built (empty unless it is an export). */
export interface WasmReply {
  json: string;
  bytes: Uint8Array;
  free?(): void;
}

/** Where the open database lives. `reason` says why a persistent one was not possible. */
export interface StorageInfo {
  persistent: boolean;
  reason?: string;
}

export type WorkerRequest =
  | { type: 'init'; persistent?: boolean; reason?: string }
  | { type: 'call'; id: number; name: string; args?: Record<string, unknown> }
  | { type: 'callb'; id: number; name: string; args?: Record<string, unknown>; input?: ArrayBuffer }
  | { type: 'export'; id: number }
  | { type: 'legacy'; id: number }
  | { type: 'restore'; id: number; bytes: ArrayBuffer };

export type WorkerResponse =
  | { type: 'ready'; storage: StorageInfo }
  | { type: 'init-error'; message: string; busy?: boolean }
  | { type: 'result'; id: number; json: string }
  | { type: 'exported'; id: number; bytes: ArrayBuffer }
  | { type: 'resultb'; id: number; json: string; bytes: ArrayBuffer }
  | { type: 'error'; id: number; message: string };

/** The name of the database on OPFS. */
export const DB_NAME = 'inkally.db';

/** What a thrown value says: the Rust error is a plain string; anything else is turned into text. */
export function errorText(e: unknown): string {
  if (typeof e === 'string') return e;
  if (e instanceof Error) return e.message;
  return String(e);
}

/** The OPFS files are held by another worker (a page that is still shutting down). */
class BusyError extends Error {}

export interface HandlerOptions {
  /** How many times, and how long apart, to retry when the OPFS files are still held by a closing page. */
  busyRetries?: number;
  busyDelayMs?: number;
}

/**
 * Returns `handle(request)`, which answers one request. Requests are processed strictly one at a time, in the order
 * they arrive, so a call that comes in while the wasm is still loading waits for it. `load` runs once, on `init`
 * (or on the first call if there was no `init`).
 *
 * `init` with `persistent: true` opens the database on OPFS. Only when OPFS itself is unusable does it fall back to an
 * in-memory database (reported in `storage`); a failure after OPFS is installed (an unreadable or unmigratable
 * database) or files held by another page is an `init-error`, never a silent empty database.
 */
export function createHandler(load: () => Promise<WasmCore>, options: HandlerOptions = {}): (req: WorkerRequest) => Promise<WorkerResponse> {
  const { busyRetries = 8, busyDelayMs = 400 } = options;
  let booted: Promise<{ core: WasmCore; storage: StorageInfo }> | null = null;
  let tail: Promise<unknown> = Promise.resolve();

  async function openStorage(c: WasmCore, persistent: boolean, reason?: string): Promise<StorageInfo> {
    if (!persistent) {
      c.open(new Uint8Array());
      return { persistent: false, reason };
    }
    for (let attempt = 0; ; attempt++) {
      try {
        await c.opfs_init();
        break;
      } catch (e) {
        const text = errorText(e);
        if (text.startsWith('BUSY:')) {
          if (attempt >= busyRetries) throw new BusyError('InkAlly is still closing in another tab or window. Please close it and try again.');
          await new Promise((r) => setTimeout(r, busyDelayMs));
          continue;
        }
        c.open(new Uint8Array());
        return { persistent: false, reason: text.replace(/^UNAVAILABLE:\s*/, '') };
      }
    }
    c.open_persistent(DB_NAME); // a failure here is real: the user's data is on disk
    return { persistent: true };
  }

  function boot(req?: { persistent?: boolean; reason?: string }) {
    booted ??= load().then(async (core) => ({ core, storage: await openStorage(core, req?.persistent ?? false, req?.reason) }));
    return booted;
  }

  async function run(req: WorkerRequest): Promise<WorkerResponse> {
    if (req.type === 'init') {
      try {
        return { type: 'ready', storage: (await boot(req)).storage };
      } catch (e) {
        booted = null; // allow a retry
        return { type: 'init-error', message: errorText(e), busy: e instanceof BusyError };
      }
    }
    try {
      const { core } = await boot();
      if (req.type === 'export' || req.type === 'legacy') {
        const u8 = req.type === 'export' ? core.export_db() : core.legacy_db();
        const bytes = u8.buffer.slice(u8.byteOffset, u8.byteOffset + u8.byteLength) as ArrayBuffer;
        return { type: 'exported', id: req.id, bytes };
      }
      if (req.type === 'restore') {
        core.restore_db(new Uint8Array(req.bytes));
        return { type: 'result', id: req.id, json: '' };
      }
      if (req.type === 'callb') {
        const reply = core.dispatch_bytes(req.name, JSON.stringify(req.args ?? {}), new Uint8Array(req.input ?? new ArrayBuffer(0)));
        const u8 = reply.bytes;
        const out: WorkerResponse = { type: 'resultb', id: req.id, json: reply.json, bytes: u8.buffer.slice(u8.byteOffset, u8.byteOffset + u8.byteLength) as ArrayBuffer };
        reply.free?.();
        return out;
      }
      return { type: 'result', id: req.id, json: core.dispatch(req.name, JSON.stringify(req.args ?? {})) };
    } catch (e) {
      return { type: 'error', id: req.id, message: errorText(e) };
    }
  }

  return (req) => {
    const p = tail.then(() => run(req));
    tail = p;
    return p;
  };
}
