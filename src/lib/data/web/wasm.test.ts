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

const glue = fileURLToPath(new URL('../../../../src-tauri/target/web-pkg/worldforge_lib.js', import.meta.url));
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

function freshAdapter() {
  const handle = createHandler(async () => createRequire(import.meta.url)(glue) as WasmCore);
  const client = createClient(() => fakeWorker(handle));
  return { client, data: makeAdapter(client.invoke) };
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

  /** Every adapter method behind a command the web build cannot do yet, with throwaway arguments. */
  const unavailable: Record<string, (d: DataAdapter) => Promise<unknown>> = {
    preview_import_cmd: (d) => d.previewImport('/x.docx', 'w'),
    list_themes_cmd: (d) => d.listThemes(),
    save_theme_cmd: (d) => d.saveTheme(null, 'T', {}),
    delete_theme_cmd: (d) => d.deleteTheme('t'),
    import_theme_json_cmd: (d) => d.importThemeJson('{}'),
    import_theme_file_cmd: (d) => d.importThemeFile('/x.json'),
    get_theme_json_cmd: (d) => d.getThemeJson('t'),
    export_theme_file_cmd: (d) => d.exportThemeFile('t', '/x.json'),
    import_asset_cmd: (d) => d.importAsset('w', '/x.png'),
    asset_data_url_cmd: (d) => d.assetDataUrl('a'),
    delete_asset_cmd: (d) => d.deleteAsset('a', false),
    export_bible_csv_cmd: (d) => d.exportBibleCsv('/x.csv', [], []),
    export_family_image_cmd: (d) => d.exportFamilyImage('/x.svg', 'svg', ''),
    export_docx_cmd: (d) => d.exportDocx('b', '/x.docx', {} as never),
    export_odt_cmd: (d) => d.exportOdt('b', '/x.odt', {} as never),
    export_epub_cmd: (d) => d.exportEpub('b', '/x.epub', {} as never),
    epub_preview_cmd: (d) => d.epubPreview('b', null),
    print_document_cmd: (d) => d.printDocument('b', {} as never),
    wiki_site_preview_cmd: (d) => d.wikiSitePreview('w', {} as never),
    export_wiki_site_cmd: (d) => d.exportWikiSite('w', '/x', {} as never),
    backup_status_cmd: (d) => d.backupStatus(),
    create_backup_cmd: (d) => d.createBackup('/x.zip'),
    inspect_backup_cmd: (d) => d.inspectBackup({} as never),
    restore_backup_cmd: (d) => d.restoreBackup({} as never),
    open_themes_folder_cmd: (d) => d.openThemesFolder(),
    open_print_window_cmd: (d) => d.openPrintWindow('b', {} as never),
    print_window_cmd: (d) => d.printWindow()
  };

  it('every file-based or desktop-only adapter method rejects with the "not available" message', async () => {
    expect(Object.keys(unavailable).length).toBe(27); // 24 file-based + 3 desktop-only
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
    for (const n of names) {
      try { core.dispatch(n, '{}'); } catch (e) { if (UNAVAILABLE.test(String(e))) found.push(n); }
    }
    expect(found.sort()).toEqual(Object.keys(unavailable).sort());
  });
});

describe('the client', () => {
  it('reports a worker that fails to load as a readable error and can retry', async () => {
    let attempts = 0;
    const handle = createHandler(async () => {
      if (++attempts === 1) throw new Error('boom');
      return { open() {}, dispatch: () => '123', export_db: () => new Uint8Array() };
    });
    const c = createClient(() => fakeWorker(handle));
    await expect(c.ready()).rejects.toThrow('boom');
    expect(await c.invoke('anything')).toBe(123);
  });

  it('rejects with the thrown string when a command fails', async () => {
    const handle = createHandler(async () => ({ open() {}, dispatch() { throw 'Nope.'; }, export_db: () => new Uint8Array() }));
    const c = createClient(() => fakeWorker(handle));
    await expect(c.invoke('x')).rejects.toBe('Nope.');
  });
});
