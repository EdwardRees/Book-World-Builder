//! wasm-bindgen entry points for the in-browser build (`--features web`). The database lives on OPFS
//! (`opfs_init` + `open_persistent`) or, as a fallback, in memory (`open`). Everything else goes through `dispatch`.

use crate::commands::{AppDir, Ctx, Db};
use rusqlite::{Connection, MAIN_DB};
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use wasm_bindgen::prelude::*;

thread_local! {
    static CTX: RefCell<Option<Ctx>> = const { RefCell::new(None) };
}

thread_local! {
    static PERSISTENT: RefCell<bool> = const { RefCell::new(false) };
}

use crate::db::connection_from_bytes as open_connection;

fn install_ctx(conn: Connection, persistent: bool) {
    let ctx = Ctx { db: Db(Mutex::new(conn)), dir: AppDir(std::path::PathBuf::new()), speller: Arc::new(crate::spell::Speller::new()) };
    CTX.with(|c| *c.borrow_mut() = Some(ctx));
    PERSISTENT.with(|p| *p.borrow_mut() = persistent);
}

/// Opens (replacing any open database) an in-memory database. `bytes` is a database file from `export_db`,
/// or empty for a new one. Migrations are applied either way. Throws a string on failure.
#[wasm_bindgen]
pub fn open(bytes: &[u8]) -> Result<(), String> {
    install_ctx(open_connection(bytes)?, false);
    Ok(())
}

/// Installs the OPFS storage (SQLite's "sahpool" VFS) as SQLite's default. Needs a dedicated worker and a secure
/// context. Rejects with a string when OPFS is unusable (private windows, old browsers, another tab holding it);
/// the host then falls back to `open`. The error starts with `UNAVAILABLE:` (fall back) or `BUSY:` (the files are
/// held by another worker: retry, never fall back). Call once, before `open_persistent`.
#[wasm_bindgen]
pub async fn opfs_init() -> Result<(), String> {
    use sqlite_wasm_vfs::sahpool::{install, OpfsSAHPoolCfg};
    install::<sqlite_wasm_rs::WasmOsCallback>(&OpfsSAHPoolCfg::default(), true).await.map(|_| ()).map_err(|e| {
        let text = e.to_string();
        // Another worker (an old tab or page still shutting down) holds the files: OPFS works, the data must not be bypassed.
        if text.contains("NoModificationAllowed") { format!("BUSY: {text}") } else { format!("UNAVAILABLE: {text}") }
    })
}

/// Opens (replacing any open database) the database called `name` on OPFS, creating it when new, and applies
/// migrations. Needs `opfs_init` to have succeeded. Throws a string on failure.
#[wasm_bindgen]
pub fn open_persistent(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("A database name is required.".to_string());
    }
    let conn = Connection::open(name).map_err(|e| e.to_string())?;
    crate::db::configure(&conn).map_err(|e| e.to_string())?;
    crate::db::migrate(&conn).map_err(|e| e.to_string())?;
    install_ctx(conn, true);
    Ok(())
}

/// True when the open database is stored on OPFS (so changes survive closing the tab).
#[wasm_bindgen]
pub fn is_persistent() -> bool {
    PERSISTENT.with(|p| *p.borrow())
}

/// Replaces the contents of the open database with `bytes` (a file from `export_db`, any older version: it is
/// migrated first). The bytes are validated and migrated in memory, then copied over in one SQLite backup
/// transaction, so a bad file or a failure leaves the open database untouched. Throws a string on failure.
#[wasm_bindgen]
pub fn restore_db(bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() {
        return Err("That file is empty.".to_string());
    }
    let src = open_connection(bytes)?;
    CTX.with(|c| {
        let c = c.borrow();
        let ctx = c.as_ref().ok_or_else(|| "No book is open yet.".to_string())?;
        let mut dst = ctx.db.0.lock().map_err(|_| "database lock poisoned".to_string())?;
        crate::db::replace_contents(&src, &mut dst)
    })
}

/// Runs a command. `args_json` is the JSON object the frontend would pass to `invoke` (camelCase keys); the
/// result is the JSON of its return value. Throws the command's error message as a string.
#[wasm_bindgen]
pub fn dispatch(name: &str, args_json: &str) -> Result<String, String> {
    let args: serde_json::Value = if args_json.trim().is_empty() { serde_json::Value::Null } else { serde_json::from_str(args_json).map_err(|e| format!("Invalid arguments: {e}"))? };
    CTX.with(|c| {
        let c = c.borrow();
        let ctx = c.as_ref().ok_or_else(|| "No book is open yet.".to_string())?;
        let v = crate::commands::dispatch(ctx, name, &args)?;
        serde_json::to_string(&v).map_err(|e| e.to_string())
    })
}

/// The answer of `dispatch_bytes`: the command's result as JSON, and the file it built (empty unless it is an export).
#[wasm_bindgen(getter_with_clone)]
pub struct Reply {
    pub json: String,
    pub bytes: Vec<u8>,
}

/// Like `dispatch`, for the commands that read or write a file on the desktop. `input` is the picked file's bytes (the
/// file's name goes in `args_json`); an export returns the built file in `bytes`. Any other command is run exactly as
/// `dispatch` would run it, with empty `bytes`, so the host can send everything through here.
#[wasm_bindgen]
pub fn dispatch_bytes(name: &str, args_json: &str, input: &[u8]) -> Result<Reply, String> {
    let args: serde_json::Value = if args_json.trim().is_empty() { serde_json::Value::Null } else { serde_json::from_str(args_json).map_err(|e| format!("Invalid arguments: {e}"))? };
    CTX.with(|c| {
        let c = c.borrow();
        let ctx = c.as_ref().ok_or_else(|| "No book is open yet.".to_string())?;
        let reply = match crate::web_files::call(ctx, name, &args, input) {
            Some(r) => r?,
            None => crate::web_files::Reply { json: crate::commands::dispatch(ctx, name, &args)?, bytes: Vec::new() },
        };
        Ok(Reply { json: serde_json::to_string(&reply.json).map_err(|e| e.to_string())?, bytes: reply.bytes })
    })
}

/// TEMPORARY (see `legacy.rs`): the database the app kept under its old name, WorldForge, as a SQLite file, or an
/// empty array when this browser has none. Needs `opfs_init`. Opens the old file without creating it and only reads.
#[wasm_bindgen]
pub fn legacy_db() -> Result<Vec<u8>, String> {
    if !is_persistent() {
        return Ok(Vec::new());
    }
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE; // no CREATE: a missing file is an error, not a new database
    let Ok(mut conn) = Connection::open_with_flags("worldforge.db", flags) else { return Ok(Vec::new()) };
    let data = conn.serialize(MAIN_DB).map_err(|e| e.to_string())?;
    Ok(data.to_vec())
}

/// The whole database as a SQLite file (what `open` accepts).
#[wasm_bindgen]
pub fn export_db() -> Result<Vec<u8>, String> {
    CTX.with(|c| {
        let c = c.borrow();
        let ctx = c.as_ref().ok_or_else(|| "No book is open yet.".to_string())?;
        let mut conn = ctx.db.0.lock().map_err(|_| "database lock poisoned".to_string())?;
        let data = conn.serialize(MAIN_DB).map_err(|e| e.to_string())?;
        Ok(data.to_vec())
    })
}
