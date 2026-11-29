/** Browser-storage checks and the request to keep the data. */

export interface StorageLike {
  getDirectory?: () => Promise<unknown>;
  persist?: () => Promise<boolean>;
  persisted?: () => Promise<boolean>;
}

export type Probe = { ok: true } | { ok: false; reason: string };

/**
 * Can this page use OPFS at all? Checked on the main thread before the worker starts (private windows in some
 * browsers, and old browsers, fail here). The worker has the final say: it falls back too if its own install fails.
 */
export async function probeOpfs(
  storage: StorageLike | undefined = typeof navigator === 'undefined' ? undefined : (navigator.storage as StorageLike | undefined)
): Promise<Probe> {
  // (Sync access handles, which the worker needs, only exist inside workers, so the worker checks those itself.)
  if (!storage || typeof storage.getDirectory !== 'function') return { ok: false, reason: 'This browser cannot save files for web pages.' };
  try {
    await storage.getDirectory();
    return { ok: true };
  } catch (e) {
    return { ok: false, reason: `This browser is not letting WorldForge save here (${e instanceof Error ? e.message : String(e)}).` };
  }
}

export type PersistResult = 'granted' | 'denied' | 'unsupported';

/** Asks the browser not to clear our data when space runs low. Never throws. */
export async function requestPersistence(
  storage: StorageLike | undefined = typeof navigator === 'undefined' ? undefined : (navigator.storage as StorageLike | undefined)
): Promise<PersistResult> {
  if (!storage || typeof storage.persist !== 'function') return 'unsupported';
  try {
    if (typeof storage.persisted === 'function' && (await storage.persisted())) return 'granted';
    return (await storage.persist()) ? 'granted' : 'denied';
  } catch {
    return 'denied';
  }
}
