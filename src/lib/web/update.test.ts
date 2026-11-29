import { describe, expect, it, vi } from 'vitest';
import { activate, watchForUpdate, type RegistrationLike, type WorkerLike } from './update';
import { APP_PAGE, isImmutable, planPrecache, route, staleAssets, staleCaches } from './swCore';

function fakeWorker(state = 'installing') {
  const handlers: (() => void)[] = [];
  const w: WorkerLike & { finish(s: string): void; sent: unknown[] } = {
    state,
    sent: [],
    postMessage(m) { w.sent.push(m); },
    addEventListener(_t, cb) { handlers.push(cb); },
    finish(s) { w.state = s; handlers.forEach((h) => h()); }
  };
  return w;
}
function fakeReg(waiting: WorkerLike | null = null) {
  let found: (() => void) | null = null;
  const reg: RegistrationLike & { found(w: WorkerLike): void } = {
    waiting,
    installing: null,
    addEventListener(_t, cb) { found = cb; },
    update: async () => {},
    found(w) { reg.installing = w; found?.(); }
  };
  return reg;
}

describe('watching for a new version', () => {
  it('reports a version that finished installing while the page is controlled', () => {
    const reg = fakeReg();
    const onReady = vi.fn();
    watchForUpdate(reg, () => true, onReady);
    const w = fakeWorker();
    reg.found(w);
    expect(onReady).not.toHaveBeenCalled();
    w.finish('installed');
    expect(onReady).toHaveBeenCalledWith(w);
  });

  it('reports a version that was already waiting when the page opened', () => {
    const waiting = fakeWorker('installed');
    const onReady = vi.fn();
    watchForUpdate(fakeReg(waiting), () => true, onReady);
    expect(onReady).toHaveBeenCalledWith(waiting);
  });

  it('does not call the very first install an update', () => {
    const reg = fakeReg();
    const onReady = vi.fn();
    watchForUpdate(reg, () => false, onReady);
    const w = fakeWorker();
    reg.found(w);
    w.finish('installed');
    expect(onReady).not.toHaveBeenCalled();
  });

  it('asks the waiting worker to take over', () => {
    const w = fakeWorker('installed');
    activate(w);
    expect(w.sent).toEqual([{ type: 'SKIP_WAITING' }]);
  });
});

describe('service worker decisions', () => {
  it('knows which files are content-hashed', () => {
    expect(isImmutable('/_app/immutable/chunks/abc.js')).toBe(true);
    expect(isImmutable('/wasm/worldforge_lib_bg.c1486416d04b.wasm')).toBe(true);
    expect(isImmutable('/wasm/worldforge_lib.d5d527288ae5.js')).toBe(true);
    expect(isImmutable('/wasm/manifest.json')).toBe(false);
    expect(isImmutable('/index.html')).toBe(false);
  });

  it('splits the build into hashed and per-release files, adds the page, drops desktop leftovers', () => {
    const plan = planPrecache(['/_app/immutable/a.js', '/_app/version.json'], ['/favicon.png', '/tauri.svg', '/wasm/worldforge_lib_bg.aaaaaaaaaaaa.wasm']);
    expect(plan.immutable.sort()).toEqual(['/_app/immutable/a.js', '/wasm/worldforge_lib_bg.aaaaaaaaaaaa.wasm']);
    expect(plan.shell.sort()).toEqual([APP_PAGE, '/_app/version.json', '/favicon.png'].sort());
  });

  it('removes only other releases and assets nothing lists any more', () => {
    expect(staleCaches(['wf-assets-v1', 'wf-shell-1', 'wf-shell-2', 'other'], 'wf-shell-2')).toEqual(['wf-shell-1']);
    expect(staleAssets(['/a', '/b'], ['/b'])).toEqual(['/a']);
  });

  it('answers cached files and page addresses from the cache and leaves the rest to the network', () => {
    const pre = new Set(['/index.html', '/_app/immutable/a.js']);
    const o = 'https://app.example';
    expect(route('GET', new URL(`${o}/_app/immutable/a.js`), o, 'no-cors', pre)).toEqual({ kind: 'cache', path: '/_app/immutable/a.js' });
    expect(route('GET', new URL(`${o}/write`), o, 'navigate', pre)).toEqual({ kind: 'page' });
    expect(route('GET', new URL(`${o}/api`), o, 'cors', pre)).toEqual({ kind: 'network' });
    expect(route('POST', new URL(`${o}/index.html`), o, 'navigate', pre)).toEqual({ kind: 'network' });
    expect(route('GET', new URL('https://other.example/index.html'), o, 'navigate', pre)).toEqual({ kind: 'network' });
  });
});
