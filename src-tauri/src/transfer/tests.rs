use super::collect::*;
use super::scope::*;
use crate::commands::books::{create_book, create_standalone_book};
use crate::commands::boards::{create_board, create_item, BoardItemInput};
use crate::commands::chapters::create_chapter;
use crate::commands::entries::create_entry;
use crate::commands::maps::{create_map, create_pin, MapInput, PinInput};
use crate::db::{new_id, now, open_in_memory};
use rusqlite::{params, Connection};
use std::collections::BTreeSet;

fn is_search_table(name: &str) -> bool {
    name.starts_with("sqlite_") || matches!(name, "entries_fts" | "chapters_fts" | "facts_fts") || name.contains("_fts_")
}

fn all_tables(c: &Connection) -> Vec<String> {
    c.prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|r| r.unwrap())
        .filter(|n| !is_search_table(n))
        .collect()
}

#[test]
fn every_table_is_classified() {
    let c = open_in_memory().unwrap();
    for t in all_tables(&c) {
        let owned = OWNED.iter().filter(|o| o.table == t).count();
        let local = LOCAL_ONLY.contains(&t.as_str());
        assert!(owned + usize::from(local) == 1, "table `{t}` must be in exactly one of OWNED or LOCAL_ONLY: add it to transfer/scope.rs");
    }
    for o in OWNED {
        assert!(all_tables(&c).iter().any(|t| t == o.table), "OWNED names a table that does not exist: {}", o.table);
    }
}

#[test]
fn every_where_clause_runs() {
    let c = open_in_memory().unwrap();
    for o in OWNED {
        let sql = format!("SELECT * FROM {} WHERE {}", o.table, o.world_where);
        let mut st = c.prepare(&sql).unwrap_or_else(|e| panic!("{sql}: {e}"));
        st.query(["x"]).unwrap_or_else(|e| panic!("{sql}: {e}")).next().unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    for (table, wh) in BOOK_OWNED {
        let sql = format!("SELECT * FROM {table} WHERE {wh}");
        let mut st = c.prepare(&sql).unwrap_or_else(|e| panic!("{sql}: {e}"));
        st.query(["x"]).unwrap_or_else(|e| panic!("{sql}: {e}")).next().unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
}

#[test]
fn world_sync_survives_deleting_its_world() {
    let c = open_in_memory().unwrap();
    c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','W','t','t')", []).unwrap();
    c.execute("INSERT INTO world_sync (for_world, for_book, fingerprint, synced_at, kind) VALUES ('w','','f','t','export')", []).unwrap();
    c.execute("DELETE FROM worlds WHERE id='w'", []).unwrap();
    let n: i64 = c.query_row("SELECT count(*) FROM world_sync", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
}

// ---------------------------------------------------------------
// A world with two books, shared by the tests of every transfer task
// ---------------------------------------------------------------

pub(super) struct Sample {
    pub world: String,
    pub book_a: String,
    pub book_b: String,
    pub ch_a: String,
    pub ch_b: String,
    pub hero: String,
    pub villain: String,
    pub place: String,
    /// The hero's portrait (used by an entry, so a book file for book A carries it).
    pub portrait: String,
    /// The map's picture (used only by the map, so a book file leaves it out).
    pub map_image: String,
}

fn asset(c: &Connection, world: &str, name: &str, bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let id = new_id();
    let sha: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    c.execute(
        "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, width, height, alt_text, created_at) VALUES (?1,?2,?3,?4,'image/png',?5,?6,1,1,'alt',?7)",
        params![id, world, format!("db/{id}.png"), name, bytes.len() as i64, sha, now()],
    )
    .unwrap();
    c.execute("INSERT INTO asset_blobs (asset_id, bytes) VALUES (?1, ?2)", params![id, bytes]).unwrap();
    id
}

fn wiki_body(entry_id: &str, name: &str) -> String {
    format!(r#"{{"type":"doc","content":[{{"type":"paragraph","content":[{{"type":"wikiLink","attrs":{{"target":"{name}","entryId":"{entry_id}"}}}}]}}]}}"#)
}

pub(super) fn sample_world(c: &Connection) -> Sample {
    let a = create_standalone_book(c, "Book A", None, None).unwrap();
    let world = a.world_id.clone();
    let b = create_book(c, &world, "Book B", None, None).unwrap();
    let ch_a = create_chapter(c, &a.book_id, "chapter", Some("1".into()), "One", None).unwrap().id;
    let ch_b = create_chapter(c, &b.book_id, "chapter", Some("1".into()), "Uno", None).unwrap().id;
    let hero = create_entry(c, &world, "character", "Hero").unwrap().summary.id;
    let villain = create_entry(c, &world, "character", "Villain").unwrap().summary.id;
    let place = create_entry(c, &world, "place", "Castle").unwrap().summary.id;
    let portrait = asset(c, &world, "portrait.png", b"portrait-bytes");
    let map_image = asset(c, &world, "map.png", b"map-bytes");
    c.execute("UPDATE entries SET parent_id=?1, profile_asset_id=?2, body=?3 WHERE id=?4", params![place, portrait, wiki_body(&villain, "Villain"), hero]).unwrap();
    c.execute("UPDATE chapters SET content=?1 WHERE id=?2", params![wiki_body(&hero, "Hero"), ch_a]).unwrap();
    c.execute("UPDATE chapters SET content=?1 WHERE id=?2", params![wiki_body(&villain, "Villain"), ch_b]).unwrap();
    c.execute("INSERT INTO aliases (id, entry_id, alias) VALUES (?1,?2,'The Hero')", params![new_id(), hero]).unwrap();
    c.execute("INSERT INTO aliases (id, entry_id, alias) VALUES (?1,?2,'The Fiend')", params![new_id(), villain]).unwrap();
    let tag = new_id();
    c.execute("INSERT INTO tags (id, world_id, name) VALUES (?1,?2,'magic')", params![tag, world]).unwrap();
    for e in [&hero, &villain] {
        c.execute("INSERT INTO entry_tags (entry_id, tag_id) VALUES (?1,?2)", params![e, tag]).unwrap();
    }
    c.execute(
        "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, created_at) VALUES (?1,?2,?3,?4,'rival',?5)",
        params![new_id(), world, hero, villain, now()],
    )
    .unwrap();
    c.execute(
        "INSERT INTO facts (id, world_id, about_entry_id, text, created_at, updated_at) VALUES (?1,?2,?3,'He is afraid of water',?4,?4)",
        params![new_id(), world, villain, now()],
    )
    .unwrap();
    c.execute("INSERT INTO mentions (chapter_id, entry_id, mention_count) VALUES (?1,?2,3)", params![ch_a, hero]).unwrap();
    c.execute("INSERT INTO mentions (chapter_id, entry_id, mention_count) VALUES (?1,?2,2)", params![ch_b, villain]).unwrap();
    c.execute("INSERT INTO entry_book_states (id, entry_id, book_id, role, created_at, updated_at) VALUES (?1,?2,?3,'lead',?4,?4)", params![new_id(), hero, a.book_id, now()]).unwrap();
    let board = create_board(c, &world, "Plot").unwrap();
    create_item(c, &board.id, BoardItemInput { kind: "entry".into(), x: 0.0, y: 0.0, width: None, height: None, text: None, color: None, entry_id: Some(hero.clone()), asset_id: None }).unwrap();
    let map = create_map(c, &world, MapInput { name: "World map".into(), image_asset_id: Some(map_image.clone()), parent_map_id: None, entry_id: None, scale_note: None }).unwrap();
    create_pin(c, &map.id, PinInput { label: "Keep".into(), x: 0.5, y: 0.5, icon: None, entry_id: Some(place.clone()) }).unwrap();
    Sample { world, book_a: a.book_id, book_b: b.book_id, ch_a, ch_b, hero, villain, place, portrait, map_image }
}

fn ids(c: &Collected, table: &str) -> BTreeSet<String> {
    c.tables.get(table).map(|rows| rows.iter().filter_map(|r| r.get("id").and_then(|v| v.as_str()).map(String::from)).collect()).unwrap_or_default()
}

fn set(v: &[&String]) -> BTreeSet<String> {
    v.iter().map(|s| (*s).clone()).collect()
}

/// Every foreign key of every collected row points at a collected row (or is null).
fn assert_self_consistent(conn: &Connection, c: &Collected) {
    for (table, rows) in &c.tables {
        let fks: Vec<(String, String, String)> = conn
            .prepare(&format!("SELECT \"from\", \"table\", COALESCE(\"to\", 'id') FROM pragma_foreign_key_list('{table}')"))
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        for row in rows {
            for (col, parent, to) in &fks {
                let Some(v) = row.get(col).filter(|v| !v.is_null()) else { continue };
                let found = c.tables.get(parent).is_some_and(|ps| ps.iter().any(|p| p.get(to) == Some(v)));
                assert!(found, "{table}.{col} = {v} has no row in {parent} of the collected data");
            }
        }
    }
}

#[test]
fn world_scope_collects_every_owned_table_and_nothing_else() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let other = create_standalone_book(&c, "Other", None, None).unwrap();
    create_entry(&c, &other.world_id, "character", "Stranger").unwrap();
    let got = collect(&c, &Scope::World { world_id: s.world.clone() }).unwrap();
    for t in ["worlds", "books", "chapters", "entries", "aliases", "tags", "entry_tags", "relationships", "facts", "mentions", "entry_book_states", "boards", "board_items", "maps", "map_pins", "assets"] {
        assert!(got.tables.get(t).is_some_and(|r| !r.is_empty()), "{t} should have rows");
    }
    assert_eq!(ids(&got, "worlds"), set(&[&s.world]));
    assert_eq!(ids(&got, "books"), set(&[&s.book_a, &s.book_b]));
    assert_eq!(ids(&got, "entries"), set(&[&s.hero, &s.villain, &s.place]));
    for t in LOCAL_ONLY.iter().chain(&["asset_blobs"]) {
        assert!(!got.tables.contains_key(*t), "{t} must not be collected");
    }
    assert_self_consistent(&c, &got);
}

#[test]
fn fingerprint_is_stable_and_sensitive() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let w = Scope::World { world_id: s.world.clone() };
    let one = fingerprint(&collect(&c, &w).unwrap());
    assert_eq!(one, fingerprint(&collect(&c, &w).unwrap()));
    assert_eq!(one.len(), 64);
    c.execute("UPDATE entries SET name='Heroine' WHERE id=?1", [&s.hero]).unwrap();
    assert_ne!(one, fingerprint(&collect(&c, &w).unwrap()));
}

#[test]
fn book_scope_excludes_other_books_and_is_self_consistent() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let got = collect(&c, &Scope::Book { world_id: s.world.clone(), book_id: s.book_a.clone() }).unwrap();
    assert_eq!(ids(&got, "worlds"), set(&[&s.world]));
    assert_eq!(ids(&got, "books"), set(&[&s.book_a]));
    assert_eq!(ids(&got, "chapters"), set(&[&s.ch_a]));
    assert_eq!(ids(&got, "entries"), set(&[&s.hero, &s.place]), "the hero (mentioned) and the castle (its parent), not the villain");
    assert_eq!(ids(&got, "assets"), set(&[&s.portrait]), "only the portrait an included entry uses");
    let aliases = got.tables.get("aliases").expect("aliases");
    let text = |r: &Row| r.get("alias").and_then(|v| v.as_str()).unwrap_or("").to_string();
    assert!(aliases.iter().any(|r| text(r) == "The Hero") && !aliases.iter().any(|r| text(r) == "The Fiend"), "the hero's alias comes along, the villain's does not");
    assert!(aliases.iter().all(|r| [&s.hero, &s.place].iter().any(|e| r.get("entry_id").and_then(|v| v.as_str()) == Some(e.as_str()))));
    assert_eq!(got.tables.get("entry_tags").map(|r| r.len()), Some(1));
    assert_eq!(got.tables.get("tags").map(|r| r.len()), Some(1));
    assert_eq!(got.tables.get("mentions").map(|r| r.len()), Some(1));
    assert_eq!(got.tables.get("entry_book_states").map(|r| r.len()), Some(1));
    for t in ["relationships", "facts", "boards", "board_items", "maps", "map_pins"] {
        assert!(got.tables.get(t).map_or(true, |r| r.is_empty()), "{t} is left out of a book file");
    }
    assert!(!ids(&got, "assets").contains(&s.map_image));
    assert_self_consistent(&c, &got);
    let b = collect(&c, &Scope::Book { world_id: s.world.clone(), book_id: s.book_b.clone() }).unwrap();
    assert_eq!(ids(&b, "entries"), set(&[&s.villain]));
    assert_eq!(b.tables.get("facts").map(|r| r.len()), Some(1), "a fact about an included entry comes along");
    assert_self_consistent(&c, &b);
}

#[test]
fn book_scope_rejects_a_book_of_another_world() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let other = create_standalone_book(&c, "Other", None, None).unwrap();
    assert!(collect(&c, &Scope::Book { world_id: other.world_id, book_id: s.book_a }).is_err());
    assert!(collect(&c, &Scope::World { world_id: "nope".into() }).is_err());
}

#[test]
fn last_change_is_the_newest_updated_at() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    c.execute("UPDATE entries SET updated_at='2099-01-01T00:00:00Z' WHERE id=?1", [&s.hero]).unwrap();
    let got = collect(&c, &Scope::World { world_id: s.world }).unwrap();
    assert_eq!(last_change(&got).as_deref(), Some("2099-01-01T00:00:00Z"));
}
