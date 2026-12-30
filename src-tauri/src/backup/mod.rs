//! Local backup and restore (IDEA.md goals, 6 "Data loss").
//!
//! A backup is one zip: `manifest.json`, `inkally.db` (a consistent snapshot taken with SQLite's
//! online backup API, never a copy of the live file), `assets/<file>` and `themes/<file>`.
//!
//! Restore validates the zip completely before anything is touched, saves a "pre-restore" backup of
//! the current state, then replaces the assets folder and copies the validated database into the
//! *live* connection with the backup API. That keeps the open connection valid (no file swap, so no
//! stale `-wal` file and no Windows file-lock problems) and the database step is a single SQLite
//! transaction. Commands hold the app's database mutex for the whole operation, which also keeps the
//! startup auto-backup thread from zipping assets in the middle of a swap.

use crate::commands::assets::{assets_dir, MAX_ASSET_BYTES};
use crate::commands::themes::themes_dir;
use crate::db::{new_id, DbError, DbResult, MIGRATIONS};
use rusqlite::{backup::{Backup, StepResult}, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

pub const KEEP_AUTO: usize = 5;
pub const KEEP_PRE_RESTORE: usize = 10;
const APP_NAME: &str = "inkally";
const FORMAT: u32 = 1;
const DB_ENTRY: &str = "inkally.db";
const MANIFEST_ENTRY: &str = "manifest.json";
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_DB_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_THEME_BYTES: u64 = 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 16 * 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 50_000;

pub fn backups_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("backups")
}

fn err(m: impl Into<String>) -> DbError {
    DbError::Invalid(m.into())
}

// ---------------------------------------------------------------
// Types
// ---------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq)]
pub struct Counts {
    pub chapters: i64,
    pub words: i64,
    pub entries: i64,
    pub assets: i64,
    /// Files in the assets folder / user themes folder at backup time.
    pub asset_files: i64,
    pub theme_files: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Manifest {
    pub app: String,
    pub format: u32,
    pub app_version: String,
    /// The database's `PRAGMA user_version` (number of migrations applied).
    pub schema_version: u32,
    pub created_at: String,
    /// 'manual' | 'auto' | 'pre-restore' | 'safety'
    pub kind: String,
    pub counts: Counts,
}

#[derive(Debug, Serialize, Clone)]
pub struct BackupInfo {
    pub path: String,
    pub file_name: String,
    pub size: u64,
    pub manifest: Manifest,
}

/// How the UI names a backup to read: a file the user picked, or an automatic/pre-restore/safety backup by
/// bare file name (resolved inside the backups folder, never as a path).
#[derive(Debug, Deserialize, Clone)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BackupRef {
    File { path: String },
    Named { name: String },
}

#[derive(Debug, Serialize, Clone)]
pub struct BackupPreview {
    pub file_name: String,
    pub size: u64,
    pub manifest: Manifest,
    /// What the book holds right now, for the "this will be replaced" comparison.
    pub current: Counts,
}

#[derive(Debug, Serialize, Clone)]
pub struct RestoreReport {
    /// The safety backup of the state that was just replaced.
    pub pre_restore: BackupInfo,
    pub restored: Manifest,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BackupFile {
    pub name: String,
    /// 'auto' | 'pre-restore' | 'safety'
    pub kind: String,
    pub size: u64,
    /// ISO time parsed from the file name (UTC).
    pub created_at: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct BackupStatus {
    pub dir: String,
    pub keep_auto: usize,
    pub last_auto_at: Option<String>,
    pub last_manual_at: Option<String>,
    pub backups: Vec<BackupFile>,
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct State {
    last_auto_at: Option<String>,
    last_auto_fingerprint: Option<String>,
    last_manual_at: Option<String>,
}

// ---------------------------------------------------------------
// Temp folders, integrity, counts
// ---------------------------------------------------------------

/// A scratch folder inside the app data folder (same filesystem as the final locations, so renames
/// are cheap and atomic). Removed on drop.
struct Workdir(PathBuf);

impl Workdir {
    fn new(data_dir: &Path, what: &str) -> DbResult<Workdir> {
        let p = data_dir.join(format!("tmp-{what}-{}", new_id()));
        std::fs::create_dir_all(&p).map_err(|e| err(format!("Could not create a working folder: {e}")))?;
        Ok(Workdir(p))
    }
}

impl Drop for Workdir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `PRAGMA integrity_check` must answer exactly one row: "ok".
fn check_integrity(conn: &Connection) -> DbResult<()> {
    let bad = |d: String| err(format!("The database failed its integrity check ({d})."));
    let mut st = conn.prepare("PRAGMA integrity_check").map_err(|e| bad(e.to_string()))?;
    let rows: Vec<String> = st
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| bad(e.to_string()))?
        .collect::<Result<_, _>>()
        .map_err(|e| bad(e.to_string()))?;
    if rows.len() == 1 && rows[0] == "ok" {
        Ok(())
    } else {
        Err(bad(rows.into_iter().take(3).collect::<Vec<_>>().join("; ")))
    }
}

fn user_version(conn: &Connection) -> DbResult<u32> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?.max(0) as u32)
}

fn count_files(dir: &Path) -> i64 {
    std::fs::read_dir(dir).map(|d| d.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file())).count() as i64).unwrap_or(0)
}

pub fn current_counts(conn: &Connection, data_dir: &Path) -> DbResult<Counts> {
    let n = |sql: &str| -> DbResult<i64> { Ok(conn.query_row(sql, [], |r| r.get(0))?) };
    Ok(Counts {
        chapters: n("SELECT count(*) FROM chapters")?,
        words: n("SELECT coalesce(sum(word_count),0) FROM chapters")?,
        entries: n("SELECT count(*) FROM entries")?,
        assets: n("SELECT count(*) FROM assets")?,
        asset_files: count_files(&assets_dir(data_dir)),
        theme_files: count_files(&themes_dir(data_dir)),
    })
}

fn stamp(t: chrono::DateTime<chrono::Utc>) -> String {
    t.format("%Y%m%dT%H%M%SZ").to_string()
}

/// A plain file name a user (or zip) may supply for something inside assets/ or themes/.
pub(crate) fn safe_member_name(n: &str) -> bool {
    !n.is_empty()
        && n.chars().count() <= 150
        && !n.starts_with('.')
        && n != ".."
        && !n.ends_with(".tmp")
        && !n.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':' | '\0'))
}

// ---------------------------------------------------------------
// Create
// ---------------------------------------------------------------

/// Snapshots the live database with SQLite's backup API into `to`, then makes the copy a standalone
/// file and verifies it.
fn snapshot_db(live: &Connection, to: &Path) -> DbResult<Connection> {
    let mut dst = Connection::open(to)?;
    {
        let b = Backup::new(live, &mut dst)?;
        match b.step(-1)? {
            StepResult::Done => {}
            other => return Err(err(format!("The database could not be copied right now ({other:?}). Try again."))),
        }
    }
    dst.pragma_update(None, "journal_mode", "DELETE")?; // one self-contained file, no -wal
    check_integrity(&dst)?;
    Ok(dst)
}

/// A uniquely named sibling of `dest` for atomic writes.
fn tmp_sibling(dest: &Path) -> PathBuf {
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("backup");
    dest.with_file_name(format!(".{name}.{}.tmp", new_id()))
}

fn plain_files(dir: &Path, max: u64) -> Vec<(String, PathBuf, u64)> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let (Ok(t), Some(name)) = (e.file_type(), e.file_name().to_str().map(str::to_string)) else { continue };
        if !t.is_file() || !safe_member_name(&name) {
            continue;
        }
        let Ok(m) = e.metadata() else { continue };
        if m.len() <= max {
            out.push((name, e.path(), m.len()));
        }
    }
    out.sort();
    out
}

/// Writes a backup zip to `dest` (atomically). `kind` is recorded in the manifest.
pub fn create_backup(live: &Connection, data_dir: &Path, dest: &Path, kind: &str) -> DbResult<BackupInfo> {
    let work = Workdir::new(data_dir, "backup")?;
    let snap_path = work.0.join(DB_ENTRY);
    let snap = snapshot_db(live, &snap_path)?;
    let schema_version = user_version(&snap)?;
    let mut counts = current_counts(&snap, data_dir)?; // rows come from the consistent snapshot
    let assets = plain_files(&assets_dir(data_dir), MAX_ASSET_BYTES);
    let themes = plain_files(&themes_dir(data_dir), MAX_THEME_BYTES);
    counts.asset_files = assets.len() as i64;
    counts.theme_files = themes.len() as i64;
    drop(snap);

    let manifest = Manifest {
        app: APP_NAME.into(),
        format: FORMAT,
        app_version: env!("CARGO_PKG_VERSION").into(),
        schema_version,
        created_at: crate::db::now(),
        kind: kind.into(),
        counts,
    };

    let tmp = tmp_sibling(dest);
    let write = || -> DbResult<u64> {
        let io = |e: std::io::Error| err(format!("Could not write the backup: {e}"));
        let ze = |e: zip::result::ZipError| err(format!("Could not write the backup: {e}"));
        let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(io)?;
        let mut z = zip::ZipWriter::new(std::io::BufWriter::new(file));
        let deflate = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
        z.start_file(DB_ENTRY, deflate).map_err(ze)?;
        std::io::copy(&mut std::fs::File::open(&snap_path).map_err(io)?, &mut z).map_err(io)?;
        for (name, path, _) in &assets {
            z.start_file(format!("assets/{name}"), stored).map_err(ze)?;
            std::io::copy(&mut std::fs::File::open(path).map_err(io)?, &mut z).map_err(io)?;
        }
        for (name, path, _) in &themes {
            z.start_file(format!("themes/{name}"), deflate).map_err(ze)?;
            std::io::copy(&mut std::fs::File::open(path).map_err(io)?, &mut z).map_err(io)?;
        }
        z.start_file(MANIFEST_ENTRY, deflate).map_err(ze)?;
        z.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes()).map_err(io)?;
        let mut w = z.finish().map_err(ze)?;
        w.flush().map_err(io)?;
        let f = w.into_inner().map_err(|e| io(e.into_error()))?;
        f.sync_all().map_err(io)?;
        let size = f.metadata().map_err(io)?.len();
        drop(f);
        std::fs::rename(&tmp, dest).map_err(io)?;
        Ok(size)
    };
    let size = match write() {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    };
    Ok(BackupInfo {
        path: dest.to_string_lossy().into_owned(),
        file_name: dest.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string(),
        size,
        manifest,
    })
}

/// Checks a destination for a user-chosen backup: absolute, `.zip`, existing folder, not a directory.
pub fn check_zip_dest(dest: &Path) -> DbResult<()> {
    if !dest.is_absolute() || dest.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(err("Choose a full file path for the backup."));
    }
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if !name.to_lowercase().ends_with(".zip") || name.len() <= 4 {
        return Err(err("The backup file name must end in .zip."));
    }
    if !dest.parent().is_some_and(Path::is_dir) {
        return Err(err("The folder for the backup does not exist."));
    }
    if let Ok(m) = std::fs::symlink_metadata(dest) {
        if !m.is_file() {
            return Err(err("That path is a folder or link, not a file. Choose a file name."));
        }
    }
    Ok(())
}

/// A user-initiated backup to a chosen file.
pub fn create_manual_backup(live: &Connection, data_dir: &Path, dest: &Path) -> DbResult<BackupInfo> {
    check_zip_dest(dest)?;
    let info = create_backup(live, data_dir, dest, "manual")?;
    let mut st = read_state(data_dir);
    st.last_manual_at = Some(crate::db::now());
    let _ = write_state(data_dir, &st);
    Ok(info)
}

// ---------------------------------------------------------------
// Validate and extract
// ---------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Member {
    Manifest,
    Db,
    Asset,
    Theme,
}

/// A fully validated backup: the zip, its manifest, and the migrated database extracted to a scratch folder.
struct Opened {
    // Field order matters: the connection must close before the folder is removed.
    conn: Connection,
    work: Workdir,
    zip_path: PathBuf,
    manifest: Manifest,
    size: u64,
}

fn classify(raw: &str, is_dir: bool) -> DbResult<Option<(Member, String)>> {
    let unsafe_entry = || err(format!("This backup contains an unsafe or unexpected entry ('{}') and was not opened.", raw.chars().take(80).collect::<String>()));
    if raw.contains('\\') || raw.contains(':') || raw.starts_with('/') || raw.chars().any(char::is_control) {
        return Err(unsafe_entry());
    }
    let comps: Vec<Component> = Path::new(raw).components().collect();
    let names: Vec<&str> = comps
        .iter()
        .map(|c| match c {
            Component::Normal(n) => n.to_str().ok_or_else(unsafe_entry),
            _ => Err(unsafe_entry()),
        })
        .collect::<Result<_, _>>()?;
    match (names.as_slice(), is_dir) {
        (["assets"], true) | (["themes"], true) => Ok(None),
        (["manifest.json"], false) => Ok(Some((Member::Manifest, String::new()))),
        (["inkally.db"], false) => Ok(Some((Member::Db, String::new()))),
        (["assets", n], false) if safe_member_name(n) => Ok(Some((Member::Asset, n.to_string()))),
        (["themes", n], false) if safe_member_name(n) => Ok(Some((Member::Theme, n.to_string()))),
        _ => Err(unsafe_entry()),
    }
}

/// Copies at most `cap` bytes; a stream that is longer than `cap` (whatever the zip header said) is an error.
fn copy_capped(r: &mut impl Read, w: &mut impl Write, cap: u64, what: &str) -> DbResult<()> {
    let mut limited = r.take(cap + 1);
    let n = std::io::copy(&mut limited, w).map_err(|e| err(format!("Could not read {what} from the backup: {e}")))?;
    if n > cap {
        return Err(err(format!("{what} in this backup is larger than allowed.")));
    }
    Ok(())
}

fn too_new(kind: &str, theirs: u32, ours: u32) -> DbError {
    err(format!(
        "This backup was made by a newer version of InkAlly ({kind} {theirs}; this version understands up to {ours}). Update InkAlly, then try again. Nothing was changed."
    ))
}

/// Validates `zip_path` without touching live data. With `extract_files`, assets and themes are
/// unpacked into the scratch folder too (used by restore).
fn open_backup(data_dir: &Path, zip_path: &Path, extract_files: bool) -> DbResult<Opened> {
    let meta = std::fs::metadata(zip_path).map_err(|e| err(format!("Could not read the backup file: {e}")))?;
    if !meta.is_file() {
        return Err(err("That is not a file."));
    }
    let file = std::fs::File::open(zip_path).map_err(|e| err(format!("Could not read the backup file: {e}")))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| err("This file is not a InkAlly backup (it is not a valid zip archive)."))?;
    if zip.len() > MAX_ENTRIES {
        return Err(err("This backup has too many files to be a InkAlly backup."));
    }

    // Pass 1: names, shapes and declared sizes. Nothing is extracted yet.
    let mut members: Vec<(usize, Member, String)> = vec![];
    let mut seen = HashSet::new();
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        let f = zip.by_index(i).map_err(|_| err("This backup's file list is damaged."))?;
        let raw = f.name().map_err(|_| err("This backup contains a file name that cannot be read."))?.into_owned();
        if f.is_symlink() || f.enclosed_name().is_none() {
            return Err(err(format!("This backup contains an unsafe entry ('{}') and was not opened.", raw.chars().take(80).collect::<String>())));
        }
        let Some((kind, name)) = classify(raw.trim_end_matches('/'), f.is_dir())? else { continue };
        if !seen.insert(raw.clone()) {
            return Err(err("This backup lists the same file twice and was not opened."));
        }
        let cap = match kind {
            Member::Manifest => MAX_MANIFEST_BYTES,
            Member::Db => MAX_DB_BYTES,
            Member::Asset => MAX_ASSET_BYTES,
            Member::Theme => MAX_THEME_BYTES,
        };
        if f.size() > cap {
            return Err(err(format!("'{raw}' in this backup is larger than allowed.")));
        }
        total = total.saturating_add(f.size());
        if total > MAX_TOTAL_BYTES {
            return Err(err("This backup is larger than allowed."));
        }
        members.push((i, kind, name));
    }
    let find = |k: Member| members.iter().find(|m| m.1 == k).map(|m| m.0);
    let mi = find(Member::Manifest).ok_or_else(|| err("This backup has no manifest.json, so it is not a InkAlly backup."))?;
    let di = find(Member::Db).ok_or_else(|| err("This backup has no database."))?;

    // Manifest.
    let mut text = Vec::new();
    copy_capped(&mut zip.by_index(mi).map_err(|e| err(e.to_string()))?, &mut text, MAX_MANIFEST_BYTES, "the manifest")?;
    let manifest: Manifest = serde_json::from_slice(&text).map_err(|_| err("This backup's manifest.json is not valid."))?;
    if manifest.app != APP_NAME {
        return Err(err("This zip was not made by InkAlly."));
    }
    if manifest.format > FORMAT {
        return Err(too_new("backup format", manifest.format, FORMAT));
    }
    let ours = MIGRATIONS.len() as u32;
    if manifest.schema_version > ours {
        return Err(too_new("database version", manifest.schema_version, ours));
    }
    if manifest.format != FORMAT || manifest.schema_version == 0 {
        return Err(err("This backup's manifest is not valid."));
    }

    // Database: extract, then prove it is a healthy database of the version the manifest claims.
    let work = Workdir::new(data_dir, "restore")?;
    let db_path = work.0.join(DB_ENTRY);
    {
        let mut out = std::fs::File::create(&db_path).map_err(|e| err(format!("Could not unpack the backup: {e}")))?;
        copy_capped(&mut zip.by_index(di).map_err(|e| err(e.to_string()))?, &mut out, MAX_DB_BYTES, "the database")?;
        out.sync_all().map_err(|e| err(format!("Could not unpack the backup: {e}")))?;
    }
    let corrupt = |why: String| err(format!("The database in this backup is damaged and cannot be restored ({why})."));
    let conn = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|e| corrupt(e.to_string()))?;
    // A non-SQLite file opens fine and only fails on the first query: treat that as corruption.
    check_integrity(&conn).map_err(|e| corrupt(e.to_string()))?;
    let found = user_version(&conn)?;
    if found != manifest.schema_version {
        return Err(err(format!("This backup's database version ({found}) does not match its manifest ({}).", manifest.schema_version)));
    }
    conn.pragma_update(None, "foreign_keys", "ON")?;
    crate::db::migrate(&conn).map_err(|e| err(format!("The backup's database could not be upgraded to this version: {e}")))?;
    current_counts(&conn, &work.0).map_err(|e| corrupt(e.to_string()))?; // the expected tables are all there

    if extract_files {
        for sub in ["assets", "themes"] {
            std::fs::create_dir_all(work.0.join(sub)).map_err(|e| err(format!("Could not unpack the backup: {e}")))?;
        }
        for (i, kind, name) in &members {
            let (sub, cap) = match kind {
                Member::Asset => ("assets", MAX_ASSET_BYTES),
                Member::Theme => ("themes", MAX_THEME_BYTES),
                _ => continue,
            };
            let mut out = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(work.0.join(sub).join(name))
                .map_err(|e| err(format!("Could not unpack {name}: {e}")))?;
            copy_capped(&mut zip.by_index(*i).map_err(|e| err(e.to_string()))?, &mut out, cap, name)?;
        }
    }
    Ok(Opened { conn, work, zip_path: zip_path.to_path_buf(), manifest, size: meta.len() })
}

// ---------------------------------------------------------------
// Resolve what the UI named
// ---------------------------------------------------------------

/// `auto-20260102T030405Z.zip` / `pre-restore-20260102T030405Z.zip` / `safety-20260102T030405Z.zip` (with an
/// optional `-N` suffix).
fn parse_backup_name(name: &str) -> Option<(&'static str, String)> {
    let (kind, rest) = if let Some(r) = name.strip_prefix("auto-") {
        ("auto", r)
    } else if let Some(r) = name.strip_prefix("pre-restore-") {
        ("pre-restore", r)
    } else if let Some(r) = name.strip_prefix("safety-") {
        ("safety", r)
    } else {
        return None;
    };
    let rest = rest.strip_suffix(".zip")?;
    let (ts, suffix) = match rest.split_once('-') {
        Some((a, b)) => (a, Some(b)),
        None => (rest, None),
    };
    if suffix.is_some_and(|s| s.is_empty() || s.len() > 4 || !s.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let b = ts.as_bytes();
    let ok = b.len() == 16 && b[8] == b'T' && b[15] == b'Z' && b.iter().enumerate().all(|(i, c)| matches!(i, 8 | 15) || c.is_ascii_digit());
    if !ok {
        return None;
    }
    let iso = format!("{}-{}-{}T{}:{}:{}Z", &ts[0..4], &ts[4..6], &ts[6..8], &ts[9..11], &ts[11..13], &ts[13..15]);
    Some((kind, iso))
}

pub fn resolve_ref(data_dir: &Path, r: &BackupRef) -> DbResult<PathBuf> {
    match r {
        BackupRef::File { path } => {
            let p = PathBuf::from(path);
            let ok_name = p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.to_lowercase().ends_with(".zip"));
            if !p.is_absolute() || !ok_name || p.components().any(|c| matches!(c, Component::ParentDir)) {
                return Err(err("Choose a backup file (.zip)."));
            }
            Ok(p)
        }
        BackupRef::Named { name } => {
            if parse_backup_name(name).is_none() {
                return Err(err("That is not the name of a InkAlly backup."));
            }
            let dir = backups_dir(data_dir);
            let p = dir.join(name);
            let (Ok(real), Ok(root)) = (p.canonicalize(), dir.canonicalize()) else {
                return Err(DbError::NotFound(format!("backup {name}")));
            };
            if real.parent() != Some(root.as_path()) || !real.is_file() {
                return Err(err("That backup is not in the backups folder."));
            }
            Ok(real)
        }
    }
}

/// Validates the backup named by `r` and describes it, changing nothing.
pub fn inspect_backup(live: &Connection, data_dir: &Path, r: &BackupRef) -> DbResult<BackupPreview> {
    let path = resolve_ref(data_dir, r)?;
    let o = open_backup(data_dir, &path, false)?;
    Ok(BackupPreview {
        file_name: o.zip_path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string(),
        size: o.size,
        manifest: o.manifest.clone(),
        current: current_counts(live, data_dir)?,
    })
}

// ---------------------------------------------------------------
// Restore
// ---------------------------------------------------------------

fn pragma_i64(c: &Connection, name: &str) -> DbResult<i64> {
    Ok(c.query_row(&format!("PRAGMA {name}"), [], |r| r.get(0))?)
}

fn unique_backup_path(dir: &Path, prefix: &str, now: chrono::DateTime<chrono::Utc>) -> PathBuf {
    let base = format!("{prefix}-{}", stamp(now));
    let mut p = dir.join(format!("{base}.zip"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{base}-{n}.zip"));
        n += 1;
    }
    p
}

/// Replaces a folder with `staged` (renamed into place), keeping the old one aside until `commit`.
struct DirSwap {
    live: PathBuf,
    aside: Option<PathBuf>,
}

impl DirSwap {
    fn apply(live: &Path, staged: &Path, data_dir: &Path, what: &str) -> DbResult<DirSwap> {
        let aside = if live.exists() {
            let a = data_dir.join(format!("tmp-old-{what}-{}", new_id()));
            std::fs::rename(live, &a).map_err(|e| err(format!("Could not set the current {what} aside: {e}")))?;
            Some(a)
        } else {
            None
        };
        if let Err(e) = std::fs::rename(staged, live) {
            if let Some(a) = &aside {
                let _ = std::fs::rename(a, live);
            }
            return Err(err(format!("Could not put the restored {what} in place: {e}")));
        }
        Ok(DirSwap { live: live.to_path_buf(), aside })
    }

    /// Puts the previous folder back.
    fn undo(self) {
        let _ = std::fs::remove_dir_all(&self.live);
        if let Some(a) = self.aside {
            let _ = std::fs::rename(a, &self.live);
        }
    }

    fn commit(self) {
        if let Some(a) = self.aside {
            let _ = std::fs::remove_dir_all(a);
        }
    }
}

/// Restores the backup named by `r` into the live app state.
///
/// Order: validate everything (nothing touched) -> pre-restore backup of the current state ->
/// replace assets (and themes, when the backup has any) -> copy the database into the live
/// connection in one step. If the database step fails, the folders are put back.
pub fn restore_backup(live: &mut Connection, data_dir: &Path, r: &BackupRef) -> DbResult<RestoreReport> {
    let path = resolve_ref(data_dir, r)?;
    let opened = open_backup(data_dir, &path, true)?;

    // Copying into a WAL database needs equal page sizes (SQLite refuses otherwise).
    let (ps_live, ps_new) = (pragma_i64(live, "page_size")?, pragma_i64(&opened.conn, "page_size")?);
    if ps_live != ps_new {
        return Err(err(format!("This backup uses a different database page size ({ps_new} vs {ps_live}) and cannot be restored into the open database.")));
    }

    std::fs::create_dir_all(backups_dir(data_dir)).map_err(|e| err(format!("Could not create the backups folder: {e}")))?;
    let pre_path = unique_backup_path(&backups_dir(data_dir), "pre-restore", chrono::Utc::now());
    let pre = create_backup(live, data_dir, &pre_path, "pre-restore")
        .map_err(|e| err(format!("The safety backup of your current data failed, so nothing was restored: {e}")))?;
    let _ = rotate(data_dir, "pre-restore", KEEP_PRE_RESTORE);

    let staged_assets = opened.work.0.join("assets");
    let staged_themes = opened.work.0.join("themes");
    let assets_swap = DirSwap::apply(&assets_dir(data_dir), &staged_assets, data_dir, "assets")?;
    let themes_swap = if count_files(&staged_themes) > 0 {
        match DirSwap::apply(&themes_dir(data_dir), &staged_themes, data_dir, "themes") {
            Ok(s) => Some(s),
            Err(e) => {
                assets_swap.undo();
                return Err(e);
            }
        }
    } else {
        None
    };

    let db_step = (|| -> DbResult<()> {
        let b = Backup::new(&opened.conn, live)?;
        match b.step(-1)? {
            StepResult::Done => Ok(()),
            other => Err(err(format!("The database could not be replaced right now ({other:?})."))),
        }
    })();
    if let Err(e) = db_step {
        assets_swap.undo();
        if let Some(t) = themes_swap {
            t.undo();
        }
        return Err(err(format!("Restore failed and your data was left as it was: {e}")));
    }
    live.pragma_update(None, "foreign_keys", "ON")?;
    crate::db::migrate(live)?;
    assets_swap.commit();
    if let Some(t) = themes_swap {
        t.commit();
    }
    Ok(RestoreReport { pre_restore: pre, restored: opened.manifest.clone() })
}

// ---------------------------------------------------------------
// Automatic backups, listing, rotation
// ---------------------------------------------------------------

fn state_path(data_dir: &Path) -> PathBuf {
    backups_dir(data_dir).join("state.json")
}

fn read_state(data_dir: &Path) -> State {
    std::fs::read_to_string(state_path(data_dir)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn write_state(data_dir: &Path, st: &State) -> DbResult<()> {
    std::fs::create_dir_all(backups_dir(data_dir)).map_err(|e| err(e.to_string()))?;
    crate::export::write_atomic(&state_path(data_dir), serde_json::to_string(st)?.as_bytes())
}

/// Hash of every row of every table: unchanged data gives an unchanged fingerprint, and (unlike
/// `max(updated_at)`) deletions and edits to tables without timestamps are noticed. Cost is one scan
/// of the database, done on a background thread at most once a day.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub fn content_fingerprint(conn: &Connection) -> DbResult<String> {
    use rusqlite::types::ValueRef;
    let mut tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    tables.sort();
    let mut h = Sha256::new();
    for t in tables {
        h.update(t.as_bytes());
        let mut st = conn.prepare(&format!("SELECT * FROM \"{}\"", t.replace('"', "\"\"")))?;
        let n = st.column_count();
        let mut rows = st.query([])?;
        while let Some(row) = rows.next()? {
            for i in 0..n {
                match row.get_ref(i)? {
                    ValueRef::Null => h.update([0u8]),
                    ValueRef::Integer(v) => { h.update([1u8]); h.update(v.to_le_bytes()); }
                    ValueRef::Real(v) => { h.update([2u8]); h.update(v.to_le_bytes()); }
                    ValueRef::Text(b) => { h.update([3u8]); h.update((b.len() as u64).to_le_bytes()); h.update(b); }
                    ValueRef::Blob(b) => { h.update([4u8]); h.update((b.len() as u64).to_le_bytes()); h.update(b); }
                }
            }
            h.update([255u8]);
        }
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

pub fn list_backups(data_dir: &Path) -> Vec<BackupFile> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(backups_dir(data_dir)) {
        for e in rd.flatten() {
            let Some(name) = e.file_name().to_str().map(str::to_string) else { continue };
            let Some((kind, created_at)) = parse_backup_name(&name) else { continue };
            if !e.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            out.push(BackupFile { name, kind: kind.into(), size: e.metadata().map(|m| m.len()).unwrap_or(0), created_at });
        }
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.name.cmp(&a.name)));
    out
}

/// Writes `safety-<UTC timestamp>.zip` into the backups folder (before a risky change). `list_backups` lists it
/// (kind 'safety') so it can be restored by name; `rotate` never prunes it.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub fn safety_backup(live: &Connection, data_dir: &Path, now: chrono::DateTime<chrono::Utc>) -> DbResult<BackupInfo> {
    std::fs::create_dir_all(backups_dir(data_dir)).map_err(|e| err(format!("Could not create the backups folder: {e}")))?;
    let dest = unique_backup_path(&backups_dir(data_dir), "safety", now);
    create_backup(live, data_dir, &dest, "safety")
}

/// Deletes all but the newest `keep` backups of one kind ('auto' or 'pre-restore'). Other files, safety backups
/// included, are never touched.
pub fn rotate(data_dir: &Path, kind: &str, keep: usize) -> DbResult<usize> {
    if kind != "auto" && kind != "pre-restore" {
        return Ok(0);
    }
    let mut removed = 0;
    for f in list_backups(data_dir).into_iter().filter(|f| f.kind == kind).skip(keep) {
        if std::fs::remove_file(backups_dir(data_dir).join(&f.name)).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

pub fn status(data_dir: &Path) -> BackupStatus {
    let st = read_state(data_dir);
    BackupStatus {
        dir: backups_dir(data_dir).to_string_lossy().into_owned(),
        keep_auto: KEEP_AUTO,
        last_auto_at: st.last_auto_at,
        last_manual_at: st.last_manual_at,
        backups: list_backups(data_dir),
    }
}

/// Removes scratch folders and partial files left by a crash. Call before any backup or restore runs.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub fn cleanup_stale(data_dir: &Path) {
    if let Ok(rd) = std::fs::read_dir(data_dir) {
        for e in rd.flatten() {
            if e.file_name().to_str().is_some_and(|n| n.starts_with("tmp-")) && e.file_type().is_ok_and(|t| t.is_dir()) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(backups_dir(data_dir)) {
        for e in rd.flatten() {
            if e.file_name().to_str().is_some_and(|n| n.starts_with('.') && n.ends_with(".tmp")) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// Writes an automatic backup unless one was already made today (UTC) or nothing changed since the
/// last one, then rotates to `keep`. Returns the new backup, if any.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub fn auto_backup_if_needed(live: &Connection, data_dir: &Path, keep: usize, now: chrono::DateTime<chrono::Utc>) -> DbResult<Option<BackupInfo>> {
    let st = read_state(data_dir);
    let today = now.format("%Y-%m-%d").to_string();
    let have_any = list_backups(data_dir).iter().any(|f| f.kind == "auto");
    if have_any && st.last_auto_at.as_deref().is_some_and(|t| t.starts_with(&today)) {
        return Ok(None);
    }
    let counts = current_counts(live, data_dir)?;
    if counts.words == 0 && counts.entries == 0 && counts.assets == 0 {
        return Ok(None); // nothing to protect yet
    }
    let fp = content_fingerprint(live)?;
    if have_any && st.last_auto_fingerprint.as_deref() == Some(fp.as_str()) {
        return Ok(None);
    }
    std::fs::create_dir_all(backups_dir(data_dir)).map_err(|e| err(format!("Could not create the backups folder: {e}")))?;
    let dest = unique_backup_path(&backups_dir(data_dir), "auto", now);
    let info = create_backup(live, data_dir, &dest, "auto")?;
    let mut st = read_state(data_dir);
    st.last_auto_at = Some(now.format("%Y-%m-%dT%H:%M:%SZ").to_string());
    st.last_auto_fingerprint = Some(fp);
    write_state(data_dir, &st)?;
    rotate(data_dir, "auto", keep)?;
    Ok(Some(info))
}

#[cfg(test)]
mod tests;
