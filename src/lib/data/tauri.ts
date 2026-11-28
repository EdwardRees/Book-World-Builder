import { invoke } from '@tauri-apps/api/core';
import { makeAdapter, type Invoke } from './make';

export const tauriAdapter = makeAdapter(invoke as Invoke);
