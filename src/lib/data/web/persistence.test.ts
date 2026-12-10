// Storage selection in the worker handler (with a fake core), the client's export/restore plumbing, and the new Rust
// entry points through the real nodejs-build core (skipped when it is not built; see WEB.md).
// @ts-expect-error node builtin
import { createRequire } from 'node:module';
// @ts-expect-error node builtin
import { existsSync } from 'node:fs';
// @ts-expect-error node builtin
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { makeAdapter } from '../make';
import { BootError, createClient, type WorkerLike } from './client';
import { createHandler, DB_NAME, type WasmCore } from './core';
import { fakeCore } from './fake';

function fakeWorker(handle: ReturnType<typeof createHandler>): WorkerLike {
  const w: WorkerLike = {
    onmessage: null,
    onerror: null,
    postMessage(msg) {
      void handle(msg).then((data) => w.onmessage?.({ data }));
    }
  };
  return w;
}

const fast = { busyRetries: 2, busyDelayMs: 1 };

describe('storage selection', () => {
  it('opens the persistent database when OPFS installs', async () => {
    const calls: string[] = [];
    const handle = createHandler(async () => fakeCore({
      opfs_init: async () => { calls.push('init'); },
      open_persistent: (n) => calls.push(`open:${n}`),
      open: () => calls.push('memory')
    }), fast);
    expect(await handle({ type: 'init', persistent: true })).toEqual({ type: 'ready', storage: { persistent: true } });
    expect(calls).toEqual(['init', `open:${DB_NAME}`]);
  });

  it('falls back to memory, with the reason, only when OPFS is unavailable', async () => {
    const calls: string[] = [];
    const handle = createHandler(async () => fakeCore({
      opfs_init: async () => { throw 'UNAVAILABLE: SecurityError: denied'; },
      open: () => calls.push('memory'),
      open_persistent: () => calls.push('persistent')
    }), fast);
    expect(await handle({ type: 'init', persistent: true })).toEqual({ type: 'ready', storage: { persistent: false, reason: 'SecurityError: denied' } });
    expect(calls).toEqual(['memory']);
  });

  it('uses memory without touching OPFS when the page said it is not usable', async () => {
    let tried = false;
    const handle = createHandler(async () => fakeCore({ opfs_init: async () => { tried = true; } }), fast);
    expect(await handle({ type: 'init', persistent: false, reason: 'private window' })).toEqual({ type: 'ready', storage: { persistent: false, reason: 'private window' } });
    expect(tried).toBe(false);
  });

  it('never falls back when the files are held by another page: retries, then an error', async () => {
    let attempts = 0;
    let memory = false;
    const handle = createHandler(async () => fakeCore({
      opfs_init: async () => { attempts++; throw 'BUSY: NoModificationAllowedError'; },
      open: () => { memory = true; }
    }), fast);
    const res = await handle({ type: 'init', persistent: true });
    expect(res).toMatchObject({ type: 'init-error', busy: true });
    expect(attempts).toBe(3);
    expect(memory).toBe(false);
  });

  it('recovers when the files are released during the retries', async () => {
    let attempts = 0;
    const handle = createHandler(async () => fakeCore({
      opfs_init: async () => { if (++attempts < 3) throw 'BUSY: NoModificationAllowedError'; }
    }), fast);
    expect(await handle({ type: 'init', persistent: true })).toEqual({ type: 'ready', storage: { persistent: true } });
  });

  it('a database that will not open (or migrate) is an error, never an empty in-memory book', async () => {
    let memory = false;
    const handle = createHandler(async () => fakeCore({
      opfs_init: async () => {},
      open_persistent: () => { throw 'database error: boom'; },
      open: () => { memory = true; }
    }), fast);
    expect(await handle({ type: 'init', persistent: true })).toMatchObject({ type: 'init-error', message: 'database error: boom' });
    expect(memory).toBe(false);
  });
});

describe('the client', () => {
  it('asks the page how to open (and whether it may) before starting the worker', async () => {
    let started = false;
    const handle = createHandler(async () => fakeCore({ opfs_init: async () => {} }), fast);
    const c = createClient(() => { started = true; return fakeWorker(handle); }, async () => { throw new BootError('locked', 'locked'); });
    await expect(c.ready()).rejects.toMatchObject({ code: 'locked' });
    expect(started).toBe(false);
  });

  it('can start after the lock is released ("Try again")', async () => {
    let locked = true;
    const handle = createHandler(async () => fakeCore({ opfs_init: async () => {} }), fast);
    const c = createClient(() => fakeWorker(handle), async () => {
      if (locked) throw new BootError('locked', 'locked');
      return { persistent: true };
    });
    await expect(c.ready()).rejects.toBeInstanceOf(BootError);
    locked = false;
    await c.ready();
    expect(c.storage()).toEqual({ persistent: true });
  });

  it('exports the database bytes and restores from bytes', async () => {
    let restored: number[] = [];
    const handle = createHandler(async () => fakeCore({
      export_db: () => new Uint8Array([1, 2, 3]),
      restore_db: (b) => { restored = [...b]; },
      legacy_db: () => new Uint8Array([7, 7])
    }), fast);
    const c = createClient(() => fakeWorker(handle));
    expect([...(await c.exportDb())]).toEqual([1, 2, 3]);
    await c.restoreDb(new Uint8Array([9, 8]));
    expect(restored).toEqual([9, 8]);
    expect([...(await c.legacyDb())]).toEqual([7, 7]); // TEMPORARY: the WorldForge database, when the browser has one
  });

  it('a failed restore rejects with the message and the database is still usable', async () => {
    const handle = createHandler(async () => fakeCore({
      restore_db: () => { throw 'That file is not a InkAlly database: x'; },
      dispatch: () => '5'
    }), fast);
    const c = createClient(() => fakeWorker(handle));
    await expect(c.restoreDb(new Uint8Array([1]))).rejects.toBe('That file is not a InkAlly database: x');
    expect(await c.invoke('x')).toBe(5);
  });
});

const glue = fileURLToPath(new URL('../../../../src-tauri/target/web-pkg/inkally_lib.js', import.meta.url));
const built = existsSync(glue);

describe.skipIf(!built)('the new Rust entry points (real core, node)', () => {
  const load = () => createRequire(import.meta.url)(glue) as WasmCore;

  it('opfs_init rejects with an UNAVAILABLE string where there is no OPFS (the fallback signal)', async () => {
    const err = await load().opfs_init().then(() => null, (e: unknown) => e);
    expect(typeof err).toBe('string');
    expect(err).toMatch(/^UNAVAILABLE:/);
  });

  it('through the handler a node "browser" falls back to memory with a reason', async () => {
    const handle = createHandler(async () => load());
    const res = await handle({ type: 'init', persistent: true });
    expect(res).toMatchObject({ type: 'ready', storage: { persistent: false } });
  });

  it('backup bytes restore into another database and bring the data back', async () => {
    const a = createClient(() => fakeWorker(createHandler(async () => load())));
    const adapterA = makeAdapter(a.invoke);
    await a.ready();
    const book = await adapterA.getBook();
    await adapterA.createEntry(book.world_id, 'character', 'Restored Hero');
    const bytes = await a.exportDb();
    expect(bytes.length).toBeGreaterThan(1000);

    const b = createClient(() => fakeWorker(createHandler(async () => load())));
    const adapterB = makeAdapter(b.invoke);
    await b.ready();
    await b.restoreDb(bytes);
    const worldB = (await adapterB.getBook()).world_id;
    expect((await adapterB.listEntries(worldB)).map((e) => e.name)).toContain('Restored Hero');
  });

  it('a file that is not a database is rejected and the open database is untouched', async () => {
    const c = createClient(() => fakeWorker(createHandler(async () => load())));
    const adapter = makeAdapter(c.invoke);
    await c.ready();
    const book = await adapter.getBook();
    await adapter.createEntry(book.world_id, 'place', 'Stays Put');
    const junk = new TextEncoder().encode('this is definitely not a sqlite database file, just some text padding it out');
    await expect(c.restoreDb(junk)).rejects.toMatch(/not a InkAlly database/);
    await expect(c.restoreDb(new Uint8Array())).rejects.toMatch(/empty/);
    expect((await adapter.listEntries(book.world_id)).map((e) => e.name)).toContain('Stays Put');
  });
});
