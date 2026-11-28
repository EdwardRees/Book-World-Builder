import { makeAdapter } from './make';
import { createClient } from './web/client';

/** The in-browser core: the Rust core compiled to wasm, in a Web Worker (see WEB.md). */
export const webCore = createClient(() => {
  if (typeof Worker === 'undefined') throw new Error('This browser does not support Web Workers, which WorldForge needs. Please use a current version of Chrome, Edge, Firefox or Safari.');
  return new Worker(new URL('./web/worker.ts', import.meta.url), { type: 'module' }) as never;
});
export const wasmAdapter = makeAdapter(webCore.invoke);
