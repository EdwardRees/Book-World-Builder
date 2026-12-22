//! Backup/restore tests use a file-backed database in a temp folder (WAL behaviour matters) and call
//! the same functions the Tauri commands call.

use super::*;
use crate::commands::assets::import_asset;
use crate::commands::chapters::{create_chapter, ensure_default_book, get_chapter, list_chapters, save_chapter_content, update_chapter_meta, ChapterMeta};
use serde_json::json;

struct Tmp(PathBuf);
impl Tmp {
    fn new() -> Tmp {
        let p = std::env::temp_dir().join(format!("wf-backup-test-{}", new_id()));
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Env {
    t: Tmp,
    data: PathBuf,
    conn: Connection,
    book_id: String,
    world_id: String,
}

fn env() -> Env {
    let t = Tmp::new();
    let data = t.0.join("data");
    std::fs::create_dir_all(data.join("assets")).unwrap();
    let conn = crate::db::open(&data.join("inkally.db")).unwrap();
    let b = ensure_default_book(&conn).unwrap();
    Env { t, data, conn, book_id: b.book_id, world_id: b.world_id }
}

fn png(salt: u8) -> Vec<u8> {
    let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    v.extend_from_slice(b"IHDR");
    v.extend_from_slice(&[0, 0, 0, 3, 0, 0, 0, 2, 8, 6, 0, 0, 0, 0, 0, 0, salt]);
    v
}

impl Env {
    fn chapter(&self, title: &str, text: &str) -> String {
        let ch = create_chapter(&self.conn, &self.book_id, "chapter", Some("1".into()), title, None).unwrap();
        let doc = json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":text}]}]});
        save_chapter_content(&self.conn, &ch.id, &doc.to_string(), 300).unwrap();
        ch.id
    }
    fn asset(&self, salt: u8) -> (String, PathBuf) {
        let src = self.t.0.join(format!("src{salt}.png"));
        std::fs::write(&src, png(salt)).unwrap();
        let a = import_asset(&self.conn, &self.data, &self.world_id, &src).unwrap();
        let path = self.data.join(format!("assets/{}.png", a.id));
        (a.id, path)
    }
    fn theme(&self, name: &str, body: &str) {
        let d = themes_dir(&self.data);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(name), body).unwrap();
    }
    fn dest(&self, name: &str) -> PathBuf {
        self.t.0.join(name)
    }
    fn titles(&self) -> Vec<String> {
        list_chapters(&self.conn, &self.book_id).unwrap().into_iter().map(|c| c.title).collect()
    }
    fn asset_count(&self) -> i64 {
        self.conn.query_row("SELECT count(*) FROM assets", [], |r| r.get(0)).unwrap()
    }
    fn restore_ref(&mut self, r: BackupRef) -> DbResult<RestoreReport> {
        restore_backup(&mut self.conn, &self.data, &r)
    }
    fn restore(&mut self, p: &Path) -> DbResult<RestoreReport> {
        let r = self.file_ref(p);
        self.restore_ref(r)
    }
    fn file_ref(&self, p: &Path) -> BackupRef {
        BackupRef::File { path: p.to_string_lossy().into_owned() }
    }
}

fn read_zip(path: &Path) -> Vec<(String, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut b = vec![];
            f.read_to_end(&mut b).unwrap();
            (f.name().unwrap().into_owned(), b)
        })
        .collect()
}

fn write_zip(path: &Path, entries: &[(String, Vec<u8>)]) {
    let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    for (n, b) in entries {
        z.start_file(n.as_str(), o).unwrap();
        z.write_all(b).unwrap();
    }
    z.finish().unwrap();
}

/// A valid backup of `e`, rewritten by `f` (which may change entries or add some).
fn tampered(e: &Env, name: &str, f: impl FnOnce(&mut Vec<(String, Vec<u8>)>)) -> PathBuf {
    let good = e.dest(&format!("good-{name}"));
    create_backup(&e.conn, &e.data, &good, "manual").unwrap();
    let mut entries = read_zip(&good);
    f(&mut entries);
    let out = e.dest(name);
    write_zip(&out, &entries);
    out
}

fn set_manifest(entries: &mut [(String, Vec<u8>)], f: impl FnOnce(&mut serde_json::Value)) {
    let m = entries.iter_mut().find(|(n, _)| n == "manifest.json").unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&m.1).unwrap();
    f(&mut v);
    m.1 = serde_json::to_vec(&v).unwrap();
}

/// Nothing outside the scratch folders changed: the book, assets and backups folder are as before.
fn untouched(e: &Env, titles: &[&str], assets: i64) {
    assert_eq!(e.titles(), titles);
    assert_eq!(e.asset_count(), assets);
    assert!(list_backups(&e.data).iter().all(|b| b.kind != "pre-restore"), "no pre-restore backup may be made for a rejected file");
    assert!(std::fs::read_dir(&e.data).unwrap().flatten().all(|d| !d.file_name().to_string_lossy().starts_with("tmp-")), "scratch folders are cleaned up");
}

#[test]
fn backup_is_a_valid_zip_with_manifest_and_a_consistent_database() {
    let e = env();
    e.chapter("Alpha", "one two three");
    let (_, apath) = e.asset(1);
    e.theme("mine.json", r#"{"id":"mine"}"#);
    let dest = e.dest("out.zip");
    let info = create_manual_backup(&e.conn, &e.data, &dest).unwrap();
    assert!(dest.is_file() && info.size > 0);
    // no partial/temp files next to the destination
    assert!(std::fs::read_dir(&e.t.0).unwrap().flatten().all(|d| !d.file_name().to_string_lossy().ends_with(".tmp")));

    let entries = read_zip(&dest);
    let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"manifest.json") && names.contains(&"inkally.db") && names.contains(&"themes/mine.json"));
    assert!(names.contains(&format!("assets/{}", apath.file_name().unwrap().to_string_lossy()).as_str()));
    let m: Manifest = serde_json::from_slice(&entries.iter().find(|(n, _)| n == "manifest.json").unwrap().1).unwrap();
    assert_eq!((m.app.as_str(), m.format, m.kind.as_str()), ("inkally", 1, "manual"));
    assert_eq!(m.schema_version as usize, MIGRATIONS.len());
    assert_eq!((m.counts.chapters, m.counts.words, m.counts.assets, m.counts.asset_files, m.counts.theme_files), (1, 3, 1, 1, 1));
    assert!(!m.app_version.is_empty() && !m.created_at.is_empty());

    // The database inside opens on its own, passes integrity_check and holds the data (including WAL-resident writes).
    let out = e.t.0.join("extracted.db");
    std::fs::write(&out, &entries.iter().find(|(n, _)| n == "inkally.db").unwrap().1).unwrap();
    let c = Connection::open(&out).unwrap();
    check_integrity(&c).unwrap();
    let title: String = c.query_row("SELECT title FROM chapters", [], |r| r.get(0)).unwrap();
    assert_eq!(title, "Alpha");
    assert_eq!(c.query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0)).unwrap(), "delete");
    assert!(read_state(&e.data).last_manual_at.is_some());
}

#[test]
fn restore_round_trip_brings_back_data_assets_and_themes() {
    let mut e = env();
    let ch = e.chapter("Alpha", "original text");
    let (a_id, a_path) = e.asset(1);
    e.theme("mine.json", "original theme");
    let zip = e.dest("snap.zip");
    create_backup(&e.conn, &e.data, &zip, "manual").unwrap();

    // Mutate everything.
    update_chapter_meta(&e.conn, &ch, ChapterMeta { title: Some("Changed".into()), ..Default::default() }).unwrap();
    e.chapter("Brand new", "x");
    e.conn.execute("DELETE FROM assets WHERE id=?1", [&a_id]).unwrap();
    std::fs::remove_file(&a_path).unwrap();
    let (_b_id, b_path) = e.asset(2);
    e.theme("mine.json", "edited theme");
    assert_eq!(e.titles(), ["Changed", "Brand new"]);

    let before = content_fingerprint(&e.conn).unwrap();
    let report = e.restore(&zip).unwrap();

    // Data is back; the open connection keeps working and sees it.
    assert_eq!(e.titles(), ["Alpha"]);
    assert_eq!(e.asset_count(), 1);
    assert_eq!(std::fs::read(&a_path).unwrap(), png(1));
    assert!(!b_path.exists(), "assets added after the backup are gone");
    assert_eq!(std::fs::read_to_string(themes_dir(&e.data).join("mine.json")).unwrap(), "original theme");
    assert!(get_chapter(&e.conn, &ch).unwrap().content.contains("original text"));
    assert_ne!(content_fingerprint(&e.conn).unwrap(), before);
    e.conn.execute("UPDATE chapters SET title='Still writable'", []).unwrap();
    assert_eq!(e.conn.query_row("PRAGMA foreign_keys", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    assert_eq!(e.conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
    assert_eq!(report.restored.counts.chapters, 1);

    // A pre-restore backup of the state that was replaced exists in the backups folder and is itself restorable.
    let pre = PathBuf::from(&report.pre_restore.path);
    assert!(pre.starts_with(backups_dir(&e.data)) && pre.is_file());
    assert_eq!(report.pre_restore.manifest.kind, "pre-restore");
    assert_eq!(report.pre_restore.manifest.counts.chapters, 2);
    let listed = list_backups(&e.data);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].kind, "pre-restore");
    let report2 = e.restore_ref(BackupRef::Named { name: listed[0].name.clone() }).unwrap();
    assert_eq!(e.titles(), ["Changed", "Brand new"], "restoring the pre-restore backup undoes the restore");
    assert_eq!(std::fs::read_to_string(themes_dir(&e.data).join("mine.json")).unwrap(), "edited theme");
    assert!(b_path.is_file() && !a_path.exists());
    assert_ne!(report2.pre_restore.path, report.pre_restore.path);
    // no scratch or aside folders remain
    assert!(std::fs::read_dir(&e.data).unwrap().flatten().all(|d| !d.file_name().to_string_lossy().starts_with("tmp-")));
}

#[test]
fn zip_slip_and_unexpected_entries_are_rejected_before_anything_changes() {
    let mut e = env();
    e.chapter("Alpha", "keep me");
    e.asset(1);
    for (i, bad) in ["../evil.txt", "assets/../../evil.txt", "/abs/evil.txt", "assets\\evil.png", "assets/sub/evil.png", "readme.txt", "assets/.hidden", "C:evil.txt", "themes/", "evil/"].iter().enumerate() {
        let p = tampered(&e, &format!("slip{i}.zip"), |entries| {
            if bad.ends_with('/') {
                entries.push((bad.to_string(), vec![]));
            } else {
                entries.push((bad.to_string(), b"pwned".to_vec()));
            }
        });
        let r = e.restore(&p);
        if *bad == "themes/" {
            assert!(r.is_ok(), "an empty themes/ directory entry is harmless");
            // restore replaced the live data with the (identical) backup; recreate a clean slate for the next cases
            continue;
        }
        let msg = r.expect_err(bad).to_string();
        assert!(msg.contains("unsafe or unexpected") || msg.contains("unsafe entry"), "{bad}: {msg}");
        assert!(!e.t.0.join("evil.txt").exists() && !e.data.join("evil.txt").exists() && !e.t.0.parent().unwrap().join("evil.txt").exists());
    }
    // inspect refuses the same files without touching anything
    let p = tampered(&e, "inspect.zip", |entries| entries.push(("../evil.txt".into(), b"x".to_vec())));
    assert!(inspect_backup(&e.conn, &e.data, &e.file_ref(&p)).is_err());
    assert_eq!(e.titles(), ["Alpha"]);
    assert_eq!(e.asset_count(), 1);
}

#[test]
fn newer_schema_or_format_is_refused_with_a_clear_message() {
    let mut e = env();
    e.chapter("Alpha", "x");
    let newer = (MIGRATIONS.len() + 1) as u64;
    let p = tampered(&e, "newer.zip", |en| set_manifest(en, |m| m["schema_version"] = json!(newer)));
    let msg = e.restore(&p).unwrap_err().to_string();
    assert!(msg.contains("newer version of InkAlly") && msg.contains("Update InkAlly"), "{msg}");
    let p = tampered(&e, "newfmt.zip", |en| set_manifest(en, |m| m["format"] = json!(99)));
    assert!(e.restore(&p).unwrap_err().to_string().contains("newer version"));
    // manifest and database disagreeing about the version is refused too
    let p = tampered(&e, "mismatch.zip", |en| set_manifest(en, |m| m["schema_version"] = json!(0)));
    assert!(e.restore(&p).is_err());
    let p = tampered(&e, "wrongapp.zip", |en| set_manifest(en, |m| m["app"] = json!("other")));
    assert!(e.restore(&p).is_err());
    let p = tampered(&e, "nomanifest.zip", |en| en.retain(|(n, _)| n != "manifest.json"));
    assert!(e.restore(&p).unwrap_err().to_string().contains("manifest"));
    untouched(&e, &["Alpha"], 0);
}

#[test]
fn corrupt_or_non_database_files_are_rejected() {
    let mut e = env();
    e.chapter("Alpha", "x");
    // Not SQLite at all.
    let p = tampered(&e, "junk.zip", |en| en.iter_mut().find(|(n, _)| n == "inkally.db").unwrap().1 = b"this is definitely not a database file, just text".repeat(50));
    let msg = e.restore(&p).unwrap_err().to_string();
    assert!(msg.contains("damaged"), "{msg}");
    // A real database with its pages overwritten.
    let p = tampered(&e, "garbled.zip", |en| {
        let db = &mut en.iter_mut().find(|(n, _)| n == "inkally.db").unwrap().1;
        for b in db.iter_mut().skip(4096) {
            *b = 0xAB;
        }
    });
    assert!(e.restore(&p).is_err());
    // Not a zip, and a zip that is not a backup.
    let notzip = e.dest("plain.zip");
    std::fs::write(&notzip, b"hello").unwrap();
    assert!(e.restore(&notzip).unwrap_err().to_string().contains("not a InkAlly backup"));
    let other = e.dest("other.zip");
    write_zip(&other, &[("a.txt".into(), b"a".to_vec())]);
    assert!(e.restore(&other).is_err());
    untouched(&e, &["Alpha"], 0);
    assert_eq!(e.conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
}

#[test]
fn oversized_streams_are_cut_off_regardless_of_the_zip_header() {
    let mut out = vec![];
    assert!(copy_capped(&mut std::io::repeat(7).take(100), &mut out, 100, "x").is_ok());
    assert!(copy_capped(&mut std::io::repeat(7).take(101), &mut out, 100, "x").is_err());
}

#[test]
fn rotation_keeps_only_the_newest_n_and_only_of_its_kind() {
    let e = env();
    let dir = backups_dir(&e.data);
    std::fs::create_dir_all(&dir).unwrap();
    for day in 1..=8 {
        std::fs::write(dir.join(format!("auto-202601{day:02}T030000Z.zip")), b"x").unwrap();
    }
    for day in 1..=3 {
        std::fs::write(dir.join(format!("pre-restore-202601{day:02}T030000Z.zip")), b"x").unwrap();
    }
    std::fs::write(dir.join("mine.zip"), b"x").unwrap();
    std::fs::write(dir.join("auto-notatimestamp.zip"), b"x").unwrap();
    assert_eq!(rotate(&e.data, "auto", KEEP_AUTO).unwrap(), 3);
    let autos: Vec<String> = list_backups(&e.data).into_iter().filter(|b| b.kind == "auto").map(|b| b.name).collect();
    assert_eq!(autos, ["auto-20260108T030000Z.zip", "auto-20260107T030000Z.zip", "auto-20260106T030000Z.zip", "auto-20260105T030000Z.zip", "auto-20260104T030000Z.zip"]);
    assert_eq!(list_backups(&e.data).iter().filter(|b| b.kind == "pre-restore").count(), 3, "pre-restore backups are outside the auto cap");
    assert!(dir.join("mine.zip").exists() && dir.join("auto-notatimestamp.zip").exists(), "unrelated files are never deleted");
    assert_eq!(list_backups(&e.data)[0].created_at, "2026-01-08T03:00:00Z");
}

#[test]
fn safety_backup_is_kept_by_rotation() {
    use chrono::TimeZone;
    let e = env();
    e.chapter("Alpha", "words here");
    let now = chrono::Utc.with_ymd_and_hms(2026, 3, 1, 9, 30, 0).unwrap();
    let info = safety_backup(&e.conn, &e.data, now).unwrap();
    assert_eq!(info.file_name, "safety-20260301T093000Z.zip");
    assert_eq!(info.manifest.kind, "safety");
    // a second one in the same second gets its own file
    assert_eq!(safety_backup(&e.conn, &e.data, now).unwrap().file_name, "safety-20260301T093000Z-2.zip");
    let dir = backups_dir(&e.data);
    for day in 1..=8 {
        std::fs::write(dir.join(format!("auto-202601{day:02}T030000Z.zip")), b"x").unwrap();
    }
    assert_eq!(rotate(&e.data, "auto", KEEP_AUTO).unwrap(), 3);
    assert_eq!(rotate(&e.data, "pre-restore", 0).unwrap(), 0);
    assert_eq!(rotate(&e.data, "safety", 0).unwrap(), 0, "safety backups are never rotated");
    assert!(dir.join("safety-20260301T093000Z.zip").exists() && dir.join("safety-20260301T093000Z-2.zip").exists());
    // still a valid backup, restorable by choosing the file
    let p = dir.join("safety-20260301T093000Z.zip").to_string_lossy().into_owned();
    assert!(inspect_backup(&e.conn, &e.data, &BackupRef::File { path: p }).is_ok());
}

#[test]
fn safety_backups_are_listed_and_restorable_by_name() {
    use chrono::TimeZone;
    let mut e = env();
    e.chapter("Alpha", "words here");
    let now = chrono::Utc.with_ymd_and_hms(2026, 3, 1, 9, 30, 0).unwrap();
    let info = safety_backup(&e.conn, &e.data, now).unwrap();
    let listed = list_backups(&e.data);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, info.file_name);
    assert_eq!(listed[0].kind, "safety");
    assert_eq!(listed[0].created_at, "2026-03-01T09:30:00Z");
    assert_eq!(status(&e.data).backups, listed, "the Backup page status lists it");
    let named = BackupRef::Named { name: info.file_name.clone() };
    assert!(resolve_ref(&e.data, &named).is_ok());
    assert!(inspect_backup(&e.conn, &e.data, &named).is_ok());
    let report = e.restore_ref(named).unwrap();
    assert_eq!(report.restored.kind, "safety");
    // restoring makes a pre-restore backup and rotates those, but the safety one stays
    assert!(backups_dir(&e.data).join(&info.file_name).exists());
    assert_eq!(rotate(&e.data, "safety", 0).unwrap(), 0);
    assert!(backups_dir(&e.data).join(&info.file_name).exists());
}

#[test]
fn automatic_backup_runs_once_a_day_only_when_changed_and_rotates() {
    use chrono::TimeZone;
    let e = env();
    let day = |d: u32| chrono::Utc.with_ymd_and_hms(2026, 3, d, 9, 30, 0).unwrap();
    // nothing written yet: nothing to protect
    assert!(auto_backup_if_needed(&e.conn, &e.data, 2, day(1)).unwrap().is_none());
    let ch = e.chapter("Alpha", "words here");
    let first = auto_backup_if_needed(&e.conn, &e.data, 2, day(1)).unwrap().expect("first backup");
    assert_eq!(first.file_name, "auto-20260301T093000Z.zip");
    assert_eq!(first.manifest.kind, "auto");
    assert!(auto_backup_if_needed(&e.conn, &e.data, 2, day(1)).unwrap().is_none(), "at most once a day");
    e.conn.execute("UPDATE chapters SET title='Edited same day'", []).unwrap();
    assert!(auto_backup_if_needed(&e.conn, &e.data, 2, day(1)).unwrap().is_none(), "still the same day");
    // next day: changed since the last backup -> new backup
    assert!(auto_backup_if_needed(&e.conn, &e.data, 2, day(2)).unwrap().is_some());
    // next day, nothing changed -> none
    assert!(auto_backup_if_needed(&e.conn, &e.data, 2, day(3)).unwrap().is_none());
    // a deletion (invisible to max(updated_at)) counts as a change
    let doc = json!({"type":"doc","content":[]});
    save_chapter_content(&e.conn, &ch, &doc.to_string(), 300).unwrap();
    e.chapter("Another", "more words");
    e.conn.execute("DELETE FROM chapters WHERE title='Another'", []).unwrap();
    e.conn.execute("UPDATE chapters SET word_count=3", []).unwrap();
    assert!(auto_backup_if_needed(&e.conn, &e.data, 2, day(4)).unwrap().is_some());
    e.conn.execute("UPDATE chapters SET title='again'", []).unwrap();
    assert!(auto_backup_if_needed(&e.conn, &e.data, 2, day(5)).unwrap().is_some());
    let names: Vec<String> = list_backups(&e.data).into_iter().map(|b| b.name).collect();
    assert_eq!(names, ["auto-20260305T093000Z.zip", "auto-20260304T093000Z.zip"], "rotated to the newest 2");
    let st = status(&e.data);
    assert_eq!(st.last_auto_at.as_deref(), Some("2026-03-05T09:30:00Z"));
    assert_eq!(st.backups.len(), 2);
    // every automatic backup is a restorable, valid backup
    assert!(inspect_backup(&e.conn, &e.data, &BackupRef::Named { name: names[0].clone() }).is_ok());
}

#[test]
#[cfg(unix)] // uses a Unix symlink
fn named_backups_resolve_only_inside_the_backups_folder() {
    let e = env();
    e.chapter("Alpha", "words");
    let dir = backups_dir(&e.data);
    std::fs::create_dir_all(&dir).unwrap();
    create_backup(&e.conn, &e.data, &dir.join("auto-20260101T000000Z.zip"), "auto").unwrap();
    let named = |n: &str| BackupRef::Named { name: n.into() };
    assert!(resolve_ref(&e.data, &named("auto-20260101T000000Z.zip")).is_ok());
    for bad in ["../auto-20260101T000000Z.zip", "/etc/passwd", "auto-20260101T000000Z.zip/../x.zip", "good.zip", "auto-2026.zip", "auto-20260101T000000Z.zip.zip", "", "sub/auto-20260101T000000Z.zip", "auto-20260101T000000Z-x.zip"] {
        assert!(resolve_ref(&e.data, &named(bad)).is_err(), "{bad}");
    }
    assert!(matches!(resolve_ref(&e.data, &named("auto-20260102T000000Z.zip")), Err(DbError::NotFound(_))));
    // a symlink in the folder pointing elsewhere is refused
    #[cfg(unix)]
    {
        let outside = e.t.0.join("outside.zip");
        std::fs::copy(dir.join("auto-20260101T000000Z.zip"), &outside).unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("auto-20260102T000000Z.zip")).unwrap();
        assert!(resolve_ref(&e.data, &named("auto-20260102T000000Z.zip")).is_err());
    }
    // picked files must be absolute .zip paths
    let file = |p: &str| BackupRef::File { path: p.into() };
    assert!(resolve_ref(&e.data, &file("relative.zip")).is_err());
    assert!(resolve_ref(&e.data, &file("/tmp/x.txt")).is_err());
    assert!(resolve_ref(&e.data, &file("/tmp/../etc/x.zip")).is_err());
}

#[test]
fn inspect_describes_a_backup_and_changes_nothing() {
    let e = env();
    e.chapter("Alpha", "one two");
    let zip = e.dest("snap.zip");
    create_backup(&e.conn, &e.data, &zip, "manual").unwrap();
    e.chapter("Beta", "three four five");
    let p = inspect_backup(&e.conn, &e.data, &e.file_ref(&zip)).unwrap();
    assert_eq!((p.manifest.counts.chapters, p.manifest.counts.words), (1, 2));
    assert_eq!((p.current.chapters, p.current.words), (2, 5));
    assert_eq!(p.file_name, "snap.zip");
    untouched(&e, &["Alpha", "Beta"], 0);
}

#[test]
fn destination_for_manual_backups_is_checked() {
    let e = env();
    assert!(check_zip_dest(&e.dest("a.zip")).is_ok() && check_zip_dest(&e.dest("A.ZIP")).is_ok());
    assert!(check_zip_dest(Path::new("a.zip")).is_err());
    assert!(check_zip_dest(&e.dest("a.txt")).is_err());
    assert!(check_zip_dest(&e.dest(".zip")).is_err());
    assert!(check_zip_dest(&e.t.0.join("nope").join("a.zip")).is_err());
    std::fs::create_dir(e.dest("dir.zip")).unwrap();
    assert!(check_zip_dest(&e.dest("dir.zip")).is_err());
    assert!(create_manual_backup(&e.conn, &e.data, &e.dest("x.txt")).is_err());
}

#[test]
fn stale_scratch_files_are_cleaned_up() {
    let e = env();
    std::fs::create_dir_all(e.data.join("tmp-restore-abc/assets")).unwrap();
    std::fs::create_dir_all(e.data.join("tmp-old-assets-abc")).unwrap();
    std::fs::create_dir_all(backups_dir(&e.data)).unwrap();
    std::fs::write(backups_dir(&e.data).join(".auto-x.zip.1.tmp"), b"x").unwrap();
    std::fs::write(backups_dir(&e.data).join("auto-20260101T000000Z.zip"), b"x").unwrap();
    cleanup_stale(&e.data);
    assert!(!e.data.join("tmp-restore-abc").exists() && !e.data.join("tmp-old-assets-abc").exists());
    assert!(!backups_dir(&e.data).join(".auto-x.zip.1.tmp").exists());
    assert!(backups_dir(&e.data).join("auto-20260101T000000Z.zip").exists());
    assert!(e.data.join("assets").is_dir() && e.data.join("inkally.db").is_file());
}

#[test]
fn restore_round_trip_includes_calendars_events_and_life_dates() {
    use crate::calendar::Date;
    use crate::commands::entries::{create_entry, get_entry};
    use crate::commands::timeline::*;
    let mut e = env();
    let aria = create_entry(&e.conn, &e.world_id, "character", "Aria").unwrap().summary.id;
    let fight = create_entry(&e.conn, &e.world_id, "event", "The Fight").unwrap().summary.id;
    let ch = e.chapter("One", "text");
    let cal = ensure_default_calendar(&e.conn, &e.world_id).unwrap();
    let mut input = TimelineEventInput { title: "Battle".into(), start: Date { era: Some("ce".into()), year: 1200, month: Some(3), day: None }, ..Default::default() };
    input.entry_id = Some(fight.clone());
    input.chapter_id = Some(ch.clone());
    input.participant_ids = vec![aria.clone()];
    let event = create_timeline_event(&e.conn, &e.world_id, input).unwrap();
    set_life_dates(&e.conn, &aria, None, Some(Date::year(1180)), None).unwrap();
    let zip = e.dest("tl.zip");
    let info = create_backup(&e.conn, &e.data, &zip, "manual").unwrap();
    assert_eq!(info.manifest.schema_version as usize, MIGRATIONS.len());
    let fp = content_fingerprint(&e.conn).unwrap();

    // Wreck the timeline, then restore.
    delete_timeline_event(&e.conn, &event.id).unwrap();
    set_life_dates(&e.conn, &aria, None, None, None).unwrap();
    e.conn.execute("UPDATE calendars SET name='Changed'", []).unwrap();
    assert_ne!(content_fingerprint(&e.conn).unwrap(), fp);
    e.restore(&zip).unwrap();

    assert_eq!(content_fingerprint(&e.conn).unwrap(), fp, "every row of every table, new ones included, is back");
    let t = list_timeline(&e.conn, &e.world_id, None, None).unwrap();
    assert_eq!(t.len(), 1);
    assert_eq!((t[0].label.as_str(), t[0].chapter_id.as_deref()), ("March 1200 CE", Some(ch.as_str())));
    assert_eq!(t[0].participants[0].id, aria);
    assert_eq!(t[0].entry.as_ref().unwrap().id, fight);
    assert_eq!(get_life_dates(&e.conn, &aria).unwrap().born.unwrap().calendar_id, cal.id);
    assert_eq!(get_entry(&e.conn, &aria).unwrap().fields["_born"]["year"], 1180);
    assert_eq!(list_calendars(&e.conn, &e.world_id).unwrap()[0].name, "Gregorian-like");
    assert_eq!(e.conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
}

#[test]
fn restore_round_trip_includes_boards_items_and_connectors() {
    use crate::commands::boards::*;
    use crate::commands::entries::create_entry;
    let mut e = env();
    let aria = create_entry(&e.conn, &e.world_id, "character", "Aria").unwrap().summary.id;
    let (asset_id, _) = e.asset(7);
    let b = create_board(&e.conn, &e.world_id, "Moods").unwrap();
    let note = create_item(&e.conn, &b.id, BoardItemInput { kind: "note".into(), x: -40.5, y: 12.0, width: None, height: None, text: Some("rain\nat dusk".into()), color: Some("blue".into()), entry_id: None, asset_id: None }).unwrap();
    let card = create_item(&e.conn, &b.id, BoardItemInput { kind: "entry".into(), x: 300.0, y: 0.0, width: None, height: None, text: None, color: None, entry_id: Some(aria.clone()), asset_id: None }).unwrap();
    create_item(&e.conn, &b.id, BoardItemInput { kind: "image".into(), x: 0.0, y: 300.0, width: None, height: None, text: None, color: None, entry_id: None, asset_id: Some(asset_id) }).unwrap();
    create_link(&e.conn, &b.id, &note.id, &card.id, Some("dreams of".into())).unwrap();
    update_board(&e.conn, &b.id, BoardUpdate { view_zoom: Some(2.0), view_cx: Some(10.0), ..Default::default() }).unwrap();
    let before = get_board(&e.conn, &b.id).unwrap();
    let zip = e.dest("boards.zip");
    create_backup(&e.conn, &e.data, &zip, "manual").unwrap();
    let fp = content_fingerprint(&e.conn).unwrap();

    delete_board(&e.conn, &b.id).unwrap();
    create_board(&e.conn, &e.world_id, "Junk").unwrap();
    assert_ne!(content_fingerprint(&e.conn).unwrap(), fp);
    e.restore(&zip).unwrap();

    assert_eq!(content_fingerprint(&e.conn).unwrap(), fp);
    assert_eq!(get_board(&e.conn, &b.id).unwrap(), before, "items, order, colours, connector label and view are all back");
    assert_eq!(list_boards(&e.conn, &e.world_id).unwrap().len(), 1);
}

#[test]
fn restore_round_trip_includes_per_book_entry_states() {
    use crate::commands::book_states::*;
    use crate::commands::books::create_book;
    use crate::commands::entries::create_entry;
    let mut e = env();
    let b2 = create_book(&e.conn, &e.world_id, "Book Two", None, None).unwrap();
    let aria = create_entry(&e.conn, &e.world_id, "character", "Aria").unwrap().summary.id;
    upsert_book_state(&e.conn, &aria, &e.book_id, Some("protagonist".into()), Some("A scribe\nwith ink-stained hands.".into()), Some("alive".into())).unwrap();
    upsert_book_state(&e.conn, &aria, &b2.book_id, Some("cameo".into()), None, Some("missing".into())).unwrap();
    let before = list_entry_states(&e.conn, &aria).unwrap();
    let zip = e.dest("states.zip");
    create_backup(&e.conn, &e.data, &zip, "manual").unwrap();
    let fp = content_fingerprint(&e.conn).unwrap();

    delete_book_state(&e.conn, &aria, &e.book_id).unwrap();
    upsert_book_state(&e.conn, &aria, &b2.book_id, Some("changed".into()), None, None).unwrap();
    assert_ne!(content_fingerprint(&e.conn).unwrap(), fp);
    e.restore(&zip).unwrap();

    assert_eq!(content_fingerprint(&e.conn).unwrap(), fp);
    assert_eq!(list_entry_states(&e.conn, &aria).unwrap(), before);
    assert_eq!(series_bible(&e.conn, &e.world_id).unwrap().rows[0].cells.len(), 2);
    assert_eq!(e.conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
}

#[test]
fn a_version_2_backup_still_restores_and_is_upgraded() {
    let mut e = env();
    e.chapter("Current", "x");
    // A database exactly as the previous release wrote it: only migrations 1 and 2, one chapter, free-text born.
    let old = e.t.0.join("old.db");
    {
        let c = Connection::open(&old).unwrap();
        c.pragma_update(None, "foreign_keys", "ON").unwrap();
        crate::db::migrate_to(&c, 2).unwrap();
        c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES (?1,'Old World','t','t')", [&e.world_id]).unwrap();
        c.execute("INSERT INTO books (id, world_id, title, created_at, updated_at) VALUES (?1,?2,'Old Book','t','t')", [&e.book_id, &e.world_id]).unwrap();
        c.execute("INSERT INTO book_styles (book_id, config, updated_at) VALUES (?1,'{}','t')", [&e.book_id]).unwrap();
        c.execute("INSERT INTO chapters (id, book_id, position, title, created_at, updated_at) VALUES ('oc',?1,1,'Old chapter','t','t')", [&e.book_id]).unwrap();
        c.execute(
            "INSERT INTO entries (id, world_id, type, name, slug, fields, created_at, updated_at) VALUES ('oe',?1,'character','Elder','elder','{\"born\":\"long ago\"}','t','t')",
            [&e.world_id],
        )
        .unwrap();
        c.pragma_update(None, "journal_mode", "DELETE").unwrap();
        assert_eq!(c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
    }
    let bytes = std::fs::read(&old).unwrap();
    let p = tampered(&e, "v2.zip", |en| {
        en.iter_mut().find(|(n, _)| n == "inkally.db").unwrap().1 = bytes.clone();
        set_manifest(en, |m| m["schema_version"] = json!(2));
    });
    let before = e.titles();
    assert_eq!(before, ["Current"]);
    e.restore(&p).unwrap();
    assert_eq!(e.titles(), ["Old chapter"]);
    assert_eq!(e.conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize, MIGRATIONS.len());
    assert_eq!(e.conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
    // The new tables exist and work on the restored data; the free text survived.
    let cal = crate::commands::timeline::ensure_default_calendar(&e.conn, &e.world_id).unwrap();
    assert!(cal.is_default);
    let fields: String = e.conn.query_row("SELECT fields FROM entries WHERE id='oe'", [], |r| r.get(0)).unwrap();
    assert!(fields.contains("long ago"));
    // And inspect (no restore) accepts it too.
    assert_eq!(inspect_backup(&e.conn, &e.data, &e.file_ref(&p)).unwrap().manifest.schema_version, 2);
}

#[test]
fn restore_round_trip_keeps_several_books_their_order_and_the_active_book() {
    use crate::commands::books::{active_book, create_book, delete_book, list_books, reorder_books, set_active_book};
    let mut e = env();
    e.chapter("Alpha", "first book text");
    let b2 = create_book(&e.conn, &e.world_id, "Second", Some("Sub".into()), None).unwrap();
    let b3 = create_book(&e.conn, &e.world_id, "Third", None, Some("Me".into())).unwrap();
    for (b, t) in [(&b2.book_id, "Beta"), (&b3.book_id, "Gamma")] {
        let ch = create_chapter(&e.conn, b, "chapter", Some("1".into()), t, None).unwrap();
        let doc = json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":t}]}]});
        save_chapter_content(&e.conn, &ch.id, &doc.to_string(), 300).unwrap();
    }
    reorder_books(&e.conn, &e.world_id, &[b3.book_id.clone(), e.book_id.clone(), b2.book_id.clone()]).unwrap();
    set_active_book(&e.conn, &b2.book_id).unwrap();
    let world = e.world_id.clone();
    let summary = move |c: &Connection| list_books(c, &world).unwrap().into_iter().map(|b| (b.title, b.series_order, b.chapter_count, b.word_count)).collect::<Vec<_>>();
    let expected = summary(&e.conn);
    assert_eq!(expected.iter().map(|b| b.0.as_str()).collect::<Vec<_>>(), ["Third", "Untitled Book", "Second"]);
    let zip = e.dest("books.zip");
    let info = create_backup(&e.conn, &e.data, &zip, "manual").unwrap();
    assert_eq!(info.manifest.counts.chapters, 3);

    // wreck the book list, then restore
    delete_book(&e.conn, &b3.book_id, true).unwrap();
    create_book(&e.conn, &e.world_id, "Extra", None, None).unwrap();
    set_active_book(&e.conn, &e.book_id).unwrap();
    assert_ne!(summary(&e.conn), expected);
    e.restore(&zip).unwrap();
    assert_eq!(summary(&e.conn), expected, "books, order and totals come back");
    assert_eq!(active_book(&e.conn).unwrap().book_id, b2.book_id, "the active book is part of the backup");
    assert_eq!(get_chapter(&e.conn, &list_chapters(&e.conn, &b3.book_id).unwrap()[0].id).unwrap().book_id, b3.book_id);
    let mut fk = e.conn.prepare("PRAGMA foreign_key_check").unwrap();
    assert_eq!(fk.query_map([], |_| Ok(())).unwrap().count(), 0);
}
