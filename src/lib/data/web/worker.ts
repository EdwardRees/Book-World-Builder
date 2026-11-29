/// <reference lib="webworker" />
// The Web Worker that hosts the wasm core. The glue is built by src-tauri/web-tests/build.sh web into static/wasm.
import { createHandler, type WasmCore, type WorkerRequest } from './core';

type Glue = WasmCore & { default: (input: { module_or_path: string }) => Promise<unknown> };

const handle = createHandler(async () => {
  const base = new URL('/wasm/', self.location.origin);
  let glue: Glue;
  try {
    glue = (await import(/* @vite-ignore */ new URL('worldforge_lib.js', base).href)) as Glue;
  } catch {
    throw new Error('The editor engine is missing (static/wasm). Build it with src-tauri/web-tests/build.sh web.');
  }
  await glue.default({ module_or_path: new URL('worldforge_lib_bg.wasm', base).href });
  return glue;
});

self.onmessage = async (ev: MessageEvent<WorkerRequest>) => {
  const res = await handle(ev.data);
  if (res.type === 'exported' || res.type === 'resultb') self.postMessage(res, [res.bytes]);
  else self.postMessage(res);
};
