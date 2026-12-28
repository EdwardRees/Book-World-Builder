import { invoke } from '@tauri-apps/api/core';
import { makeAdapter, type Invoke } from './make';
import { observed } from '../extensions/observe';

const adapter = makeAdapter(invoke as Invoke);
/** Desktop writes are watched so extensions with `book.changes` can be told. The web build compiles this branch away. */
export const tauriAdapter = __WF_DESKTOP__ ? observed(adapter) : adapter;
