import type { WasmCore } from './core';

/** A stand-in for the wasm core in tests: every method is a harmless stub unless overridden. */
export function fakeCore(over: Partial<WasmCore> = {}): WasmCore {
  return {
    open() {},
    dispatch: () => '{}',
    dispatch_bytes: () => ({ json: '{}', bytes: new Uint8Array() }),
    export_db: () => new Uint8Array(),
    opfs_init: async () => { throw 'UNAVAILABLE: no OPFS in tests'; },
    open_persistent() {},
    is_persistent: () => false,
    restore_db() {},
    legacy_db: () => new Uint8Array(),
    ...over
  };
}
