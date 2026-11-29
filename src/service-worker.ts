/// <reference types="@sveltejs/kit" />
/// <reference no-default-lib="true"/>
/// <reference lib="esnext" />
/// <reference lib="webworker" />
// The browser build's service worker: precaches the app, so WorldForge opens and works offline after the first visit.
// It exists only in the web build (svelte.config.js leaves it out of desktop builds) and is registered by
// src/lib/web/update.ts, which is never called in the desktop app. See WEB.md, Phase 6.
import { build, files, version } from '$service-worker';
import { APP_PAGE, ASSET_CACHE, SHELL_PREFIX, planPrecache, route, staleAssets, staleCaches } from '$lib/web/swCore';

const sw = self as unknown as ServiceWorkerGlobalScope;
const SHELL_CACHE = SHELL_PREFIX + version;
const plan = planPrecache(build, files);
const precached = new Set([...plan.immutable, ...plan.shell]);

async function precache() {
  const assets = await caches.open(ASSET_CACHE);
  const have = new Set((await assets.keys()).map((r) => new URL(r.url).pathname));
  // Hashed files already stored by an earlier release are kept: only the new ones are downloaded.
  await Promise.all(plan.immutable.filter((p) => !have.has(p)).map((p) => assets.add(new Request(p, { cache: 'reload' }))));
  const shell = await caches.open(SHELL_CACHE);
  await shell.addAll(plan.shell.map((p) => new Request(p, { cache: 'reload' })));
}

async function cleanUp() {
  for (const name of staleCaches(await caches.keys(), SHELL_CACHE)) await caches.delete(name);
  const assets = await caches.open(ASSET_CACHE);
  for (const req of await assets.keys()) {
    if (staleAssets([new URL(req.url).pathname], plan.immutable).length) await assets.delete(req);
  }
}

// A new worker waits (it does not take over) until the person asks for it, so an edit in progress is never interrupted.
sw.addEventListener('install', (event) => {
  event.waitUntil(precache());
});

sw.addEventListener('activate', (event) => {
  event.waitUntil(cleanUp().then(() => sw.clients.claim()));
});

sw.addEventListener('message', (event) => {
  if (event.data && event.data.type === 'SKIP_WAITING') void sw.skipWaiting();
});

sw.addEventListener('fetch', (event) => {
  const req = event.request;
  const r = route(req.method, new URL(req.url), sw.location.origin, req.mode, precached);
  if (r.kind === 'network') return;
  event.respondWith(
    (async () => {
      const hit = await caches.match(r.kind === 'page' ? APP_PAGE : r.path);
      if (hit) return hit;
      return fetch(req);
    })()
  );
});
