/**
 * The decisions the service worker (src/service-worker.ts) makes, as plain functions so they can be tested.
 *
 * Two caches:
 * - `wf-assets-v1`: files whose names contain a content hash (the app's chunks and the wasm). The same URL always holds
 *   the same bytes, so a new release only downloads what changed, and entries are pruned once nothing lists them.
 * - `wf-shell-<version>`: everything else that the app needs offline (the HTML page, manifest, icons). One per release;
 *   old ones are deleted when the new worker activates.
 */
export const ASSET_CACHE = 'wf-assets-v1';
export const SHELL_PREFIX = 'wf-shell-';
/** The single-page app's entry document, used for every page address. */
export const APP_PAGE = '/index.html';

/** Static files that are not part of the web app. */
const NOT_APP = new Set(['/tauri.svg', '/vite.svg', '/svelte.svg', '/vercel.json', '/.DS_Store', '/wasm/manifest.json']);

/** True when the file name carries a content hash, so its bytes never change. */
export function isImmutable(path: string): boolean {
  return path.startsWith('/_app/immutable/') || /^\/wasm\/worldforge_lib(_bg)?\.[0-9a-f]{12}\.(js|wasm)$/.test(path);
}

export interface Plan {
  /** Hashed files, kept across releases. */
  immutable: string[];
  /** Everything else, cached per release. */
  shell: string[];
}

/** Splits the build's file lists (from `$service-worker`) into what each cache holds. */
export function planPrecache(build: string[], files: string[]): Plan {
  const all = new Set([...build, ...files, APP_PAGE].filter((p) => !NOT_APP.has(p)));
  const immutable: string[] = [];
  const shell: string[] = [];
  for (const p of all) (isImmutable(p) ? immutable : shell).push(p);
  return { immutable, shell };
}

/** Which cache entries to delete when a new version activates. */
export function staleCaches(names: string[], currentShell: string): string[] {
  return names.filter((n) => n.startsWith(SHELL_PREFIX) && n !== currentShell);
}

/** Asset-cache URLs (paths) that no longer appear in the plan. */
export function staleAssets(cached: string[], immutable: string[]): string[] {
  const keep = new Set(immutable);
  return cached.filter((p) => !keep.has(p));
}

export type Route =
  /** Answer from the cache (the path to look up). */
  | { kind: 'cache'; path: string }
  /** A page address: answer with the app's HTML. */
  | { kind: 'page' }
  /** Leave it to the network (and the browser's own caching). */
  | { kind: 'network' };

/** Decides how to answer a request. `precached` is the set of paths in the plan. */
export function route(method: string, url: URL, origin: string, mode: string, precached: ReadonlySet<string>): Route {
  if (method !== 'GET' || url.origin !== origin) return { kind: 'network' };
  if (precached.has(url.pathname)) return { kind: 'cache', path: url.pathname };
  if (mode === 'navigate') return { kind: 'page' };
  return { kind: 'network' };
}
