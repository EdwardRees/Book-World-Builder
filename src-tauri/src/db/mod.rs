use rusqlite::Connection;
use std::path::Path;

pub const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_init", include_str!("migrations/0001_init.sql")),
    ("0002_wiki", include_str!("migrations/0002_wiki.sql")),
    ("0003_timeline", include_str!("migrations/0003_timeline.sql")),
    ("0004_boards", include_str!("migrations/0004_boards.sql")),
    ("0005_book_states", include_str!("migrations/0005_book_states.sql")),
    ("0006_book_styles", include_str!("migrations/0006_book_styles.sql")),
    ("0007_knowledge", include_str!("migrations/0007_knowledge.sql")),
    ("0008_view_layouts", include_str!("migrations/0008_view_layouts.sql")),
    ("0009_board_link_direction", include_str!("migrations/0009_board_link_direction.sql")),
    ("0010_book_cover", include_str!("migrations/0010_book_cover.sql")),
    ("0011_facts_fts", include_str!("migrations/0011_facts_fts.sql")),
    ("0012_asset_blobs", include_str!("migrations/0012_asset_blobs.sql")),
    ("0013_app_themes", include_str!("migrations/0013_app_themes.sql")),
    ("0014_entry_order", include_str!("migrations/0014_entry_order.sql")),
    ("0015_sibling_links", include_str!("migrations/0015_sibling_links.sql")),
    ("0016_entry_groups", include_str!("migrations/0016_entry_groups.sql")),
    ("0017_series", include_str!("migrations/0017_series.sql")),
    ("0018_board_item_pinned", include_str!("migrations/0018_board_item_pinned.sql")),
    ("0019_world_sync", include_str!("migrations/0019_world_sync.sql")),
];

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("not found: {0}")]
    NotFound(String),
}

impl serde::Serialize for DbError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type DbResult<T> = Result<T, DbError>;

pub fn now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub fn open(path: &Path) -> DbResult<Connection> {
    let conn = Connection::open(path)?;
    configure(&conn)?;
    migrate(&conn)?;
    Ok(conn)
}

#[allow(dead_code)] // the web build opens its own in-memory connection; desktop uses this only in tests
pub fn open_in_memory() -> DbResult<Connection> {
    let conn = Connection::open_in_memory()?;
    configure(&conn)?;
    migrate(&conn)?;
    Ok(conn)
}

pub(crate) fn configure(conn: &Connection) -> DbResult<()> {
    conn.pragma_update(None, "foreign_keys", "ON")?;
    // The browser's SQLite has no WAL (it answers `memory`), so only the desktop build asks for it.
    #[cfg(not(target_family = "wasm"))]
    conn.pragma_update(None, "journal_mode", "WAL")?;
    Ok(())
}

/// A migrated in-memory connection from `bytes` (a database file; empty means a new database). Anything that is not
/// a SQLite database is rejected with a message fit to show. Used by the web build (open from bytes, restore).
#[cfg_attr(not(feature = "web"), allow(dead_code))]
pub fn connection_from_bytes(bytes: &[u8]) -> Result<Connection, String> {
    let mut conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
    if !bytes.is_empty() {
        let bad = |e: rusqlite::Error| format!("That file is not a InkAlly database: {e}");
        conn.deserialize_read_exact(rusqlite::MAIN_DB, bytes, bytes.len(), false).map_err(bad)?;
        // `deserialize` accepts any bytes; reading the schema is what shows whether they are a database.
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0)).map_err(bad)?;
    }
    configure(&conn).map_err(|e| e.to_string())?;
    migrate(&conn).map_err(|e| e.to_string())?;
    Ok(conn)
}

/// Replaces everything in `dst` with the contents of `src` in one SQLite backup step, so a failure leaves `dst` as it was.
#[cfg_attr(not(feature = "web"), allow(dead_code))]
pub fn replace_contents(src: &Connection, dst: &mut Connection) -> Result<(), String> {
    let backup = rusqlite::backup::Backup::new(src, dst).map_err(|e| e.to_string())?;
    match backup.step(-1).map_err(|e| e.to_string())? {
        rusqlite::backup::StepResult::Done => Ok(()),
        _ => Err("The database is busy; nothing was changed. Please try again.".to_string()),
    }
}

/// Applies pending migrations, tracked with `PRAGMA user_version`.
pub fn migrate(conn: &Connection) -> DbResult<()> {
    migrate_to(conn, MIGRATIONS.len())
}

/// Applies pending migrations up to and including the first `target` ones (tests use this to build an old database).
pub(crate) fn migrate_to(conn: &Connection, target: usize) -> DbResult<()> {
    let current = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
    for (i, (name, sql)) in MIGRATIONS.iter().enumerate().take(target).skip(current) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        if *name == "0002_wiki" {
            // Existing entries have bodies but no derived text or link index yet.
            crate::commands::links::backfill_after_wiki_migration(&tx)?;
        }
        if *name == "0015_sibling_links" {
            // Siblings used to be computed from shared parents; store them so existing trees look the same.
            crate::commands::family::seed_sibling_links(&tx)?;
        }
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn migrations_apply_and_are_idempotent() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        let n: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='chapters'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v as usize, MIGRATIONS.len());
    }

    /// A database as the previous release left it (version 2), with a character whose free-text born/died must survive.
    pub(crate) fn v2_database_with_data() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        configure(&conn).unwrap();
        migrate_to(&conn, 2).unwrap();
        conn.execute_batch(
            "INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','My World','t','t');
             INSERT INTO books (id, world_id, title, created_at, updated_at) VALUES ('b','w','Book','t','t');
             INSERT INTO chapters (id, book_id, position, title, created_at, updated_at) VALUES ('c','b',1,'One','t','t');
             INSERT INTO entries (id, world_id, type, name, slug, fields, created_at, updated_at)
               VALUES ('e','w','character','Aria','aria','{\"born\":\"Year 5 of the Reach\",\"died\":\"Year 80\",\"role\":\"Queen\"}','t','t');",
        )
        .unwrap();
        conn
    }

    #[test]
    fn bytes_of_an_old_database_open_migrate_and_keep_their_data() {
        let mut old = v2_database_with_data();
        let bytes = old.serialize(rusqlite::MAIN_DB).unwrap().to_vec();
        let conn = connection_from_bytes(&bytes).unwrap();
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize, MIGRATIONS.len());
        let name: String = conn.query_row("SELECT name FROM entries WHERE id='e'", [], |r| r.get(0)).unwrap();
        assert_eq!(name, "Aria");
        assert_eq!(connection_from_bytes(&[]).unwrap().query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize, MIGRATIONS.len());
    }

    #[test]
    fn bytes_that_are_not_a_database_are_rejected() {
        let err = connection_from_bytes(b"this is definitely not a sqlite database file, just some text padding it out").unwrap_err();
        assert!(err.contains("not a InkAlly database"), "{err}");
    }

    #[test]
    fn replace_contents_swaps_a_file_database_for_the_source() {
        let dir = std::env::temp_dir().join(format!("wf-replace-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("live.db");
        let mut live = open(&path).unwrap();
        live.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('mine','Mine','t','t')", []).unwrap();
        let mut old = v2_database_with_data();
        let src = connection_from_bytes(&old.serialize(rusqlite::MAIN_DB).unwrap()).unwrap();
        replace_contents(&src, &mut live).unwrap();
        let names: Vec<String> = live.prepare("SELECT name FROM worlds ORDER BY name").unwrap().query_map([], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect();
        assert_eq!(names, vec!["My World".to_string()]);
        assert_eq!(live.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize, MIGRATIONS.len());
        drop(live);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Manual check against a COPY of a real database: `WF_SANITY_DB=/path/copy.db cargo test real_database -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_database_copy_migrates_with_a_clean_integrity_check() {
        let Ok(path) = std::env::var("WF_SANITY_DB") else { return };
        let count = |c: &Connection, t: &str| c.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).unwrap();
        let conn = Connection::open(&path).unwrap();
        let v0: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        let before = (count(&conn, "entries"), count(&conn, "chapters"), count(&conn, "worlds"));
        open(std::path::Path::new(&path)).map(drop).unwrap();
        let v1: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        let after = (count(&conn, "entries"), count(&conn, "chapters"), count(&conn, "worlds"));
        let check: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
        println!("user_version {v0} -> {v1}; (entries, chapters, worlds) {before:?} -> {after:?}; integrity_check {check}");
        assert_eq!((v1 as usize, check.as_str(), before), (MIGRATIONS.len(), "ok", after));
    }

    #[test]
    fn migration_0003_applies_to_a_v2_database_and_keeps_every_row() {
        let conn = v2_database_with_data();
        let has = |t: &str| -> bool {
            conn.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1", [t], |r| r.get::<_, i64>(0)).unwrap() == 1
        };
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
        assert!(!has("calendars") && !has("timeline_events"));
        let snapshot = |c: &Connection| -> Vec<String> {
            ["SELECT id||name||slug||fields||body||created_at FROM entries", "SELECT id||book_id||position||title FROM chapters", "SELECT id||name FROM worlds"]
                .iter()
                .flat_map(|q| c.prepare(q).unwrap().query_map([], |r| r.get::<_, String>(0)).unwrap().map(|x| x.unwrap()).collect::<Vec<_>>())
                .collect()
        };
        let before = snapshot(&conn);
        assert_eq!(before.len(), 3);

        migrate(&conn).unwrap();
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize, MIGRATIONS.len());
        assert!(has("calendars") && has("timeline_events") && has("timeline_event_participants"));
        assert_eq!(snapshot(&conn), before, "existing data is untouched");
        assert_eq!(conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
        assert_eq!(conn.prepare("PRAGMA foreign_key_check").unwrap().query_map([], |_| Ok(())).unwrap().count(), 0);
        let fields: String = conn.query_row("SELECT fields FROM entries WHERE id='e'", [], |r| r.get(0)).unwrap();
        assert!(fields.contains("Year 5 of the Reach"));

        // The new tables work with the old data, and running again changes nothing.
        let cal = crate::commands::timeline::ensure_default_calendar(&conn, "w").unwrap();
        assert!(cal.is_default);
        migrate(&conn).unwrap();
        assert_eq!(conn.query_row("SELECT count(*) FROM calendars", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        // A world delete cascades through the new tables.
        conn.execute("DELETE FROM worlds WHERE id='w'", []).unwrap();
        assert_eq!(conn.query_row("SELECT count(*) FROM calendars", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    /// A database as the previous release left it (version 3): the v2 data plus a calendar, a timeline event and a
    /// structured birth date.
    pub(crate) fn v3_database_with_data() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        configure(&conn).unwrap();
        migrate_to(&conn, 3).unwrap();
        conn.execute_batch(
            "INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','My World','t','t');
             INSERT INTO books (id, world_id, title, created_at, updated_at) VALUES ('b','w','Book','t','t');
             INSERT INTO chapters (id, book_id, position, title, created_at, updated_at) VALUES ('c','b',1,'One','t','t');
             INSERT INTO entries (id, world_id, type, name, slug, fields, created_at, updated_at)
               VALUES ('e','w','character','Aria','aria','{\"role\":\"Queen\"}','t','t');
             INSERT INTO calendars (id, world_id, name, months, is_default, created_at, updated_at)
               VALUES ('cal','w','Reach','[{\"name\":\"Frost\",\"days\":30}]',1,'t','t');
             INSERT INTO timeline_events (id, world_id, calendar_id, title, start_year, created_at, updated_at)
               VALUES ('ev','w','cal','Coronation',30,'t','t');",
        )
        .unwrap();
        conn
    }

    #[test]
    fn migration_0004_applies_to_a_v3_database_and_keeps_every_row() {
        let conn = v3_database_with_data();
        let has = |t: &str| -> bool {
            conn.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1", [t], |r| r.get::<_, i64>(0)).unwrap() == 1
        };
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 3);
        assert!(!has("boards") && !has("board_items") && !has("board_links"));
        let snapshot = |c: &Connection| -> Vec<String> {
            [
                "SELECT id||name||slug||fields||body||created_at FROM entries",
                "SELECT id||book_id||position||title FROM chapters",
                "SELECT id||name FROM worlds",
                "SELECT id||name||months FROM calendars",
                "SELECT id||title||start_year FROM timeline_events",
            ]
            .iter()
            .flat_map(|q| c.prepare(q).unwrap().query_map([], |r| r.get::<_, String>(0)).unwrap().map(|x| x.unwrap()).collect::<Vec<_>>())
            .collect()
        };
        let before = snapshot(&conn);
        assert_eq!(before.len(), 5);

        migrate_to(&conn, 4).unwrap();
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 4);
        assert!(has("boards") && has("board_items") && has("board_links"));
        assert_eq!(snapshot(&conn), before, "existing data is untouched");
        assert_eq!(conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
        assert_eq!(conn.prepare("PRAGMA foreign_key_check").unwrap().query_map([], |_| Ok(())).unwrap().count(), 0);

        // The new tables work with the old data (the board code targets the latest schema, so bring it up to date first), and running again changes nothing.
        migrate(&conn).unwrap();
        let b = crate::commands::boards::create_board(&conn, "w", "Ideas").unwrap();
        let item = crate::commands::boards::create_item(
            &conn,
            &b.id,
            crate::commands::boards::BoardItemInput { kind: "entry".into(), x: 0.0, y: 0.0, width: None, height: None, text: None, color: None, entry_id: Some("e".into()), asset_id: None },
        )
        .unwrap();
        assert_eq!(item.entry_name.as_deref(), Some("Aria"));
        migrate(&conn).unwrap();
        assert_eq!(conn.query_row("SELECT count(*) FROM board_items", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        conn.execute("DELETE FROM worlds WHERE id='w'", []).unwrap();
        assert_eq!(conn.query_row("SELECT count(*) FROM boards", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    /// A database as the previous release left it (version 4): v3 data plus a second book, a board, and a chapter mention.
    pub(crate) fn v4_database_with_data() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        configure(&conn).unwrap();
        migrate_to(&conn, 4).unwrap();
        conn.execute_batch(
            "INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','My World','t','t');
             INSERT INTO books (id, world_id, title, series_order, created_at, updated_at) VALUES ('b','w','Book',1,'t','t');
             INSERT INTO books (id, world_id, title, series_order, created_at, updated_at) VALUES ('b2','w','Book Two',2,'t','t');
             INSERT INTO chapters (id, book_id, position, title, created_at, updated_at) VALUES ('c','b',1,'One','t','t');
             INSERT INTO entries (id, world_id, type, name, slug, fields, body_text, created_at, updated_at)
               VALUES ('e','w','character','Aria','aria','{\"role\":\"Queen\"}','She rules.','t','t');
             INSERT INTO mentions (chapter_id, entry_id, mention_count) VALUES ('c','e',3);
             INSERT INTO boards (id, world_id, name, created_at, updated_at) VALUES ('bd','w','Ideas','t','t');",
        )
        .unwrap();
        conn
    }

    #[test]
    fn migration_0009_adds_connector_arrowheads_and_keeps_every_connector_as_a_plain_line() {
        let conn = Connection::open_in_memory().unwrap();
        configure(&conn).unwrap();
        migrate_to(&conn, 8).unwrap();
        let columns = |c: &Connection| -> Vec<String> {
            c.prepare("SELECT name FROM pragma_table_info('board_links')").unwrap().query_map([], |r| r.get::<_, String>(0)).unwrap().map(|x| x.unwrap()).collect()
        };
        assert!(!columns(&conn).contains(&"direction".to_string()));
        conn.execute_batch(
            "INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','World','t','t');
             INSERT INTO boards (id, world_id, name, created_at, updated_at) VALUES ('bd','w','Ideas','t','t');
             INSERT INTO board_items (id, board_id, kind, x, y, width, height, created_at, updated_at) VALUES ('i1','bd','note',0,0,50,50,'t','t');
             INSERT INTO board_items (id, board_id, kind, x, y, width, height, created_at, updated_at) VALUES ('i2','bd','note',9,9,50,50,'t','t');
             INSERT INTO board_items (id, board_id, kind, x, y, width, height, created_at, updated_at) VALUES ('i3','bd','note',5,5,50,50,'t','t');
             INSERT INTO board_links (id, board_id, from_item_id, to_item_id, label, created_at) VALUES ('l1','bd','i1','i2','rivals','t');
             INSERT INTO board_links (id, board_id, from_item_id, to_item_id, label, created_at) VALUES ('l2','bd','i2','i3',NULL,'t');",
        )
        .unwrap();
        let snapshot = |c: &Connection| -> Vec<String> {
            c.prepare("SELECT id||'|'||board_id||'|'||from_item_id||'|'||to_item_id||'|'||coalesce(label,'-')||'|'||created_at FROM board_links ORDER BY id")
                .unwrap()
                .query_map([], |r| r.get::<_, String>(0))
                .unwrap()
                .map(|x| x.unwrap())
                .collect()
        };
        let before = snapshot(&conn);
        assert_eq!(before.len(), 2);

        migrate(&conn).unwrap();
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize, MIGRATIONS.len());
        assert!(MIGRATIONS.len() >= 11);
        assert!(columns(&conn).contains(&"direction".to_string()));
        assert_eq!(snapshot(&conn), before, "existing connectors are untouched");
        let dirs: Vec<String> = conn.prepare("SELECT direction FROM board_links ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect();
        assert_eq!(dirs, ["none", "none"], "every old connector is a plain line");
        assert_eq!(conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
        assert_eq!(conn.prepare("PRAGMA foreign_key_check").unwrap().query_map([], |_| Ok(())).unwrap().count(), 0);

        // The column is checked, the old connectors can be given arrowheads, and running again changes nothing.
        assert!(conn.execute("UPDATE board_links SET direction='sideways' WHERE id='l1'", []).is_err());
        let l = crate::commands::boards::set_link_direction(&conn, "l1", "forward").unwrap();
        assert_eq!((l.direction.as_str(), l.label.as_deref()), ("forward", Some("rivals")));
        migrate(&conn).unwrap();
        assert_eq!(conn.query_row("SELECT direction FROM board_links WHERE id='l1'", [], |r| r.get::<_, String>(0)).unwrap(), "forward");
        // Cascades still work with the new column.
        conn.execute("DELETE FROM board_items WHERE id='i2'", []).unwrap();
        assert_eq!(conn.query_row("SELECT count(*) FROM board_links", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn migration_0005_applies_to_a_v4_database_and_keeps_every_row() {
        let conn = v4_database_with_data();
        let has = |t: &str| -> bool {
            conn.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1", [t], |r| r.get::<_, i64>(0)).unwrap() == 1
        };
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 4);
        assert!(!has("entry_book_states"));
        let snapshot = |c: &Connection| -> Vec<String> {
            [
                "SELECT id||name||slug||fields||body||body_text||created_at FROM entries",
                "SELECT id||book_id||position||title FROM chapters",
                "SELECT id||title||series_order FROM books",
                "SELECT chapter_id||entry_id||mention_count FROM mentions",
                "SELECT id||name FROM boards",
            ]
            .iter()
            .flat_map(|q| c.prepare(q).unwrap().query_map([], |r| r.get::<_, String>(0)).unwrap().map(|x| x.unwrap()).collect::<Vec<_>>())
            .collect()
        };
        let before = snapshot(&conn);
        assert_eq!(before.len(), 6);

        migrate(&conn).unwrap();
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize, MIGRATIONS.len());
        assert!(MIGRATIONS.len() >= 11);
        assert!(has("facts") && has("fact_knowledge") && has("view_layouts"));
        assert!(has("entry_book_states"));
        assert_eq!(snapshot(&conn), before, "existing data is untouched");
        assert_eq!(conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
        assert_eq!(conn.prepare("PRAGMA foreign_key_check").unwrap().query_map([], |_| Ok(())).unwrap().count(), 0);

        // The new table works with the old data, and running again changes nothing.
        let s = crate::commands::book_states::upsert_book_state(&conn, "e", "b2", Some("protagonist".into()), Some("Exiled.".into()), None).unwrap();
        assert_eq!(s.book_title, "Book Two");
        migrate(&conn).unwrap();
        assert_eq!(conn.query_row("SELECT count(*) FROM entry_book_states", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        conn.execute("DELETE FROM worlds WHERE id='w'", []).unwrap();
        assert_eq!(conn.query_row("SELECT count(*) FROM entry_book_states", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn migration_0010_adds_a_nullable_book_cover_and_keeps_every_book() {
        let conn = Connection::open_in_memory().unwrap();
        configure(&conn).unwrap();
        migrate_to(&conn, 9).unwrap();
        let has_col = |c: &Connection| c.query_row("SELECT count(*) FROM pragma_table_info('books') WHERE name='cover_asset_id'", [], |r| r.get::<_, i64>(0)).unwrap() == 1;
        assert!(!has_col(&conn));
        conn.execute_batch(
            "INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','World','t','t');
             INSERT INTO books (id, world_id, title, series_order, created_at, updated_at) VALUES ('b1','w','One',1,'t','t');
             INSERT INTO books (id, world_id, title, series_order, created_at, updated_at) VALUES ('b2','w','Two',2,'t','t');
             INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, alt_text, created_at) VALUES ('a','w','assets/a.png','a.png','image/png',1,'h','','t');",
        )
        .unwrap();
        migrate(&conn).unwrap();
        assert!(has_col(&conn));
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize, MIGRATIONS.len());
        assert_eq!(conn.query_row("SELECT count(*) FROM books WHERE cover_asset_id IS NULL", [], |r| r.get::<_, i64>(0)).unwrap(), 2, "no book has a cover yet");
        assert_eq!(conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
        assert_eq!(conn.prepare("PRAGMA foreign_key_check").unwrap().query_map([], |_| Ok(())).unwrap().count(), 0);
        // The foreign key is enforced, and deleting the asset clears the cover but keeps the book.
        assert!(conn.execute("UPDATE books SET cover_asset_id='nope' WHERE id='b1'", []).is_err());
        conn.execute("UPDATE books SET cover_asset_id='a' WHERE id='b1'", []).unwrap();
        conn.execute("DELETE FROM assets WHERE id='a'", []).unwrap();
        assert_eq!(conn.query_row("SELECT cover_asset_id IS NULL FROM books WHERE id='b1'", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        assert_eq!(conn.query_row("SELECT count(*) FROM books", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
        migrate(&conn).unwrap(); // running again changes nothing
    }

    #[test]
    fn migration_0013_adds_app_themes_and_keeps_existing_data() {
        let conn = Connection::open_in_memory().unwrap();
        configure(&conn).unwrap();
        migrate_to(&conn, 12).unwrap();
        conn.execute_batch("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','World','t','t');").unwrap();
        migrate(&conn).unwrap();
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize, MIGRATIONS.len());
        assert_eq!(conn.query_row("SELECT count(*) FROM worlds", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        conn.execute("INSERT INTO app_themes (id, name, variables) VALUES ('mine','Mine','{}')", []).unwrap();
        assert!(conn.execute("INSERT INTO app_themes (id, name, variables) VALUES ('mine','Again','{}')", []).is_err(), "ids are unique");
        migrate(&conn).unwrap(); // running again changes nothing
    }

    #[test]
    fn migration_0012_adds_asset_blobs_that_follow_their_asset() {
        let conn = Connection::open_in_memory().unwrap();
        configure(&conn).unwrap();
        migrate_to(&conn, 11).unwrap();
        conn.execute_batch(
            "INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','World','t','t');
             INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, alt_text, created_at) VALUES ('a','w','assets/a.png','a.png','image/png',1,'h','','t');",
        )
        .unwrap();
        migrate(&conn).unwrap();
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize, MIGRATIONS.len());
        assert_eq!(conn.query_row("SELECT count(*) FROM assets", [], |r| r.get::<_, i64>(0)).unwrap(), 1, "existing assets are untouched");
        conn.execute("INSERT INTO asset_blobs (asset_id, bytes) VALUES ('a', x'89504e47')", []).unwrap();
        conn.execute("DELETE FROM assets WHERE id='a'", []).unwrap();
        assert_eq!(conn.query_row("SELECT count(*) FROM asset_blobs", [], |r| r.get::<_, i64>(0)).unwrap(), 0, "deleting an asset deletes its bytes");
        migrate(&conn).unwrap(); // running again changes nothing
    }

    #[test]
    fn sibling_seed_runs_when_migrating_an_old_database() {
        let conn = Connection::open_in_memory().unwrap();
        configure(&conn).unwrap();
        migrate_to(&conn, 14).unwrap();
        // A and B share both parents (full); C shares only Mum (half of both).
        conn.execute_batch(
            "INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','World','t','t');
             INSERT INTO entries (id, world_id, type, name, slug, created_at, updated_at) VALUES
               ('em','w','character','Mum','mum','t','t'), ('ed','w','character','Dad','dad','t','t'),
               ('ex','w','character','Ex','ex','t','t'), ('ea','w','character','A','a','t','t'),
               ('eb','w','character','B','b','t','t'), ('ec','w','character','C','c','t','t');
             INSERT INTO family_links (id, parent_id, child_id, kind) VALUES
               ('l1','em','ea','biological'), ('l2','ed','ea','biological'),
               ('l3','em','eb','biological'), ('l4','ed','eb','biological'),
               ('l5','em','ec','biological'), ('l6','ex','ec','biological');",
        )
        .unwrap();
        migrate(&conn).unwrap();
        let rows: Vec<(String, String, String)> = conn
            .prepare("SELECT entry_a_id, entry_b_id, kind FROM sibling_links ORDER BY entry_a_id, entry_b_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let want = |a: &str, b: &str, k: &str| (a.to_string(), b.to_string(), k.to_string());
        assert_eq!(rows, vec![want("ea", "eb", "full"), want("ea", "ec", "half"), want("eb", "ec", "half")]);
        assert_eq!(crate::commands::family::seed_sibling_links(&conn).unwrap(), 0, "running the seed again adds nothing");
        migrate(&conn).unwrap(); // running again changes nothing
        assert_eq!(conn.query_row("SELECT count(*) FROM sibling_links", [], |r| r.get::<_, i64>(0)).unwrap(), 3);
    }

    #[test]
    fn migration_0017_flags_multi_book_worlds() {
        let conn = Connection::open_in_memory().unwrap();
        configure(&conn).unwrap();
        migrate_to(&conn, 16).unwrap();
        conn.execute_batch(
            "INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w1','One','t','t'), ('w2','Two','t','t');
             INSERT INTO books (id, world_id, title, series_order, created_at, updated_at) VALUES
               ('b1','w1','A',1,'t','t'), ('b2','w1','B',2,'t','t'), ('b3','w1','C',3,'t','t'), ('b4','w2','D',1,'t','t');",
        )
        .unwrap();
        let snapshot = |c: &Connection| -> Vec<(String, String, String, String)> {
            c.prepare("SELECT id, name, created_at, updated_at FROM worlds ORDER BY id")
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        let before = snapshot(&conn);
        migrate(&conn).unwrap();
        let flag = |id: &str| conn.query_row("SELECT is_series FROM worlds WHERE id=?1", [id], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(flag("w1"), 1);
        assert_eq!(flag("w2"), 0);
        assert_eq!(snapshot(&conn), before, "no other column changed");
        assert_eq!(conn.query_row("SELECT count(*) FROM books", [], |r| r.get::<_, i64>(0)).unwrap(), 4);
        migrate(&conn).unwrap(); // running again changes nothing
        assert_eq!(flag("w1"), 1);
    }

    #[test]
    fn migration_0016_leaves_existing_entries_ungrouped() {
        let conn = Connection::open_in_memory().unwrap();
        configure(&conn).unwrap();
        migrate_to(&conn, 15).unwrap();
        conn.execute_batch(
            "INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','World','t','t');
             INSERT INTO entries (id, world_id, type, name, slug, created_at, updated_at) VALUES ('e','w','character','Ann','ann','t','t');",
        )
        .unwrap();
        migrate(&conn).unwrap();
        let g: Option<String> = conn.query_row("SELECT group_id FROM entries WHERE id='e'", [], |r| r.get(0)).unwrap();
        assert_eq!(g, None);
        assert_eq!(conn.query_row("SELECT count(*) FROM entry_groups", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }

    #[test]
    fn migration_0011_backfills_existing_facts_and_keeps_the_index_in_step() {
        let conn = Connection::open_in_memory().unwrap();
        configure(&conn).unwrap();
        migrate_to(&conn, 10).unwrap();
        conn.execute_batch(
            "INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','World','t','t');
             INSERT INTO facts (id, world_id, text, created_at, updated_at) VALUES ('f1','w','The ferryman is the lost heir','t','t');
             INSERT INTO facts (id, world_id, text, created_at, updated_at) VALUES ('f2','w','Zoë hides a café','t','t');",
        )
        .unwrap();
        let hits = |c: &Connection, q: &str| -> Vec<String> {
            c.prepare("SELECT fact_id FROM facts_fts WHERE facts_fts MATCH ?1 ORDER BY fact_id").unwrap().query_map([q], |r| r.get::<_, String>(0)).unwrap().map(|x| x.unwrap()).collect()
        };
        migrate(&conn).unwrap();
        assert_eq!(conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap() as usize, MIGRATIONS.len());
        assert_eq!(hits(&conn, "\"heir\"*"), ["f1"], "existing facts are backfilled");
        assert_eq!(hits(&conn, "\"cafe\"*"), ["f2"], "diacritics are folded");
        assert_eq!(conn.query_row("SELECT count(*) FROM facts", [], |r| r.get::<_, i64>(0)).unwrap(), 2, "facts are untouched");
        assert_eq!(conn.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0)).unwrap(), "ok");
        // the triggers: update, insert, delete and a world's cascade
        conn.execute("UPDATE facts SET text='The ferryman is a decoy' WHERE id='f1'", []).unwrap();
        assert!(hits(&conn, "\"heir\"*").is_empty());
        assert_eq!(hits(&conn, "\"decoy\"*"), ["f1"]);
        conn.execute("INSERT INTO facts (id, world_id, text, created_at, updated_at) VALUES ('f3','w','A third secret','t','t')", []).unwrap();
        assert_eq!(hits(&conn, "\"third\"*"), ["f3"]);
        conn.execute("DELETE FROM facts WHERE id='f3'", []).unwrap();
        assert!(hits(&conn, "\"third\"*").is_empty());
        migrate(&conn).unwrap(); // running again changes nothing
        assert_eq!(conn.query_row("SELECT count(*) FROM facts_fts", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
        conn.execute("DELETE FROM worlds WHERE id='w'", []).unwrap();
        assert_eq!(conn.query_row("SELECT count(*) FROM facts_fts", [], |r| r.get::<_, i64>(0)).unwrap(), 0, "a world's cascade removes its index rows");
    }
}
