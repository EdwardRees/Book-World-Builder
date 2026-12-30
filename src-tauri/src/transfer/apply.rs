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
use std::collections::{HashMap, HashSet};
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
    let mut written: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::new();
    let done = (|| -> DbResult<()> {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
        let tables: Vec<String> = opened.data.tables.keys().cloned().collect();
        let before = violations(&tx, &tables)?;
        let merge_into_existing = m.book_id.is_some() && (replacing || exists_world(&tx, &m.world_id)?);
        if merge_into_existing {
            reuse_local_rows(&tx, &mut opened.data, &m.world_id)?;
        }
        match (&m.book_id, replacing) {
            (Some(b), true) => clear_book_for_update(&tx, b, &opened.data)?,
            (None, true) => {
                tx.execute("DELETE FROM worlds WHERE id=?1", [&m.world_id])?;
            }
            _ => {}
        }
        insert_all(&tx, data_dir, &opened, merge_into_existing, replacing && m.book_id.is_some(), &mut written)?;
        if violations(&tx, &tables)?.difference(&before).next().is_some() {
            return Err(DbError::Invalid("Some items in this file refer to things that are not in it, so it cannot be imported. Nothing was changed.".into()));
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
        // A Replace may have dropped pictures: their files are no longer referenced by any world.
        if replacing && !blob_mode(data_dir) {
            let _ = crate::commands::assets::purge_orphan_assets(conn, &assets_dir(data_dir));
        }
        Ok(())
    })();
    if let Err(e) = done {
        for (path, before) in written.iter().rev() {
            match before {
                Some(bytes) => {
                    let _ = std::fs::write(path, bytes);
                }
                None => {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        return Err(match e {
            DbError::Invalid(msg) if msg.ends_with("Nothing was changed.") => DbError::Invalid(msg),
            _ => DbError::Invalid("This file could not be applied to the data on this computer. Nothing was changed.".into()),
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

/// Rows (table, rowid, constraint) that currently break a foreign key in these tables.
fn violations(conn: &Connection, tables: &[String]) -> DbResult<HashSet<(String, i64, i64)>> {
    let mut out = HashSet::new();
    for t in tables {
        let mut st = conn.prepare(&format!("PRAGMA foreign_key_check({t})"))?;
        let found = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?.unwrap_or(-1), r.get::<_, i64>(3)?)))?;
        for f in found {
            out.insert(f?);
        }
    }
    Ok(out)
}

/// Tables in an order where every row's parents come first, so triggers that look a parent up (the search index of an
/// entry's aliases) find it.
fn insert_order(conn: &Connection, data: &Collected) -> DbResult<Vec<String>> {
    fn visit(conn: &Connection, data: &Collected, t: &str, seen: &mut HashSet<String>, out: &mut Vec<String>) -> DbResult<()> {
        if !seen.insert(t.to_string()) {
            return Ok(());
        }
        for fk in super::collect::foreign_keys(conn, t)? {
            if fk.parent != t && data.tables.contains_key(&fk.parent) {
                visit(conn, data, &fk.parent, seen, out)?;
            }
        }
        out.push(t.to_string());
        Ok(())
    }
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    for t in data.tables.keys() {
        visit(conn, data, t, &mut seen, &mut out)?;
    }
    Ok(out)
}

/// Replacing a book keeps its row and its chapters' ids (rows elsewhere in the world refer to them): what the file does
/// not carry is removed, the rest is updated in place by `insert_all`.
fn clear_book_for_update(conn: &Connection, book_id: &str, data: &Collected) -> DbResult<()> {
    for (table, wh) in BOOK_OWNED.iter().filter(|(t, _)| !matches!(*t, "books" | "chapters")) {
        conn.execute(&format!("DELETE FROM {table} WHERE {wh}"), [book_id])?;
    }
    let keep: HashSet<&str> = data.tables.get("chapters").into_iter().flatten().filter_map(|r| r.get("id").and_then(|v| v.as_str())).collect();
    let local: Vec<String> = conn.prepare("SELECT id FROM chapters WHERE book_id=?1")?.query_map([book_id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    for id in local.iter().filter(|i| !keep.contains(i.as_str())) {
        conn.execute("DELETE FROM chapters WHERE id=?1", [id])?;
    }
    Ok(())
}

/// A tag, entry or glossary term the file has under another id than the one here, with the same name, is the same thing:
/// the file's row is dropped and everything that referred to it now refers to the local one.
fn reuse_local_rows(conn: &Connection, data: &mut Collected, world_id: &str) -> DbResult<()> {
    const KEYS: [(&str, &str, &str); 3] = [("entries", "slug", "slug = ?2"), ("tags", "name", "name = ?2 COLLATE NOCASE"), ("glossary_terms", "term", "term = ?2")];
    let mut map: HashMap<String, String> = HashMap::new();
    for (table, col, cond) in KEYS {
        let Some(rows) = data.tables.get_mut(table) else { continue };
        rows.retain(|r| {
            let (Some(id), Some(key)) = (r.get("id").and_then(|v| v.as_str()), r.get(col).and_then(|v| v.as_str())) else { return true };
            let local: Option<String> = conn.query_row(&format!("SELECT id FROM {table} WHERE world_id=?1 AND {cond}"), [world_id, key], |x| x.get(0)).ok();
            match local {
                Some(l) if l != id => {
                    map.insert(id.to_string(), l);
                    false
                }
                _ => true,
            }
        });
    }
    if map.is_empty() {
        return Ok(());
    }
    for rows in data.tables.values_mut() {
        for r in rows {
            for v in r.values_mut() {
                rewrite_json(v, &map);
            }
        }
    }
    Ok(())
}

fn insert_all(conn: &Connection, data_dir: &Path, opened: &Opened, merge_into_existing: bool, update_book: bool, written: &mut Vec<(PathBuf, Option<Vec<u8>>)>) -> DbResult<()> {
    for table in &insert_order(conn, &opened.data)? {
        let rows = &opened.data.tables[table];
        let book_owned = BOOK_OWNED.iter().any(|(t, _)| t == table);
        let upsert = update_book && matches!(table.as_str(), "books" | "chapters");
        let verb = if merge_into_existing && !book_owned { "INSERT OR IGNORE" } else { "INSERT" };
        for row in rows {
            let id = row.get("id").and_then(|v| v.as_str()).map(String::from);
            // Only a picture's row is changed (its path is local); every other row is used as it is.
            let adjusted: Row;
            let row: &Row = if table == "assets" {
                let Some(id) = &id else { continue };
                let bytes = opened.assets.get(id).ok_or_else(|| DbError::Invalid("an image is missing".into()))?;
                let mut r = row.clone();
                r.insert("rel_path".into(), Value::String(local_rel_path(data_dir, id, bytes, row.get("rel_path").and_then(|v| v.as_str()).unwrap_or(""))));
                adjusted = r;
                &adjusted
            } else {
                row
            };
            let cols: Vec<&String> = row.keys().collect();
            let mut sql = format!("{verb} INTO {table} ({}) VALUES ({})", cols.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(","), (1..=cols.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(","));
            if upsert {
                let sets: Vec<String> = cols.iter().filter(|c| c.as_str() != "id").map(|c| format!("\"{c}\"=excluded.\"{c}\"")).collect();
                sql.push_str(&format!(" ON CONFLICT(id) DO UPDATE SET {}", sets.join(",")));
            }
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

fn place_bytes(conn: &Connection, data_dir: &Path, id: &str, rel: &str, bytes: &[u8], inserted: bool, written: &mut Vec<(PathBuf, Option<Vec<u8>>)>) -> DbResult<()> {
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
    written.push((path.clone(), std::fs::read(&path).ok()));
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

const LINK: &str = r#""entryId":""#;

/// `"entryId":"<uuid>"` where the uuid is not one of `known` becomes `"entryId":null`.
fn blank_unknown_entry_links(s: &str, known: &HashSet<&String>) -> Option<String> {
    if !s.contains(LINK) {
        return None;
    }
    let (mut out, mut rest, mut changed) = (String::new(), s, false);
    while let Some(at) = rest.find(LINK) {
        let start = at + LINK.len();
        let id = rest.get(start..start + 36);
        let closes = rest.get(start + 36..start + 37) == Some("\"");
        match id {
            Some(id) if closes && looks_like_uuid(id.as_bytes()) && !known.contains(&id.to_string()) => {
                out.push_str(&rest[..at]);
                out.push_str(r#""entryId":null"#);
                rest = &rest[start + 37..];
                changed = true;
            }
            _ => {
                out.push_str(&rest[..start]);
                rest = &rest[start..];
            }
        }
    }
    out.push_str(rest);
    changed.then_some(out)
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
    // A link to an entry the file does not carry would point at nothing here (and at the original's id): drop the id,
    // the link keeps its text and is found by name again.
    let known: HashSet<&String> = map.values().collect();
    for rows in data.tables.values_mut() {
        for r in rows {
            for v in r.values_mut() {
                if let Value::String(s) = v {
                    if let Some(n) = blank_unknown_entry_links(s, &known) {
                        *s = n;
                    }
                }
            }
        }
    }
    let one_book = o.manifest.book_id.is_some();
    if let Some(w) = data.tables.get_mut("worlds").and_then(|w| w.first_mut()) {
        if let Some(Value::String(n)) = w.get_mut("name") {
            n.push_str(SUFFIX);
        }
        if one_book {
            w.insert("is_series".into(), Value::from(0));
        }
    }
    if one_book {
        o.manifest.is_series = false;
    }
    o.assets = std::mem::take(&mut o.assets).into_iter().map(|(id, b)| (map.get(&id).cloned().unwrap_or(id), b)).collect();
    let m = &mut o.manifest;
    m.world_id = map.get(&m.world_id).cloned().unwrap_or_else(|| m.world_id.clone());
    m.book_id = m.book_id.take().map(|b| map.get(&b).cloned().unwrap_or(b));
    m.world_name.push_str(SUFFIX);
}
