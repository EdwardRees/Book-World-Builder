import { makeAdapter } from './make';
import { createClient } from './web/client';

/** The in-browser core: the Rust core compiled to wasm, in a Web Worker (see WEB.md). */
export const webCore = createClient(() => new Worker(new URL('./web/worker.ts', import.meta.url), { type: 'module' }) as never);
export const wasmAdapter = makeAdapter(webCore.invoke);
