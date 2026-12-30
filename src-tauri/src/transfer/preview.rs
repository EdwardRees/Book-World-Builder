//! Looking at a file before importing it: what it holds, what is here, and whether replacing would lose work.
//! Nothing is written.

use super::collect::{collect, fingerprint, last_change, Scope};
use super::file::{counts_of, open_bytes, Manifest};
use super::scope::OWNED;
use crate::db::DbResult;
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

/// How the local copy relates to the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncState {
    /// Nothing like it here yet.
    NewHere,
    /// The local copy has exactly the file's content.
    Identical,
    /// The local copy is as it was the last time it was exported or imported here.
    InSync,
    /// The local copy has changed since then: replacing it would discard those changes.
    LocalChanged,
    /// The file was made from a different version than this computer's last transfer: it may not hold work done here.
    Diverged,
    /// A copy exists here but was never exported or imported on this computer, so nobody can say what it holds.
    NeverTransferred,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct LocalSummary {
    pub exists: bool,
    pub books: i64,
    pub chapters: i64,
    pub entries: i64,
    pub images: i64,
    pub last_change: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TransferPreview {
    pub manifest: Manifest,
    pub local: LocalSummary,
    pub state: SyncState,
    pub last_synced_at: Option<String>,
    /// The file was made before the last file this computer exchanged for the same thing.
    pub file_older: bool,
    /// Some of the file's rows already live in a different world here: only a separate copy is possible.
    pub id_conflict: bool,
    /// Replacing the local copy is possible (it exists and nothing clashes).
    pub can_replace: bool,
}

pub(crate) fn scope_of(m: &Manifest) -> Scope {
    match &m.book_id {
        Some(b) => Scope::Book { world_id: m.world_id.clone(), book_id: b.clone() },
        None => Scope::World { world_id: m.world_id.clone() },
    }
}

/// Whether what the file is about (the world, or for a book file the book in that world) is here.
pub(crate) fn exists_locally(conn: &Connection, m: &Manifest) -> DbResult<bool> {
    let found: Option<i64> = match &m.book_id {
        Some(b) => conn.query_row("SELECT 1 FROM books WHERE id=?1 AND world_id=?2", [b, &m.world_id], |r| r.get(0)).optional()?,
        None => conn.query_row("SELECT 1 FROM worlds WHERE id=?1", [&m.world_id], |r| r.get(0)).optional()?,
    };
    Ok(found.is_some())
}

/// True when a row of the file has the id of a row here that belongs to another world.
pub(crate) fn has_id_conflict(conn: &Connection, world_id: &str, data: &super::collect::Collected) -> DbResult<bool> {
    for (table, rows) in &data.tables {
        let Some(o) = OWNED.iter().find(|o| o.table == table) else { continue };
        // Tables keyed by something other than `id` (book_styles, entry_book_states…) cannot clash by id.
        if !rows.first().is_some_and(|r| r.contains_key("id")) {
            continue;
        }
        let mut st = conn.prepare(&format!("SELECT 1 FROM {table} WHERE id=?2 AND id NOT IN (SELECT id FROM {table} WHERE {}) LIMIT 1", o.world_where))?;
        for r in rows {
            let Some(id) = r.get("id").and_then(|v| v.as_str()) else { continue };
            if st.exists(rusqlite::params![world_id, id])? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub fn inspect_bytes(conn: &Connection, bytes: &[u8]) -> DbResult<TransferPreview> {
    let opened = open_bytes(conn, bytes)?;
    let m = opened.manifest;
    let exists = exists_locally(conn, &m)?;
    let id_conflict = has_id_conflict(conn, &m.world_id, &opened.data)?;
    let for_book = m.book_id.clone().unwrap_or_default();
    let sync: Option<(String, String, Option<String>)> = conn
        .query_row("SELECT fingerprint, synced_at, exported_at FROM world_sync WHERE for_world=?1 AND for_book=?2", [&m.world_id, &for_book], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?;
    let (local, state) = if !exists {
        (LocalSummary::default(), SyncState::NewHere)
    } else {
        let here = collect(conn, &scope_of(&m))?;
        let counts = counts_of(&here);
        let local = LocalSummary { exists: true, books: counts.books, chapters: counts.chapters, entries: counts.entries, images: counts.images, last_change: last_change(&here) };
        let fp = fingerprint(&here);
        let state = if fp == m.fingerprint {
            SyncState::Identical
        } else {
            match &sync {
                Some((recorded, _, _)) if *recorded == fp => match &m.based_on {
                    Some(base) if base != recorded => SyncState::Diverged,
                    _ => SyncState::InSync,
                },
                Some(_) => SyncState::LocalChanged,
                None => SyncState::NeverTransferred,
            }
        };
        (local, state)
    };
    let file_older = sync.as_ref().and_then(|(_, _, exported)| exported.as_deref()).is_some_and(|last| m.exported_at.as_str() < last);
    Ok(TransferPreview { can_replace: exists && !id_conflict, last_synced_at: sync.map(|s| s.1), file_older, id_conflict, local, state, manifest: m })
}
