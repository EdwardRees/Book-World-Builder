# WorldForge web build (Phases 1-2: the wasm core and the in-browser UI)

The Rust core also compiles to `wasm32-unknown-unknown` and runs in a browser (or node) without Tauri. It exposes three
functions through wasm-bindgen. Everything is in memory; persistence (OPFS) comes in a later phase.

| Export | What it does |
| --- | --- |
| `open(bytes)` | Opens an in-memory database (replacing any open one). `bytes` is a database from `export_db`, or empty for a new one. Migrations are applied either way. Throws a string on failure. |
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
and custom themes (built-in themes only). The database is in memory: reloading the page loses everything (Phase 3).

Tests: `src-tauri/web-tests/build.sh nodejs && pnpm test` runs `src/lib/data/web/wasm.test.ts` against the real core
(it skips with a warning if the nodejs build is missing).
