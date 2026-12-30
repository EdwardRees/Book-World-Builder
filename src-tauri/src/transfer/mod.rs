//! Moving a world, a series or one book between computers as a single `.inkally-world` file (see
//! docs/superpowers/specs/2026-12-29-board-pin-layering-and-world-transfer-design.md). Everything here works on bytes,
//! so the desktop commands (paths) and the web commands (picked files) share one implementation.

pub mod apply;
pub mod collect;
pub mod file;
pub mod preview;
pub mod scope;

use crate::db::{DbError, DbResult};
use apply::{apply_bytes, ImportMode, TransferReport};
use collect::Scope;
use file::{export_bytes, read_manifest, Limits, Manifest};
use preview::{inspect_bytes, TransferPreview};
use rusqlite::Connection;
use std::io::Read;
use std::path::Path;

/// The extension of a transfer file.
pub const EXTENSION: &str = "inkally-world";

/// Writes the export to `dest` (an absolute `.inkally-world` path) and returns what it holds.
pub fn export_to_path(conn: &Connection, data_dir: &Path, scope: &Scope, dest: &Path) -> DbResult<Manifest> {
    crate::export::check_dest_ext(dest, EXTENSION)?;
    let bytes = export_bytes(conn, data_dir, scope)?;
    crate::export::write_atomic(dest, &bytes)?;
    read_manifest(&bytes)
}

/// Reads a picked file, refusing one larger than any valid file could be.
fn read_path(path: &Path) -> DbResult<Vec<u8>> {
    let lim = Limits::default();
    let cap = lim.max_total_bytes + lim.max_data_bytes + 1024 * 1024;
    let mut bytes = Vec::new();
    let unreadable = |_| DbError::Invalid("That file could not be read.".into());
    std::fs::File::open(path).map_err(unreadable)?.take(cap + 1).read_to_end(&mut bytes).map_err(unreadable)?;
    if bytes.len() as u64 > cap {
        return Err(DbError::Invalid("This file is larger than allowed.".into()));
    }
    Ok(bytes)
}

pub fn inspect_path(conn: &Connection, path: &Path) -> DbResult<TransferPreview> {
    inspect_bytes(conn, &read_path(path)?)
}

/// Imports a picked file. Before a Replace that overwrites local work the desktop app takes a safety backup, so the
/// previous version can be restored from the backups list.
pub fn import_from_path(conn: &Connection, data_dir: &Path, path: &Path, mode: ImportMode) -> DbResult<TransferReport> {
    let bytes = read_path(path)?;
    if mode == ImportMode::Replace && preview::exists_locally(conn, &read_manifest(&bytes)?)? {
        crate::backup::safety_backup(conn, data_dir, chrono::Utc::now())?;
    }
    apply_bytes(conn, data_dir, &bytes, mode)
}

#[cfg(test)]
mod tests;
