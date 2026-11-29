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

console.log(`web smoke test passed (${bytes.length} byte database)`);
