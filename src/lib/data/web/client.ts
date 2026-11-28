import type { WorkerRequest, WorkerResponse } from './core';

/** The part of a Worker the client uses (so tests can pass a fake). */
export interface WorkerLike {
  postMessage(msg: WorkerRequest): void;
  onmessage: ((ev: { data: WorkerResponse }) => void) | null;
  onerror: ((ev: { message?: string }) => void) | null;
}

export interface WebCoreClient {
  /** Resolves when the wasm core is loaded and a database is open; rejects with a readable message. */
  ready(): Promise<void>;
  /** Same shape as Tauri's invoke: resolves with the parsed result, rejects with the Rust error string. */
  invoke(name: string, args?: Record<string, unknown>): Promise<any>;
}

export function unsupportedReason(): string | null {
  if (typeof WebAssembly === 'undefined') return 'This browser does not support WebAssembly, which WorldForge needs. Please use a current version of Chrome, Edge, Firefox or Safari.';
  if (typeof Worker === 'undefined') return 'This browser does not support Web Workers, which WorldForge needs. Please use a current version of Chrome, Edge, Firefox or Safari.';
  return null;
}

/** Promise RPC to the worker. The worker is created lazily, on the first `ready()` or `invoke()`. */
export function createClient(makeWorker: () => WorkerLike): WebCoreClient {
  let worker: WorkerLike | null = null;
  let nextId = 1;
  let readyP: Promise<void> | null = null;
  let settleReady: { resolve: () => void; reject: (e: Error) => void } | null = null;
  const pending = new Map<number, { resolve: (v: unknown) => void; reject: (e: unknown) => void }>();

  function start(): Promise<void> {
    if (readyP) return readyP;
    readyP = new Promise<void>((resolve, reject) => {
      settleReady = { resolve, reject };
      const bad = unsupportedReason();
      if (bad) return reject(new Error(bad));
      try {
        worker = makeWorker();
      } catch (e) {
        return reject(new Error(`WorldForge could not start its background engine: ${e instanceof Error ? e.message : String(e)}`));
      }
      worker.onmessage = ({ data }) => {
        if (data.type === 'ready') settleReady?.resolve();
        else if (data.type === 'init-error') {
          settleReady?.reject(new Error(data.message));
          readyP = null; // a later call may try again
        } else if (data.type === 'result') {
          const p = pending.get(data.id);
          pending.delete(data.id);
          try {
            p?.resolve(data.json === '' ? undefined : JSON.parse(data.json));
          } catch (e) {
            p?.reject(e);
          }
        } else if (data.type === 'error') {
          const p = pending.get(data.id);
          pending.delete(data.id);
          p?.reject(data.message); // the Rust error string, as Tauri's invoke rejects
        }
      };
      worker.onerror = (ev) => {
        const message = `WorldForge's background engine failed: ${ev.message ?? 'unknown error'}`;
        settleReady?.reject(new Error(message));
        for (const p of pending.values()) p.reject(message);
        pending.clear();
        worker = null;
        readyP = null;
      };
      worker.postMessage({ type: 'init' });
    });
    return readyP;
  }

  return {
    ready: start,
    async invoke(name, args) {
      await start();
      const w = worker;
      if (!w) throw 'The background engine is not running.';
      const id = nextId++;
      return new Promise((resolve, reject) => {
        pending.set(id, { resolve, reject });
        w.postMessage({ type: 'call', id, name, args });
      });
    }
  };
}
