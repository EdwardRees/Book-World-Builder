# WorldForge web build (Phases 1-3: the wasm core, the in-browser UI, and persistence)

The Rust core also compiles to `wasm32-unknown-unknown` and runs in a browser (or node) without Tauri. In the browser the
database lives on OPFS (Phase 3, below); the in-memory database is the fallback.

| Export | What it does |
| --- | --- |
| `open(bytes)` | Opens an in-memory database (replacing any open one). `bytes` is a database from `export_db`, or empty for a new one. Migrations are applied either way. Throws a string on failure. |
| `opfs_init()` | async. Installs SQLite's OPFS "sahpool" VFS. Rejects `UNAVAILABLE: ...` (no OPFS: fall back to `open`) or `BUSY: ...` (files still held by another worker: retry, never fall back). |
| `open_persistent(name)` | Opens (creating if new) the database on OPFS and runs migrations. After `opfs_init`. |
| `is_persistent()` | True when the open database is on OPFS. |
| `restore_db(bytes)` | Validates and migrates `bytes` in memory, then copies them over the open database in one SQLite backup transaction. A bad file changes nothing. |
| `dispatch(name, argsJson)` | Runs a command by its Tauri name (`create_book_cmd`, `search_cmd`, ...). `argsJson` is the object `invoke` would send, with camelCase keys. Returns the result as a JSON string; throws the error message as a string. |
| `export_db()` | The whole database as a SQLite file (`Uint8Array`). |

## Cargo features

- `desktop` (default): the Tauri app. Enables `tauri`, the Tauri plugins, `tauri-build` and a bundled SQLite.
- `web`: the browser build. Enables `wasm-bindgen`, `sqlite-wasm-rs` (rusqlite uses it automatically on wasm) and the
  wasm clock/randomness glue for `chrono` and `uuid`. Always build it with `--no-default-features`.

The desktop build is unchanged: `cargo test`, `pnpm tauri build` and `pnpm tauri dev` work as before.

## Prerequisites

1. The Rust target: `rustup target add wasm32-unknown-unknown`
2. A wasm-capable clang (Apple's clang cannot target wasm; SQLite is compiled from C): `brew install llvm`.
   Check it: `/opt/homebrew/opt/llvm/bin/clang --print-targets | grep wasm32`
   (Intel Macs: `/usr/local/opt/llvm`; set `LLVM_PREFIX` for `web-tests/build.sh`.)
3. The wasm-bindgen CLI, at the version in `Cargo.lock`: `cargo install wasm-bindgen-cli --version <that version>`
   (`web-tests/build.sh` prints the exact command if it is missing or mismatched).

## Build

Using the script (build + wasm-bindgen into `src-tauri/target/web-pkg`):

```sh
src-tauri/web-tests/build.sh nodejs   # for the node smoke test
src-tauri/web-tests/build.sh web      # ES module output for a browser; also copied to static/wasm (git-ignored)
```

Or by hand, from `src-tauri/`:

```sh
export CC_wasm32_unknown_unknown=/opt/homebrew/opt/llvm/bin/clang
export AR_wasm32_unknown_unknown=/opt/homebrew/opt/llvm/bin/llvm-ar
cargo build --lib --target wasm32-unknown-unknown --no-default-features --features web --release
wasm-bindgen --target nodejs --out-dir target/web-pkg target/wasm32-unknown-unknown/release/worldforge_lib.wasm
```

## Test

```sh
src-tauri/web-tests/build.sh nodejs && node src-tauri/web-tests/smoke.mjs
```

The smoke test opens an in-memory database through `dispatch`, creates a book, chapter and entry, searches (FTS5),
checks error messages, and round-trips the database through `export_db` and `open`.

## How commands are declared

Each command is written once, inside `wf_commands! { ... }` in `src-tauri/src/commands/mod.rs`, as an ordinary
function. The macro (`src-tauri/src/dispatch.rs`) generates the plain function, the `#[tauri::command]` wrapper
(desktop build only) and the dispatch table entry. Shared state is recognised by argument name: `db`, `dir`,
`speller`. To add a command: add the function there and add its name to `generate_handler!` in `lib.rs`; tests fail
if the two lists disagree.

A command that takes `dir`, `path` or `dest_path` needs files on disk, and the web build answers it with "This isn't
available in the web version yet." (24 commands today: imports, exports, backup/restore, assets, themes). Phase 4
adds byte-based versions. `open_themes_folder_cmd`, `open_print_window_cmd` and `print_window_cmd` are desktop-only
(`DESKTOP_ONLY`).

## Running the UI in a browser (Phase 2)

```sh
src-tauri/web-tests/build.sh web   # once, and after any Rust change: writes static/wasm/
pnpm dev                           # open http://127.0.0.1:1420 in a normal browser
```

If `wasm-bindgen` is not on your PATH but wasm-pack has cached it, put that folder on PATH
(`~/Library/Caches/.wasm-pack/wasm-bindgen-*`). Without `static/wasm` the app shows "The editor engine is missing".
A desktop build made while `static/wasm` exists would bundle it; delete the folder first.

How it fits together:

- `src/lib/data/make.ts`: `makeAdapter(invoke)`, the single mapping from `DataAdapter` methods to command names.
  `tauri.ts` passes Tauri's `invoke`; `wasm.ts` passes the worker client's.
- `src/lib/data/web/core.ts`: the worker's message handler (init, call), free of the Worker API; one request at a time.
  `worker.ts` loads `/wasm/worldforge_lib.js` and wires it to `postMessage`; `client.ts` is the promise RPC (errors
  reject with the Rust error string, like Tauri's invoke).
- `src/lib/data/index.ts` picks the adapter: Tauri when `__TAURI_INTERNALS__` is in `window`, otherwise wasm. The root
  layout shows "Loading WorldForge..." until the core is ready, and a plain error (with "Try again") if it cannot start.
- `src/lib/dialogs.ts` wraps the Tauri file pickers; in a browser they report "This isn't available in the web version yet."

Not yet in the browser: everything that needs files (the 24 commands above plus the three desktop-only ones): importing
.docx/.odt, inserting images and covers, exports (docx, odt, epub, wiki, CSV, family image), print/PDF, backup/restore
and custom themes (built-in themes only).

Tests: `src-tauri/web-tests/build.sh nodejs && pnpm test` runs `src/lib/data/web/wasm.test.ts` and
`persistence.test.ts` against the real core (they skip with a warning if the nodejs build is missing).

## Persistence (Phase 3)

**Approach: SQLite runs directly on OPFS** through the `sqlite-wasm-vfs` crate (0.3, feature `sahpool`, paired with
`sqlite-wasm-rs` 0.6) inside the worker. Spiked first in a real browser: data written, page reloaded, data present.
The alternative (in-memory DB plus debounced `export_db` snapshots) was not needed. Every write is durable once SQLite
commits (rollback journal; the VFS has no WAL). Cost: about +75 KB of wasm (4.38 MB to 4.45 MB). The database is the
OPFS file `worldforge.db` in the `.opfs-sahpool` directory (it holds opaque slot files, not a readable `.db`).

Boot order (`src/lib/data/wasm.ts` `beforeInit`, `web/core.ts`):

1. Main thread probes `navigator.storage.getDirectory()`. If it is missing or throws, the app runs in memory with a banner.
2. Otherwise the page takes `navigator.locks` `worldforge-database` (`ifAvailable`, retried for ~1.2 s so a reload does not
   trip over its own previous page) for the lifetime of the page. If another tab holds it, the "already open in another
   tab" screen shows and the worker is never started (so the database is never opened); that screen re-checks every
   2.5 s and carries on by itself when the other tab closes ("Try again" also works). Without the Web Locks API the VFS's
   exclusive file handles are the only guard (the second tab then reports "still closing" after retries, not a fallback).
3. The worker runs `opfs_init`. `UNAVAILABLE` falls back to memory (banner). `BUSY` is retried, then an error screen.
   A failure after OPFS is installed (open, migration) is an error screen, never an empty in-memory book. Migrations
   (`PRAGMA user_version`) run on open exactly as on desktop.
4. After boot `navigator.storage.persist()` is requested (result in `web.persistResult`; unsupported is fine).

UI (all web-only, shown when `inTauri` is false; see `src/lib/stores/web.svelte.ts`, `WebNotices`, `WebStatus`,
`WebBackup`): a red banner when not persistent; a first-run notice (remembered in localStorage); a header
"Backed up N days ago" link; a reminder after 7 days (counted from first use if never backed up) when the book has
chapters or entries; "Install app" (needs `static/manifest.webmanifest` and icons, added here as the minimum; Phase 6 adds
the real PWA/service worker; the manifest link is injected only in the browser build) and iOS "Add to Home Screen" help.
The Backup page shows `WebBackup` instead of the file-path based desktop page.

Backup: "Download backup" runs `export_db` in the worker and downloads `worldforge-backup-YYYY-MM-DD.db` (a plain SQLite
file). The time is stored in the `settings` table (`web.last_backup`) before the export. Restore: pick a file, confirm,
`restore_db` (validated and migrated in memory first; copied in one transaction), then the page reloads. Pending edits are
flushed first and nothing is flushed after (`web.restoring`). Restore is disabled in the in-memory fallback.

### Testing OPFS

```sh
src-tauri/web-tests/build.sh web && pnpm dev     # http://127.0.0.1:1420 (localhost counts as a secure context)
```

Checks done in Chromium with Playwright: edit, reload, data present; second tab shows the lock screen and continues once
the first closes; fallback banner with `navigator.storage.getDirectory` stubbed to reject (stub it with
`addInitScript` on the page; the worker has its own `navigator`, which is why the main-thread probe decides); backup
download, restore of that file, restore of an old version-2 database (migrated to version 11, data kept), and a
non-database file rejected with the data untouched. Unit tests: `src/lib/web/web.test.ts`,
`src/lib/data/web/persistence.test.ts`, node smoke test, and `cargo test` (`db::tests`).

### Known limits

- Tested in Chromium only. Safari (16.4+ has OPFS sync handles in workers; private windows reject `getDirectory`) and
  Firefox (OPFS works; ephemeral in private windows) are untested. `sahpool` needs a secure context and a dedicated worker.
- Chromium incognito has working OPFS that is wiped when the window closes, so it is NOT detected; only
  `persisted() === false` hints at it. The first-run notice still tells the user to download backups.
- `beforeinstallprompt` was seen to fire in Chromium and the button was rendered; the install itself and iOS
  instructions were not exercised. Chromium-only event; Safari and Firefox have no prompt.
- A tab closing mid-save can lose the last unflushed keystrokes (the editor debounces; it flushes on blur, tab hide and unload).
- Clearing site data deletes everything (hence the backup nudges). `persist()` only lowers the risk of eviction.
- Saving to a user-chosen file (File System Access API) is deferred.
