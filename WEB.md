# WorldForge web build (Phase 1: the wasm core)

The Rust core also compiles to `wasm32-unknown-unknown` and runs in a browser (or node) without Tauri. It exposes three
functions through wasm-bindgen. Everything is in memory; persistence (OPFS) and the UI adapter come in later phases.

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
src-tauri/web-tests/build.sh web      # ES module output for a browser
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
