/**
 * Registers the service worker and tells the page when a new version is ready. Browser build only: the desktop app
 * never calls this (and its build has no service worker). A new version never takes over by itself; the page shows
 * "update available" and the person chooses when to reload, so an edit is never interrupted.
 */

/** The parts of a ServiceWorkerRegistration this file uses (so it can be tested without a browser). */
export interface RegistrationLike {
  waiting: WorkerLike | null;
  installing: WorkerLike | null;
  addEventListener(type: 'updatefound', cb: () => void): void;
  update(): Promise<unknown>;
}
export interface WorkerLike {
  state: string;
  postMessage(message: unknown): void;
  addEventListener(type: 'statechange', cb: () => void): void;
}

/**
 * Calls `onReady(worker)` when a new version has finished installing and is waiting. `hasController` is false on the very
 * first visit (the first worker is not an "update", it just starts working).
 */
export function watchForUpdate(reg: RegistrationLike, hasController: () => boolean, onReady: (w: WorkerLike) => void): void {
  if (reg.waiting && hasController()) onReady(reg.waiting);
  reg.addEventListener('updatefound', () => {
    const w = reg.installing;
    if (!w) return;
    w.addEventListener('statechange', () => {
      if (w.state === 'installed' && hasController()) onReady(w);
    });
  });
}

/** Asks the waiting worker to take over. The page reloads when it has (see `registerServiceWorker`). */
export function activate(worker: WorkerLike): void {
  worker.postMessage({ type: 'SKIP_WAITING' });
}

/** True where a service worker can run: a secure context in a browser that has them, in a production build. */
export function canRegister(): boolean {
  return import.meta.env.PROD && typeof navigator !== 'undefined' && 'serviceWorker' in navigator;
}

const CHECK_EVERY_MS = 60 * 60 * 1000;

/** Registers /service-worker.js and reports updates. Never throws: without a worker the app just needs the network. */
export async function registerServiceWorker(onReady: (w: WorkerLike) => void): Promise<void> {
  if (!canRegister()) return;
  try {
    const reg = await navigator.serviceWorker.register('/service-worker.js');
    watchForUpdate(reg, () => !!navigator.serviceWorker.controller, onReady);
    // A long-open tab would otherwise not look for a new version until it was reloaded.
    const check = () => void reg.update().catch(() => {});
    setInterval(check, CHECK_EVERY_MS);
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible') check();
    });
  } catch {
    /* blocked or unsupported (private window, old browser) */
  }
}

/** Reloads once the new worker is in charge. Call just before `activate`. */
export function reloadWhenReplaced(): void {
  navigator.serviceWorker.addEventListener('controllerchange', () => location.reload(), { once: true });
}
