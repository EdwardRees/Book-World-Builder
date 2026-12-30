//! The `.inkally-world` file: a zip with `manifest.json`, `data.json` (the collected rows) and `assets/<asset id>` (one
//! member per picture). Writing refuses what is too big instead of cutting it down; reading treats the file as hostile
//! and checks all of it before anything is handed back.

use super::collect::{collect, fingerprint, Collected, Scope};
use super::scope::OWNED;
use crate::backup::safe_member_name;
use crate::commands::assets::{read_asset_bytes, MAX_ASSET_BYTES};
use crate::db::{now, DbError, DbResult, MIGRATIONS};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Write};
use std::path::Path;

pub const FORMAT: u32 = 1;
const APP_NAME: &str = "inkally";
const MANIFEST: &str = "manifest.json";
const DATA: &str = "data.json";
const ASSET_PREFIX: &str = "assets/";
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;

/// What the caps are. A transfer file is built and read in memory (the browser build has no files to stream to), so
/// the total is smaller than a backup's.
#[derive(Debug, Clone)]
pub struct Limits {
    pub max_data_bytes: u64,
    pub max_asset_bytes: u64,
    pub max_total_bytes: u64,
    pub max_rows_per_table: usize,
    pub max_members: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { max_data_bytes: 512 * 1024 * 1024, max_asset_bytes: MAX_ASSET_BYTES, max_total_bytes: 1024 * 1024 * 1024, max_rows_per_table: 500_000, max_members: 50_000 }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Counts {
    pub books: i64,
    pub chapters: i64,
    pub entries: i64,
    pub images: i64,
    pub boards: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub app: String,
    pub schema_version: u32,
    /// `world` (a world or a series) or `book`.
    pub scope_kind: String,
    pub world_id: String,
    pub world_name: String,
    pub is_series: bool,
    pub book_id: Option<String>,
    pub book_title: Option<String>,
    pub exported_at: String,
    /// What the exporting computer last exported or imported for this same world or book (its fingerprint), when it had.
    /// It lets the importer tell a file that continues its own copy from one that branched off an earlier version.
    #[serde(default)]
    pub based_on: Option<String>,
    pub counts: Counts,
    pub fingerprint: String,
}

/// A file that passed every check.
#[derive(Debug)]
pub struct Opened {
    pub manifest: Manifest,
    pub data: Collected,
    /// Picture bytes by asset id.
    pub assets: HashMap<String, Vec<u8>>,
}

fn invalid(m: impl Into<String>) -> DbError {
    DbError::Invalid(m.into())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn rows<'a>(c: &'a Collected, table: &str) -> &'a [serde_json::Map<String, serde_json::Value>] {
    c.tables.get(table).map(|r| r.as_slice()).unwrap_or(&[])
}

fn text<'a>(r: &'a serde_json::Map<String, serde_json::Value>, k: &str) -> &'a str {
    r.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

/// The headline numbers of a collection, for the manifest and the preview.
pub fn counts_of(c: &Collected) -> Counts {
    let n = |t: &str| rows(c, t).len() as i64;
    Counts { books: n("books"), chapters: n("chapters"), entries: n("entries"), images: n("assets"), boards: n("boards") }
}

/// Remembers what a scope looked like at this export or import (see `world_sync`).
pub(crate) fn record_sync(conn: &Connection, world_id: &str, book_id: &str, fp: &str, kind: &str, exported_at: Option<&str>) -> DbResult<()> {
    conn.execute(
        "INSERT INTO world_sync (for_world, for_book, fingerprint, synced_at, exported_at, kind) VALUES (?1,?2,?3,?4,?5,?6)
         ON CONFLICT(for_world, for_book) DO UPDATE SET fingerprint=excluded.fingerprint, synced_at=excluded.synced_at, exported_at=excluded.exported_at, kind=excluded.kind",
        params![world_id, book_id, fp, now(), exported_at, kind],
    )?;
    Ok(())
}

pub fn export_bytes(conn: &Connection, data_dir: &Path, scope: &Scope) -> DbResult<Vec<u8>> {
    export_with(conn, data_dir, scope, &Limits::default())
}

pub fn export_with(conn: &Connection, data_dir: &Path, scope: &Scope, lim: &Limits) -> DbResult<Vec<u8>> {
    let too_big = || invalid("This is too large to move as one file. Try exporting the books separately.");
    let collected = collect(conn, scope)?;
    let fp = fingerprint(&collected);
    let world = rows(&collected, "worlds").first().ok_or_else(|| invalid("The world could not be read."))?;
    let (book_id, book_title) = match scope {
        Scope::Book { book_id, .. } => (Some(book_id.clone()), rows(&collected, "books").first().map(|b| text(b, "title").to_string())),
        Scope::World { .. } => (None, None),
    };
    let world_id = text(world, "id").to_string();
    let prior: Option<String> = conn
        .query_row("SELECT fingerprint FROM world_sync WHERE for_world=?1 AND for_book=?2", params![world_id, book_id.clone().unwrap_or_default()], |r| r.get(0))
        .optional()?;
    let manifest = Manifest {
        format: FORMAT,
        app: APP_NAME.into(),
        schema_version: MIGRATIONS.len() as u32,
        scope_kind: if book_id.is_some() { "book" } else { "world" }.into(),
        world_id: world_id.clone(),
        world_name: text(world, "name").to_string(),
        is_series: world.get("is_series").and_then(|v| v.as_i64()) == Some(1),
        book_id: book_id.clone(),
        book_title,
        exported_at: now(),
        based_on: prior,
        counts: counts_of(&collected),
        fingerprint: fp.clone(),
    };

    let data = serde_json::to_vec(&collected)?;
    if data.len() as u64 > lim.max_data_bytes {
        return Err(too_big());
    }
    let ze = |e: zip::result::ZipError| invalid(format!("Could not build the file: {e}"));
    let io = |e: std::io::Error| invalid(format!("Could not build the file: {e}"));
    let deflate = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    z.start_file(DATA, deflate).map_err(ze)?;
    z.write_all(&data).map_err(io)?;
    let mut total = data.len() as u64;
    for a in rows(&collected, "assets") {
        let (id, rel, name) = (text(a, "id"), text(a, "rel_path"), text(a, "file_name"));
        let bytes = read_asset_bytes(conn, data_dir, id, rel).map_err(|_| invalid(format!("The image \"{name}\" could not be read, so the file cannot be built.")))?;
        total += bytes.len() as u64;
        if bytes.len() as u64 > lim.max_asset_bytes || total > lim.max_total_bytes {
            return Err(too_big());
        }
        z.start_file(format!("{ASSET_PREFIX}{id}"), stored).map_err(ze)?;
        z.write_all(&bytes).map_err(io)?;
    }
    z.start_file(MANIFEST, deflate).map_err(ze)?;
    z.write_all(&serde_json::to_vec_pretty(&manifest)?).map_err(io)?;
    let out = z.finish().map_err(ze)?.into_inner();

    match scope {
        Scope::World { world_id } => {
            record_sync(conn, world_id, "", &fp, "export", Some(&manifest.exported_at))?;
            for b in rows(&collected, "books") {
                let id = text(b, "id");
                let part = collect(conn, &Scope::Book { world_id: world_id.clone(), book_id: id.to_string() })?;
                record_sync(conn, world_id, id, &fingerprint(&part), "export", Some(&manifest.exported_at))?;
            }
        }
        Scope::Book { world_id, book_id } => record_sync(conn, world_id, book_id, &fp, "export", Some(&manifest.exported_at))?,
    }
    Ok(out)
}

fn read_capped(r: &mut impl Read, cap: u64, what: &str) -> DbResult<Vec<u8>> {
    let mut out = Vec::new();
    r.take(cap + 1).read_to_end(&mut out).map_err(|e| invalid(format!("Could not read {what} from the file: {e}")))?;
    if out.len() as u64 > cap {
        return Err(invalid(format!("{what} in this file is larger than allowed.")));
    }
    Ok(out)
}

/// Just the manifest of a file this app has built (used to report what an export wrote).
pub fn read_manifest(bytes: &[u8]) -> DbResult<Manifest> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| invalid("This is not a valid Inkally file."))?;
    let mut f = z.by_name(MANIFEST).map_err(|_| invalid("This file has no manifest."))?;
    serde_json::from_slice(&read_capped(&mut f, MAX_MANIFEST_BYTES, "The manifest")?).map_err(|_| invalid("The manifest in this file cannot be read."))
}

pub fn open_bytes(conn: &Connection, bytes: &[u8]) -> DbResult<Opened> {
    open_with(conn, bytes, &Limits::default())
}

pub fn open_with(conn: &Connection, bytes: &[u8], lim: &Limits) -> DbResult<Opened> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| invalid("This is not a valid Inkally file."))?;
    if z.len() > lim.max_members {
        return Err(invalid("This file has too many items."));
    }
    let mut manifest_bytes = None;
    let mut data_bytes = None;
    let mut assets: HashMap<String, Vec<u8>> = HashMap::new();
    let mut seen = HashSet::new();
    let mut total = 0u64;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|_| invalid("This is not a valid Inkally file."))?;
        let name = f.name().map_err(|_| invalid("This file contains a name that cannot be read."))?.into_owned();
        if f.is_symlink() {
            return Err(invalid(format!("The file contains an unexpected item ({name}).")));
        }
        if f.is_dir() {
            continue;
        }
        let unexpected = || invalid(format!("The file contains an unexpected item ({name})."));
        if !seen.insert(name.clone()) {
            return Err(unexpected());
        }
        match name.as_str() {
            MANIFEST => manifest_bytes = Some(read_capped(&mut f, MAX_MANIFEST_BYTES, "The manifest")?),
            DATA => data_bytes = Some(read_capped(&mut f, lim.max_data_bytes, "The data")?),
            n if n.starts_with(ASSET_PREFIX) => {
                let id = &n[ASSET_PREFIX.len()..];
                if !safe_member_name(id) || id.contains('.') {
                    return Err(unexpected());
                }
                let b = read_capped(&mut f, lim.max_asset_bytes, "An image")?;
                total += b.len() as u64;
                if total > lim.max_total_bytes {
                    return Err(invalid("This file is larger than allowed."));
                }
                assets.insert(id.to_string(), b);
            }
            _ => return Err(unexpected()),
        }
    }
    let manifest_bytes = manifest_bytes.ok_or_else(|| invalid("This file has no manifest, so it is not a complete Inkally file."))?;
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes).map_err(|_| invalid("The manifest in this file cannot be read."))?;
    if manifest.app != APP_NAME {
        return Err(invalid("This is not an Inkally file."));
    }
    if manifest.format > FORMAT || manifest.schema_version as usize > MIGRATIONS.len() {
        return Err(invalid("This file was made by a newer version of Inkally. Update the app, then try again. Nothing was changed."));
    }
    let data: Collected = serde_json::from_slice(&data_bytes.ok_or_else(|| invalid("This file has no data, so it is not a complete Inkally file."))?)
        .map_err(|_| invalid("The data in this file cannot be read."))?;
    check_against_schema(conn, &data, lim)?;
    check_contents(conn, &manifest, &data)?;
    check_assets(&data, &assets)?;
    if fingerprint(&data) != manifest.fingerprint {
        return Err(invalid("This file is damaged (its contents do not match what was exported)."));
    }
    Ok(Opened { manifest, data, assets })
}

/// Every table is one this app knows and exports, every column exists here, and no table is absurdly long.
fn check_against_schema(conn: &Connection, data: &Collected, lim: &Limits) -> DbResult<()> {
    for (table, rows) in &data.tables {
        if table == "asset_blobs" || !OWNED.iter().any(|o| o.table == table) {
            return Err(invalid(format!("The file refers to data this version does not know ({table}).")));
        }
        if rows.len() > lim.max_rows_per_table {
            return Err(invalid(format!("This file has too many rows in {table}.")));
        }
        let cols: HashMap<String, String> = conn
            .prepare("SELECT name, upper(type) FROM pragma_table_info(?1)")?
            .query_map([table], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<Result<_, _>>()?;
        for r in rows {
            if let Some(k) = r.keys().find(|k| !cols.contains_key(*k)) {
                return Err(invalid(format!("The file refers to data this version does not know ({table}.{k}).")));
            }
            for (k, v) in r {
                let ty = cols[k].as_str();
                let fits = match v {
                    serde_json::Value::Null => true,
                    serde_json::Value::String(_) => !(ty.contains("INT") || ty.contains("REAL") || ty.contains("FLOA") || ty.contains("DOUB")),
                    serde_json::Value::Number(_) => !(ty.contains("TEXT") || ty.contains("CHAR")),
                    _ => false,
                };
                if !fits {
                    return Err(invalid(format!("The file holds a value of the wrong kind ({table}.{k}), so it cannot be imported. Nothing was changed.")));
                }
            }
        }
    }
    Ok(())
}

/// The rows describe one coherent world: the world row is the manifest's, every row belongs to that world, every id is
/// text, and every reference points at a row in the file. A file that is not like that cannot have been made by this
/// app, and applying it could write into another world on this computer.
fn check_contents(conn: &Connection, m: &Manifest, data: &Collected) -> DbResult<()> {
    let bad = |what: &str| invalid(format!("This file's contents are inconsistent ({what}), so it cannot be imported. Nothing was changed."));
    let worlds = rows(data, "worlds");
    if worlds.len() != 1 || text(&worlds[0], "id") != m.world_id {
        return Err(bad("its world"));
    }
    if let Some(b) = &m.book_id {
        if !rows(data, "books").iter().any(|r| text(r, "id") == b) {
            return Err(bad("its book"));
        }
    }
    let mut keys: HashMap<(String, String), HashSet<String>> = HashMap::new();
    for (table, rs) in &data.tables {
        let fks: Vec<_> = super::collect::foreign_keys(conn, table)?.into_iter().filter(|f| OWNED.iter().any(|o| o.table == f.parent)).collect();
        for f in &fks {
            keys.entry((f.parent.clone(), f.to.clone())).or_insert_with(|| rows(data, &f.parent).iter().filter_map(|r| r.get(&f.to).and_then(|v| v.as_str()).map(String::from)).collect());
        }
        for r in rs {
            if let Some(id) = r.get("id") {
                if !id.as_str().is_some_and(|s| !s.is_empty()) {
                    return Err(bad(&format!("an id in {table}")));
                }
            }
            if let Some(w) = r.get("world_id").filter(|v| !v.is_null()) {
                if w.as_str() != Some(m.world_id.as_str()) {
                    return Err(bad(&format!("{table} belongs to another world")));
                }
            }
            for f in &fks {
                let Some(v) = r.get(&f.col).filter(|v| !v.is_null()) else { continue };
                if !v.as_str().is_some_and(|s| keys[&(f.parent.clone(), f.to.clone())].contains(s)) {
                    return Err(bad(&format!("{table}.{} refers to something that is not in the file", f.col)));
                }
            }
        }
    }
    Ok(())
}

/// Every picture row has its bytes (matching its hash) and every picture member has a row.
fn check_assets(data: &Collected, assets: &HashMap<String, Vec<u8>>) -> DbResult<()> {
    let listed = rows(data, "assets");
    for id in assets.keys() {
        if !listed.iter().any(|a| text(a, "id") == id) {
            return Err(invalid("The file holds an image that its data does not list."));
        }
    }
    for a in listed {
        let (id, name) = (text(a, "id"), text(a, "file_name"));
        let Some(bytes) = assets.get(id) else {
            return Err(invalid(format!("The image \"{name}\" is missing from this file.")));
        };
        if hex(&Sha256::digest(bytes)) != text(a, "sha256") {
            return Err(invalid(format!("The image \"{name}\" in this file is damaged.")));
        }
    }
    Ok(())
}
