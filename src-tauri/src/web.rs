//! wasm-bindgen entry points for the in-browser build (`--features web`). The database lives in memory; saving it
//! (OPFS) is the host page's job, via `export_db`. Everything else goes through `dispatch`.

use crate::commands::{AppDir, Ctx, Db};
use rusqlite::{Connection, MAIN_DB};
use std::cell::RefCell;
use std::sync::{Arc, Mutex};
use wasm_bindgen::prelude::*;

thread_local! {
    static CTX: RefCell<Option<Ctx>> = const { RefCell::new(None) };
}

fn open_connection(bytes: &[u8]) -> Result<Connection, String> {
    let mut conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
    if !bytes.is_empty() {
        conn.deserialize_read_exact(MAIN_DB,bytes, bytes.len(), false)
            .map_err(|e| format!("That file is not a WorldForge database: {e}"))?;
    }
    crate::db::configure(&conn).map_err(|e| e.to_string())?;
    crate::db::migrate(&conn).map_err(|e| e.to_string())?;
    Ok(conn)
}

/// Opens (replacing any open database) an in-memory database. `bytes` is a database file from `export_db`,
/// or empty for a new one. Migrations are applied either way. Throws a string on failure.
#[wasm_bindgen]
pub fn open(bytes: &[u8]) -> Result<(), String> {
    let conn = open_connection(bytes)?;
    let ctx = Ctx { db: Db(Mutex::new(conn)), dir: AppDir(std::path::PathBuf::new()), speller: Arc::new(crate::spell::Speller::new()) };
    CTX.with(|c| *c.borrow_mut() = Some(ctx));
    Ok(())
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
