//! TEMPORARY: bring over data from the app's old name, WorldForge (identifier `com.worldforge.app`).
//!
//! The app data folder is named after the bundle identifier, so after the rename InkAlly looks in a new,
//! empty folder and the old book is left behind. This finds the old folder (a sibling of the new one),
//! snapshots its database and images into a backup zip *inside the new data folder*, and hands that to the
//! normal, fully validated restore. The old folder is only read, never changed or deleted.
//!
//! To remove this once nobody needs it: delete this file, its `mod`/command registrations in `lib.rs` and
//! `commands/mod.rs` (search for `legacy`), `LegacyMigration.svelte` and its use on the backup page.

use crate::backup::{self, BackupRef, Counts, RestoreReport};
use crate::db::{new_id, DbError, DbResult};
use rusqlite::Connection;
use serde::Serialize;
use std::path::{Path, PathBuf};

const OLD_IDENTIFIER: &str = "com.worldforge.app";
const OLD_DB: &str = "worldforge.db";

#[derive(Debug, Serialize, Clone)]
pub struct LegacyFound {
    /// The old folder, shown to the author.
    pub dir: String,
    /// What the old book holds.
    pub old: Counts,
    /// What the book holds right now (it is replaced by an import).
    pub current: Counts,
}

fn err(m: impl Into<String>) -> DbError {
    DbError::Invalid(m.into())
}

/// The old app folder, when it exists next to `data_dir` and holds a database.
pub fn old_dir(data_dir: &Path) -> Option<PathBuf> {
    let dir = data_dir.parent()?.join(OLD_IDENTIFIER);
    if dir == data_dir {
        return None;
    }
    let db = std::fs::symlink_metadata(dir.join(OLD_DB)).ok()?;
    (db.is_file() && std::fs::metadata(&dir).ok()?.is_dir()).then_some(dir)
}

/// A scratch folder inside the new data folder (same filesystem), removed on drop.
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Copies the old database (and any `-wal`/`-shm` beside it, so recent unsaved-to-main changes count) into a
/// scratch folder, opens the *copy* (which also upgrades it to the current version) and zips it with the old
/// images and themes. Returns the open copy, the zip, and the scratch folder that holds them.
fn snapshot(data_dir: &Path, old: &Path) -> DbResult<(Connection, PathBuf, Scratch)> {
    let scratch = Scratch(data_dir.join(format!("tmp-legacy-{}", new_id())));
    std::fs::create_dir_all(&scratch.0).map_err(|e| err(format!("Could not create a working folder: {e}")))?;
    for suffix in ["", "-wal", "-shm"] {
        let from = old.join(format!("{OLD_DB}{suffix}"));
        if from.is_file() {
            std::fs::copy(&from, scratch.0.join(format!("copy.db{suffix}"))).map_err(|e| err(format!("Could not read the earlier WorldForge data: {e}")))?;
        }
    }
    let conn = crate::db::open(&scratch.0.join("copy.db")).map_err(|e| err(format!("The earlier WorldForge data could not be opened: {e}")))?;
    let zip = scratch.0.join("legacy.zip");
    backup::create_backup(&conn, old, &zip, "manual")?;
    Ok((conn, zip, scratch))
}

/// Looks for WorldForge data. `None` when there is none. Changes nothing that matters.
pub fn find(live: &Connection, data_dir: &Path) -> DbResult<Option<LegacyFound>> {
    let Some(old) = old_dir(data_dir) else { return Ok(None) };
    let (conn, _zip, _scratch) = snapshot(data_dir, &old)?;
    let mut counts = backup::current_counts(&conn, &old)?;
    counts.asset_files = std::fs::read_dir(crate::commands::assets::assets_dir(&old)).map(|d| d.flatten().count() as i64).unwrap_or(0);
    let found = LegacyFound { dir: old.to_string_lossy().into_owned(), old: counts, current: backup::current_counts(live, data_dir)? };
    // Close the copy before `_scratch` is dropped: Windows cannot delete a folder holding an open file.
    drop(conn);
    Ok(Some(found))
}

/// Replaces the current book with the WorldForge one, through the normal restore: validated first, and a
/// pre-restore backup of the current book is saved before anything changes.
pub fn import(live: &mut Connection, data_dir: &Path) -> DbResult<RestoreReport> {
    let old = old_dir(data_dir).ok_or_else(|| err("No earlier WorldForge data was found on this computer."))?;
    let (_conn, zip, _scratch) = snapshot(data_dir, &old)?;
    drop(_conn); // close the copy before `_scratch` removes its folder (Windows cannot delete open files)
    backup::restore_backup(live, data_dir, &BackupRef::File { path: zip.to_string_lossy().into_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::{create_chapter, ensure_default_book, list_chapters};

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// `<tmp>/com.inkally.app` (new, with one chapter) next to `<tmp>/com.worldforge.app` (old, with two plus an image).
    fn setup(with_old: bool) -> (Tmp, PathBuf, PathBuf, Connection) {
        let t = Tmp(std::env::temp_dir().join(format!("wf-legacy-test-{}", new_id())));
        let (new, old) = (t.0.join("com.inkally.app"), t.0.join(OLD_IDENTIFIER));
        for d in [&new, &old] {
            std::fs::create_dir_all(d.join("assets")).unwrap();
        }
        if with_old {
            let c = crate::db::open(&old.join(OLD_DB)).unwrap();
            let b = ensure_default_book(&c).unwrap();
            create_chapter(&c, &b.book_id, "chapter", None, "Old one", None).unwrap();
            create_chapter(&c, &b.book_id, "chapter", None, "Old two", None).unwrap();
            std::fs::write(old.join("assets").join("pic.png"), b"png-bytes").unwrap();
        }
        let live = crate::db::open(&new.join("inkally.db")).unwrap();
        let b = ensure_default_book(&live).unwrap();
        create_chapter(&live, &b.book_id, "chapter", None, "New one", None).unwrap();
        (t, new, old, live)
    }

    #[test]
    fn finds_nothing_when_there_is_no_old_folder_or_no_database() {
        let (_t, new, old, live) = setup(false);
        assert!(find(&live, &new).unwrap().is_none());
        assert!(import(&mut { live }, &new).is_err());
        std::fs::write(old.join("notes.txt"), "x").unwrap(); // a folder without the database is not a book
        let live = crate::db::open(&new.join("inkally.db")).unwrap();
        assert!(find(&live, &new).unwrap().is_none());
    }

    #[test]
    fn finds_the_old_book_and_describes_both() {
        let (_t, new, old, live) = setup(true);
        let f = find(&live, &new).unwrap().unwrap();
        assert_eq!(f.dir, old.to_string_lossy());
        assert_eq!(f.old.chapters, 2);
        assert_eq!(f.old.asset_files, 1);
        assert_eq!(f.current.chapters, 1);
        // looking changes nothing and leaves no scratch folder behind
        assert_eq!(std::fs::read_dir(&new).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("tmp-")).count(), 0);
    }

    #[test]
    fn import_replaces_the_book_with_the_old_one_keeps_a_safety_backup_and_leaves_the_old_folder_alone() {
        let (_t, new, old, mut live) = setup(true);
        let before = std::fs::read(old.join(OLD_DB)).unwrap();
        let report = import(&mut live, &new).unwrap();
        assert_eq!(report.pre_restore.manifest.counts.chapters, 1);
        let book = ensure_default_book(&live).unwrap();
        let titles: Vec<String> = list_chapters(&live, &book.book_id).unwrap().into_iter().map(|c| c.title).collect();
        assert_eq!(titles, vec!["Old one", "Old two"]);
        assert_eq!(std::fs::read(new.join("assets").join("pic.png")).unwrap(), b"png-bytes");
        assert!(std::path::Path::new(&report.pre_restore.path).is_file());
        assert_eq!(std::fs::read(old.join(OLD_DB)).unwrap(), before, "the old database is untouched");
        assert!(old.join("assets").join("pic.png").is_file());
    }
}
