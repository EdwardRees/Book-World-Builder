//! Image assets (IDEA.md 4.13). Files live in `<app data>/assets/<id>.<ext>`; metadata lives in the
//! `assets` table; everything else refers to an asset by id, never by path.
//!
//! Paths from the UI are untrusted: the source file is only ever read, the stored file name is built
//! from a fresh id plus an extension derived from the sniffed content type, and every stored
//! `rel_path` is re-validated before it is touched.

use super::books::STORY_ORDER;
use crate::db::{new_id, now, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Largest image we import (bytes). Larger files are rejected before they are fully read.
pub const MAX_ASSET_BYTES: u64 = 25 * 1024 * 1024;
const ASSETS_SUBDIR: &str = "assets";

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Asset {
    pub id: String,
    pub world_id: String,
    pub file_name: String,
    pub mime_type: String,
    pub byte_size: i64,
    pub sha256: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub alt_text: String,
    pub created_at: String,
}

const COLS: &str = "id, world_id, file_name, mime_type, byte_size, sha256, width, height, alt_text, created_at";

fn row_asset(r: &rusqlite::Row) -> rusqlite::Result<Asset> {
    Ok(Asset {
        id: r.get(0)?,
        world_id: r.get(1)?,
        file_name: r.get(2)?,
        mime_type: r.get(3)?,
        byte_size: r.get(4)?,
        sha256: r.get(5)?,
        width: r.get(6)?,
        height: r.get(7)?,
        alt_text: r.get(8)?,
        created_at: r.get(9)?,
    })
}

/// Content type from the first bytes. Only png, jpeg, gif and webp are accepted (no SVG: it can carry script).
pub fn sniff_mime(b: &[u8]) -> Option<(&'static str, &'static str)> {
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(("image/png", "png"))
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("image/jpeg", "jpg"))
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some(("image/gif", "gif"))
    } else if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some(("image/webp", "webp"))
    } else {
        None
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A display-only name: base name of the source, control characters removed, length capped.
fn display_name(src: &Path) -> String {
    let base = src.file_name().and_then(|n| n.to_str()).unwrap_or("image");
    let cleaned: String = base.chars().filter(|c| !c.is_control()).take(120).collect();
    if cleaned.trim().is_empty() { "image".into() } else { cleaned }
}

pub fn assets_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(ASSETS_SUBDIR)
}

/// The file name inside the assets folder that a stored `rel_path` names: exactly `assets/<single file name>`, not
/// hidden. None for anything else (including the browser build's `db/<id>.<ext>`, which names no file).
fn stored_file_name(rel_path: &str) -> Option<&str> {
    let comps: Vec<Component> = Path::new(rel_path).components().collect();
    let [Component::Normal(dir), Component::Normal(name)] = comps.as_slice() else { return None };
    let name = name.to_str()?;
    (*dir == ASSETS_SUBDIR && !name.is_empty() && !name.starts_with('.')).then_some(name)
}

/// Resolves a stored `rel_path` to a file inside the assets directory, or errors. Accepts exactly
/// `assets/<single file name>`; anything with `..`, roots, extra components or a symlink escape is refused.
pub fn resolve_asset_path(data_dir: &Path, rel_path: &str) -> DbResult<PathBuf> {
    let bad = || DbError::Invalid("asset path is outside the assets folder".into());
    let name = stored_file_name(rel_path).ok_or_else(bad)?;
    let full = assets_dir(data_dir).join(name);
    // If anything exists there, its real location must still be inside the real assets dir.
    if full.exists() {
        let root = assets_dir(data_dir).canonicalize().map_err(|_| bad())?;
        let real = full.canonicalize().map_err(|_| bad())?;
        if !real.starts_with(&root) || real.parent() != Some(root.as_path()) {
            return Err(bad());
        }
    }
    Ok(full)
}

/// Where the app keeps image bytes. The desktop app has an app data folder and stores files in it. The browser build
/// has no files: it passes an empty data folder, and every image lives in the `asset_blobs` table instead (so it is
/// part of the database and of any backup of it). Rows stored that way have a `db/<id>.<ext>` `rel_path`, which
/// `resolve_asset_path` refuses, so such a row can never reach the file system.
pub fn blob_mode(data_dir: &Path) -> bool {
    data_dir.as_os_str().is_empty()
}

/// The bytes of an asset: from the database when stored there, otherwise from its file in the assets folder.
/// `rel` is the asset's stored `rel_path`. Reads are capped at `MAX_ASSET_BYTES`; anything larger is not found.
pub fn read_asset_bytes(conn: &Connection, data_dir: &Path, id: &str, rel: &str) -> DbResult<Vec<u8>> {
    let missing = || DbError::NotFound(format!("image file for asset {id}"));
    let blob: Option<Vec<u8>> = conn.query_row("SELECT bytes FROM asset_blobs WHERE asset_id=?1", [id], |r| r.get(0)).optional()?;
    if let Some(b) = blob {
        return if b.len() as u64 > MAX_ASSET_BYTES { Err(missing()) } else { Ok(b) };
    }
    if blob_mode(data_dir) {
        return Err(missing());
    }
    let path = resolve_asset_path(data_dir, rel)?;
    let mut bytes = Vec::new();
    std::fs::File::open(path).map_err(|_| missing())?.take(MAX_ASSET_BYTES + 1).read_to_end(&mut bytes).map_err(|_| missing())?;
    if bytes.len() as u64 > MAX_ASSET_BYTES {
        return Err(missing());
    }
    Ok(bytes)
}

fn world_exists(conn: &Connection, world_id: &str) -> DbResult<()> {
    let n: i64 = conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    if n == 0 {
        return Err(DbError::NotFound(format!("world {world_id}")));
    }
    Ok(())
}

pub(crate) fn write_atomic(dest: &Path, bytes: &[u8]) -> DbResult<()> {
    let tmp = dest.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| DbError::Invalid(format!("Could not store the image: {e}")))?;
    std::fs::rename(&tmp, dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        DbError::Invalid(format!("Could not store the image: {e}"))
    })
}

/// Copies an image from `src` into the app's assets folder and records it. Identical bytes already
/// imported into this world return the existing asset.
pub fn import_asset(conn: &Connection, data_dir: &Path, world_id: &str, src: &Path) -> DbResult<Asset> {
    world_exists(conn, world_id)?;
    let name = display_name(src);
    // Stat before opening: on Windows, opening a directory fails with "access denied" rather than succeeding.
    let meta = std::fs::metadata(src).map_err(|e| DbError::Invalid(format!("Could not read {name}: {e}")))?;
    if !meta.is_file() {
        return Err(DbError::Invalid(format!("{name} is not a file")));
    }
    let mut f = std::fs::File::open(src).map_err(|e| DbError::Invalid(format!("Could not read {name}: {e}")))?;
    let too_big = || DbError::Invalid(format!("{name} is larger than {} MB", MAX_ASSET_BYTES / 1024 / 1024));
    if meta.len() > MAX_ASSET_BYTES {
        return Err(too_big());
    }
    // Bounded read: never trust the reported size alone.
    let mut bytes = Vec::new();
    (&mut f).take(MAX_ASSET_BYTES + 1).read_to_end(&mut bytes).map_err(|e| DbError::Invalid(format!("Could not read {name}: {e}")))?;
    if bytes.len() as u64 > MAX_ASSET_BYTES {
        return Err(too_big());
    }
    import_asset_bytes(conn, data_dir, world_id, &name, &bytes)
}

/// The shared core of every image import (a picked file, or a picture inside an imported manuscript):
/// size cap, content sniffing, de-duplication by hash, and a stored name built from a fresh id.
/// `name` is display-only.
pub fn import_asset_bytes(conn: &Connection, data_dir: &Path, world_id: &str, name: &str, bytes: &[u8]) -> DbResult<Asset> {
    world_exists(conn, world_id)?;
    let name = name.to_string();
    if bytes.len() as u64 > MAX_ASSET_BYTES {
        return Err(DbError::Invalid(format!("{name} is larger than {} MB", MAX_ASSET_BYTES / 1024 / 1024)));
    }
    let (mime, ext) = sniff_mime(bytes)
        .ok_or_else(|| DbError::Invalid(format!("{name} is not a PNG, JPEG, GIF or WebP image")))?;
    let sha = hex(&Sha256::digest(bytes));

    let existing: Option<(Asset, String)> = conn
        .query_row(
            &format!("SELECT {COLS}, rel_path FROM assets WHERE world_id=?1 AND sha256=?2 LIMIT 1"),
            params![world_id, sha],
            |r| Ok((row_asset(r)?, r.get(10)?)),
        )
        .optional()?;
    if let Some((asset, rel)) = existing {
        if blob_mode(data_dir) {
            // Heal missing bytes (an asset row that came from a desktop database has none here).
            conn.execute("INSERT OR IGNORE INTO asset_blobs (asset_id, bytes) VALUES (?1, ?2)", params![asset.id, bytes])?;
            return Ok(asset);
        }
        // Heal a missing file (e.g. the folder was cleaned) so the asset displays again.
        let path = resolve_asset_path(data_dir, &rel)?;
        if !path.exists() {
            std::fs::create_dir_all(assets_dir(data_dir)).map_err(|e| DbError::Invalid(e.to_string()))?;
            write_atomic(&path, &bytes)?;
        }
        return Ok(asset);
    }

    let (width, height) = match imagesize::blob_size(&bytes) {
        Ok(s) => (Some(s.width as i64), Some(s.height as i64)),
        Err(_) => (None, None),
    };
    let id = new_id();
    if blob_mode(data_dir) {
        let rel = format!("db/{id}.{ext}");
        conn.execute(
            "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, width, height, alt_text, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'',?10)",
            params![id, world_id, rel, name, mime, bytes.len() as i64, sha, width, height, now()],
        )?;
        if let Err(e) = conn.execute("INSERT INTO asset_blobs (asset_id, bytes) VALUES (?1, ?2)", params![id, bytes]) {
            let _ = conn.execute("DELETE FROM assets WHERE id=?1", [&id]);
            return Err(e.into());
        }
        return get_asset(conn, &id);
    }
    let rel = format!("{ASSETS_SUBDIR}/{id}.{ext}");
    std::fs::create_dir_all(assets_dir(data_dir)).map_err(|e| DbError::Invalid(e.to_string()))?;
    let dest = resolve_asset_path(data_dir, &rel)?;
    write_atomic(&dest, &bytes)?;
    let inserted = conn.execute(
        "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, width, height, alt_text, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'',?10)",
        params![id, world_id, rel, name, mime, bytes.len() as i64, sha, width, height, now()],
    );
    if let Err(e) = inserted {
        let _ = std::fs::remove_file(&dest);
        return Err(e.into());
    }
    get_asset(conn, &id)
}

pub fn get_asset(conn: &Connection, id: &str) -> DbResult<Asset> {
    conn.query_row(&format!("SELECT {COLS} FROM assets WHERE id=?1"), [id], row_asset)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("asset {id}")))
}

pub fn list_assets(conn: &Connection, world_id: &str) -> DbResult<Vec<Asset>> {
    let mut st = conn.prepare(&format!("SELECT {COLS} FROM assets WHERE world_id=?1 ORDER BY created_at DESC, id"))?;
    let rows = st.query_map([world_id], row_asset)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn update_asset_alt(conn: &Connection, id: &str, alt: &str) -> DbResult<Asset> {
    let alt = alt.trim();
    if alt.chars().count() > 1000 {
        return Err(DbError::Invalid("Alt text is too long (1000 characters at most)".into()));
    }
    let n = conn.execute("UPDATE assets SET alt_text=?1 WHERE id=?2", params![alt, id])?;
    if n == 0 {
        return Err(DbError::NotFound(format!("asset {id}")));
    }
    get_asset(conn, id)
}

/// The image as a `data:` URL, looked up by id only. The webview never sees a file path, and no
/// asset-protocol scope is needed.
pub fn asset_data_url(conn: &Connection, data_dir: &Path, id: &str) -> DbResult<String> {
    use base64::Engine;
    let (mime, rel): (String, String) = conn
        .query_row("SELECT mime_type, rel_path FROM assets WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("asset {id}")))?;
    let bytes = read_asset_bytes(conn, data_dir, id, &rel)?;
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

// ---------------------------------------------------------------
// Usage, deletion
// ---------------------------------------------------------------

#[derive(Debug, Serialize, Clone, Default, PartialEq)]
pub struct NameRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize, Clone, Default, PartialEq)]
pub struct AssetUsage {
    /// Entries using it as their profile image.
    pub profile_entries: Vec<NameRef>,
    /// Chapters whose text contains it (inline image or scene-break ornament).
    pub chapters: Vec<NameRef>,
    /// Entries whose body or notes contain it.
    pub entry_texts: Vec<NameRef>,
    pub maps: i64,
    /// Boards with an image item for it (counted per board).
    pub boards: i64,
    /// It is the book style's scene-break ornament.
    pub book_style: bool,
    /// Books that use it as their cover image.
    pub covers: Vec<NameRef>,
}

impl AssetUsage {
    pub fn in_use(&self) -> bool {
        !self.profile_entries.is_empty()
            || !self.chapters.is_empty()
            || !self.entry_texts.is_empty()
            || self.maps > 0
            || self.boards > 0
            || self.book_style
            || !self.covers.is_empty()
    }
}

/// True when any node in the document has `attrs.assetId == id`.
fn doc_references(doc: &str, id: &str) -> bool {
    fn walk(n: &Value, id: &str) -> bool {
        n.get("attrs").and_then(|a| a.get("assetId")).and_then(Value::as_str) == Some(id)
            || n.get("content").and_then(Value::as_array).is_some_and(|c| c.iter().any(|x| walk(x, id)))
    }
    // Cheap pre-filter: the id must appear literally.
    doc.contains(id) && serde_json::from_str::<Value>(doc).is_ok_and(|v| walk(&v, id))
}

pub fn asset_usage(conn: &Connection, id: &str) -> DbResult<AssetUsage> {
    let asset = get_asset(conn, id)?;
    let like = format!("%{id}%");
    let mut u = AssetUsage::default();
    let mut st = conn.prepare("SELECT id, name FROM entries WHERE profile_asset_id=?1 ORDER BY name")?;
    u.profile_entries = st.query_map([id], |r| Ok(NameRef { id: r.get(0)?, name: r.get(1)? }))?.collect::<Result<_, _>>()?;
    let mut st = conn.prepare(&format!(
        "SELECT c.id, c.title, c.content, c.notes FROM chapters c JOIN books b ON b.id=c.book_id
         WHERE b.world_id=?1 AND (c.content LIKE ?2 OR c.notes LIKE ?2) ORDER BY {STORY_ORDER}"
    ))?;
    for row in st.query_map(params![asset.world_id, like], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
    })? {
        let (cid, title, content, notes) = row?;
        if doc_references(&content, id) || doc_references(&notes, id) {
            u.chapters.push(NameRef { id: cid, name: title });
        }
    }
    let mut st = conn.prepare("SELECT id, name, body, notes FROM entries WHERE world_id=?1 AND (body LIKE ?2 OR notes LIKE ?2)")?;
    for row in st.query_map(params![asset.world_id, like], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
    })? {
        let (eid, name, body, notes) = row?;
        if doc_references(&body, id) || doc_references(&notes, id) {
            u.entry_texts.push(NameRef { id: eid, name });
        }
    }
    let mut st = conn.prepare("SELECT id, title FROM books WHERE cover_asset_id=?1 ORDER BY series_order, created_at, id")?;
    u.covers = st.query_map([id], |r| Ok(NameRef { id: r.get(0)?, name: r.get(1)? }))?.collect::<Result<_, _>>()?;
    u.maps = conn.query_row("SELECT count(*) FROM maps WHERE image_asset_id=?1", [id], |r| r.get(0))?;
    u.boards = conn.query_row("SELECT count(DISTINCT board_id) FROM board_items WHERE asset_id=?1", [id], |r| r.get(0))?;
    let mut st = conn.prepare("SELECT config FROM book_styles bs JOIN books b ON b.id=bs.book_id WHERE b.world_id=?1")?;
    for cfg in st.query_map([&asset.world_id], |r| r.get::<_, String>(0))? {
        let cfg = serde_json::from_str::<Value>(&cfg?).unwrap_or(Value::Null);
        if cfg.pointer("/scene_break/asset_id").and_then(Value::as_str) == Some(id) {
            u.book_style = true;
        }
    }
    Ok(u)
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct DeleteReport {
    pub deleted: bool,
    pub usage: AssetUsage,
}

/// Deletes an asset and its file (the file stays while another asset row names it: a book that left its series took
/// a copy of the row, not of the file). Refuses (deleted = false) while anything still references it,
/// unless `force`; with `force`, references are left dangling (entry/map profile links are cleared by
/// the schema's ON DELETE SET NULL, and board image items are removed) and the report says what was affected.
pub fn delete_asset(conn: &Connection, data_dir: &Path, id: &str, force: bool) -> DbResult<DeleteReport> {
    let usage = asset_usage(conn, id)?;
    if usage.in_use() && !force {
        return Ok(DeleteReport { deleted: false, usage });
    }
    let rel: String = conn.query_row("SELECT rel_path FROM assets WHERE id=?1", [id], |r| r.get(0))?;
    if rel.starts_with("db/") || blob_mode(data_dir) {
        // Stored in the database: the row's cascade removes the bytes. There is no file.
        conn.execute("DELETE FROM assets WHERE id=?1", [id])?;
        return Ok(DeleteReport { deleted: true, usage });
    }
    let path = resolve_asset_path(data_dir, &rel)?;
    conn.execute("DELETE FROM assets WHERE id=?1", [id])?;
    // A book that left a series took a copy of the row naming the same file: the file stays while one names it.
    let shared: i64 = conn.query_row("SELECT count(*) FROM assets WHERE rel_path=?1", [&rel], |r| r.get(0))?;
    if shared > 0 {
        return Ok(DeleteReport { deleted: true, usage });
    }
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(DbError::Invalid(format!("Removed the record but not the file: {e}"))),
    }
    Ok(DeleteReport { deleted: true, usage })
}

// ---------------------------------------------------------------
// Orphaned files
// ---------------------------------------------------------------

/// Extensions `sniff_mime` gives stored files (`assets/<id>.<ext>`).
const STORED_EXTS: [&str; 4] = ["png", "jpg", "gif", "webp"];

#[derive(Debug, Serialize, Clone, Copy, Default, PartialEq)]
pub struct PurgeReport {
    /// Asset files no `assets` row refers to, now deleted.
    pub removed: usize,
    /// Asset files left on disk: still referenced, or they could not be removed.
    pub kept: usize,
}

/// True for a name the app gives a stored image: `<uuid>.<png|jpg|gif|webp>`. Anything else in the folder
/// (a `.tmp` mid-import, `.DS_Store`, a user's own file) is not ours to delete.
fn is_stored_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, ext)| STORED_EXTS.contains(&ext) && uuid::Uuid::try_parse(stem).is_ok())
}

/// Deletes image files in `assets_dir` that no `assets` row (of any world) refers to, e.g. after a world was deleted
/// (its rows cascade away; its files would stay and be copied into every backup). Only regular files with a stored
/// name are touched; subfolders, symlinks and other files are ignored. A missing or unreadable folder, or a file that
/// cannot be removed, is counted (or skipped), never an error. Must run under the database lock, like imports, so a
/// file written but not yet recorded is never seen as an orphan.
pub fn purge_orphan_assets(conn: &Connection, assets_dir: &Path) -> DbResult<PurgeReport> {
    purge_with(conn, assets_dir, |p| std::fs::remove_file(p))
}

fn purge_with(conn: &Connection, dir: &Path, mut remove: impl FnMut(&Path) -> std::io::Result<()>) -> DbResult<PurgeReport> {
    let mut report = PurgeReport::default();
    let Ok(rd) = std::fs::read_dir(dir) else { return Ok(report) };
    // The whole referenced set first; a database error stops here, before anything is deleted. Names are compared
    // without letter case so a case-insensitive file system can never lose a referenced file.
    let mut referenced = std::collections::HashSet::new();
    let mut st = conn.prepare("SELECT rel_path FROM assets")?;
    for rel in st.query_map([], |r| r.get::<_, String>(0))? {
        if let Some(name) = stored_file_name(&rel?) {
            referenced.insert(name.to_lowercase());
        }
    }
    for e in rd.flatten() {
        let (Ok(t), Some(name)) = (e.file_type(), e.file_name().to_str().map(str::to_string)) else { continue };
        if !t.is_file() || !is_stored_name(&name) {
            continue;
        }
        if referenced.contains(&name.to_lowercase()) {
            report.kept += 1;
            continue;
        }
        match remove(&e.path()) {
            Ok(()) => report.removed += 1,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => report.removed += 1,
            Err(_) => report.kept += 1,
        }
    }
    Ok(report)
}

// ---------------------------------------------------------------
// Accessibility check for export
// ---------------------------------------------------------------

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct MissingAlt {
    pub chapter_id: String,
    pub chapter_kind: String,
    pub chapter_number_label: Option<String>,
    pub chapter_title: String,
    pub position: i64,
    pub asset_id: String,
    /// None when the asset record no longer exists.
    pub file_name: Option<String>,
    /// 'missing_alt' (no alt text on the image or its asset) or 'missing_asset' (dangling reference).
    pub reason: String,
    pub count: i64,
}

/// Inline images in the book's chapters that have no alt text (neither on the image nor on its asset),
/// or that point at a deleted asset. Scene-break ornaments are decorative and not checked.
pub fn images_missing_alt(conn: &Connection, book_id: &str) -> DbResult<Vec<MissingAlt>> {
    fn walk(n: &Value, out: &mut Vec<(String, String)>) {
        if n.get("type").and_then(Value::as_str) == Some("image") {
            let attrs = n.get("attrs");
            let id = attrs.and_then(|a| a.get("assetId")).and_then(Value::as_str).unwrap_or("").to_string();
            let alt = attrs.and_then(|a| a.get("alt")).and_then(Value::as_str).unwrap_or("").trim().to_string();
            out.push((id, alt));
        }
        if let Some(c) = n.get("content").and_then(Value::as_array) {
            for x in c {
                walk(x, out);
            }
        }
    }
    let mut st = conn.prepare(
        "SELECT id, kind, number_label, title, position, content FROM chapters WHERE book_id=?1 ORDER BY position",
    )?;
    let chapters = st
        .query_map([book_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?, r.get::<_, String>(5)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::new();
    for (cid, kind, label, title, position, content) in chapters {
        if !content.contains("\"image\"") {
            continue;
        }
        let Ok(doc) = serde_json::from_str::<Value>(&content) else { continue };
        let mut found = Vec::new();
        walk(&doc, &mut found);
        let mut per: Vec<MissingAlt> = Vec::new();
        for (asset_id, alt) in found {
            let asset = if asset_id.is_empty() { None } else { get_asset(conn, &asset_id).ok() };
            let reason = match &asset {
                None => "missing_asset",
                Some(_) if !alt.is_empty() => continue,
                Some(a) if !a.alt_text.trim().is_empty() => continue,
                Some(_) => "missing_alt",
            };
            if let Some(m) = per.iter_mut().find(|m| m.asset_id == asset_id && m.reason == reason) {
                m.count += 1;
            } else {
                per.push(MissingAlt {
                    chapter_id: cid.clone(),
                    chapter_kind: kind.clone(),
                    chapter_number_label: label.clone(),
                    chapter_title: title.clone(),
                    position,
                    asset_id,
                    file_name: asset.map(|a| a.file_name),
                    reason: reason.into(),
                    count: 1,
                });
            }
        }
        out.extend(per);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::{create_chapter, ensure_default_book, save_chapter_content};
    use crate::db::open_in_memory;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new() -> Tmp {
            let p = std::env::temp_dir().join(format!("wf-assets-test-{}", new_id()));
            std::fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
        fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let p = self.0.join(name);
            std::fs::write(&p, bytes).unwrap();
            p
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn png(w: u32, h: u32, salt: u8) -> Vec<u8> {
        let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&w.to_be_bytes());
        v.extend_from_slice(&h.to_be_bytes());
        v.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, salt]);
        v
    }

    fn setup() -> (Connection, String, Tmp, PathBuf) {
        let c = open_in_memory().unwrap();
        let b = ensure_default_book(&c).unwrap();
        let t = Tmp::new();
        let data = t.0.join("data");
        std::fs::create_dir_all(&data).unwrap();
        (c, b.world_id, t, data)
    }

    #[test]
    fn imports_each_allowed_type_and_records_metadata() {
        let (c, w, t, data) = setup();
        // `?` is not allowed in Windows file names, so use a different hostile character there.
        let evil = if cfg!(windows) { "evil name!.exe" } else { "evil name?.exe" };
        let a = import_asset(&c, &data, &w, &t.file(evil, &png(3, 2, 0))).unwrap();
        assert_eq!(a.mime_type, "image/png");
        assert_eq!((a.width, a.height), (Some(3), Some(2)));
        assert_eq!(a.byte_size, png(3, 2, 0).len() as i64);
        assert_eq!(a.file_name, evil); // display only
        assert_eq!(a.alt_text, "");
        assert_eq!(a.sha256.len(), 64);
        // stored under assets/<id>.png regardless of the source name
        assert!(data.join(format!("assets/{}.png", a.id)).is_file());

        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&[5, 0, 4, 0, 0, 0, 0]);
        let g = import_asset(&c, &data, &w, &t.file("g.bin", &gif)).unwrap();
        assert_eq!((g.mime_type.as_str(), g.width, g.height), ("image/gif", Some(5), Some(4)));
        let j = import_asset(&c, &data, &w, &t.file("j", &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3])).unwrap();
        assert_eq!(j.mime_type, "image/jpeg");
        assert!(data.join(format!("assets/{}.jpg", j.id)).is_file());
        let mut webp = b"RIFF\x10\0\0\0WEBPVP8 ".to_vec();
        webp.extend_from_slice(&[0; 8]);
        let wp = import_asset(&c, &data, &w, &t.file("w", &webp)).unwrap();
        assert_eq!(wp.mime_type, "image/webp");
        assert_eq!(list_assets(&c, &w).unwrap().len(), 4);
    }

    #[test]
    fn rejects_other_types_missing_files_and_directories() {
        let (c, w, t, data) = setup();
        for (name, bytes) in [
            ("a.svg", &b"<svg xmlns='http://www.w3.org/2000/svg'><script/></svg>"[..]),
            ("a.pdf", b"%PDF-1.4"),
            ("renamed.png", b"MZ not an image"),
            ("empty.png", b""),
        ] {
            let err = import_asset(&c, &data, &w, &t.file(name, bytes)).unwrap_err().to_string();
            assert!(err.contains("not a PNG, JPEG, GIF or WebP"), "{name}: {err}");
        }
        assert!(import_asset(&c, &data, &w, &t.0.join("nope.png")).is_err());
        assert!(import_asset(&c, &data, &w, &t.0).unwrap_err().to_string().contains("not a file"));
        assert!(matches!(import_asset(&c, &data, "no-world", &t.file("p.png", &png(1, 1, 0))), Err(DbError::NotFound(_))));
        assert!(list_assets(&c, &w).unwrap().is_empty());
        // nothing stray was written
        assert!(!assets_dir(&data).exists() || std::fs::read_dir(assets_dir(&data)).unwrap().count() == 0);
    }

    #[test]
    fn enforces_size_cap() {
        let (c, w, t, data) = setup();
        let mut big = png(1, 1, 0);
        big.resize(MAX_ASSET_BYTES as usize + 1, 0);
        let err = import_asset(&c, &data, &w, &t.file("big.png", &big)).unwrap_err().to_string();
        assert!(err.contains("larger than 25 MB"), "{err}");
        big.truncate(MAX_ASSET_BYTES as usize);
        assert!(import_asset(&c, &data, &w, &t.file("ok.png", &big)).is_ok());
    }

    #[test]
    fn identical_bytes_dedupe_within_a_world_and_heal_missing_files() {
        let (c, w, t, data) = setup();
        let a = import_asset(&c, &data, &w, &t.file("one.png", &png(2, 2, 1))).unwrap();
        let b = import_asset(&c, &data, &w, &t.file("copy-of-one.png", &png(2, 2, 1))).unwrap();
        assert_eq!(a, b);
        assert_eq!(list_assets(&c, &w).unwrap().len(), 1);
        let other = import_asset(&c, &data, &w, &t.file("two.png", &png(2, 2, 2))).unwrap();
        assert_ne!(a.id, other.id);
        // a second world gets its own copy
        c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Two','t','t')", []).unwrap();
        let in_w2 = import_asset(&c, &data, "w2", &t.file("one-again.png", &png(2, 2, 1))).unwrap();
        assert_ne!(in_w2.id, a.id);
        // the file went missing: re-importing restores it
        let path = data.join(format!("assets/{}.png", a.id));
        std::fs::remove_file(&path).unwrap();
        import_asset(&c, &data, &w, &t.file("one.png", &png(2, 2, 1))).unwrap();
        assert!(path.is_file());
    }

    #[test]
    fn resolver_keeps_paths_inside_the_assets_dir() {
        let (_c, _w, t, data) = setup();
        for bad in [
            "../secret.txt", "assets/../secret.txt", "assets/../../etc/passwd", "/etc/passwd", "assets/sub/x.png",
            "other/x.png", "assets", "assets/", "x.png", "assets/.hidden", "", "assets/..",
        ] {
            assert!(resolve_asset_path(&data, bad).is_err(), "{bad} should be refused");
        }
        let ok = resolve_asset_path(&data, "assets/abc.png").unwrap();
        assert_eq!(ok, data.join("assets/abc.png"));
        // a tampered DB row cannot be used to read or delete outside the folder
        let (c, w, _t2, data2) = setup();
        let a = import_asset(&c, &data2, &w, &t.file("p.png", &png(1, 1, 9))).unwrap();
        c.execute("UPDATE assets SET rel_path='../inkally.db' WHERE id=?1", [&a.id]).unwrap();
        assert!(asset_data_url(&c, &data2, &a.id).is_err());
        assert!(delete_asset(&c, &data2, &a.id, false).is_err());
    }

    #[cfg(unix)]
    #[test]
    #[cfg(unix)] // uses a Unix symlink
    fn resolver_refuses_symlinks_that_escape() {
        let (_c, _w, t, data) = setup();
        let secret = t.file("secret.txt", b"top secret");
        std::fs::create_dir_all(assets_dir(&data)).unwrap();
        std::os::unix::fs::symlink(&secret, assets_dir(&data).join("link.png")).unwrap();
        assert!(resolve_asset_path(&data, "assets/link.png").is_err());
    }

    #[test]
    fn data_url_round_trips_and_alt_text_updates() {
        let (c, w, t, data) = setup();
        let bytes = png(4, 4, 7);
        let a = import_asset(&c, &data, &w, &t.file("p.png", &bytes)).unwrap();
        let url = asset_data_url(&c, &data, &a.id).unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        use base64::Engine;
        let b64 = url.trim_start_matches("data:image/png;base64,");
        assert_eq!(base64::engine::general_purpose::STANDARD.decode(b64).unwrap(), bytes);
        assert!(matches!(asset_data_url(&c, &data, "nope"), Err(DbError::NotFound(_))));

        let updated = update_asset_alt(&c, &a.id, "  A lighthouse at dusk  ").unwrap();
        assert_eq!(updated.alt_text, "A lighthouse at dusk");
        assert_eq!(get_asset(&c, &a.id).unwrap().alt_text, "A lighthouse at dusk");
        assert_eq!(update_asset_alt(&c, &a.id, "").unwrap().alt_text, "");
        assert!(update_asset_alt(&c, &a.id, &"x".repeat(1001)).is_err());
        assert!(matches!(update_asset_alt(&c, "nope", "x"), Err(DbError::NotFound(_))));
    }

    #[test]
    fn delete_reports_usage_and_clears_profile_links() {
        let (c, w, t, data) = setup();
        let book = ensure_default_book(&c).unwrap();
        let a = import_asset(&c, &data, &w, &t.file("p.png", &png(1, 1, 3))).unwrap();
        let e = crate::commands::entries::create_entry(&c, &w, "character", "Mara").unwrap();
        c.execute("UPDATE entries SET profile_asset_id=?1 WHERE id=?2", params![a.id, e.summary.id]).unwrap();
        let ch = create_chapter(&c, &book.book_id, "chapter", Some("1".into()), "One", None).unwrap();
        let doc = serde_json::json!({"type":"doc","content":[{"type":"blockquote","content":[
            {"type":"image","attrs":{"assetId": a.id, "alt":"", "caption":""}}]}]});
        save_chapter_content(&c, &ch.id, &doc.to_string(), 300).unwrap();

        let u = asset_usage(&c, &a.id).unwrap();
        assert_eq!(u.profile_entries.len(), 1);
        assert_eq!(u.chapters.len(), 1);
        let r = delete_asset(&c, &data, &a.id, false).unwrap();
        assert!(!r.deleted);
        assert!(data.join(format!("assets/{}.png", a.id)).is_file());

        let r = delete_asset(&c, &data, &a.id, true).unwrap();
        assert!(r.deleted);
        assert!(!data.join(format!("assets/{}.png", a.id)).exists());
        assert!(get_asset(&c, &a.id).is_err());
        let still: Option<String> =
            c.query_row("SELECT profile_asset_id FROM entries WHERE id=?1", [&e.summary.id], |r| r.get(0)).unwrap();
        assert_eq!(still, None);

        // unreferenced assets delete without force
        let b = import_asset(&c, &data, &w, &t.file("q.png", &png(1, 1, 4))).unwrap();
        assert!(delete_asset(&c, &data, &b.id, false).unwrap().deleted);
    }

    #[test]
    fn delete_keeps_a_file_another_asset_row_shares() {
        // A book leaving a series takes a copy of the asset row that names the same file.
        let (c, w, t, data) = setup();
        let a = import_asset(&c, &data, &w, &t.file("p.png", &png(1, 1, 5))).unwrap();
        let copy = new_id();
        c.execute(
            "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, alt_text, created_at)
             SELECT ?1, world_id, rel_path, file_name, mime_type, byte_size, sha256, alt_text, created_at FROM assets WHERE id=?2",
            params![copy, a.id],
        )
        .unwrap();
        let file = data.join(format!("assets/{}.png", a.id));
        assert!(delete_asset(&c, &data, &a.id, false).unwrap().deleted);
        assert!(file.is_file(), "the copy still shows it");
        assert_eq!(read_asset_bytes(&c, &data, &copy, &format!("assets/{}.png", a.id)).unwrap(), png(1, 1, 5));
        assert!(delete_asset(&c, &data, &copy, false).unwrap().deleted);
        assert!(!file.exists(), "the last row takes the file with it");
    }

    #[test]
    fn profile_image_set_validated_and_cleared() {
        use crate::commands::entries::{get_entry, update_entry, EntryUpdate};
        let (c, w, t, data) = setup();
        let a = import_asset(&c, &data, &w, &t.file("p.png", &png(1, 1, 6))).unwrap();
        let e = crate::commands::entries::create_entry(&c, &w, "character", "Mara").unwrap();
        let id = e.summary.id.clone();
        assert_eq!(e.profile_asset_id, None);
        let e = update_entry(&c, &id, EntryUpdate { profile_asset_id: Some(Some(a.id.clone())), ..Default::default() }).unwrap();
        assert_eq!(e.profile_asset_id.as_deref(), Some(a.id.as_str()));
        // unrelated updates keep it
        let e = update_entry(&c, &id, EntryUpdate { subtype: Some(Some("hero".into())), ..Default::default() }).unwrap();
        assert_eq!(e.profile_asset_id.as_deref(), Some(a.id.as_str()));
        assert!(update_entry(&c, &id, EntryUpdate { profile_asset_id: Some(Some("nope".into())), ..Default::default() }).is_err());
        // an asset from another world is refused
        c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Two','t','t')", []).unwrap();
        let other = import_asset(&c, &data, "w2", &t.file("o.png", &png(1, 1, 7))).unwrap();
        assert!(update_entry(&c, &id, EntryUpdate { profile_asset_id: Some(Some(other.id)), ..Default::default() }).is_err());
        let e = update_entry(&c, &id, EntryUpdate { profile_asset_id: Some(None), ..Default::default() }).unwrap();
        assert_eq!(e.profile_asset_id, None);
        assert_eq!(get_entry(&c, &id).unwrap().profile_asset_id, None);
        // once unlinked the asset can be deleted without force
        assert!(delete_asset(&c, &data, &a.id, false).unwrap().deleted);
    }

    #[test]
    fn scene_break_ornament_counts_as_usage() {
        let (c, w, t, data) = setup();
        let book = ensure_default_book(&c).unwrap();
        let a = import_asset(&c, &data, &w, &t.file("o.png", &png(1, 1, 5))).unwrap();
        let cfg = serde_json::json!({"scene_break": {"style": "asset", "asset_id": a.id}});
        c.execute("UPDATE book_styles SET config=?1 WHERE book_id=?2", params![cfg.to_string(), book.book_id]).unwrap();
        assert!(asset_usage(&c, &a.id).unwrap().book_style);
        assert!(!delete_asset(&c, &data, &a.id, false).unwrap().deleted);
    }

    #[test]
    fn images_missing_alt_flags_chapters_and_assets() {
        let (c, w, t, data) = setup();
        let book = ensure_default_book(&c).unwrap();
        let bare = import_asset(&c, &data, &w, &t.file("bare.png", &png(1, 1, 1))).unwrap();
        let described = import_asset(&c, &data, &w, &t.file("desc.png", &png(1, 1, 2))).unwrap();
        update_asset_alt(&c, &described.id, "A map of the coast").unwrap();
        let orn = import_asset(&c, &data, &w, &t.file("orn.png", &png(1, 1, 3))).unwrap();
        let ch1 = create_chapter(&c, &book.book_id, "chapter", Some("1".into()), "One", None).unwrap();
        let ch2 = create_chapter(&c, &book.book_id, "chapter", Some("2".into()), "Two", Some(&ch1.id)).unwrap();
        let img = |id: &str, alt: &str| serde_json::json!({"type":"image","attrs":{"assetId":id,"alt":alt,"caption":""}});
        let doc1 = serde_json::json!({"type":"doc","content":[
            {"type":"paragraph","content":[{"type":"text","text":"Hello there"}]},
            img(&bare.id, ""), img(&bare.id, "  "),
            {"type":"bulletList","content":[{"type":"listItem","content":[img(&described.id, "")]}]},
            img(&bare.id, "Explicit alt wins"),
            img("deleted-asset-id", "alt"),
            {"type":"sceneBreak","attrs":{"style":"asset","assetId": orn.id}}]});
        save_chapter_content(&c, &ch1.id, &doc1.to_string(), 300).unwrap();
        let doc2 = serde_json::json!({"type":"doc","content":[img(&described.id, "")]});
        save_chapter_content(&c, &ch2.id, &doc2.to_string(), 300).unwrap();

        let m = images_missing_alt(&c, &book.book_id).unwrap();
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].chapter_id.as_str(), m[0].asset_id.as_str(), m[0].reason.as_str(), m[0].count), (ch1.id.as_str(), bare.id.as_str(), "missing_alt", 2));
        assert_eq!(m[0].file_name.as_deref(), Some("bare.png"));
        assert_eq!((m[1].asset_id.as_str(), m[1].reason.as_str(), m[1].file_name.clone()), ("deleted-asset-id", "missing_asset", None));
        // giving the asset alt text clears the warning
        update_asset_alt(&c, &bare.id, "A bare rock").unwrap();
        let m = images_missing_alt(&c, &book.book_id).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].reason, "missing_asset");
    }

    #[test]
    fn image_and_scene_break_nodes_save_without_disturbing_words_or_mentions() {
        let (c, w, _t, _data) = setup();
        let book = ensure_default_book(&c).unwrap();
        crate::commands::entries::create_entry(&c, &w, "character", "Mara").unwrap();
        let ch = create_chapter(&c, &book.book_id, "chapter", Some("1".into()), "One", None).unwrap();
        let doc = serde_json::json!({"type":"doc","content":[
            {"type":"paragraph","content":[{"type":"text","text":"Mara walked home"}]},
            {"type":"image","attrs":{"assetId":"x","alt":"Mara","caption":"Mara at the door"}},
            {"type":"sceneBreak","attrs":{"style":"asset","assetId":"y"}},
            {"type":"paragraph","content":[{"type":"text","text":"Then Mara slept"}]}]});
        let r = save_chapter_content(&c, &ch.id, &doc.to_string(), 300).unwrap();
        assert_eq!(r.word_count, 6);
        let n: i64 = c.query_row("SELECT coalesce(sum(mention_count),0) FROM mentions WHERE chapter_id=?1", [&ch.id], |r| r.get(0)).unwrap();
        assert_eq!(n, 2); // alt text and captions are not scanned
    }

    // ---- orphan purge ----

    #[test]
    fn stored_names_match_what_imports_write() {
        for b in [&png(1, 1, 0)[..], &[0xFF, 0xD8, 0xFF], b"GIF89a", b"RIFF\0\0\0\0WEBP"] {
            let (_, ext) = sniff_mime(b).unwrap();
            assert!(is_stored_name(&format!("{}.{ext}", new_id())), "{ext}");
        }
        assert!(!is_stored_name("holiday.png") && !is_stored_name(&format!("{}.tmp", new_id())));
    }

    #[test]
    fn purge_removes_only_unreferenced_files() {
        use crate::commands::books::{create_standalone_book, delete_book};
        let (c, w, t, data) = setup();
        let lone = create_standalone_book(&c, "Lone", None, None).unwrap();
        let keep1 = import_asset(&c, &data, &w, &t.file("k1.png", &png(1, 1, 1))).unwrap();
        let keep_same = import_asset(&c, &data, &w, &t.file("same.png", &png(1, 1, 7))).unwrap();
        let gone1 = import_asset(&c, &data, &lone.world_id, &t.file("g1.png", &png(1, 1, 2))).unwrap();
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&[5, 0, 4, 0, 0, 0, 0]);
        let gone2 = import_asset(&c, &data, &lone.world_id, &t.file("g2.gif", &gif)).unwrap();
        // identical bytes in both worlds: two rows, two files (de-duplication is per world)
        let gone_same = import_asset(&c, &data, &lone.world_id, &t.file("same.png", &png(1, 1, 7))).unwrap();
        assert_ne!(gone_same.id, keep_same.id);
        // the standalone book uses one as its cover: still only referenced through its asset row
        c.execute("UPDATE books SET cover_asset_id=?1 WHERE id=?2", params![gone1.id, lone.book_id]).unwrap();
        let file = |a: &Asset, ext: &str| data.join(format!("assets/{}.{ext}", a.id));

        assert!(delete_book(&c, &lone.book_id, true).unwrap().impact.world_deleted);
        let n: i64 = c.query_row("SELECT count(*) FROM assets", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2, "the world's asset rows cascade away");
        // ...but its files are still on disk until purged
        assert!(file(&gone1, "png").is_file() && file(&gone2, "gif").is_file() && file(&gone_same, "png").is_file());

        let r = purge_orphan_assets(&c, &assets_dir(&data)).unwrap();
        assert_eq!(r, PurgeReport { removed: 3, kept: 2 });
        assert!(!file(&gone1, "png").exists());
        assert!(!file(&gone2, "gif").exists());
        assert!(!file(&gone_same, "png").exists());
        assert!(file(&keep1, "png").is_file());
        assert!(file(&keep_same, "png").is_file());
        // the remaining assets still display
        assert!(asset_data_url(&c, &data, &keep1.id).is_ok());
        // a second run finds nothing to do
        assert_eq!(purge_orphan_assets(&c, &assets_dir(&data)).unwrap(), PurgeReport { removed: 0, kept: 2 });
    }

    #[test]
    fn purge_keeps_a_file_whose_row_differs_only_in_letter_case() {
        let (c, w, t, data) = setup();
        let a = import_asset(&c, &data, &w, &t.file("a.png", &png(1, 1, 1))).unwrap();
        let upper = format!("assets/{}.PNG", a.id.to_uppercase());
        c.execute("UPDATE assets SET rel_path=?1 WHERE id=?2", params![upper, a.id]).unwrap();
        assert_eq!(purge_orphan_assets(&c, &assets_dir(&data)).unwrap(), PurgeReport { removed: 0, kept: 1 });
        assert!(data.join(format!("assets/{}.png", a.id)).is_file());
    }

    #[test]
    fn purge_ignores_unknown_files_and_missing_dir() {
        let (c, w, t, data) = setup();
        // no assets folder at all
        assert!(!assets_dir(&data).exists());
        assert_eq!(purge_orphan_assets(&c, &assets_dir(&data)).unwrap(), PurgeReport::default());
        assert!(!assets_dir(&data).exists(), "purge does not create the folder");

        let kept = import_asset(&c, &data, &w, &t.file("k.png", &png(1, 1, 1))).unwrap();
        let dir = assets_dir(&data);
        let orphan_id = new_id();
        let foreign = [
            "notes.txt".to_string(),
            ".DS_Store".to_string(),
            format!("{orphan_id}.tmp"),       // an import in progress (write_atomic)
            format!("{orphan_id}.svg"),       // not a type the app stores
            "holiday.png".to_string(),        // not named by the app
            format!(".{orphan_id}.png"),      // hidden
            format!("{orphan_id}.png.bak"),
        ];
        for n in &foreign {
            std::fs::write(dir.join(n), b"x").unwrap();
        }
        // a subfolder, even one with an asset-like name
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub").join(format!("{}.png", new_id())), b"x").unwrap();
        std::fs::create_dir_all(dir.join(format!("{}.png", new_id()))).unwrap();
        // one genuine orphan
        let orphan = dir.join(format!("{orphan_id}.png"));
        std::fs::write(&orphan, png(1, 1, 3)).unwrap();

        let r = purge_orphan_assets(&c, &dir).unwrap();
        assert_eq!(r, PurgeReport { removed: 1, kept: 1 });
        assert!(!orphan.exists());
        assert!(data.join(format!("assets/{}.png", kept.id)).is_file());
        for n in &foreign {
            assert!(dir.join(n).is_file(), "{n} must be left alone");
        }
        assert_eq!(std::fs::read_dir(dir.join("sub")).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn purge_ignores_symlinks() {
        let (c, _w, t, data) = setup();
        let dir = assets_dir(&data);
        std::fs::create_dir_all(&dir).unwrap();
        let target = t.file("outside.png", &png(1, 1, 1));
        let link = dir.join(format!("{}.png", new_id()));
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(purge_orphan_assets(&c, &dir).unwrap(), PurgeReport::default());
        assert!(link.symlink_metadata().is_ok() && target.is_file());
    }

    #[test]
    fn purge_never_fails_on_one_unreadable_file() {
        let (c, _w, _t, data) = setup();
        let dir = assets_dir(&data);
        std::fs::create_dir_all(&dir).unwrap();
        let stuck = dir.join(format!("{}.png", new_id()));
        let free = dir.join(format!("{}.jpg", new_id()));
        std::fs::write(&stuck, b"x").unwrap();
        std::fs::write(&free, b"x").unwrap();
        let r = purge_with(&c, &dir, |p| {
            if p == stuck.as_path() {
                Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "locked"))
            } else {
                std::fs::remove_file(p)
            }
        })
        .unwrap();
        assert_eq!(r, PurgeReport { removed: 1, kept: 1 }, "the file that could not be removed is counted, not raised");
        assert!(stuck.is_file());
        assert!(!free.exists());
        // a file that vanished before it could be removed is not an error either
        let gone = dir.join(format!("{}.webp", new_id()));
        std::fs::write(&gone, b"x").unwrap();
        let r = purge_with(&c, &dir, |p| {
            if p == gone.as_path() {
                std::fs::remove_file(p).and_then(|_| std::fs::remove_file(p))
            } else {
                Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "locked"))
            }
        })
        .unwrap();
        assert_eq!(r, PurgeReport { removed: 1, kept: 1 });
    }
}
