import type { DataAdapter } from './adapter';
import { tauriAdapter } from './tauri';
import { wasmAdapter, webCore } from './wasm';

/** True inside the desktop app's webview. */
export const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** The desktop app talks to the Rust backend through Tauri; a plain browser runs the same core as wasm in a worker. */
export const data: DataAdapter = inTauri ? tauriAdapter : wasmAdapter;
export type { DataAdapter };

/** Resolves once the data layer can answer (immediately on desktop); rejects with a message fit to show the user. */
export const dataReady: () => Promise<void> = inTauri ? () => Promise.resolve() : webCore.ready;
