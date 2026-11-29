/** True inside the desktop app's webview. A module of its own so pages can ask without loading the data layer. */
export const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
