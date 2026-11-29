/** The single-tab lock: only one page at a time may open the browser database (two would corrupt it). */

export const LOCK_NAME = 'worldforge-database';

/** The part of `navigator.locks` used here (so tests can pass a fake). */
export interface LockManagerLike {
  request(name: string, options: { ifAvailable: true }, callback: (lock: unknown) => Promise<unknown>): Promise<unknown>;
}

export type LockResult = 'held' | 'busy' | 'unsupported';

/** The lock managers this page already holds the lock on (asking again is a no-op, not a self-deadlock). */
const held = new WeakSet<object>();

/**
 * Takes the lock for the lifetime of the page (the callback never settles, so the browser releases it when the page
 * goes away). `busy` means another page holds it. A page that has just been reloaded can see the old page's lock for
 * a moment, so a busy answer is retried a few times before it is believed.
 */
export async function acquirePageLock(
  locks: LockManagerLike | null | undefined =typeof navigator === 'undefined' ? undefined : (navigator as { locks?: LockManagerLike }).locks,
  { retries = 4, delayMs = 300 }: { retries?: number; delayMs?: number } = {}
): Promise<LockResult> {
  if (!locks) return 'unsupported';
  if (held.has(locks)) return 'held';
  for (let attempt = 0; attempt <= retries; attempt++) {
    const got = await new Promise<boolean>((resolve, reject) => {
      locks
        .request(LOCK_NAME, { ifAvailable: true }, (lock) => {
          resolve(lock != null);
          return lock == null ? Promise.resolve() : new Promise<never>(() => {});
        })
        .catch(reject);
    });
    if (got) {
      held.add(locks);
      return 'held';
    }
    if (attempt < retries) await new Promise((r) => setTimeout(r, delayMs));
  }
  return 'busy';
}
