// Runs the REAL wasm core (the nodejs-target build) through the same message handler, client and adapter the browser
// uses, minus the Worker. Build it first: src-tauri/web-tests/build.sh nodejs   (see WEB.md).
// The project does not depend on @types/node, so the node imports are untyped (as in vite.config.js).
// @ts-expect-error node builtin
import { createRequire } from 'node:module';
// @ts-expect-error node builtin
import { existsSync } from 'node:fs';
// @ts-expect-error node builtin
import { fileURLToPath } from 'node:url';
import { describe, expect, it, beforeAll } from 'vitest';
import { makeAdapter } from '../make';
import { createClient, type WorkerLike } from './client';
import { createHandler, type WasmCore } from './core';
import type { DataAdapter } from '../adapter';
import { fakeCore } from './fake';

const glue = fileURLToPath(new URL('../../../../src-tauri/target/web-pkg/inkally_lib.js', import.meta.url));
const built = existsSync(glue);
if (!built) console.warn(`SKIPPING the wasm core tests: ${glue} is not built. Run src-tauri/web-tests/build.sh nodejs`);

const UNAVAILABLE = /isn't available in the web version yet|only available in the desktop app/;

/** A Worker stand-in that feeds messages straight to the handler. */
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

function freshAdapter(download: (bytes: Uint8Array, name: string, mime?: string) => unknown = () => {}) {
  // (Node caches the module, so every adapter shares one core; `ready()` reopens an empty database in it.)
  const handle = createHandler(async () => createRequire(import.meta.url)(glue) as WasmCore);
  const client = createClient(() => fakeWorker(handle));
  return { client, data: makeAdapter(client.invoke, { call: client.callBytes, download: (bytes, name, mime) => void download(bytes, name, mime) }) };
}

describe.skipIf(!built)('the wasm core through the adapter', () => {
  let data: DataAdapter;
  let client: ReturnType<typeof freshAdapter>['client'];
  let worldId: string;
  let bookId: string;

  beforeAll(async () => {
    ({ data, client } = freshAdapter());
    await client.ready();
    const book = await data.getBook();
    worldId = book.world_id;
    bookId = book.book_id;
  });

  it('books: create, list, reorder', async () => {
    const b = await data.createBook(worldId, 'Second book', null, 'Me');
    expect(b.title).toBe('Second book');
    const list = await data.listBooks(worldId);
    expect(list.map((x) => x.title)).toContain('Second book');
    expect(list.length).toBe(2);
  });

  it('chapters: create and save content', async () => {
    const ch = await data.createChapter({ bookId, kind: 'chapter', numberLabel: '1', title: 'The Gate' });
    const doc = { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Mira crossed the zephyrine river at dawn.' }] }] };
    const saved = await data.saveChapterContent(ch.id, JSON.stringify(doc));
    expect(saved.word_count).toBe(7);
    const back = await data.getChapter(ch.id);
    expect(back.title).toBe('The Gate');
    expect(back.content).toContain('zephyrine');
    expect((await data.listChapters(bookId)).some((c) => c.id === ch.id)).toBe(true);
  });

  it('entries and aliases', async () => {
    const e = await data.createEntry(worldId, 'character', 'Mira Vance');
    expect(e.name).toBe('Mira Vance');
    await data.addAlias(e.id, 'Mir', 'nickname', false, false);
    const aliases = await data.listWorldAliases(worldId);
    expect(aliases.some((a) => a.alias === 'Mir' && a.entry_id === e.id)).toBe(true);
    expect((await data.listEntries(worldId, 'character')).map((x) => x.id)).toContain(e.id);
  });

  it('search and links find entries and chapter text', async () => {
    const byName = await data.search(worldId, 'Vance');
    expect(byName.entries.length).toBeGreaterThanOrEqual(1);
    const byText = await data.search(worldId, 'zephyrine');
    expect(byText.chapters.length).toBeGreaterThanOrEqual(1);
    const found = await data.findInManuscript(worldId, 'Mir');
    expect(found.entries.length).toBeGreaterThanOrEqual(1);
    expect(await data.brokenLinks(worldId)).toEqual([]);
  });

  it('timeline: calendar, event, life dates', async () => {
    const e = (await data.listEntries(worldId))[0];
    const cals = await data.listCalendars(worldId);
    expect(cals.length).toBeGreaterThanOrEqual(1);
    const ev = await data.createTimelineEvent(worldId, {
      calendar_id: cals[0].id, title: 'The crossing', start: { era: null, year: 100, month: 1, day: 2 }, participant_ids: [e.id]
    });
    expect(ev.title).toBe('The crossing');
    expect((await data.listTimeline(worldId)).map((x) => x.id)).toContain(ev.id);
    await data.setLifeDates(e.id, { era: null, year: 80, month: null, day: null }, null, cals[0].id);
    expect((await data.getLifeDates(e.id)).born).not.toBeNull();
  });

  it('boards: create and add a note', async () => {
    const board = await data.createBoard(worldId, 'Plot');
    const item = await data.createBoardItem(board.id, { kind: 'note', x: 10, y: 20, text: 'Remember the river' });
    const detail = await data.getBoard(board.id);
    expect(detail.items.map((i) => i.id)).toContain(item.id);
    expect((await data.listBoards(worldId)).map((b) => b.id)).toContain(board.id);
  });

  it('settings round-trip', async () => {
    await data.setSetting('web.test', 'yes');
    expect(await data.getSetting('web.test')).toBe('yes');
    expect((await data.listSettings())['web.test']).toBe('yes');
  });

  it('errors reject with the Rust message as a plain string', async () => {
    const err = await data.getChapter('no-such-id').then(() => null, (e) => e);
    expect(typeof err).toBe('string');
    expect(err).toMatch(/\S/);
  });

  it('runs calls in order when many are sent at once', async () => {
    const names = Array.from({ length: 12 }, (_, i) => `Order ${i}`);
    await Promise.all(names.map((n) => data.createEntry(worldId, 'place', n)));
    const got = (await data.listEntries(worldId, 'place')).map((e) => e.name);
    for (const n of names) expect(got).toContain(n);
  });

  /** Every adapter method behind a command that can never run in a browser (the desktop backup zip and the desktop shell), with throwaway arguments. */
  const unavailable: Record<string, (d: DataAdapter) => Promise<unknown>> = {
    backup_status_cmd: (d) => d.backupStatus(),
    create_backup_cmd: (d) => d.createBackup('/x.zip'),
    inspect_backup_cmd: (d) => d.inspectBackup({} as never),
    restore_backup_cmd: (d) => d.restoreBackup({} as never),
    legacy_find_cmd: (d) => d.legacyFind(),
    legacy_import_cmd: (d) => d.legacyImport(),
    open_themes_folder_cmd: (d) => d.openThemesFolder(),
    open_print_window_cmd: (d) => d.openPrintWindow('b', {} as never),
    print_window_cmd: (d) => d.printWindow()
  };

  it('the commands that stay unavailable reject with the "not available" message', async () => {
    expect(Object.keys(unavailable).length).toBe(9); // 4 desktop backup-zip commands + 5 desktop-only (incl. the temporary WorldForge import) (themes and print work since Phase 5)
    for (const [name, call] of Object.entries(unavailable)) {
      const err = await call(data).then(() => null, (e) => e);
      expect(err, name).toMatch(UNAVAILABLE);
    }
  });

  it('and no other command is unavailable (so the list above is complete)', async () => {
    const { default: source } = await import('../make.ts?raw');
    const names = new Set([...source.matchAll(/invoke\('([a-z_0-9]+)'/g)].map((m) => m[1]));
    const core = createRequire(import.meta.url)(glue) as WasmCore;
    core.open(new Uint8Array());
    const found: string[] = [];
    // Desktop-only commands the web adapter answers itself with a harmless no-op (nothing to back up or clean on the web).
    const noopOnWeb = new Set(['safety_backup_cmd', 'purge_orphan_assets_cmd']);
    // dispatch_bytes is the browser's entry for the file commands; with nothing to read they fail on their arguments, not as "unavailable"
    for (const n of names) {
      if (noopOnWeb.has(n)) continue;
      try { core.dispatch_bytes(n, '{}', new Uint8Array()); } catch (e) { if (UNAVAILABLE.test(String(e))) found.push(n); }
    }
    expect(found.sort()).toEqual(Object.keys(unavailable).sort());
  });
});

/** A 1x1 PNG. */
const PNG = new Uint8Array([
  0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0x0d, 0x49,
  0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xff, 0xff, 0x3f, 0, 5, 0xfe, 2, 0xfe, 0xa7, 0x35, 0x81, 0x84, 0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82
]);
const magic = (b: Uint8Array, n = 2) => new TextDecoder().decode(b.slice(0, n));

describe.skipIf(!built)('files in and out through the wasm core (Phase 4)', () => {
  const downloads: { name: string; bytes: Uint8Array; mime?: string }[] = [];
  let data: DataAdapter;
  let client: ReturnType<typeof freshAdapter>['client'];
  let worldId: string;
  let bookId: string;
  const dest = (name: string) => ({ webSave: true as const, name });
  const web = (name: string, bytes: Uint8Array) => ({ webFile: true as const, name, bytes });

  beforeAll(async () => {
    ({ data, client } = freshAdapter((bytes, name, mime) => downloads.push({ name, bytes, mime })));
    await client.ready();
    const book = await data.getBook();
    worldId = book.world_id;
    bookId = book.book_id;
    const ch = await data.createChapter({ bookId, kind: 'chapter', numberLabel: '1', title: 'The Gate' });
    await data.saveChapterContent(ch.id, JSON.stringify({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Mira crossed the zephyrine river at dawn.' }] }] }));
    await data.createEntry(worldId, 'character', 'Mira Vance');
  });

  it('exports docx, odt and epub as downloads, with the file name in the result', async () => {
    for (const [method, name] of [['exportDocx', 'book.docx'], ['exportOdt', 'book.odt'], ['exportEpub', 'book.epub']] as const) {
      downloads.length = 0;
      const r = await (data[method] as (b: string, d: unknown, o: unknown) => Promise<{ saved: boolean; path: string; bytes: number }>)(bookId, dest(name), {});
      expect(r.saved, name).toBe(true);
      expect(r.path).toBe(name);
      expect(downloads.length).toBe(1);
      expect(downloads[0].name).toBe(name);
      expect(magic(downloads[0].bytes)).toBe('PK');
      expect(downloads[0].bytes.length).toBe(r.bytes);
    }
  });

  it('imports a docx it exported (chapters come back), and rejects a bad file in plain words', async () => {
    downloads.length = 0;
    await data.exportDocx(bookId, dest('round.docx'), {} as never);
    const p = await data.previewImport(web('round.docx', downloads[0].bytes), worldId);
    expect(p.chapters.length).toBeGreaterThanOrEqual(1);
    expect(JSON.stringify(p.chapters)).toContain('zephyrine');
    expect(p.source_name).toBe('round.docx');
    await expect(data.previewImport(web('notes.pdf', new Uint8Array([1, 2, 3])), worldId)).rejects.toMatch(/Only .docx and .odt/);
  });

  it('stores an image in the database, shows it, and it survives a backup and restore', async () => {
    const a = await data.importAsset(worldId, web('pixel.png', PNG));
    expect(a.mime_type).toBe('image/png');
    expect((await data.importAsset(worldId, web('same.png', PNG))).id).toBe(a.id);
    expect(await data.assetDataUrl(a.id)).toMatch(/^data:image\/png;base64,iVBOR/);
    await expect(data.importAsset(worldId, web('x.txt', new Uint8Array([104, 105])))).rejects.toMatch(/not a PNG/);
    // the whole database file is the backup: restoring it into a brand new book brings the image back
    const file = await client.exportDb();
    const other = freshAdapter(() => {});
    await other.client.ready();
    await other.client.restoreDb(file);
    expect(await other.data.assetDataUrl(a.id)).toMatch(/^data:image\/png;base64,iVBOR/);
    expect((await other.data.listAssets(worldId)).map((x) => x.id)).toContain(a.id);
    // deleting removes it
    expect((await data.deleteAsset(a.id, true)).deleted).toBe(true);
    await expect(data.assetDataUrl(a.id)).rejects.toMatch(/not found/);
  });

  it('previews the e-reader and the wiki, and exports the wiki as a zip', async () => {
    const prev = await data.epubPreview(bookId, null);
    expect(JSON.stringify(prev.pages)).toContain('zephyrine');
    const options = { horizon: { kind: 'everything' }, include_states: false, include_relationships: true, include_timeline: true, theme: 'light' } as never;
    expect((await data.wikiSitePreview(worldId, options)).included).toBeGreaterThanOrEqual(1);
    downloads.length = 0;
    const r = await data.exportWikiSite(worldId, dest('wiki.zip'), options);
    expect(r.kind).toBe('zip');
    expect(downloads[0].name).toBe('wiki.zip');
    expect(magic(downloads[0].bytes)).toBe('PK');
  });

  it('exports the bible CSV and a family image', async () => {
    downloads.length = 0;
    const n = await data.exportBibleCsv(dest('bible.csv'), ['Name'], [['Mira']]);
    expect(n).toBe(downloads[0].bytes.length);
    expect(new TextDecoder().decode(downloads[0].bytes.slice(3))).toBe('Name\r\nMira\r\n');
    await data.exportFamilyImage(dest('tree.svg'), 'svg', '<svg xmlns="http://www.w3.org/2000/svg"></svg>');
    expect(downloads[1].name).toBe('tree.svg');
    await expect(data.exportFamilyImage(dest('tree.svg'), 'svg', 'not svg')).rejects.toMatch(/isn.t an SVG/);
  });
});

describe.skipIf(!built)('themes, print and spelling through the wasm core (Phase 5)', () => {
  const printed: { html: string; title?: string }[] = [];
  const downloads: { name: string; bytes: Uint8Array }[] = [];
  let data: DataAdapter;
  let client: ReturnType<typeof freshAdapter>['client'];
  let worldId: string;
  let bookId: string;
  const vars = { '--bg': '#102030', '--fg': '#f0f0f0' };

  beforeAll(async () => {
    const handle = createHandler(async () => createRequire(import.meta.url)(glue) as WasmCore);
    client = createClient(() => fakeWorker(handle));
    data = makeAdapter(client.invoke, {
      call: client.callBytes,
      download: (bytes, name) => void downloads.push({ name, bytes }),
      print: async (html, title) => void printed.push({ html, title })
    });
    await client.ready();
    const book = await data.getBook();
    worldId = book.world_id;
    bookId = book.book_id;
    const ch = await data.createChapter({ bookId, kind: 'chapter', numberLabel: '1', title: 'The Gate' });
    await data.saveChapterContent(ch.id, JSON.stringify({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Mira crossed the river.' }] }] }));
  });

  it('creates, lists, updates, exports, imports and deletes custom themes (stored in the database)', async () => {
    expect((await data.listThemes()).themes).toEqual([]);
    const t = await data.saveTheme(null, 'Dusk', vars);
    expect(t.id).toBe('dusk');
    const list = await data.listThemes();
    expect(list.themes.map((x) => x.name)).toEqual(['Dusk']);
    expect(list.dir).toBe('');
    expect((await data.saveTheme('dusk', 'Dusk II', { '--bg': '#000000' })).name).toBe('Dusk II');
    expect(JSON.parse(await data.getThemeJson('dusk')).variables['--bg']).toBe('#000000');
    await expect(data.saveTheme('dark', 'Dark', vars)).rejects.toMatch(/built-in/);
    await expect(data.saveTheme(null, 'Evil', { '--bg': 'url(http://x)' })).rejects.toBeTruthy();
    // export as a download, import the same file (picked from disk) back
    downloads.length = 0;
    await data.exportThemeFile('dusk', { webSave: true, name: 'dusk.json' });
    expect(downloads[0].name).toBe('dusk.json');
    const imported = await data.importThemeFile({ webFile: true, name: 'dusk.json', bytes: downloads[0].bytes });
    expect(imported.id).toBe('dusk-2');
    expect((await data.importThemeJson(await data.getThemeJson('dusk'))).id).toBe('dusk-3');
    await expect(data.importThemeFile({ webFile: true, name: 'dusk.txt', bytes: downloads[0].bytes })).rejects.toMatch(/\.json/);
    await expect(data.importThemeFile({ webFile: true, name: 'x.json', bytes: new TextEncoder().encode('{') })).rejects.toBeTruthy();
    await data.deleteTheme('dusk-2');
    await data.deleteTheme('dusk-3');
    expect((await data.listThemes()).themes.map((x) => x.id)).toEqual(['dusk']);
  });

  it('keeps themes in a database backup and restores them', async () => {
    const file = await client.exportDb();
    const handle = createHandler(async () => createRequire(import.meta.url)(glue) as WasmCore);
    const other = createClient(() => fakeWorker(handle));
    await other.ready();
    const otherData = makeAdapter(other.invoke);
    expect((await otherData.listThemes()).themes).toEqual([]);
    await other.restoreDb(file);
    expect((await otherData.listThemes()).themes.map((x) => x.id)).toEqual(['dusk']);
    // a custom theme can be chosen for the wiki export
    const options = { horizon: { kind: 'everything' }, include_states: false, include_relationships: true, include_timeline: true, theme: 'dusk' } as never;
    await expect(otherData.wikiSitePreview(worldId, options)).resolves.toBeTruthy();
    await expect(otherData.wikiSitePreview(worldId, { ...(options as object), theme: 'gone' } as never)).rejects.toMatch(/Unknown theme/);
  });

  it('prints: the core builds the print HTML and the browser bridge gets it', async () => {
    const doc = await data.printDocument(bookId, { chapter_ids: null, toc: true, page_numbers: true });
    expect(doc.html).toContain('Mira crossed the river.');
    printed.length = 0;
    await data.openPrintWindow(bookId, { chapter_ids: null, toc: false, page_numbers: false });
    expect(printed.length).toBe(1);
    expect(printed[0].html).toContain('Mira crossed the river.');
    expect(printed[0].html).toContain('@page');
    // a failing print (blocked pop-up) rejects with the message
    const failing = makeAdapter(client.invoke, { call: client.callBytes, download: () => {}, print: () => Promise.reject('Pop-ups are blocked.') });
    await expect(failing.openPrintWindow(bookId, { chapter_ids: null, toc: true, page_numbers: true })).rejects.toBe('Pop-ups are blocked.');
  });

  it('spell-checks with the bundled dictionary and remembers added words', async () => {
    const r = await data.spellCheck(bookId, ['house', 'recieve', "Zhar'ok"]);
    expect(r).toEqual({ supported: true, misspelled: ['recieve', "Zhar'ok"] });
    expect((await data.spellSuggest(bookId, 'recieve', 3))[0]).toBe('receive');
    await data.createGlossaryTerm(worldId, { term: "Zhar'ok", ignore_spellcheck: true, protect_from_autocorrect: true });
    expect((await data.spellCheck(bookId, ['recieve', "Zhar'ok"])).misspelled).toEqual(['recieve']);
    // the added word is in the database file, so a restored backup keeps it
    // (the node core is shared: take the file before the second client reopens an empty database in it)
    const file = await client.exportDb();
    const handle = createHandler(async () => createRequire(import.meta.url)(glue) as WasmCore);
    const other = createClient(() => fakeWorker(handle));
    await other.ready();
    await other.restoreDb(file);
    const otherBook = (await makeAdapter(other.invoke).getBook()).book_id;
    expect((await makeAdapter(other.invoke).spellCheck(otherBook, ["Zhar'ok"])).misspelled).toEqual([]);
  });
});

describe('the client', () => {
  it('reports a worker that fails to load as a readable error and can retry', async () => {
    let attempts = 0;
    const handle = createHandler(async () => {
      if (++attempts === 1) throw new Error('boom');
      return fakeCore({ dispatch: () => '123' });
    });
    const c = createClient(() => fakeWorker(handle));
    await expect(c.ready()).rejects.toThrow('boom');
    expect(await c.invoke('anything')).toBe(123);
  });

  it('posts only structured-cloneable arguments (a reactive proxy or function inside them would throw)', async () => {
    const handle = createHandler(async () => fakeCore({ dispatch: (_n, a) => a }));
    const w = fakeWorker(handle);
    const post = w.postMessage.bind(w);
    w.postMessage = (msg, t) => post(structuredClone(msg, { transfer: t }) as never);
    const c = createClient(() => w);
    const withFn = { chapters: [{ title: 'A', onclick() {} }] };
    expect(await c.invoke('x', withFn)).toEqual({ chapters: [{ title: 'A' }] });
  });

  it('rejects with the thrown string when a command fails', async () => {
    const handle = createHandler(async () => fakeCore({ dispatch() { throw 'Nope.'; } }));
    const c = createClient(() => fakeWorker(handle));
    await expect(c.invoke('x')).rejects.toBe('Nope.');
  });
});
