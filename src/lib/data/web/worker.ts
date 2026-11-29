/// <reference lib="webworker" />
// The Web Worker that hosts the wasm core. The glue is built by src-tauri/web-tests/build.sh web into static/wasm
// under content-hashed names; vite.config.js passes the names in as __WF_WASM__.
import { createHandler, type WasmCore, type WorkerRequest } from './core';

type Glue = WasmCore & { default: (input: { module_or_path: string }) => Promise<unknown> };

/** { js, wasm } file names in /wasm/, or null when the web build was never made. */
declare const __WF_WASM__: { js: string; wasm: string } | null;

const MISSING = 'The editor engine is missing (static/wasm). Build it with src-tauri/web-tests/build.sh web.';

const handle = createHandler(async () => {
  if (!__WF_WASM__) throw new Error(MISSING);
  const base = new URL('/wasm/', self.location.origin);
  let glue: Glue;
  try {
    glue = (await import(/* @vite-ignore */ new URL(__WF_WASM__.js, base).href)) as Glue;
  } catch {
    throw new Error(MISSING);
  }
  await glue.default({ module_or_path: new URL(__WF_WASM__.wasm, base).href });
  return glue;
});

self.onmessage = async (ev: MessageEvent<WorkerRequest>) => {
  const res = await handle(ev.data);
  if (res.type === 'exported' || res.type === 'resultb') self.postMessage(res, [res.bytes]);
  else self.postMessage(res);
};
