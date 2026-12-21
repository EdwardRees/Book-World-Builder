use super::*;
use crate::commands::books::{create_book, create_standalone_book};
use crate::commands::entries::create_entry;
use crate::db::{new_id, open_in_memory};

fn alias(c: &Connection, entry_id: &str, a: &str) {
    c.execute("INSERT INTO aliases (id, entry_id, alias) VALUES (?1, ?2, ?3)", rusqlite::params![new_id(), entry_id, a]).unwrap();
}

#[test]
fn preview_finds_matches_by_name_and_alias_case_insensitively() {
    let c = open_in_memory().unwrap();
    let series = create_standalone_book(&c, "One", None, None).unwrap();
    create_book(&c, &series.world_id, "Two", None, None).unwrap();
    let book = create_standalone_book(&c, "Solo", None, None).unwrap();
    let old = create_entry(&c, &series.world_id, "character", "Anna Vale").unwrap();
    let by_alias = create_entry(&c, &series.world_id, "character", "The Captain").unwrap();
    alias(&c, &by_alias.summary.id, "Cap");
    let a = create_entry(&c, &book.world_id, "character", "anna vale").unwrap();
    let b = create_entry(&c, &book.world_id, "character", "CAP").unwrap();
    create_entry(&c, &book.world_id, "character", "Nobody").unwrap();
    let p = preview_join(&c, &book.book_id, &series.world_id).unwrap();
    assert_eq!(p.moving_entries, 3);
    assert!(!p.target_is_standalone);
    assert_eq!(p.matches.len(), 2);
    let m = |id: &str| p.matches.iter().find(|m| m.incoming_id == id).unwrap().series_id.clone();
    assert_eq!(m(&a.summary.id), old.summary.id);
    assert_eq!(m(&b.summary.id), by_alias.summary.id);
}

#[test]
fn preview_prefers_name_match_then_oldest() {
    let c = open_in_memory().unwrap();
    let target = create_standalone_book(&c, "T", None, None).unwrap();
    let book = create_standalone_book(&c, "Solo", None, None).unwrap();
    let first = create_entry(&c, &target.world_id, "character", "Rex").unwrap();
    alias(&c, &first.summary.id, "Ranger");
    let named = create_entry(&c, &target.world_id, "character", "Ranger").unwrap();
    let inc = create_entry(&c, &book.world_id, "character", "Ranger").unwrap();
    let p = preview_join(&c, &book.book_id, &target.world_id).unwrap();
    assert!(p.target_is_standalone);
    assert_eq!(p.matches.len(), 1);
    assert_eq!((p.matches[0].incoming_id.as_str(), p.matches[0].series_id.as_str()), (inc.summary.id.as_str(), named.summary.id.as_str()));
}

#[test]
fn preview_ignores_other_types() {
    let c = open_in_memory().unwrap();
    let target = create_standalone_book(&c, "T", None, None).unwrap();
    let book = create_standalone_book(&c, "Solo", None, None).unwrap();
    create_entry(&c, &target.world_id, "place", "Anna").unwrap();
    create_entry(&c, &book.world_id, "character", "Anna").unwrap();
    assert!(preview_join(&c, &book.book_id, &target.world_id).unwrap().matches.is_empty());
}

#[test]
fn preview_refuses_a_book_that_is_in_a_series() {
    let c = open_in_memory().unwrap();
    let a = create_standalone_book(&c, "A", None, None).unwrap();
    let sibling = create_book(&c, &a.world_id, "B", None, None).unwrap();
    let other = create_standalone_book(&c, "C", None, None).unwrap();
    let err = preview_join(&c, &sibling.book_id, &other.world_id).unwrap_err();
    assert!(err.to_string().contains("Leave its series first"), "{err}");
}

#[test]
fn preview_refuses_own_world_and_missing_target() {
    let c = open_in_memory().unwrap();
    let a = create_standalone_book(&c, "A", None, None).unwrap();
    assert!(matches!(preview_join(&c, &a.book_id, &a.world_id), Err(DbError::Invalid(_))));
    assert!(preview_join(&c, &a.book_id, "nope").is_err());
}

// ---------------------------------------------------------------
// join_series
// ---------------------------------------------------------------

use crate::commands::books::{active_book, list_books, set_active_book};
use crate::commands::chapters::{create_chapter, save_chapter_content};
use crate::commands::entries::{entry_appearances, reorder_entries, update_entry, EntryUpdate};
use crate::commands::search::{search, SearchScope};
use crate::db::now;
use rusqlite::params;
use serde_json::json;

fn n(c: &Connection, sql: &str, p: impl rusqlite::Params) -> i64 {
    c.query_row(sql, p, |r| r.get(0)).unwrap()
}
fn s(c: &Connection, sql: &str, p: impl rusqlite::Params) -> String {
    c.query_row(sql, p, |r| r.get(0)).unwrap()
}
fn doc(t: &str) -> String {
    json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":t}]}]}).to_string()
}
fn chapter(c: &Connection, book: &str, body: &str) -> String {
    let ch = create_chapter(c, book, "chapter", None, "Chapter", None).unwrap();
    save_chapter_content(c, &ch.id, &doc(body), 300).unwrap();
    ch.id
}
fn entry(c: &Connection, w: &str, ty: &str, name: &str) -> String {
    create_entry(c, w, ty, name).unwrap().summary.id
}
fn keep(ids: &[&str]) -> Vec<JoinChoice> {
    ids.iter().map(|i| JoinChoice { incoming_id: i.to_string(), merge_into: None }).collect()
}
fn join(c: &Connection, book: &str, target: &str) -> ShelfWorld {
    join_series(c, book, target, &[], None).unwrap()
}
fn fk_clean(c: &Connection) -> bool {
    c.prepare("PRAGMA foreign_key_check").unwrap().query_map([], |_| Ok(())).unwrap().count() == 0
}
/// A target series of two books plus a standalone "Solo" book.
fn series_and_solo(c: &Connection) -> (String, String, String) {
    let one = create_standalone_book(c, "One", None, None).unwrap();
    create_book(c, &one.world_id, "Two", None, None).unwrap();
    let solo = create_standalone_book(c, "Solo", None, None).unwrap();
    (one.world_id, solo.book_id, solo.world_id)
}
const MONTHS: &str = r#"[{"name":"M","days":30}]"#;
fn calendar(c: &Connection, w: &str, default: bool) -> String {
    let id = new_id();
    c.execute(
        "INSERT INTO calendars (id, world_id, name, months, is_default, created_at, updated_at) VALUES (?1,?2,'Cal',?3,?4,?5,?5)",
        params![id, w, MONTHS, default as i64, now()],
    )
    .unwrap();
    id
}

/// Inserts one minimal valid row (plus whatever it needs) into a world-scoped table. Panics on a table it doesn't
/// know, so a new world-scoped table must be taught here (and its join rule considered) before tests pass.
fn seed_row(c: &Connection, table: &str, w: &str, tag: &str) {
    let ts = now();
    match table {
        "assets" => {
            let id = new_id();
            c.execute(
                "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, alt_text, created_at)
                 VALUES (?1,?2,'p','f.png','image/png',1,'h','alt',?3)",
                params![id, w, ts],
            )
            .unwrap();
            c.execute("INSERT INTO asset_blobs (asset_id, bytes) VALUES (?1, x'00')", [&id]).unwrap();
        }
        "audit_dismissals" => {
            c.execute("INSERT INTO audit_dismissals (world_id, check_id, subject_key, dismissed_at) VALUES (?1,'chk',?2,?3)", params![w, tag, ts])
                .unwrap();
        }
        "boards" => {
            let id = new_id();
            c.execute("INSERT INTO boards (id, world_id, name, created_at, updated_at) VALUES (?1,?2,'B',?3,?3)", params![id, w, ts]).unwrap();
            c.execute(
                "INSERT INTO board_items (id, board_id, kind, x, y, width, height, text, created_at, updated_at) VALUES (?1,?2,'note',0,0,1,1,'n',?3,?3)",
                params![new_id(), id, ts],
            )
            .unwrap();
        }
        "calendars" => {
            calendar(c, w, false);
        }
        "entries" => {
            let e = entry(c, w, "character", &format!("{tag}hero"));
            crate::commands::entries::add_alias(c, &e, &format!("{tag}alias"), "alias", false, false).unwrap();
        }
        "entry_groups" => {
            c.execute("INSERT INTO entry_groups (id, world_id, entry_type, name, sort_order) VALUES (?1,?2,'item','G',1)", params![new_id(), w]).unwrap();
        }
        "entry_templates" => {
            c.execute(
                "INSERT INTO entry_templates (id, world_id, type, name, definition, created_at, updated_at) VALUES (?1,?2,'character','T','{}',?3,?3)",
                params![new_id(), w, ts],
            )
            .unwrap();
        }
        "facts" => {
            c.execute("INSERT INTO facts (id, world_id, text, created_at, updated_at) VALUES (?1,?2,?3,?4,?4)", params![new_id(), w, format!("{tag}secret"), ts])
                .unwrap();
        }
        "glossary_terms" => {
            c.execute("INSERT INTO glossary_terms (id, world_id, term, created_at) VALUES (?1,?2,?3,?4)", params![new_id(), w, format!("{tag}term"), ts]).unwrap();
        }
        "maps" => {
            let id = new_id();
            c.execute("INSERT INTO maps (id, world_id, name, created_at, updated_at) VALUES (?1,?2,'M',?3,?3)", params![id, w, ts]).unwrap();
            c.execute("INSERT INTO map_pins (id, map_id, label, x, y) VALUES (?1,?2,'p',0.5,0.5)", params![new_id(), id]).unwrap();
        }
        "relationships" => {
            let a = entry(c, w, "character", &format!("{tag}rela"));
            let b = entry(c, w, "character", &format!("{tag}relb"));
            c.execute(
                "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, created_at) VALUES (?1,?2,?3,?4,'ally',?5)",
                params![new_id(), w, a, b, ts],
            )
            .unwrap();
        }
        "slug_redirects" => {
            let e = entry(c, w, "place", &format!("{tag}redir"));
            c.execute("INSERT INTO slug_redirects (world_id, old_slug, entry_id) VALUES (?1,?2,?3)", params![w, format!("{tag}-old"), e]).unwrap();
        }
        "tags" => {
            let e = entry(c, w, "item", &format!("{tag}tagged"));
            crate::commands::tags::add_entry_tag(c, &e, &format!("{tag}tag")).unwrap();
        }
        "timeline_events" => {
            let cal = calendar(c, w, false);
            let ev = new_id();
            c.execute(
                "INSERT INTO timeline_events (id, world_id, calendar_id, title, start_year, created_at, updated_at) VALUES (?1,?2,?3,'E',1,?4,?4)",
                params![ev, w, cal, ts],
            )
            .unwrap();
            let e = entry(c, w, "event", &format!("{tag}event"));
            c.execute("INSERT INTO timeline_event_participants (event_id, entry_id) VALUES (?1,?2)", params![ev, e]).unwrap();
        }
        "view_layouts" => {
            let e = entry(c, w, "concept", &format!("{tag}node"));
            c.execute("INSERT INTO view_layouts (world_id, view, node_key, x, y) VALUES (?1,'graph',?2,1,2)", params![w, e]).unwrap();
        }
        other => panic!("world-scoped table `{other}` has no fixture: teach seed_row about it and decide its join rule"),
    }
}

fn rows_in(c: &Connection, t: &str, w: &str) -> i64 {
    n(c, &format!("SELECT count(*) FROM {t} WHERE world_id=?1"), [w])
}

const CHILDREN: [&str; 11] = [
    "aliases", "entry_tags", "map_pins", "board_items", "asset_blobs", "timeline_event_participants", "chapters", "mentions",
    "entry_book_states", "fact_knowledge", "book_styles",
];

#[test]
fn world_scoped_tables_lists_every_table_with_a_world_id_except_books_and_search() {
    let c = open_in_memory().unwrap();
    let t = world_scoped_tables(&c).unwrap();
    assert_eq!(
        t,
        [
            "assets", "audit_dismissals", "boards", "calendars", "entries", "entry_groups", "entry_templates", "facts", "glossary_terms",
            "maps", "relationships", "slug_redirects", "tags", "timeline_events", "view_layouts"
        ]
    );
}

#[test]
fn join_moves_every_world_scoped_row() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let tables = world_scoped_tables(&c).unwrap();
    assert!(tables.len() >= 15, "{tables:?}");
    for t in &tables {
        seed_row(&c, t, &old, "inq");
        seed_row(&c, t, &target, "tgq");
    }
    // a chapter mentioning an incoming entry, a per-book state and a knowledge record
    let ch = chapter(&c, &book, "inqhero walks in");
    let hero = s(&c, "SELECT id FROM entries WHERE name='inqhero'", []);
    c.execute("INSERT INTO entry_book_states (id, entry_id, book_id, role, created_at, updated_at) VALUES (?1,?2,?3,'lead',?4,?4)", params![new_id(), hero, book, now()])
        .unwrap();
    let fact = s(&c, "SELECT id FROM facts WHERE world_id=?1", [&old]);
    c.execute(
        "INSERT INTO fact_knowledge (id, fact_id, entry_id, learned_chapter_id, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
        params![new_id(), fact, hero, ch, now()],
    )
    .unwrap();
    for t in &tables {
        assert!(rows_in(&c, t, &old) >= 1, "{t} is seeded in the joining world");
    }
    let before: Vec<(i64, i64)> = tables.iter().map(|t| (rows_in(&c, t, &target), rows_in(&c, t, &old))).collect();
    let children: Vec<i64> = CHILDREN.iter().map(|t| n(&c, &format!("SELECT count(*) FROM {t}"), [])).collect();
    assert_eq!(n(&c, "SELECT count(*) FROM mentions WHERE chapter_id=?1 AND entry_id=?2", [&ch, &hero]), 1);

    join(&c, &book, &target);

    assert_eq!(n(&c, "SELECT count(*) FROM worlds WHERE id=?1", [&old]), 0, "the emptied world is deleted");
    for (t, (tgt, inc)) in tables.iter().zip(before) {
        assert_eq!(rows_in(&c, t, &old), 0, "{t} still has rows of the old world");
        assert_eq!(rows_in(&c, t, &target), tgt + inc, "{t}: every row moved, nothing lost to the cascade");
    }
    for (t, before) in CHILDREN.iter().zip(children) {
        assert_eq!(n(&c, &format!("SELECT count(*) FROM {t}"), []), before, "{t}: child rows are kept");
    }
    for t in ["entries_fts", "chapters_fts", "facts_fts"] {
        assert_eq!(rows_in(&c, t, &old), 0, "{t} keeps rows of the old world");
    }
    assert_eq!(n(&c, "SELECT count(*) FROM mentions WHERE chapter_id=?1 AND entry_id=?2", [&ch, &hero]), 1);
    assert_eq!(s(&c, "SELECT world_id FROM books WHERE id=?1", [&book]), target);
    assert!(fk_clean(&c));
}

#[test]
fn keep_separate_suffixes_slug_and_adds_redirect() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let t_mara = entry(&c, &target, "character", "Mara");
    let t_other = entry(&c, &target, "character", "Other");
    // the target once had entries called "Mara 2" and "Old": both slugs are taken by redirects
    c.execute("INSERT INTO slug_redirects (world_id, old_slug, entry_id) VALUES (?1,'mara-2',?2)", params![target, t_other]).unwrap();
    c.execute("INSERT INTO slug_redirects (world_id, old_slug, entry_id) VALUES (?1,'old',?2)", params![target, t_other]).unwrap();
    let mara = entry(&c, &old, "character", "Mara");
    let mara3 = entry(&c, &old, "character", "Mara 3");
    let old_e = entry(&c, &old, "item", "Old");
    let linker = entry(&c, &old, "concept", "Linker");
    let body = json!({"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"wikiLink","attrs":{"target":"Mara","entryId":mara}}]}]})
    .to_string();
    update_entry(&c, &linker, EntryUpdate { body: Some(body), ..Default::default() }).unwrap();
    assert_eq!(s(&c, "SELECT target_entry_id FROM entry_links WHERE source_entry_id=?1", [&linker]), mara);

    join_series(&c, &book, &target, &keep(&[&mara]), None).unwrap();

    let slug = |id: &str| s(&c, "SELECT slug FROM entries WHERE id=?1", [id]);
    assert_eq!(slug(&t_mara), "mara");
    assert_eq!(slug(&mara), "mara-4", "mara, mara-2 (redirect) and mara-3 (incoming) are taken");
    assert_eq!(slug(&mara3), "mara-3");
    assert_eq!(slug(&old_e), "old-2");
    assert_eq!(n(&c, "SELECT count(*) FROM entries WHERE world_id=?1 AND name='Mara'", [&target]), 2, "two Maras");
    assert_eq!(s(&c, "SELECT entry_id FROM slug_redirects WHERE world_id=?1 AND old_slug='mara'", [&target]), mara);
    assert_eq!(s(&c, "SELECT entry_id FROM slug_redirects WHERE world_id=?1 AND old_slug='old'", [&target]), t_other, "the target's redirect wins");
    assert_eq!(s(&c, "SELECT target_entry_id FROM entry_links WHERE source_entry_id=?1", [&linker]), mara, "old links still resolve");
    assert_eq!(n(&c, "SELECT count(*) FROM entries WHERE id IN (?1,?2,?3,?4) AND world_id=?5", params![mara, mara3, old_e, linker, target]), 4);
    assert!(fk_clean(&c));
}

#[test]
fn merge_choices_are_refused_for_now_and_change_nothing() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let t = entry(&c, &target, "character", "Mara");
    let m = entry(&c, &old, "character", "Mara");
    let err = join_series(&c, &book, &target, &[JoinChoice { incoming_id: m.clone(), merge_into: Some(t) }], None).unwrap_err();
    assert!(matches!(err, DbError::Invalid(_)), "{err}");
    assert_eq!(s(&c, "SELECT world_id FROM books WHERE id=?1", [&book]), old);
    let err = join_series(&c, &book, &target, &keep(&["not-an-entry"]), None).unwrap_err();
    assert!(matches!(err, DbError::Invalid(_)), "{err}");
    assert_eq!(s(&c, "SELECT world_id FROM entries WHERE id=?1", [&m]), old);
}

#[test]
fn join_refuses_invalid_joins() {
    let c = open_in_memory().unwrap();
    let a = create_standalone_book(&c, "A", None, None).unwrap();
    let sibling = create_book(&c, &a.world_id, "B", None, None).unwrap();
    let other = create_standalone_book(&c, "C", None, None).unwrap();
    let err = join_series(&c, &sibling.book_id, &other.world_id, &[], Some("S".into())).unwrap_err();
    assert!(err.to_string().contains("Leave its series first"), "{err}");
    assert!(matches!(join_series(&c, &other.book_id, &other.world_id, &[], None), Err(DbError::Invalid(_))));
    assert!(matches!(join_series(&c, &other.book_id, "nope", &[], None), Err(DbError::NotFound(_))));
}

#[test]
fn tags_fold_and_entry_tags_follow() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let te = entry(&c, &target, "character", "T");
    crate::commands::tags::add_entry_tag(&c, &te, "Villain").unwrap();
    let t_tag = s(&c, "SELECT id FROM tags WHERE world_id=?1", [&target]);
    let x = entry(&c, &old, "character", "X");
    crate::commands::tags::add_entry_tag(&c, &x, "villain").unwrap();
    crate::commands::tags::add_entry_tag(&c, &x, "Hero").unwrap();
    let in_villain = s(&c, "SELECT id FROM tags WHERE world_id=?1 AND name='villain'", [&old]);

    join(&c, &book, &target);

    assert_eq!(n(&c, "SELECT count(*) FROM tags WHERE world_id=?1", [&target]), 2);
    assert_eq!(n(&c, "SELECT count(*) FROM tags WHERE id=?1", [&in_villain]), 0, "the incoming tag folded away");
    assert_eq!(s(&c, "SELECT name FROM tags WHERE id=?1", [&t_tag]), "Villain", "the target's tag keeps its name");
    let tags_of = |e: &str| -> Vec<String> {
        c.prepare("SELECT t.name FROM entry_tags et JOIN tags t ON t.id=et.tag_id WHERE et.entry_id=?1 AND t.world_id=?2 ORDER BY t.name")
            .unwrap()
            .query_map([e, &target], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    assert_eq!(tags_of(&x), ["Hero", "Villain"]);
    assert_eq!(tags_of(&te), ["Villain"]);
    assert!(fk_clean(&c));
}

#[test]
fn glossary_clash_is_renamed() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let term = |w: &str, t: &str| {
        c.execute("INSERT INTO glossary_terms (id, world_id, term, created_at) VALUES (?1,?2,?3,?4)", params![new_id(), w, t, now()]).unwrap();
    };
    term(&target, "Aether");
    term(&target, "Wyrd");
    term(&target, "WYRD (solo)");
    term(&old, "aether");
    term(&old, "wyrd");
    term(&old, "Flux");

    join(&c, &book, &target);

    let terms: Vec<String> = c
        .prepare("SELECT term FROM glossary_terms WHERE world_id=?1 ORDER BY term")
        .unwrap()
        .query_map([&target], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(terms, ["Aether", "Flux", "WYRD (solo)", "Wyrd", "aether (Solo)", "wyrd (Solo 2)"]);
}

#[test]
fn incoming_default_calendar_is_demoted() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let t_cal = calendar(&c, &target, true);
    let in_cal = calendar(&c, &old, true);
    join(&c, &book, &target);
    assert_eq!(n(&c, "SELECT is_default FROM calendars WHERE id=?1", [&t_cal]), 1);
    assert_eq!(n(&c, "SELECT is_default FROM calendars WHERE id=?1", [&in_cal]), 0);
    assert_eq!(s(&c, "SELECT world_id FROM calendars WHERE id=?1", [&in_cal]), target);

    // a target with no calendar keeps the incoming default as its default
    let (target2, book2, old2) = series_and_solo(&c);
    let in2 = calendar(&c, &old2, true);
    join(&c, &book2, &target2);
    assert_eq!(n(&c, "SELECT is_default FROM calendars WHERE id=?1", [&in2]), 1);
}

#[test]
fn view_layouts_and_dismissals_target_wins() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let e = entry(&c, &old, "character", "E");
    let f = entry(&c, &old, "character", "F");
    c.execute("INSERT INTO audit_dismissals VALUES (?1,'chk','same','target-time')", [&target]).unwrap();
    c.execute("INSERT INTO audit_dismissals VALUES (?1,'chk','same','incoming-time')", [&old]).unwrap();
    c.execute("INSERT INTO audit_dismissals VALUES (?1,'chk','only-incoming','t')", [&old]).unwrap();
    c.execute("INSERT INTO view_layouts VALUES (?1,'graph',?2,1,1)", params![target, e]).unwrap();
    c.execute("INSERT INTO view_layouts VALUES (?1,'graph',?2,2,2)", params![old, e]).unwrap();
    c.execute("INSERT INTO view_layouts VALUES (?1,'family',?2,3,3)", params![old, f]).unwrap();

    join(&c, &book, &target);

    assert_eq!(rows_in(&c, "audit_dismissals", &target), 2);
    assert_eq!(s(&c, "SELECT dismissed_at FROM audit_dismissals WHERE world_id=?1 AND subject_key='same'", [&target]), "target-time");
    assert_eq!(rows_in(&c, "view_layouts", &target), 2);
    assert_eq!(n(&c, "SELECT CAST(x AS INTEGER) FROM view_layouts WHERE world_id=?1 AND view='graph' AND node_key=?2", [&target, &e]), 1);
    assert_eq!(n(&c, "SELECT CAST(x AS INTEGER) FROM view_layouts WHERE world_id=?1 AND view='family' AND node_key=?2", [&target, &f]), 3);
}

#[test]
fn moved_entries_append_to_sort_order() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let order = |id: &str| -> Option<i64> { c.query_row("SELECT sort_order FROM entries WHERE id=?1", [id], |r| r.get(0)).unwrap() };
    // characters: the target has an order, the incoming book has its own order plus one unplaced entry
    let t1 = entry(&c, &target, "character", "T1");
    let t2 = entry(&c, &target, "character", "T2");
    reorder_entries(&c, &target, "character", &[t2.clone(), t1.clone()]).unwrap();
    let a = entry(&c, &old, "character", "A");
    let b = entry(&c, &old, "character", "B");
    reorder_entries(&c, &old, "character", &[b.clone(), a.clone()]).unwrap();
    let unplaced = entry(&c, &old, "character", "C");
    c.execute("UPDATE entries SET sort_order=NULL WHERE id=?1", [&unplaced]).unwrap();
    // places: neither side has an order
    let tp = entry(&c, &target, "place", "TP");
    let ip = entry(&c, &old, "place", "IP");
    // items: only the incoming book has an order, so the target's items are placed first, alphabetically
    let zed = entry(&c, &target, "item", "Zed");
    let amy = entry(&c, &target, "item", "Amy");
    let i1 = entry(&c, &old, "item", "I1");
    let i2 = entry(&c, &old, "item", "I2");
    reorder_entries(&c, &old, "item", &[i2.clone(), i1.clone()]).unwrap();
    // groups append after the target's groups of the same type
    let tg = new_id();
    let ig = new_id();
    c.execute("INSERT INTO entry_groups (id, world_id, entry_type, name, sort_order) VALUES (?1,?2,'character','TG',1)", params![tg, target]).unwrap();
    c.execute("INSERT INTO entry_groups (id, world_id, entry_type, name, sort_order) VALUES (?1,?2,'character','IG',1)", params![ig, old]).unwrap();

    join(&c, &book, &target);

    assert_eq!((order(&t2), order(&t1)), (Some(1), Some(2)), "the target's order is kept");
    assert_eq!((order(&b), order(&a), order(&unplaced)), (Some(3), Some(4), Some(5)));
    assert_eq!((order(&tp), order(&ip)), (None, None), "unordered stays unordered");
    assert_eq!((order(&amy), order(&zed), order(&i2), order(&i1)), (Some(1), Some(2), Some(3), Some(4)));
    assert_eq!(n(&c, "SELECT sort_order FROM entry_groups WHERE id=?1", [&tg]), 1);
    assert_eq!(n(&c, "SELECT sort_order FROM entry_groups WHERE id=?1", [&ig]), 2);
}

#[test]
fn search_finds_moved_chapters_and_entries_in_new_world() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let e = entry(&c, &old, "character", "Quixotal");
    crate::commands::entries::add_alias(&c, &e, "Zanthor", "alias", false, false).unwrap();
    let ch = chapter(&c, &book, "a glimmerword appears");
    c.execute("INSERT INTO facts (id, world_id, text, created_at, updated_at) VALUES (?1,?2,'murkfact',?3,?3)", params![new_id(), old, now()]).unwrap();

    join(&c, &book, &target);

    let hits = search(&c, &target, "zanthor", SearchScope::All, 10).unwrap();
    assert_eq!(hits.entries.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), [e.as_str()], "found by alias");
    assert_eq!(search(&c, &target, "quixotal", SearchScope::All, 10).unwrap().entries.len(), 1);
    let hits = search(&c, &target, "glimmerword", SearchScope::All, 10).unwrap();
    assert_eq!(hits.chapters.iter().map(|h| h.chapter_id.as_str()).collect::<Vec<_>>(), [ch.as_str()]);
    assert_eq!(search(&c, &target, "murkfact", SearchScope::All, 10).unwrap().facts.len(), 1);
    for t in ["entries_fts", "chapters_fts", "facts_fts"] {
        assert_eq!(rows_in(&c, t, &old), 0, "{t}");
    }
    assert_eq!(n(&c, "SELECT count(*) FROM entries_fts WHERE entry_id=?1", [&e]), 1, "one index row per entry");
    assert_eq!(n(&c, "SELECT count(*) FROM chapters_fts WHERE chapter_id=?1", [&ch]), 1);
}

#[test]
fn joined_book_goes_last_and_combine_puts_it_first() {
    let c = open_in_memory().unwrap();
    let (target, book, _) = series_and_solo(&c);
    let w = join(&c, &book, &target);
    assert_eq!(w.world_id, target);
    assert!(w.is_series);
    assert_eq!(w.books.iter().map(|b| (b.title.as_str(), b.series_order)).collect::<Vec<_>>(), [("One", 1), ("Two", 2), ("Solo", 3)]);

    let a = create_standalone_book(&c, "Acted", None, None).unwrap();
    let other = create_standalone_book(&c, "Other", None, None).unwrap();
    let w = join_series(&c, &a.book_id, &other.world_id, &[], Some("Saga".into())).unwrap();
    assert_eq!(w.books.iter().map(|b| (b.title.as_str(), b.series_order)).collect::<Vec<_>>(), [("Acted", 1), ("Other", 2)]);
    assert_eq!(titles_in(&c, &other.world_id), ["Acted", "Other"]);
}

fn titles_in(c: &Connection, w: &str) -> Vec<String> {
    list_books(c, w).unwrap().into_iter().map(|b| b.title).collect()
}

#[test]
fn combine_requires_a_valid_name_and_sets_is_series() {
    let c = open_in_memory().unwrap();
    let a = create_standalone_book(&c, "A", None, None).unwrap();
    let b = create_standalone_book(&c, "B", None, None).unwrap();
    for bad in [None, Some("   ".to_string()), Some("x".repeat(81))] {
        let err = join_series(&c, &a.book_id, &b.world_id, &[], bad).unwrap_err();
        assert!(matches!(err, DbError::Invalid(_)), "{err}");
        assert_eq!(s(&c, "SELECT world_id FROM books WHERE id=?1", [&a.book_id]), a.world_id, "nothing moved");
    }
    let w = join_series(&c, &a.book_id, &b.world_id, &[], Some(format!("  {}  ", "y".repeat(80)))).unwrap();
    assert_eq!(w.name, "y".repeat(80));
    assert!(w.is_series);
    assert_eq!(n(&c, "SELECT is_series FROM worlds WHERE id=?1", [&b.world_id]), 1);
    assert_eq!(s(&c, "SELECT name FROM worlds WHERE id=?1", [&b.world_id]), "y".repeat(80));

    // joining an existing series ignores the name, and so does a named series of one
    let solo = create_standalone_book(&c, "Solo", None, None).unwrap();
    let w = join_series(&c, &solo.book_id, &b.world_id, &[], Some("Ignored".into())).unwrap();
    assert_eq!(w.name, "y".repeat(80));
    let one = create_standalone_book(&c, "One", None, None).unwrap();
    crate::commands::books::name_series(&c, &one.world_id, "Named").unwrap();
    let late = create_standalone_book(&c, "Late", None, None).unwrap();
    let w = join_series(&c, &late.book_id, &one.world_id, &[], None).unwrap();
    assert_eq!(w.name, "Named");
    assert_eq!(w.books.iter().map(|b| (b.title.as_str(), b.series_order)).collect::<Vec<_>>(), [("One", 1), ("Late", 2)]);
}

/// Every row of every table (search tables and their shadow tables included), sorted.
fn snapshot(c: &Connection) -> Vec<String> {
    let tables: Vec<String> = c
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mut out = vec![];
    for t in tables {
        let mut st = c.prepare(&format!("SELECT * FROM \"{t}\"")).unwrap();
        let cols = st.column_count();
        let mut rows: Vec<String> = st
            .query_map([], |r| Ok((0..cols).map(|i| format!("{:?}", r.get_ref(i).unwrap())).collect::<Vec<_>>().join("|")))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        rows.sort();
        out.extend(rows.into_iter().map(|r| format!("{t}: {r}")));
    }
    out
}

#[test]
fn join_rolls_back_on_failure() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    for t in world_scoped_tables(&c).unwrap() {
        seed_row(&c, &t, &old, "inq");
        seed_row(&c, &t, &target, "tgq");
    }
    entry(&c, &target, "character", "Mara");
    entry(&c, &old, "character", "Mara");
    calendar(&c, &target, true);
    calendar(&c, &old, true);
    chapter(&c, &book, "inqhero and Mara");
    let before = snapshot(&c);
    assert!(before.len() > 100);

    let err = join_series_with(&c, &book, &target, &[], None, Some("before_commit")).unwrap_err();
    assert!(err.to_string().contains("before_commit"), "{err}");
    assert_eq!(snapshot(&c), before, "nothing changed");
    // and the same join without the failure goes through
    join(&c, &book, &target);
    assert_eq!(n(&c, "SELECT count(*) FROM worlds WHERE id=?1", [&old]), 0);
}

#[test]
fn moved_chapters_keep_their_mentions_and_the_active_book() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let bran = entry(&c, &old, "character", "Brannoch");
    let ch = chapter(&c, &book, "Brannoch rode north");
    set_active_book(&c, &book).unwrap();
    // the series already talks about Brannoch, who only exists in the joining book so far
    let series_book = s(&c, "SELECT id FROM books WHERE world_id=?1 ORDER BY series_order LIMIT 1", [&target]);
    let series_ch = chapter(&c, &series_book, "they feared Brannoch");
    let linker = entry(&c, &target, "concept", "Fear");
    update_entry(&c, &linker, EntryUpdate { body: Some(doc("see [[Brannoch]]")), ..Default::default() }).unwrap();
    let link = |c: &Connection| -> Option<String> {
        c.query_row("SELECT target_entry_id FROM entry_links WHERE source_entry_id=?1", [&linker], |r| r.get(0)).unwrap()
    };
    assert_eq!(link(&c), None, "a broken link before the join");

    join(&c, &book, &target);

    let apps = entry_appearances(&c, &bran).unwrap();
    assert_eq!(apps.iter().map(|a| a.chapter_id.as_str()).collect::<Vec<_>>(), [series_ch.as_str(), ch.as_str()], "mentions are rescanned");
    assert_eq!(link(&c), Some(bran.clone()), "wiki links are rebuilt");
    assert_eq!(s(&c, "SELECT world_id FROM entries WHERE id=?1", [&bran]), target);
    let active = active_book(&c).unwrap();
    assert_eq!((active.book_id.as_str(), active.world_id.as_str()), (book.as_str(), target.as_str()));
    assert!(fk_clean(&c));
}
