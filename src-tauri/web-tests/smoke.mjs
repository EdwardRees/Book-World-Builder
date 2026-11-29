// Smoke test for the web core: open an in-memory database through the wasm `dispatch` entry point, create a
// book/chapter/entry, search (FTS5), and round-trip the database through `export_db`/`open`.
// Run: web-tests/build.sh nodejs && node web-tests/smoke.mjs   (see WEB.md)
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = process.env.WF_WASM_PKG ?? path.join(here, '..', 'target', 'web-pkg');
const wf = createRequire(import.meta.url)(path.join(pkg, 'worldforge_lib.js'));

const call = (name, args = {}) => JSON.parse(wf.dispatch(name, JSON.stringify(args)));
const fails = (name, args = {}) => {
  try {
    wf.dispatch(name, JSON.stringify(args));
  } catch (e) {
    return String(e);
  }
  assert.fail(`${name} should have failed`);
};

// Before open() there is nothing to talk to.
assert.match(fails('get_book'), /No book is open/);

wf.open(new Uint8Array());
const book = call('get_book');
assert.ok(book.world_id && book.book_id, 'a default book exists');

// Arguments use camelCase keys, as the frontend's invoke does.
const second = call('create_book_cmd', { worldId: book.world_id, title: 'Second book', subtitle: null, author: 'Me' });
assert.equal(second.title, 'Second book');
assert.equal(call('list_books_cmd', { worldId: book.world_id }).length, 2);

const chapter = call('create_chapter_cmd', { bookId: book.book_id, kind: 'chapter', numberLabel: '1', title: 'The Gate', afterId: null });
const doc = { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Mira crossed the zephyrine river at dawn.' }] }] };
call('save_chapter_content_cmd', { id: chapter.id, content: JSON.stringify(doc) });

const entry = call('create_entry_cmd', { worldId: book.world_id, entryType: 'character', name: 'Mira Vance' });
assert.equal(entry.name, 'Mira Vance');

// FTS5: entries and chapter text are both found.
const byName = call('search_cmd', { worldId: book.world_id, query: 'Vance', scope: 'all', limit: null });
assert.ok(byName.entries.some((e) => e.id === entry.id), 'entry found by name');
const byText = call('search_cmd', { worldId: book.world_id, query: 'zephyrine', scope: 'all', limit: null });
assert.ok(byText.chapters.length >= 1, 'chapter found by its text');

// Errors reach the caller as plain messages; file commands say so clearly.
assert.match(fails('no_such_command'), /Unknown command/);
assert.match(fails('create_entry_cmd', {}), /Invalid argument/);
assert.match(fails('export_docx_cmd', {}), /isn't available in the web version/);
assert.match(fails('print_window_cmd'), /desktop app/);

// Export, reopen from the bytes, and find everything again.
const bytes = wf.export_db();
assert.ok(bytes.length > 4096 && Buffer.from(bytes.slice(0, 15)).toString() === 'SQLite format 3', 'a SQLite file');
wf.open(bytes);
assert.equal(call('list_books_cmd', { worldId: book.world_id }).length, 2);
assert.ok(call('search_cmd', { worldId: book.world_id, query: 'zephyrine', scope: 'all', limit: null }).chapters.length >= 1);
assert.equal(call('get_entry_cmd', { id: entry.id }).name, 'Mira Vance');

// Garbage is rejected without breaking the open database.
assert.throws(() => wf.open(new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8, 9, 10])), /not a WorldForge database|database/i);
wf.open(new Uint8Array());
assert.equal(call('list_books_cmd', { worldId: call('get_book').world_id }).length, 1);

// Restore replaces the open database with a backup (and a bad file leaves it alone). Node has no OPFS, so
// opfs_init rejects with the "UNAVAILABLE:" string the host uses to fall back to memory.
assert.equal(wf.is_persistent(), false);
wf.restore_db(bytes);
assert.equal(call('get_entry_cmd', { id: entry.id }).name, 'Mira Vance');
assert.throws(() => wf.restore_db(new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8, 9, 10])), /not a WorldForge database|database/i);
assert.throws(() => wf.restore_db(new Uint8Array()), /empty/);
assert.equal(call('get_entry_cmd', { id: entry.id }).name, 'Mira Vance');
await assert.rejects(() => wf.opfs_init(), (e) => typeof e === 'string' && e.startsWith('UNAVAILABLE:'));

// Phase 4: files in and out as bytes. An export comes back as a built file, an import takes the file's bytes.
const callBytes = (name, args = {}, input = new Uint8Array()) => {
  const r = wf.dispatch_bytes(name, JSON.stringify(args), input);
  return { value: r.json === '' ? undefined : JSON.parse(r.json), bytes: r.bytes };
};
const here2 = process.env.WF_SMOKE_OUT; // optional: write the files out so a browser test can upload them
const ids = call('get_book');
const docx = callBytes('export_docx_cmd', { bookId: ids.book_id, options: {} });
assert.equal(docx.value.saved, true);
assert.equal(Buffer.from(docx.bytes.slice(0, 2)).toString(), 'PK', 'a zip container');
assert.equal(docx.bytes.length, docx.value.bytes);
const imported = callBytes('preview_import_cmd', { worldId: ids.world_id, name: 'round.docx' }, docx.bytes);
assert.ok(imported.value.chapters.length >= 1, 'the exported chapters are proposed again');
assert.match(JSON.stringify(imported.value.chapters), /zephyrine/);
// an image is stored in the database, shown, and is part of the exported database file
const PNG = Uint8Array.from(Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64'));
const asset = callBytes('import_asset_cmd', { worldId: ids.world_id, name: 'pixel.png' }, PNG).value;
assert.equal(asset.mime_type, 'image/png');
assert.match(call('asset_data_url_cmd', { id: asset.id }), /^data:image\/png;base64,/);
wf.restore_db(wf.export_db());
assert.match(call('asset_data_url_cmd', { id: asset.id }), /^data:image\/png;base64,/, 'the image survives a backup round trip');
// the wiki is one zip; the e-reader preview needs no file at all
const wiki = callBytes('export_wiki_site_cmd', { worldId: ids.world_id, options: { horizon: { kind: 'everything' }, theme: 'light' } });
assert.equal(wiki.value.kind, 'zip');
assert.equal(Buffer.from(wiki.bytes.slice(0, 2)).toString(), 'PK');
assert.ok(call('epub_preview_cmd', { bookId: ids.book_id, chapterIds: null }).pages.length >= 1);
// ordinary commands also work through dispatch_bytes; plain dispatch still refuses the path-based ones
assert.equal(callBytes('get_book').value.book_id, ids.book_id);
assert.match(fails('export_docx_cmd', {}), /isn't available in the web version/);
assert.throws(() => wf.dispatch_bytes('preview_import_cmd', JSON.stringify({ worldId: ids.world_id, name: 'x.pdf' }), new Uint8Array([1])), /Only .docx and .odt/);

// Phase 5: custom themes live in the database (so the backup carries them), print builds the HTML, spelling has a dictionary
const theme = call('save_theme_cmd', { id: null, name: 'Dusk', variables: { '--bg': '#102030', '--fg': '#f0f0f0' } });
assert.equal(theme.id, 'dusk');
assert.deepEqual(call('list_themes_cmd').themes.map((t) => t.id), ['dusk']);
assert.match(fails('save_theme_cmd', { id: 'dark', name: 'Dark', variables: { '--bg': '#000000' } }), /built-in/);
assert.ok(fails('save_theme_cmd', { id: null, name: 'Evil', variables: { '--bg': 'url(http://x)' } }).length > 0);
const themeFile = callBytes('export_theme_file_cmd', { id: 'dusk' });
assert.match(Buffer.from(themeFile.bytes).toString(), /"--bg": "#102030"/);
assert.equal(callBytes('import_theme_file_cmd', { name: 'dusk.json' }, themeFile.bytes).value.id, 'dusk-2');
call('delete_theme_cmd', { id: 'dusk-2' });
wf.restore_db(wf.export_db());
assert.deepEqual(call('list_themes_cmd').themes.map((t) => t.id), ['dusk'], 'themes survive a backup round trip');
const printDoc = call('print_document_cmd', { bookId: ids.book_id, options: { chapter_ids: null, toc: true, page_numbers: true } });
assert.match(printDoc.html, /<html[\s\S]*zephyrine[\s\S]*<\/html>/);
assert.match(printDoc.html, /@page/);
assert.deepEqual(call('spell_check_cmd', { bookId: ids.book_id, words: ['house', 'recieve'] }), { supported: true, misspelled: ['recieve'] });
call('create_glossary_term_cmd', { worldId: ids.world_id, input: { term: 'recieve', ignore_spellcheck: true, protect_from_autocorrect: false } });
assert.deepEqual(call('spell_check_cmd', { bookId: ids.book_id, words: ['recieve'] }).misspelled, [], 'an added word is remembered');

if (here2) {
  const fs = await import('node:fs');
  fs.writeFileSync(path.join(here2, 'smoke.docx'), docx.bytes);
  fs.writeFileSync(path.join(here2, 'smoke.png'), PNG);
  fs.writeFileSync(path.join(here2, 'smoke.db'), wf.export_db());
}

console.log(`web smoke test passed (${bytes.length} byte database)`);
