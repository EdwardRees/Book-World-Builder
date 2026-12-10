import type { StorageInfo, WorkerRequest, WorkerResponse } from './core';

/** The part of a Worker the client uses (so tests can pass a fake). */
export interface WorkerLike {
  postMessage(msg: WorkerRequest, transfer?: Transferable[]): void;
  onmessage: ((ev: { data: WorkerResponse }) => void) | null;
  onerror: ((ev: { message?: string }) => void) | null;
  terminate?(): void;
}

/** Why the core did not start, beyond the message: `locked` is another tab holding the database. */
export class BootError extends Error {
  constructor(message: string, readonly code?: 'locked' | 'busy') {
    super(message);
  }
}

/** What to tell the worker before it opens the database (decided on the main thread, where the lock and probes live). */
export interface InitOptions {
  persistent: boolean;
  reason?: string;
}

export interface WebCoreClient {
  /** Resolves when the wasm core is loaded and a database is open; rejects with a readable message (a `BootError`). */
  ready(): Promise<void>;
  /** Same shape as Tauri's invoke: resolves with the parsed result, rejects with the Rust error string. */
  invoke(name: string, args?: Record<string, unknown>): Promise<any>;
  /** Like `invoke`, for the file commands: bytes in (a picked file) and/or bytes out (a built file). Rejects with the Rust error string. */
  callBytes(name: string, args?: Record<string, unknown>, input?: Uint8Array): Promise<{ value: any; bytes: Uint8Array }>;
  /** Where the database lives (null until ready). */
  storage(): StorageInfo | null;
  /** The whole database as a SQLite file. */
  exportDb(): Promise<Uint8Array>;
  /** TEMPORARY: the database the browser kept under the old name (WorldForge); empty when there is none. */
  legacyDb(): Promise<Uint8Array>;
  /** Replaces the database with the contents of a backup file (validated and migrated first; rejects with a string). */
  restoreDb(bytes: Uint8Array): Promise<void>;
}

/** Why this browser cannot run the core, or null. (Whether Workers exist is checked where the Worker is created.) */
export function unsupportedReason(): string | null {
  if (typeof WebAssembly === 'undefined') return 'This browser does not support WebAssembly, which InkAlly needs. Please use a current version of Chrome, Edge, Firefox or Safari.';
  return null;
}

/** Arguments as plain data: the worker JSON-encodes them anyway, and a Svelte state proxy cannot be posted to a Worker. */
const plain = (args?: Record<string, unknown>) => (args === undefined ? undefined : (JSON.parse(JSON.stringify(args)) as Record<string, unknown>));

type Pending = { resolve: (v: any) => void; reject: (e: unknown) => void };

/**
 * Promise RPC to the worker. The worker is created lazily, on the first `ready()` or `invoke()`, after `beforeInit`
 * (the single-tab lock and the OPFS probe) has said how to open the database; it may reject with a `BootError`.
 */
export function createClient(makeWorker: () => WorkerLike, beforeInit: () => Promise<InitOptions> = async () => ({ persistent: false })): WebCoreClient {
  let worker: WorkerLike | null = null;
  let nextId = 1;
  let readyP: Promise<void> | null = null;
  let info: StorageInfo | null = null;
  const pending = new Map<number, Pending>();

  function start(): Promise<void> {
    if (readyP) return readyP;
    const p = new Promise<void>((resolve, reject) => {
      const fail = (e: Error) => {
        if (readyP === p) readyP = null; // a later call may try again
        reject(e);
      };
      const bad = unsupportedReason();
      if (bad) return fail(new BootError(bad));
      beforeInit().then((init) => {
        try {
          worker?.terminate?.();
          worker = makeWorker();
        } catch (e) {
          return fail(new BootError(`InkAlly could not start its background engine: ${e instanceof Error ? e.message : String(e)}`));
        }
        worker.onmessage = ({ data }) => {
          if (data.type === 'ready') {
            info = data.storage;
            resolve();
          } else if (data.type === 'init-error') {
            fail(new BootError(data.message, data.busy ? 'busy' : undefined));
          } else if (data.type === 'resultb') {
            const q = pending.get(data.id);
            pending.delete(data.id);
            try {
              q?.resolve({ value: data.json === '' ? undefined : JSON.parse(data.json), bytes: new Uint8Array(data.bytes) });
            } catch (e) {
              q?.reject(e);
            }
          } else if (data.type === 'result' || data.type === 'exported') {
            const q = pending.get(data.id);
            pending.delete(data.id);
            try {
              q?.resolve(data.type === 'exported' ? new Uint8Array(data.bytes) : data.json === '' ? undefined : JSON.parse(data.json));
            } catch (e) {
              q?.reject(e);
            }
          } else if (data.type === 'error') {
            const q = pending.get(data.id);
            pending.delete(data.id);
            q?.reject(data.message); // the Rust error string, as Tauri's invoke rejects
          }
        };
        worker.onerror = (ev) => {
          const message = `InkAlly's background engine failed: ${ev.message ?? 'unknown error'}`;
          for (const q of pending.values()) q.reject(message);
          pending.clear();
          worker = null;
          fail(new BootError(message));
        };
        worker.postMessage({ type: 'init', persistent: init.persistent, reason: init.reason });
      }, (e) => fail(e instanceof Error ? e : new BootError(String(e))));
    });
    readyP = p;
    return p;
  }

  async function send<T>(make: (id: number) => { msg: WorkerRequest; transfer?: Transferable[] }): Promise<T> {
    await start();
    const w = worker;
    if (!w) throw 'The background engine is not running.';
    const id = nextId++;
    return new Promise<T>((resolve, reject) => {
      pending.set(id, { resolve, reject });
      const { msg, transfer } = make(id);
      w.postMessage(msg, transfer);
    });
  }

  return {
    ready: start,
    invoke: (name, args) => send((id) => ({ msg: { type: 'call', id, name, args: plain(args) } })),
    callBytes(name, args, input) {
      // A copy, so the caller keeps its bytes; the copy moves to the worker without a second one.
      const copy = input ? (input.slice().buffer as ArrayBuffer) : undefined;
      return send<{ value: any; bytes: Uint8Array }>((id) => ({ msg: { type: 'callb', id, name, args: plain(args), input: copy }, transfer: copy ? [copy] : undefined }));
    },
    storage: () => info,
    exportDb: () => send<Uint8Array>((id) => ({ msg: { type: 'export', id } })),
    legacyDb: () => send<Uint8Array>((id) => ({ msg: { type: 'legacy', id } })),
    restoreDb(bytes) {
      const copy = bytes.slice().buffer as ArrayBuffer;
      return send<void>((id) => ({ msg: { type: 'restore', id, bytes: copy }, transfer: [copy] }));
    }
  };
}
