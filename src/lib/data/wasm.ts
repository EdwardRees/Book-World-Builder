import { makeAdapter } from './make';
import { downloadFile } from '../files';
import { printHtml } from '../webPrint';
import { BootError, createClient, type InitOptions } from './web/client';
import { acquirePageLock } from '../web/lock';
import { probeOpfs } from '../web/opfs';

/**
 * Decides how the worker opens the database. If OPFS is usable, this page must first win the single-tab lock (a second
 * tab must never open the database). If OPFS is not usable, the app runs in memory and says so.
 */
export async function beforeInit(): Promise<InitOptions> {
  const probe = await probeOpfs();
  if (!probe.ok) return { persistent: false, reason: probe.reason };
  if ((await acquirePageLock()) === 'busy') throw new BootError('InkAlly is already open in another tab.', 'locked');
  return { persistent: true };
}

/** The in-browser core: the Rust core compiled to wasm, in a Web Worker (see WEB.md). */
export const webCore = createClient(() => {
  if (typeof Worker === 'undefined') throw new Error('This browser does not support Web Workers, which InkAlly needs. Please use a current version of Chrome, Edge, Firefox or Safari.');
  return new Worker(new URL('./web/worker.ts', import.meta.url), { type: 'module' }) as never;
}, beforeInit);
export const wasmAdapter = {
  ...makeAdapter(webCore.invoke, { call: webCore.callBytes, download: downloadFile, print: (html, title) => printHtml(html, title) }),
  /** The browser has no zip backup; edits run in transactions, so a safety backup is a no-op here. */
  safetyBackup: async () => null,
  /** Images live in the database here and are deleted with their rows: no files to clean up. */
  purgeOrphanAssets: async () => {},
};
