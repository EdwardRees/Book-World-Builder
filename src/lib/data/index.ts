import type { DataAdapter } from './adapter';
import { tauriAdapter } from './tauri';

// A web (IndexedDB) adapter can be swapped in here later.
export const data: DataAdapter = tauriAdapter;
export type { DataAdapter };
