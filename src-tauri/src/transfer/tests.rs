use super::collect::*;
use super::file::*;
use super::preview::*;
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

// ---------------------------------------------------------------
// The export file
// ---------------------------------------------------------------

fn empty_dir() -> &'static std::path::Path {
    std::path::Path::new("")
}

fn members_of(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut b = Vec::new();
            f.read_to_end(&mut b).unwrap();
            (f.name().unwrap().to_string(), b)
        })
        .collect()
}

fn zip_of(members: &[(String, Vec<u8>)]) -> Vec<u8> {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (n, b) in members {
        z.start_file(n.as_str(), zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b).unwrap();
    }
    z.finish().unwrap().into_inner()
}

/// An export of the sample world with one member changed by `f` (given the member's name and bytes).
fn tampered(c: &Connection, s: &Sample, f: impl Fn(&str, Vec<u8>) -> Vec<u8>) -> Vec<u8> {
    let good = export_bytes(c, empty_dir(), &Scope::World { world_id: s.world.clone() }).unwrap();
    zip_of(&members_of(&good).into_iter().map(|(n, b)| { let nb = f(&n, b); (n, nb) }).collect::<Vec<_>>())
}

fn edit_json(bytes: Vec<u8>, f: impl Fn(&mut serde_json::Value)) -> Vec<u8> {
    let mut v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    f(&mut v);
    serde_json::to_vec(&v).unwrap()
}

#[test]
fn export_then_open_round_trips() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let scope = Scope::World { world_id: s.world.clone() };
    let bytes = export_bytes(&c, empty_dir(), &scope).unwrap();
    let o = open_bytes(&c, &bytes).unwrap();
    assert_eq!(fingerprint(&o.data), fingerprint(&collect(&c, &scope).unwrap()));
    assert_eq!(o.manifest.fingerprint, fingerprint(&o.data));
    assert_eq!((o.manifest.world_id.as_str(), o.manifest.world_name.as_str(), o.manifest.scope_kind.as_str()), (s.world.as_str(), "Book A", "world"));
    assert_eq!((o.manifest.counts.books, o.manifest.counts.chapters, o.manifest.counts.entries, o.manifest.counts.images, o.manifest.counts.boards), (2, 2, 3, 2, 1));
    assert_eq!(o.assets.get(&s.portrait).map(|b| b.as_slice()), Some(&b"portrait-bytes"[..]));
    assert_eq!(o.assets.len(), 2);
    let book = export_bytes(&c, empty_dir(), &Scope::Book { world_id: s.world.clone(), book_id: s.book_a.clone() }).unwrap();
    let ob = open_bytes(&c, &book).unwrap();
    assert_eq!((ob.manifest.scope_kind.as_str(), ob.manifest.book_id.as_deref(), ob.manifest.book_title.as_deref()), ("book", Some(s.book_a.as_str()), Some("Book A")));
    assert_eq!(ob.assets.len(), 1, "a book file carries only the pictures it uses");
}

#[test]
fn export_records_sync_state() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    export_bytes(&c, empty_dir(), &Scope::World { world_id: s.world.clone() }).unwrap();
    let rows: Vec<(String, String, String)> = c
        .prepare("SELECT for_world, for_book, fingerprint FROM world_sync ORDER BY for_book")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert_eq!(rows.len(), 3);
    let fp = |scope: Scope| fingerprint(&collect(&c, &scope).unwrap());
    assert_eq!(rows[0].1, "");
    assert_eq!(rows[0].2, fp(Scope::World { world_id: s.world.clone() }));
    let book_a = rows.iter().find(|r| r.1 == s.book_a).unwrap();
    assert_eq!(book_a.2, fp(Scope::Book { world_id: s.world.clone(), book_id: s.book_a.clone() }));
    let c2 = open_in_memory().unwrap();
    let s2 = sample_world(&c2);
    export_bytes(&c2, empty_dir(), &Scope::Book { world_id: s2.world.clone(), book_id: s2.book_b.clone() }).unwrap();
    let n: i64 = c2.query_row("SELECT count(*) FROM world_sync", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1, "a book export records only that book");
}

#[test]
fn open_rejects_hostile_or_damaged_files() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let reject = |what: &str, bytes: Vec<u8>, needle: &str| {
        let e = open_bytes(&c, &bytes).err().unwrap_or_else(|| panic!("{what}: should be refused")).to_string();
        assert!(e.to_lowercase().contains(needle), "{what}: `{e}` should mention `{needle}`");
    };
    reject("not a zip", b"hello".to_vec(), "not a valid");
    let good = export_bytes(&c, empty_dir(), &Scope::World { world_id: s.world.clone() }).unwrap();
    let no_manifest: Vec<_> = members_of(&good).into_iter().filter(|(n, _)| n != "manifest.json").collect();
    reject("no manifest", zip_of(&no_manifest), "manifest");
    reject("format 2", tampered(&c, &s, |n, b| if n == "manifest.json" { edit_json(b, |v| v["format"] = 2.into()) } else { b }), "newer");
    reject("other app", tampered(&c, &s, |n, b| if n == "manifest.json" { edit_json(b, |v| v["app"] = "other".into()) } else { b }), "inkally");
    reject("newer schema", tampered(&c, &s, |n, b| if n == "manifest.json" { edit_json(b, |v| v["schema_version"] = 9999.into()) } else { b }), "newer");
    for bad in ["../evil", "/abs", "a\\b", "other.txt"] {
        let mut m = members_of(&good);
        m.push((bad.to_string(), b"x".to_vec()));
        reject(bad, zip_of(&m), "unexpected");
    }
    let mut stray = members_of(&good);
    stray.push(("assets/zzz".to_string(), b"x".to_vec()));
    reject("image with no row", zip_of(&stray), "image");
    reject("image bytes changed", tampered(&c, &s, |n, b| if n.starts_with("assets/") { b"tampered".to_vec() } else { b }), "image");
    let without_image: Vec<_> = members_of(&good).into_iter().filter(|(n, _)| !n.starts_with("assets/")).collect();
    reject("image missing", zip_of(&without_image), "image");
    reject("unknown table", tampered(&c, &s, |n, b| if n == "data.json" { edit_json(b, |v| v["tables"]["nope"] = serde_json::json!([{"id": "x"}])) } else { b }), "nope");
    reject("unknown column", tampered(&c, &s, |n, b| if n == "data.json" { edit_json(b, |v| v["tables"]["entries"][0]["evil"] = 1.into()) } else { b }), "evil");
    reject("blob table", tampered(&c, &s, |n, b| if n == "data.json" { edit_json(b, |v| v["tables"]["asset_blobs"] = serde_json::json!([])) } else { b }), "asset_blobs");
    reject("content changed after export", tampered(&c, &s, |n, b| if n == "data.json" { edit_json(b, |v| v["tables"]["entries"][0]["name"] = "Edited".into()) } else { b }), "damaged");
    let tiny = Limits { max_rows_per_table: 1, ..Limits::default() };
    assert!(open_with(&c, &good, &tiny).err().unwrap().to_string().contains("too many"));
}

#[test]
fn export_over_the_cap_is_refused_not_truncated() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let tiny = Limits { max_asset_bytes: 5, ..Limits::default() };
    let e = export_with(&c, empty_dir(), &Scope::World { world_id: s.world.clone() }, &tiny).unwrap_err().to_string();
    assert!(e.contains("books separately"), "{e}");
    let n: i64 = c.query_row("SELECT count(*) FROM world_sync", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0, "a refused export records nothing");
}

// ---------------------------------------------------------------
// Preview
// ---------------------------------------------------------------

fn world_file(c: &Connection, s: &Sample) -> Vec<u8> {
    export_bytes(c, empty_dir(), &Scope::World { world_id: s.world.clone() }).unwrap()
}

fn book_file(c: &Connection, s: &Sample, book: &str) -> Vec<u8> {
    export_bytes(c, empty_dir(), &Scope::Book { world_id: s.world.clone(), book_id: book.to_string() }).unwrap()
}

fn edit_hero(c: &Connection, s: &Sample, name: &str) {
    c.execute("UPDATE entries SET name=?1, updated_at='2099-05-05T00:00:00Z' WHERE id=?2", params![name, s.hero]).unwrap();
}

#[test]
fn a_world_that_is_not_here_is_new() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = world_file(&c, &s);
    let elsewhere = open_in_memory().unwrap();
    let p = inspect_bytes(&elsewhere, &file).unwrap();
    assert_eq!(p.state, SyncState::NewHere);
    assert!(!p.local.exists && !p.can_replace && !p.id_conflict);
    assert_eq!(p.manifest.world_id, s.world);
}

#[test]
fn a_book_file_whose_world_is_not_here_is_new_and_cannot_replace() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = book_file(&c, &s, &s.book_a);
    let p = inspect_bytes(&open_in_memory().unwrap(), &file).unwrap();
    assert_eq!((p.state, p.can_replace), (SyncState::NewHere, false));
}

#[test]
fn a_file_that_matches_the_local_copy_is_identical() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = world_file(&c, &s);
    let p = inspect_bytes(&c, &file).unwrap();
    assert_eq!(p.state, SyncState::Identical);
    assert!(p.local.exists && p.can_replace);
    assert_eq!((p.local.books, p.local.entries, p.local.images), (2, 3, 2));
}

#[test]
fn local_work_since_the_last_transfer_is_flagged() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = world_file(&c, &s);
    edit_hero(&c, &s, "Heroine");
    let p = inspect_bytes(&c, &file).unwrap();
    assert_eq!(p.state, SyncState::LocalChanged);
    assert_eq!(p.local.last_change.as_deref(), Some("2099-05-05T00:00:00Z"));
    assert!(p.last_synced_at.is_some());
    assert!(p.can_replace);
}

#[test]
fn an_unchanged_local_copy_is_in_sync_and_an_older_file_is_marked() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let old = world_file(&c, &s);
    edit_hero(&c, &s, "Heroine");
    world_file(&c, &s); // exporting again records the new state as synced
    let p = inspect_bytes(&c, &old).unwrap();
    assert_eq!(p.state, SyncState::InSync);
    c.execute("UPDATE world_sync SET exported_at='2999-01-01T00:00:00Z'", []).unwrap();
    assert!(inspect_bytes(&c, &old).unwrap().file_older);
}

#[test]
fn a_copy_that_was_never_transferred_here_is_flagged_differently() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = world_file(&c, &s);
    edit_hero(&c, &s, "Heroine");
    c.execute("DELETE FROM world_sync", []).unwrap();
    let p = inspect_bytes(&c, &file).unwrap();
    assert_eq!(p.state, SyncState::NeverTransferred);
    assert_eq!(p.last_synced_at, None);
}

#[test]
fn a_book_file_is_compared_with_that_book_only() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = book_file(&c, &s, &s.book_a);
    c.execute("UPDATE chapters SET title='Changed', updated_at='2099-06-06T00:00:00Z' WHERE id=?1", [&s.ch_b]).unwrap();
    assert_eq!(inspect_bytes(&c, &file).unwrap().state, SyncState::Identical, "an edit to book B does not touch book A's comparison");
    c.execute("UPDATE chapters SET title='Changed', updated_at='2099-06-06T00:00:00Z' WHERE id=?1", [&s.ch_a]).unwrap();
    assert_eq!(inspect_bytes(&c, &file).unwrap().state, SyncState::LocalChanged);
}

#[test]
fn ids_that_live_in_another_world_here_forbid_replace() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = book_file(&c, &s, &s.book_a);
    let other = create_standalone_book(&c, "Other", None, None).unwrap();
    c.execute("UPDATE books SET world_id=?1 WHERE id=?2", params![other.world_id, s.book_a]).unwrap();
    let p = inspect_bytes(&c, &file).unwrap();
    assert!(p.id_conflict);
    assert!(!p.can_replace);
}

#[test]
fn inspecting_writes_nothing() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = world_file(&c, &s);
    let before = c.total_changes();
    inspect_bytes(&c, &file).unwrap();
    inspect_bytes(&open_in_memory().unwrap(), &file).unwrap();
    assert_eq!(c.total_changes(), before);
}

// ---------------------------------------------------------------
// Apply
// ---------------------------------------------------------------

use super::apply::*;
use crate::commands::assets::{import_asset_bytes, read_asset_bytes};

fn rel_path(c: &Connection, id: &str) -> String {
    c.query_row("SELECT rel_path FROM assets WHERE id=?1", [id], |r| r.get(0)).unwrap()
}

fn world_fp(c: &Connection, world: &str) -> String {
    fingerprint(&collect(c, &Scope::World { world_id: world.to_string() }).unwrap())
}

fn scratch_dir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("inkally-transfer-{}", new_id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn all_text_cells(c: &Connection, world: &str) -> Vec<String> {
    let got = collect(c, &Scope::World { world_id: world.to_string() }).unwrap();
    let mut out = vec![];
    for rows in got.tables.values() {
        for r in rows {
            for v in r.values() {
                if let Some(s) = v.as_str() {
                    out.push(s.to_string());
                }
            }
        }
    }
    out
}

#[test]
fn replace_world_restores_the_file_exactly() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = world_file(&c, &s);
    let before = world_fp(&c, &s.world);
    c.execute("UPDATE entries SET name='Discarded' WHERE id=?1", [&s.hero]).unwrap();
    c.execute("DELETE FROM chapters WHERE id=?1", [&s.ch_a]).unwrap();
    create_entry(&c, &s.world, "character", "Newcomer").unwrap();
    let r = apply_bytes(&c, empty_dir(), &file, ImportMode::Replace).unwrap();
    assert!(r.replaced);
    assert_eq!(r.world_id, s.world);
    assert_eq!(world_fp(&c, &s.world), before);
    let hits = |q: &str| -> i64 { c.query_row("SELECT count(*) FROM entries_fts WHERE entries_fts MATCH ?1", [q], |r| r.get(0)).unwrap() };
    assert_eq!(hits("Hero"), 1);
    assert_eq!(hits("Discarded"), 0);
}

#[test]
fn replace_is_atomic() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let mut opened = open_bytes(&c, &world_file(&c, &s)).unwrap();
    // Remove the castle: the hero's parent now points at nothing.
    opened.data.tables.get_mut("entries").unwrap().retain(|r| r.get("id").and_then(|v| v.as_str()) != Some(s.place.as_str()));
    c.execute("UPDATE entries SET name='Local work' WHERE id=?1", [&s.villain]).unwrap();
    let before = world_fp(&c, &s.world);
    let e = apply_opened(&c, empty_dir(), opened, ImportMode::Replace).unwrap_err();
    assert!(e.to_string().contains("Nothing was changed"), "{e}");
    assert_eq!(world_fp(&c, &s.world), before);
}

#[test]
fn copy_makes_an_independent_world() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = world_file(&c, &s);
    let original = world_fp(&c, &s.world);
    let r = apply_bytes(&c, empty_dir(), &file, ImportMode::Copy).unwrap();
    assert!(!r.replaced);
    assert_ne!(r.world_id, s.world);
    let worlds: i64 = c.query_row("SELECT count(*) FROM worlds", [], |r| r.get(0)).unwrap();
    assert_eq!(worlds, 2);
    let name: String = c.query_row("SELECT name FROM worlds WHERE id=?1", [&r.world_id], |r| r.get(0)).unwrap();
    assert!(name.ends_with(" (imported)"), "{name}");
    let old: Vec<String> = [&s.world, &s.book_a, &s.book_b, &s.ch_a, &s.ch_b, &s.hero, &s.villain, &s.place, &s.portrait, &s.map_image].iter().map(|x| (*x).clone()).collect();
    for cell in all_text_cells(&c, &r.world_id) {
        for o in &old {
            assert!(!cell.contains(o.as_str()), "the copy still holds the old id {o} in {cell}");
        }
    }
    let new_hero: String = c.query_row("SELECT id FROM entries WHERE world_id=?1 AND name='Hero'", [&r.world_id], |r| r.get(0)).unwrap();
    let bodies: Vec<String> = c
        .prepare("SELECT content FROM chapters WHERE book_id IN (SELECT id FROM books WHERE world_id=?1)")
        .unwrap()
        .query_map([&r.world_id], |r| r.get(0))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    assert!(bodies.iter().any(|b| b.contains(&format!(r#""entryId":"{new_hero}""#))), "a chapter link should point at the copy's hero");
    c.execute("UPDATE entries SET name='Changed' WHERE id=?1", [&new_hero]).unwrap();
    assert_eq!(world_fp(&c, &s.world), original);
}

#[test]
fn book_replace_is_non_destructive_to_the_rest() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = book_file(&c, &s, &s.book_a);
    create_chapter(&c, &s.book_a, "chapter", Some("2".into()), "Extra", None).unwrap();
    c.execute("DELETE FROM chapters WHERE id=?1", [&s.ch_a]).unwrap();
    c.execute("UPDATE entries SET name='Local hero' WHERE id=?1", [&s.hero]).unwrap();
    c.execute("UPDATE chapters SET title='B edited' WHERE id=?1", [&s.ch_b]).unwrap();
    let r = apply_bytes(&c, empty_dir(), &file, ImportMode::Replace).unwrap();
    assert_eq!(r.book_id.as_deref(), Some(s.book_a.as_str()));
    let titles = |book: &str| -> Vec<String> {
        c.prepare("SELECT title FROM chapters WHERE book_id=?1 ORDER BY title").unwrap().query_map([book], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect()
    };
    assert_eq!(titles(&s.book_a), vec!["One".to_string()]);
    assert_eq!(titles(&s.book_b), vec!["B edited".to_string()]);
    let hero: String = c.query_row("SELECT name FROM entries WHERE id=?1", [&s.hero], |r| r.get(0)).unwrap();
    assert_eq!(hero, "Local hero");
}

#[test]
fn book_file_into_missing_world_creates_a_partial_world() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = book_file(&c, &s, &s.book_a);
    let empty = open_in_memory().unwrap();
    let r = apply_bytes(&empty, empty_dir(), &file, ImportMode::Replace).unwrap();
    assert!(!r.replaced);
    let name: String = empty.query_row("SELECT name FROM worlds WHERE id=?1", [&s.world], |r| r.get(0)).unwrap();
    assert_eq!(name, c.query_row::<String, _, _>("SELECT name FROM worlds WHERE id=?1", [&s.world], |r| r.get(0)).unwrap());
    let books: i64 = empty.query_row("SELECT count(*) FROM books", [], |r| r.get(0)).unwrap();
    assert_eq!(books, 1);
    let entries: i64 = empty.query_row("SELECT count(*) FROM entries", [], |r| r.get(0)).unwrap();
    assert!(entries >= 1 && entries < 3, "only referenced entries come along, got {entries}");
}

#[test]
fn replace_refused_on_cross_world_id_conflict() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = world_file(&c, &s);
    // The hero's id now lives in another world here.
    let other = create_standalone_book(&c, "Other", None, None).unwrap();
    c.execute("UPDATE entries SET world_id=?1 WHERE id=?2", params![other.world_id, s.hero]).unwrap();
    let e = apply_bytes(&c, empty_dir(), &file, ImportMode::Replace).unwrap_err();
    assert!(e.to_string().contains("separate copy"), "{e}");
    // A separate copy is still possible.
    apply_bytes(&c, empty_dir(), &file, ImportMode::Copy).unwrap();
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-not-really-a-picture-but-sniffs-as-one";

#[test]
fn images_cross_platforms() {
    // blob-mode (browser) -> file-mode (desktop)
    let web = open_in_memory().unwrap();
    let s = sample_world(&web);
    let file = world_file(&web, &s);
    let dir = scratch_dir();
    let desk = open_in_memory().unwrap();
    apply_bytes(&desk, &dir, &file, ImportMode::Replace).unwrap();
    let rel = rel_path(&desk, &s.portrait);
    assert!(rel.starts_with("assets/"), "{rel}");
    assert_eq!(read_asset_bytes(&desk, &dir, &s.portrait, &rel).unwrap(), b"portrait-bytes");
    let blobs: i64 = desk.query_row("SELECT count(*) FROM asset_blobs", [], |r| r.get(0)).unwrap();
    assert_eq!(blobs, 0);
    // file-mode -> blob-mode
    let from_desk = open_in_memory().unwrap();
    let b = create_standalone_book(&from_desk, "Desk book", None, None).unwrap();
    let img = import_asset_bytes(&from_desk, &dir, &b.world_id, "p.png", PNG).unwrap();
    let file2 = export_bytes(&from_desk, &dir, &Scope::World { world_id: b.world_id.clone() }).unwrap();
    let web2 = open_in_memory().unwrap();
    apply_bytes(&web2, empty_dir(), &file2, ImportMode::Replace).unwrap();
    let rel2 = rel_path(&web2, &img.id);
    assert!(rel2.starts_with("db/"), "{rel2}");
    assert_eq!(read_asset_bytes(&web2, empty_dir(), &img.id, &rel2).unwrap(), PNG);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_records_sync_state() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = world_file(&c, &s);
    edit_hero(&c, &s, "Heroine");
    assert_eq!(inspect_bytes(&c, &file).unwrap().state, SyncState::LocalChanged);
    apply_bytes(&c, empty_dir(), &file, ImportMode::Replace).unwrap();
    assert_eq!(inspect_bytes(&c, &file).unwrap().state, SyncState::Identical);
    let kind: String = c.query_row("SELECT kind FROM world_sync WHERE for_world=?1 AND for_book=''", [&s.world], |r| r.get(0)).unwrap();
    assert_eq!(kind, "import");
}

#[test]
fn files_on_disk_round_trip_and_replace_takes_a_safety_backup() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let dir = scratch_dir();
    let dest = dir.join("world.inkally-world");
    let m = super::export_to_path(&c, &dir, &Scope::World { world_id: s.world.clone() }, &dest).unwrap();
    assert_eq!(m.world_id, s.world);
    assert!(super::export_to_path(&c, &dir, &Scope::World { world_id: s.world.clone() }, &dir.join("world.zip")).is_err());
    assert_eq!(super::inspect_path(&c, &dest).unwrap().state, SyncState::Identical);
    edit_hero(&c, &s, "Heroine");
    super::import_from_path(&c, &dir, &dest, ImportMode::Replace).unwrap();
    let backups = std::fs::read_dir(dir.join("backups")).map(|d| d.count()).unwrap_or(0);
    assert!(backups >= 1, "a safety backup should exist");
    assert!(super::inspect_path(&c, &dir.join("missing.inkally-world")).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------
// Final-review regressions
// ---------------------------------------------------------------

/// A valid file with its contents changed by `f`: fingerprint and manifest are recomputed, so only the checks on
/// the contents themselves can refuse it.
fn craft(file: &[u8], f: impl Fn(&mut Collected)) -> Vec<u8> {
    let c = open_in_memory().unwrap();
    let mut o = open_bytes(&c, file).unwrap();
    f(&mut o.data);
    o.manifest.fingerprint = fingerprint(&o.data);
    let mut members = vec![("data.json".to_string(), serde_json::to_vec(&o.data).unwrap()), ("manifest.json".to_string(), serde_json::to_vec(&o.manifest).unwrap())];
    for (id, b) in &o.assets {
        members.push((format!("assets/{id}"), b.clone()));
    }
    zip_of(&members)
}

/// Every occurrence of `old` in any text cell becomes `new`.
fn rename_id(data: &mut Collected, old: &str, new: &str) {
    for rows in data.tables.values_mut() {
        for r in rows {
            for v in r.values_mut() {
                if let serde_json::Value::String(s) = v {
                    if s.contains(old) {
                        *s = s.replace(old, new);
                    }
                }
            }
        }
    }
}

#[test]
fn book_replace_keeps_world_level_links_to_the_books_chapters() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let fact: String = c.query_row("SELECT id FROM facts LIMIT 1", [], |r| r.get(0)).unwrap();
    let rel: String = c.query_row("SELECT id FROM relationships LIMIT 1", [], |r| r.get(0)).unwrap();
    c.execute("UPDATE entries SET reveal_chapter_id=?1 WHERE id=?2", params![s.ch_a, s.hero]).unwrap();
    c.execute("UPDATE relationships SET start_chapter_id=?1 WHERE id=?2", params![s.ch_a, rel]).unwrap();
    c.execute("UPDATE facts SET reveal_chapter_id=?1 WHERE id=?2", params![s.ch_a, fact]).unwrap();
    let file = book_file(&c, &s, &s.book_a);
    apply_bytes(&c, empty_dir(), &file, ImportMode::Replace).unwrap();
    let get = |sql: &str, id: &str| -> Option<String> { c.query_row(sql, [id], |r| r.get(0)).unwrap() };
    assert_eq!(get("SELECT reveal_chapter_id FROM entries WHERE id=?1", &s.hero).as_deref(), Some(s.ch_a.as_str()));
    assert_eq!(get("SELECT start_chapter_id FROM relationships WHERE id=?1", &rel).as_deref(), Some(s.ch_a.as_str()));
    assert_eq!(get("SELECT reveal_chapter_id FROM facts WHERE id=?1", &fact).as_deref(), Some(s.ch_a.as_str()));
}

#[test]
fn a_crafted_file_cannot_reach_into_another_world() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let other = create_standalone_book(&c, "Other", None, None).unwrap();
    let stranger = create_entry(&c, &other.world_id, "character", "Stranger").unwrap().summary.id;
    let file = world_file(&c, &s);
    let planted_alias = craft(&file, |d| {
        let mut r = d.tables["aliases"][0].clone();
        r.insert("id".into(), new_id().into());
        r.insert("entry_id".into(), stranger.clone().into());
        d.tables.get_mut("aliases").unwrap().push(r);
    });
    assert!(inspect_bytes(&c, &planted_alias).is_err(), "an alias for another world's entry");
    assert!(apply_bytes(&c, empty_dir(), &planted_alias, ImportMode::Copy).is_err());
    let planted_entry = craft(&file, |d| {
        let mut r = d.tables["entries"][0].clone();
        r.insert("id".into(), new_id().into());
        r.insert("world_id".into(), other.world_id.clone().into());
        d.tables.get_mut("entries").unwrap().push(r);
    });
    assert!(apply_bytes(&c, empty_dir(), &planted_entry, ImportMode::Copy).is_err(), "an entry for another world");
    let other_world_entries: i64 = c.query_row("SELECT count(*) FROM entries WHERE world_id=?1", [&other.world_id], |r| r.get(0)).unwrap();
    assert_eq!(other_world_entries, 1);
    let wrong_world = craft(&file, |d| d.tables.get_mut("worlds").unwrap()[0].insert("id".into(), new_id().into()).map(|_| ()).unwrap_or(()));
    assert!(inspect_bytes(&c, &wrong_world).is_err(), "the world row must be the manifest's world");
    let no_id = craft(&file, |d| { d.tables.get_mut("entries").unwrap()[0].insert("id".into(), serde_json::Value::Null); });
    assert!(inspect_bytes(&c, &no_id).is_err(), "an id must be text");
}

#[test]
fn search_finds_aliases_after_an_import() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let hits = |c: &Connection| -> i64 { c.query_row("SELECT count(*) FROM entries_fts WHERE entries_fts MATCH 'Fiend'", [], |r| r.get(0)).unwrap() };
    assert_eq!(hits(&c), 1, "the fixture's alias is searchable");
    let file = world_file(&c, &s);
    apply_bytes(&c, empty_dir(), &file, ImportMode::Replace).unwrap();
    assert_eq!(hits(&c), 1, "after Replace");
    let fresh = open_in_memory().unwrap();
    apply_bytes(&fresh, empty_dir(), &file, ImportMode::Copy).unwrap();
    assert_eq!(hits(&fresh), 1, "after Copy into a fresh database");
}

#[test]
fn a_file_made_from_a_different_version_is_flagged_as_diverged() {
    let a = open_in_memory().unwrap();
    let s = sample_world(&a);
    let f1 = world_file(&a, &s);
    let b = open_in_memory().unwrap();
    apply_bytes(&b, empty_dir(), &f1, ImportMode::Replace).unwrap();
    // B changes the hero and saves a file (which records B's version as synced).
    b.execute("UPDATE entries SET name='Heroine' WHERE id=?1", [&s.hero]).unwrap();
    world_file(&b, &s);
    // A changes the villain on its own and sends that.
    a.execute("UPDATE entries SET name='Fiend' WHERE id=?1", [&s.villain]).unwrap();
    let fa = world_file(&a, &s);
    assert_eq!(inspect_bytes(&b, &fa).unwrap().state, SyncState::Diverged);
    // The plain hand-over still reads as in sync: B did nothing, A moved on from what B has.
    let b2 = open_in_memory().unwrap();
    apply_bytes(&b2, empty_dir(), &f1, ImportMode::Replace).unwrap();
    assert_eq!(inspect_bytes(&b2, &fa).unwrap().state, SyncState::InSync);
}

#[test]
fn a_book_file_reuses_local_tags_and_entries_that_have_the_same_name() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = book_file(&c, &s, &s.book_a);
    // The file's copy of the tag and of the hero have other ids than the ones here (made separately on the other computer).
    let tag: String = c.query_row("SELECT id FROM tags", [], |r| r.get(0)).unwrap();
    let crafted = craft(&file, |d| {
        rename_id(d, &tag, &new_id());
        rename_id(d, &s.hero, &new_id());
    });
    assert!(inspect_bytes(&c, &crafted).unwrap().can_replace);
    apply_bytes(&c, empty_dir(), &crafted, ImportMode::Replace).unwrap();
    let n = |sql: &str| -> i64 { c.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(n("SELECT count(*) FROM tags"), 1);
    assert_eq!(n("SELECT count(*) FROM entries WHERE name='Hero'"), 1);
    let m: String = c.query_row("SELECT entry_id FROM mentions WHERE chapter_id=?1", [&s.ch_a], |r| r.get(0)).unwrap();
    assert_eq!(m, s.hero, "the chapter's mention points at the local hero");
}

#[test]
fn an_old_orphan_elsewhere_does_not_block_an_import() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = world_file(&c, &s);
    c.execute_batch("PRAGMA foreign_keys=OFF; INSERT INTO aliases (id, entry_id, alias) VALUES ('orphan','nobody','x'); PRAGMA foreign_keys=ON;").unwrap();
    apply_bytes(&c, empty_dir(), &file, ImportMode::Copy).unwrap();
}

// ---------------------------------------------------------------
// Hardening: the minors the final review deferred
// ---------------------------------------------------------------

#[test]
fn values_of_the_wrong_type_are_refused() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let file = world_file(&c, &s);
    let text_in_number = craft(&file, |d| { d.tables.get_mut("books").unwrap()[0].insert("series_order".into(), "abc".into()); });
    assert!(inspect_bytes(&c, &text_in_number).unwrap_err().to_string().contains("books.series_order"));
    let number_in_text = craft(&file, |d| { d.tables.get_mut("entries").unwrap()[0].insert("name".into(), 5.into()); });
    assert!(inspect_bytes(&c, &number_in_text).is_err());
    let object = craft(&file, |d| { d.tables.get_mut("entries").unwrap()[0].insert("summary".into(), serde_json::json!({"a": 1})); });
    assert!(inspect_bytes(&c, &object).is_err());
    assert!(inspect_bytes(&c, &file).is_ok());
}

#[test]
fn a_failed_import_puts_overwritten_image_files_back_and_a_replace_clears_dropped_ones() {
    let dir = scratch_dir();
    let c = open_in_memory().unwrap();
    let b = create_standalone_book(&c, "Desk", None, None).unwrap();
    let img = import_asset_bytes(&c, &dir, &b.world_id, "p.png", PNG).unwrap();
    let path = dir.join(rel_path(&c, &img.id));
    let file = export_bytes(&c, &dir, &Scope::World { world_id: b.world_id.clone() }).unwrap();
    // A file that cannot be applied (a dangling reference) must not leave the picture's file changed.
    std::fs::write(&path, b"someone else's bytes").unwrap();
    let mut opened = open_bytes(&c, &file).unwrap();
    opened.data.tables.insert("aliases".into(), vec![serde_json::from_str(r#"{"id":"x","entry_id":"missing","alias":"a"}"#).unwrap()]);
    assert!(apply_opened(&c, &dir, opened, ImportMode::Replace).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"someone else's bytes");
    // A Replace that drops a picture removes its file afterwards.
    let extra = import_asset_bytes(&c, &dir, &b.world_id, "q.png", b"\x89PNG\r\n\x1a\nsecond-picture").unwrap();
    let extra_path = dir.join(rel_path(&c, &extra.id));
    assert!(extra_path.exists());
    apply_bytes(&c, &dir, &file, ImportMode::Replace).unwrap();
    assert!(!extra_path.exists(), "the dropped picture's file should be gone");
    assert!(path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_does_not_fit_says_so_in_plain_words() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let mut opened = open_bytes(&c, &world_file(&c, &s)).unwrap();
    opened.data.tables.get_mut("entries").unwrap().retain(|r| r.get("id").and_then(|v| v.as_str()) != Some(s.place.as_str()));
    let e = apply_opened(&c, empty_dir(), opened, ImportMode::Replace).unwrap_err().to_string();
    assert!(e.contains("refer to things that are not in it") && e.contains("Nothing was changed"), "{e}");
    assert!(!e.to_lowercase().contains("constraint"), "{e}");
}

#[test]
fn a_copy_of_a_book_does_not_keep_links_to_entries_the_file_lacks() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    let ghost = new_id();
    c.execute("UPDATE chapters SET content=?1 WHERE id=?2", params![wiki_body(&ghost, "Ghost"), s.ch_a]).unwrap();
    let file = book_file(&c, &s, &s.book_a);
    let r = apply_bytes(&open_in_memory().unwrap(), empty_dir(), &file, ImportMode::Copy);
    let fresh = open_in_memory().unwrap();
    let r2 = apply_bytes(&fresh, empty_dir(), &file, ImportMode::Copy).unwrap();
    drop(r);
    let body: String = fresh.query_row("SELECT content FROM chapters WHERE book_id=?1", [r2.book_id.as_ref().unwrap()], |r| r.get(0)).unwrap();
    assert!(!body.contains(&ghost), "the old id must not survive: {body}");
    assert!(body.contains("Ghost"), "the link text stays");
}

#[test]
fn a_copy_of_a_book_from_a_series_is_not_itself_a_series() {
    let c = open_in_memory().unwrap();
    let s = sample_world(&c);
    c.execute("UPDATE worlds SET is_series=1 WHERE id=?1", [&s.world]).unwrap();
    let file = book_file(&c, &s, &s.book_a);
    let fresh = open_in_memory().unwrap();
    let r = apply_bytes(&fresh, empty_dir(), &file, ImportMode::Copy).unwrap();
    let flag: i64 = fresh.query_row("SELECT is_series FROM worlds WHERE id=?1", [&r.world_id], |r| r.get(0)).unwrap();
    assert_eq!(flag, 0);
}
