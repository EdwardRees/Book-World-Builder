//! Putting a transfer file into the database: replace the local copy, or add it as a separate copy. Everything happens in
//! one transaction, so a file that cannot be applied leaves the database as it was.

use super::collect::{collect, fingerprint, Collected, Row, Scope};
use super::file::{counts_of, open_bytes, record_sync, Counts, Opened};
use super::preview::{exists_locally, has_id_conflict, scope_of};
use super::scope::BOOK_OWNED;
use crate::commands::assets::{assets_dir, blob_mode, resolve_asset_path, sniff_mime, write_atomic};
use crate::db::{new_id, DbError, DbResult};
use rusqlite::{types::Value as Sql, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportMode {
    /// Make the local copy match the file (or add it if it is not here yet).
    Replace,
    /// Add the file as a new world, leaving everything here alone.
    Copy,
}

#[derive(Debug, Clone, Serialize)]
pub struct TransferReport {
    pub world_id: String,
    pub book_id: Option<String>,
    pub mode: ImportMode,
    /// A local copy was overwritten.
    pub replaced: bool,
    pub counts: Counts,
}

const SUFFIX: &str = " (imported)";

pub fn apply_bytes(conn: &Connection, data_dir: &Path, bytes: &[u8], mode: ImportMode) -> DbResult<TransferReport> {
    let opened = open_bytes(conn, bytes)?;
    apply_opened(conn, data_dir, opened, mode)
}

pub(crate) fn apply_opened(conn: &Connection, data_dir: &Path, mut opened: Opened, mode: ImportMode) -> DbResult<TransferReport> {
    if mode == ImportMode::Replace && has_id_conflict(conn, &opened.manifest.world_id, &opened.data)? {
        return Err(DbError::Invalid(
            "Some of what is in this file already belongs to a different world on this computer, so it cannot replace anything. Import it as a separate copy instead. Nothing was changed.".into(),
        ));
    }
    let replacing = mode == ImportMode::Replace && exists_locally(conn, &opened.manifest)?;
    if mode == ImportMode::Copy {
        make_copy(&mut opened);
    }
    let m = opened.manifest.clone();
    let counts = counts_of(&opened.data);
    let mut written: Vec<(PathBuf, bool)> = Vec::new();
    let done = (|| -> DbResult<()> {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
        if replacing {
            match &m.book_id {
                Some(b) => tx.execute("DELETE FROM books WHERE id=?1", [b])?,
                None => tx.execute("DELETE FROM worlds WHERE id=?1", [&m.world_id])?,
            };
        }
        let merge_into_existing = m.book_id.is_some() && (replacing || exists_world(&tx, &m.world_id)?);
        insert_all(&tx, data_dir, &opened, merge_into_existing, &mut written)?;
        if tx.prepare("PRAGMA foreign_key_check")?.exists([])? {
            return Err(DbError::Invalid("the file's contents do not fit together".into()));
        }
        if mode == ImportMode::Replace {
            let mut scopes = vec![scope_of(&m)];
            if m.book_id.is_none() {
                scopes.extend(opened.data.tables.get("books").into_iter().flatten().filter_map(|b| b.get("id").and_then(|v| v.as_str())).map(|b| Scope::Book { world_id: m.world_id.clone(), book_id: b.to_string() }));
            }
            for sc in scopes {
                let fp = fingerprint(&collect(&tx, &sc)?);
                let book = match &sc {
                    Scope::Book { book_id, .. } => book_id.as_str(),
                    Scope::World { .. } => "",
                };
                record_sync(&tx, &m.world_id, book, &fp, "import", Some(&m.exported_at))?;
            }
        }
        tx.commit()?;
        Ok(())
    })();
    if let Err(e) = done {
        for (path, existed) in written.iter().rev() {
            if !existed {
                let _ = std::fs::remove_file(path);
            }
        }
        return Err(match e {
            DbError::Invalid(msg) if msg.ends_with("Nothing was changed.") => DbError::Invalid(msg),
            other => DbError::Invalid(format!("This file could not be imported ({other}). Nothing was changed.")),
        });
    }
    Ok(TransferReport { world_id: m.world_id, book_id: m.book_id, mode, replaced: replacing, counts })
}

fn exists_world(conn: &Connection, id: &str) -> DbResult<bool> {
    Ok(conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [id], |r| r.get::<_, i64>(0))? > 0)
}

fn to_sql(v: &Value) -> Sql {
    match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(*b as i64),
        Value::Number(n) => n.as_i64().map(Sql::Integer).unwrap_or_else(|| Sql::Real(n.as_f64().unwrap_or(0.0))),
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}

fn insert_all(conn: &Connection, data_dir: &Path, opened: &Opened, merge_into_existing: bool, written: &mut Vec<(PathBuf, bool)>) -> DbResult<()> {
    for (table, rows) in &opened.data.tables {
        let book_owned = BOOK_OWNED.iter().any(|(t, _)| t == table);
        let verb = if merge_into_existing && !book_owned { "INSERT OR IGNORE" } else { "INSERT" };
        for row in rows {
            let mut row: Row = row.clone();
            let id = row.get("id").and_then(|v| v.as_str()).map(String::from);
            if table == "assets" {
                let Some(id) = &id else { continue };
                let bytes = opened.assets.get(id).ok_or_else(|| DbError::Invalid("an image is missing".into()))?;
                row.insert("rel_path".into(), Value::String(local_rel_path(data_dir, id, bytes, row.get("rel_path").and_then(|v| v.as_str()).unwrap_or(""))));
            }
            let cols: Vec<&String> = row.keys().collect();
            let sql = format!("{verb} INTO {table} ({}) VALUES ({})", cols.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(","), (1..=cols.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(","));
            let params: Vec<Sql> = cols.iter().map(|c| to_sql(&row[*c])).collect();
            let inserted = conn.execute(&sql, rusqlite::params_from_iter(params))? > 0;
            if table == "assets" {
                let id = id.unwrap();
                place_bytes(conn, data_dir, &id, row.get("rel_path").and_then(|v| v.as_str()).unwrap_or(""), &opened.assets[&id], inserted, written)?;
            }
        }
    }
    Ok(())
}

/// `db/<id>.<ext>` in the browser build, `assets/<id>.<ext>` on the desktop.
fn local_rel_path(data_dir: &Path, id: &str, bytes: &[u8], old: &str) -> String {
    let ext = sniff_mime(bytes).map(|(_, e)| e.to_string()).or_else(|| Path::new(old).extension().and_then(|e| e.to_str()).filter(|e| e.chars().all(|c| c.is_ascii_alphanumeric())).map(String::from)).unwrap_or_else(|| "img".into());
    if blob_mode(data_dir) { format!("db/{id}.{ext}") } else { format!("assets/{id}.{ext}") }
}

fn place_bytes(conn: &Connection, data_dir: &Path, id: &str, rel: &str, bytes: &[u8], inserted: bool, written: &mut Vec<(PathBuf, bool)>) -> DbResult<()> {
    if blob_mode(data_dir) {
        let verb = if inserted { "INSERT OR REPLACE" } else { "INSERT OR IGNORE" };
        conn.execute(&format!("{verb} INTO asset_blobs (asset_id, bytes) VALUES (?1, ?2)"), rusqlite::params![id, bytes])?;
        return Ok(());
    }
    if !inserted {
        return Ok(());
    }
    let path = resolve_asset_path(data_dir, rel)?;
    std::fs::create_dir_all(assets_dir(data_dir)).map_err(|e| DbError::Invalid(e.to_string()))?;
    written.push((path.clone(), path.exists()));
    write_atomic(&path, bytes)
}

// ---------------------------------------------------------------
// Copy: every id becomes a fresh one
// ---------------------------------------------------------------

fn looks_like_uuid(b: &[u8]) -> bool {
    b.len() == 36 && b.iter().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { *c == b'-' } else { c.is_ascii_hexdigit() })
}

/// The text with every old id in it (a whole value, or a UUID-shaped piece of a longer one) swapped for its new id.
fn rewrite(s: &str, map: &HashMap<String, String>) -> Option<String> {
    if let Some(n) = map.get(s) {
        return Some(n.clone());
    }
    let b = s.as_bytes();
    let (mut out, mut last, mut i, mut changed) = (String::new(), 0, 0, false);
    while i + 36 <= b.len() {
        if looks_like_uuid(&b[i..i + 36]) {
            if let Some(n) = map.get(&s[i..i + 36]) {
                out.push_str(&s[last..i]);
                out.push_str(n);
                i += 36;
                last = i;
                changed = true;
                continue;
            }
        }
        i += 1;
    }
    if !changed {
        return None;
    }
    out.push_str(&s[last..]);
    Some(out)
}

fn rewrite_json(v: &mut Value, map: &HashMap<String, String>) {
    if let Value::String(s) = v {
        if let Some(n) = rewrite(s, map) {
            *s = n;
        }
    }
}

fn make_copy(o: &mut Opened) {
    let mut map: HashMap<String, String> = HashMap::new();
    for rows in o.data.tables.values() {
        for r in rows {
            if let Some(id) = r.get("id").and_then(|v| v.as_str()) {
                map.insert(id.to_string(), new_id());
            }
        }
    }
    let data: &mut Collected = &mut o.data;
    for rows in data.tables.values_mut() {
        for r in rows {
            for v in r.values_mut() {
                rewrite_json(v, &map);
            }
        }
    }
    if let Some(w) = data.tables.get_mut("worlds").and_then(|w| w.first_mut()) {
        if let Some(Value::String(n)) = w.get_mut("name") {
            n.push_str(SUFFIX);
        }
    }
    o.assets = std::mem::take(&mut o.assets).into_iter().map(|(id, b)| (map.get(&id).cloned().unwrap_or(id), b)).collect();
    let m = &mut o.manifest;
    m.world_id = map.get(&m.world_id).cloned().unwrap_or_else(|| m.world_id.clone());
    m.book_id = m.book_id.take().map(|b| map.get(&b).cloned().unwrap_or(b));
    m.world_name.push_str(SUFFIX);
}
