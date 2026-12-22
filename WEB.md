# InkAlly web build (Phases 1-6: the wasm core, the in-browser UI, persistence, files, print/themes/spelling, and shipping)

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
| `dispatch_bytes(name, argsJson, input)` | Like `dispatch` for the commands that take files on the desktop (Phase 4): `input` is the picked file's bytes, and an export returns the built file in `Reply.bytes` (with the usual result as `Reply.json`). Other commands run as `dispatch`. |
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
wasm-bindgen --target nodejs --out-dir target/web-pkg target/wasm32-unknown-unknown/release/inkally_lib.wasm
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

24 commands take `dir`, `path` or `dest_path`. Each is in exactly one of three lists in `commands/mod.rs` (a test enforces
it): `WEB_BYTES` (a byte-based twin in `src/web_files.rs`), `WEB_DIR_OK` (uses `dir` only for images, which the browser keeps in
the database) or `WEB_UNSUPPORTED` (answered with "This isn't available in the web version yet."). `open_themes_folder_cmd`,
`open_print_window_cmd` and `print_window_cmd` are desktop-only (`DESKTOP_ONLY`).

## Running the UI in a browser (Phase 2)

```sh
src-tauri/web-tests/build.sh web   # once, and after any Rust change: writes static/wasm/
pnpm dev                           # open http://127.0.0.1:1420 in a normal browser
```

If `wasm-bindgen` is not on your PATH but wasm-pack has cached it, put that folder on PATH
(`~/Library/Caches/.wasm-pack/wasm-bindgen-*`). Without `static/wasm` the app shows "The editor engine is missing".
`pnpm build` (desktop) now removes `static/wasm` from its output automatically (Phase 6). The wasm files have hashed names
and the worker learns them from `static/wasm/manifest.json` when vite starts, so restart `pnpm dev` after rebuilding the wasm.
Manual builds by hand (the "Or by hand" block above) use `--release` and so skip the size profile; use the script.

How it fits together:

- `src/lib/data/make.ts`: `makeAdapter(invoke)`, the single mapping from `DataAdapter` methods to command names.
  `tauri.ts` passes Tauri's `invoke`; `wasm.ts` passes the worker client's.
- `src/lib/data/web/core.ts`: the worker's message handler (init, call), free of the Worker API; one request at a time.
  `worker.ts` loads `/wasm/inkally_lib.js` and wires it to `postMessage`; `client.ts` is the promise RPC (errors
  reject with the Rust error string, like Tauri's invoke).
- `src/lib/data/index.ts` picks the adapter: Tauri when `__TAURI_INTERNALS__` is in `window`, otherwise wasm. The root
  layout shows "Loading InkAlly..." until the core is ready, and a plain error (with "Try again") if it cannot start.
- `src/lib/dialogs.ts` wraps the Tauri file pickers; in a browser they fall back to the browser's own chooser/download (Phase 4, below).

Still not in the browser: the desktop shell commands and the desktop backup zip (Phase 5 added print, custom themes and spelling).

Tests: `src-tauri/web-tests/build.sh nodejs && pnpm test` runs `src/lib/data/web/wasm.test.ts` and
`persistence.test.ts` against the real core (they skip with a warning if the nodejs build is missing).

## Persistence (Phase 3)

**Approach: SQLite runs directly on OPFS** through the `sqlite-wasm-vfs` crate (0.3, feature `sahpool`, paired with
`sqlite-wasm-rs` 0.6) inside the worker. Spiked first in a real browser: data written, page reloaded, data present.
The alternative (in-memory DB plus debounced `export_db` snapshots) was not needed. Every write is durable once SQLite
commits (rollback journal; the VFS has no WAL). Cost: about +75 KB of wasm (4.38 MB to 4.45 MB). The database is the
OPFS file `inkally.db` in the `.opfs-sahpool` directory (it holds opaque slot files, not a readable `.db`).

Boot order (`src/lib/data/wasm.ts` `beforeInit`, `web/core.ts`):

1. Main thread probes `navigator.storage.getDirectory()`. If it is missing or throws, the app runs in memory with a banner.
2. Otherwise the page takes `navigator.locks` `inkally-database` (`ifAvailable`, retried for ~1.2 s so a reload does not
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

Backup: "Download backup" runs `export_db` in the worker and downloads `inkally-backup-YYYY-MM-DD.db` (a plain SQLite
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

## Files in the browser (Phase 4)

Imports, images, exports and previews work with bytes instead of paths. Same command names, same Rust logic (the desktop
path commands and the byte versions share the functions; the desktop behaviour is unchanged).

| Desktop command | In the browser |
| --- | --- |
| `preview_import_cmd` (.docx/.odt) | bytes in (`web_files`); pictures go into the database |
| `import_asset_cmd` | bytes in; stored in the database |
| `asset_data_url_cmd`, `delete_asset_cmd` | run as they are (`WEB_DIR_OK`); read/delete the database copy |
| `export_docx_cmd`, `export_odt_cmd`, `export_epub_cmd` | bytes out, downloaded as a file; the alt-text gate still applies (`saved:false`, no download) |
| `export_wiki_site_cmd` | one .zip, downloaded (a folder cannot be chosen; the folder button is hidden) |
| `export_bible_csv_cmd`, `export_family_image_cmd` | bytes out, downloaded |
| `epub_preview_cmd`, `wiki_site_preview_cmd` | run as they are |
| `backup_status_cmd`, `create_backup_cmd`, `inspect_backup_cmd`, `restore_backup_cmd`, `safety_backup_cmd` | unsupported (`safety_backup_cmd`: the adapter's `safetyBackup()` resolves at once on the web): the browser has its own backup page (download/restore of the database file, Phase 3), which now includes images |
| `purge_orphan_assets_cmd` | unsupported; the adapter's `purgeOrphanAssets()` resolves at once on the web: images live in `asset_blobs` and are deleted with their rows, so a deleted world leaves no files behind |
| `print_document_cmd`, the 7 theme commands | work since Phase 5 (below) |

**Image storage: in the database.** Migration 0012 adds `asset_blobs(asset_id, bytes)` (cascade-deleted with the asset). The
desktop leaves it empty and keeps files in `assets/`. The browser passes an empty app folder, which `assets::blob_mode`
reads as "store in the database"; rows get a `db/<id>.<ext>` `rel_path` that the desktop path resolver refuses. Why: one
store, so backup/restore (the .db file) carries the images with no extra sync, deletes cascade, and OPFS holds a single file.
Cost: the database grows with the images and a backup loads it all in memory (25 MB cap per image). Display still uses
`assetDataUrl` (base64 data URLs), so entries, covers, maps, boards and the graph needed no UI change.
A desktop database opened in the browser keeps its `assets/` rows but has no bytes for them (they show as missing).

Transport: `dispatch_bytes` (Uint8Array in, `Reply { json, bytes }` out) through worker messages `callb`/`resultb` with
transferred ArrayBuffers; no base64 for files (only the family-tree PNG is base64, as before). The client now posts
JSON-plain arguments (a Svelte state proxy cannot be posted to a Worker; this bug only showed up with the import commit).

Frontend: `src/lib/files.ts` (`WebFile` = picked bytes, `WebSave` = download name, `downloadFile`, `pickWebFile` using
<input type=file> with the cancel event). `dialogs.ts` tries Tauri's dialog and in a browser falls back to these; the
`DataAdapter` methods take `string | WebFile` / `string | WebSave`, and `makeAdapter(invoke, files)` sends bytes through the
`FileBridge` when given a web target. Exports report the download name in `path`.

Checked in Chromium with Playwright: import a .docx (chapters appear and persist), entry image (shown; present after
reload), docx/odt/epub/wiki-zip downloads (valid zips, `unzip -t`), EPUB preview, wiki preview, backup download (contains
the image row), delete the image, restore that backup, image back. Not verified in a browser: images inside exported
documents (Rust tests cover them), cover/profile/map/board pickers (same `pickAndImport` path as the entry image),
Safari/Firefox.

Size (release wasm): 4,454,706 to 5,687,804 bytes raw (+1.23 MB); gzip 1,653,271 to 2,144,963 (+0.49 MB). The import/export
code (docx/odt/epub/wiki/zip) was previously dead-code-eliminated because those commands were unreachable.

## Print, themes and spelling (Phase 5)

Only genuinely desktop-only commands still answer "not available": the 5 desktop backup-zip commands (`WEB_UNSUPPORTED`; the
browser has its own database backup) and the 3 `DESKTOP_ONLY` shell commands.

**Print / PDF.** `print_document_cmd` already returned the complete print HTML, so it is simply in `WEB_DIR_OK` now (its images come
from the database via the empty app folder). The desktop opens a separate window and the system print dialog; in a browser
`openPrintWindow` (in `make.ts`) asks the core for the document and hands the HTML to `FileBridge.print` (`src/lib/webPrint.ts`):
the document goes into a hidden `srcdoc` iframe (a script-free page, the same CSP as the desktop) and `contentWindow.print()` opens the
browser's dialog, where the user prints or chooses "Save as PDF". An iframe is used first because it is not a pop-up and cannot be
blocked; if printing the frame throws, the HTML opens in a new tab, and if the browser blocks that, the user gets a plain message
("Your browser blocked the print window. Allow pop-ups for this site...") shown in the Export page's error line. The desktop
path is unchanged. The page preview (`Show page preview`) needed nothing.

**Custom themes.** Migration 0013 adds `app_themes(id, name, variables JSON, created_at)`. The desktop keeps theme files in
`<app data>/themes/` and leaves the table empty. As in Phase 4, an empty app folder means "use the database"
(`themes::store_in_db`), so the five commands that take the folder (`list`, `save`, `delete`, `import_theme_json`, `get_theme_json`)
are in `WEB_DIR_OK` and branch on it (`db_*` functions in `commands/themes.rs`). Every stored theme goes through the same
`parse_theme`/`build` validation on the way in and on the way out (a hand-edited row becomes a warning, never a theme), built-in
ids cannot be overwritten, ids stay unique, 100 themes at most. `import_theme_file_cmd` (picked `.json` bytes in) and
`export_theme_file_cmd` (JSON bytes out, downloaded) are `WEB_BYTES` twins in `web_files.rs`. The wiki export and its preview can use a
custom theme (`resolve_theme_in`). Because the themes are in the database file, backup and restore carry them. UI: the Themes page
is unchanged except it takes picked files and downloads; the header theme menu's "Files" popover explains that themes live in the
browser and links to the Themes page instead of offering a folder; `inTauri` (now in `src/lib/env.ts` so pages can use it without the
data layer) gates desktop-only wording, including the Export page ("You will choose where to save the file next" is desktop only;
the browser says the file goes to Downloads, or that the print dialog opens).

**Spelling: bundled dictionary, not the browser's.** The spell-check was already a core command (`spell_check_cmd`/`spell_suggest_cmd`
use the pure-Rust `spellbook` crate with the en_US Hunspell dictionary compiled in with `include_str!`), and none of it needs files, so it
ran in the wasm build without changes (the dictionary was in the wasm already; this phase only proved it with tests and in a browser).
Decision: keep it rather than use the browser's native spellcheck, because it gives the same results on every platform, knows the
world's names, aliases and glossary terms (so character names are not flagged), supports "Add to glossary", and the browser's
spellcheck cannot be queried or extended by the page. The user's added words are glossary terms with `ignore_spellcheck`, i.e. rows
in the database, so they persist and travel with a backup. Only English is bundled, as on the desktop. The 551 KB dictionary is
part of the wasm size below.

Tests: `wasm.test.ts` (Phase 5 block: themes CRUD/import/export, backup round trip with themes, a custom theme for the wiki, print
through the bridge and a failing print, spelling and added words; the unavailable list is now 7), `webPrint.test.ts`, Rust tests in
`commands/themes.rs`, `db/mod.rs` (migration 0013) and `web_files.rs`, and `web-tests/smoke.mjs`.

Checked in Chromium with Playwright: create a theme (Duplicate), apply it, reload (still there and in use); export it (download) and
import the file; delete a theme; download a backup, delete the theme, restore the backup (theme back); spell errors underlined in
the editor, "Add to glossary" clears the word and it stays cleared after a reload; Export > Print / Save as PDF built the hidden
frame with the right HTML (chapter text, `@page`) and `print()` was called once (stubbed; no real dialog was shown or a PDF
produced). Not verified: real print dialogs or PDFs, Safari/Firefox (Safari is the likeliest to differ for iframe printing), the
new-tab fallback and pop-up message in a real browser (unit tested only).

Size (release wasm): 5,687,804 to 5,752,994 bytes raw (+65 KB); gzip 2,144,963 to 2,169,193.

## Shipping it (Phase 6)

### Offline and updates (PWA)

`src/service-worker.ts` (SvelteKit's service worker) precaches the whole app: every build file, the static files and the
wasm, plus `/index.html`, which answers every page address (the app is a single-page app). After the first visit the app opens
and works with no network. Decisions are plain functions in `src/lib/web/swCore.ts` (tested in `update.test.ts`).

- **Two caches.** `wf-assets-v1` holds content-hashed files (`/_app/immutable/*` and `/wasm/*.<hash>.*`): an update downloads
  only the hashed files it does not already have, and prunes the ones no longer listed. `wf-shell-<version>` holds the rest
  (HTML, manifest, icons), one per release; old ones are deleted when the new worker activates.
- **Updates never interrupt.** A new worker installs in the background and waits. The page (`src/lib/web/update.ts`, shown by
  `WebNotices`) says "A new version of InkAlly is ready. Reload to use it. Your work is saved first." On "Reload now" pending
  edits are flushed, the worker is told to take over (`SKIP_WAITING`) and the page reloads when it has. "Later" dismisses it; the
  new version also takes over naturally once every tab is closed. The page re-checks for a new version hourly and when the tab
  becomes visible. The database is in OPFS, untouched by cache changes, so no data is lost. Migrations run on the next open as always.
- **Not in the desktop app.** `svelte.config.js` leaves the service worker out unless `WF_TARGET=web` (set by `pnpm build:web`);
  registration is in `registerServiceWorker`, only called by the web store, and a no-op outside production builds.
- Verified in Chromium (Playwright, production build served by `scripts/serve-web.mjs`): first load registers and controls the
  page and fills both caches (105 assets, 5 shell files); typed text, went offline, reloaded, text still there; rebuilt, reloaded
  online: the update prompt appeared with both shell caches present, "Reload now" activated the new worker, the old shell cache
  was deleted, unchanged hashed files were kept, and the text was still there.
  Not verified: Safari/Firefox service workers, installing the PWA, two tabs during an update.

### Wasm size

`web-tests/build.sh` now builds with `--profile web` (in `Cargo.toml`: release with `opt-level = "z"`; it was `"s"` until the series feature) and runs `wasm-opt -Os --all-features`
when it is on PATH or in wasm-pack's cache (`~/Library/Caches/.wasm-pack/wasm-opt-*`, `~/.cache/.wasm-pack/...`); otherwise it warns and ships
the unoptimised file (`WASM_OPT=skip` forces that). `brew install binaryen` also works. Desktop builds do not use the profile.

| | raw | gzip -9 |
| --- | --- | --- |
| Phase 5 (release, opt-level 3, no wasm-opt) | 5,752,994 | 2,162,584 |
| `--profile web` (opt-level s) | 4,571,819 | n/a |
| plus wasm-opt -Os | 4,284,060 | 1,688,077 |

(wasm-opt alone on the old build only saved about 1%: the win is the size profile.)

Joining a series (merge and move code) pushed the `s` build to 1,785,091 gzipped, 15 KB under the budget, so the profile moved to
`opt-level = "z"` (about 1,563,000 gzipped, 12% smaller) rather than raising the budget. Measured in node on a 150-chapter book with
400 entries (`s` then `z`): search 39 / 39 ms, audit 98 / 180 ms, wiki export 38 / 53 ms, docx export 98 / 108 ms. **Budget: 1,800,000 bytes gzipped**, in `scripts/web-lib.mjs`
(`WASM_GZIP_BUDGET`). With leaving a series added (`leave_series_cmd`, a web command) the `z` build is 1,577,687 gzipped (about 222 KB under the budget). It is checked by `pnpm check:wasm-size`, by `pnpm build:web` (fails the build), by a vitest test
(`src/lib/web/build.test.ts`, skipped when the wasm is not built) and in CI. Raise it deliberately and note why here. CI uses Ubuntu's
older binaryen, so its result can differ a little from a Mac with a newer one; there is about 12% headroom (1,577,687 of 1,800,000 bytes).

`scripts/wasm-finish.mjs` copies the output to `static/wasm` as `inkally_lib_bg.<hash>.wasm` and `inkally_lib.<hash>.js` and writes
`manifest.json`; `vite.config.js` reads it and defines `__WF_WASM__` for the worker. The hosting config serves `/wasm/*` as immutable.

### Hosting on Vercel

**Layout: a second Vercel project on its own address, e.g. `app.<your domain>`**, separate from the landing page project (`site/`,
root directory `site`). Reasons: the landing page keeps its strict no-script CSP; the app gets its own origin, so its OPFS data,
service worker and CSP are isolated from the marketing site; no `paths.base` is needed, so the same build and manifest
(`start_url: "/"`) work. A path like `/app` on the landing project was rejected: it would force a base path into the desktop build too.

The wasm toolchain (Rust, LLVM, wasm-bindgen) is not something Vercel's build image is set up for, so **the app is built in CI or
on your machine and the finished static folder is uploaded**: no build runs on Vercel.

`pnpm build:web` (`scripts/build.mjs web`): requires the wasm, builds with `WF_TARGET=web`, checks the size budget, removes the
build-only manifest and writes `build/vercel.json` from `web/vercel.json`. The Content-Security-Policy is filled in at build time,
because SvelteKit's SPA page has one inline bootstrap script whose hash changes every build:

`default-src 'self'; script-src 'self' 'wasm-unsafe-eval' 'sha256-<inline script>'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:;
font-src 'self' data:; connect-src 'self'; worker-src 'self'; manifest-src 'self'; frame-src 'self' about: data: blob:; object-src 'none';
base-uri 'self'; form-action 'self'; frame-ancestors 'none'`

`'wasm-unsafe-eval'` lets the worker compile the wasm; there is no `unsafe-eval` and no inline script other than the hashed one.
`unsafe-inline` is for styles only (Svelte style attributes, the print and preview frames). Headers: `application/wasm` for `*.wasm`; `/_app/immutable/*`
and `/wasm/*` cache for a year, immutable; everything else (the HTML, `service-worker.js`, the manifest) is `max-age=0, must-revalidate`;
`nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, a locked-down Permissions-Policy; every path that is not a file falls back to `/index.html`.

**No special isolation headers are needed.** OPFS with the `sahpool` VFS uses synchronous access handles in a dedicated worker, not
SharedArrayBuffer, so no `Cross-Origin-Opener-Policy` / `Cross-Origin-Embedder-Policy` is required (the app has worked without them
through Phases 3 to 5). It needs a secure context (HTTPS, or localhost).

`pnpm serve:web` (`scripts/serve-web.mjs`) serves `build/` with exactly those headers and the fallback, for testing the production build
in a browser. The headers were verified through it in Chromium (the app boots under the CSP with no violations, the wasm loads);
**the `vercel.json` itself was never run by Vercel** (nothing is deployed), including the `"/wasm/(.*)\\.wasm"` source pattern. Check the
deployed headers with `curl -I` (see the checklist).

CI (`.github/workflows/ci.yml`, job `web` on Ubuntu) builds the wasm, runs the node smoke test and all vitest tests (the wasm tests no
longer skip), checks the budget, runs `pnpm build:web`, uploads `build/` as the artifact `inkally-web`, then makes a desktop build and
fails if it contains `wasm/` or `service-worker.js`. The workflow was validated only by parsing the YAML locally; it has not run on GitHub.

### Desktop builds exclude the web parts

`pnpm build` is `scripts/build.mjs desktop`: SvelteKit is told there is no service worker, and after the build `build/wasm` is deleted if
`static/wasm` existed (checked: with the wasm present, the desktop build output has neither). The wasm file names are only
baked into the worker bundle, which is just a few unused lines on desktop. The unused-constant warning for `WEB_BYTES` / `WEB_DIR_OK` on wasm
builds is gone (`#[cfg_attr(not(test), allow(dead_code))]`: only tests read them).

### Launch checklist (you, not the code)

1. Make sure the CI `web` job is green on GitHub (first real run of that job).
2. Pick the app address and a Vercel project: New Project, import this repo or create an empty one, and deploy the `inkally-web`
   artifact: download it (or run `src-tauri/web-tests/build.sh web && pnpm build:web` locally), then from that `build/` folder run
   `npx vercel deploy --prod` (log in, link the project; no build command, framework Other). Add the domain, for example `app.yourdomain`.
   Do not use Git-based builds for this project: Vercel cannot build the wasm.
3. In `site/index.html` replace `https://app.inkally.example/` with the real address; redeploy the landing project.
4. Check on the live URL: `curl -sI https://<app>/wasm/<file>.wasm` shows `content-type: application/wasm` and `cache-control: ... immutable`;
   `curl -sI https://<app>/` shows the Content-Security-Policy and `max-age=0, must-revalidate`; `curl -sI https://<app>/service-worker.js` is not cached.
5. Open it in Chrome: create a chapter, reload, go offline (DevTools, Network), reload: still works. Download and restore a backup.
6. Try Edge, then Safari and Firefox (untested: OPFS in private windows, print to PDF in Safari, install behaviour). Decide whether to
   say "Chrome or Edge recommended" only (the README and landing page already do).
7. Later releases: build, deploy; open tabs show "A new version is ready". If the wasm grows past the budget, the build fails on purpose.
8. Be ready to explain that clearing site data deletes books and that there is no sync between devices.
