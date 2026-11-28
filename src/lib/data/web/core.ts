/** The message handler behind the web worker, free of any Worker API so tests can drive it directly. */

/** The wasm-bindgen exports of the core (see WEB.md). */
export interface WasmCore {
  open(bytes: Uint8Array): void;
  dispatch(name: string, argsJson: string): string;
  export_db(): Uint8Array;
}

export type WorkerRequest =
  | { type: 'init' }
  | { type: 'call'; id: number; name: string; args?: Record<string, unknown> };

export type WorkerResponse =
  | { type: 'ready' }
  | { type: 'init-error'; message: string }
  | { type: 'result'; id: number; json: string }
  | { type: 'error'; id: number; message: string };

/** What a thrown value says: the Rust error is a plain string; anything else is turned into text. */
export function errorText(e: unknown): string {
  if (typeof e === 'string') return e;
  if (e instanceof Error) return e.message;
  return String(e);
}

/**
 * Returns `handle(request)`, which answers one request. Requests are processed strictly one at a time, in the order
 * they arrive, so a call that comes in while the wasm is still loading waits for it. `load` runs once, on `init`
 * (or on the first call if there was no `init`), and opens a fresh in-memory database.
 */
export function createHandler(load: () => Promise<WasmCore>): (req: WorkerRequest) => Promise<WorkerResponse> {
  let core: Promise<WasmCore> | null = null;
  let tail: Promise<unknown> = Promise.resolve();

  function boot(): Promise<WasmCore> {
    core ??= load().then((c) => {
      c.open(new Uint8Array());
      return c;
    });
    return core;
  }

  async function run(req: WorkerRequest): Promise<WorkerResponse> {
    if (req.type === 'init') {
      try {
        await boot();
        return { type: 'ready' };
      } catch (e) {
        core = null; // allow a retry
        return { type: 'init-error', message: errorText(e) };
      }
    }
    try {
      const c = await boot();
      return { type: 'result', id: req.id, json: c.dispatch(req.name, JSON.stringify(req.args ?? {})) };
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
