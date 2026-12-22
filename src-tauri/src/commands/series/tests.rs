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

pub(super) fn n(c: &Connection, sql: &str, p: impl rusqlite::Params) -> i64 {
    c.query_row(sql, p, |r| r.get(0)).unwrap()
}
fn s(c: &Connection, sql: &str, p: impl rusqlite::Params) -> String {
    c.query_row(sql, p, |r| r.get(0)).unwrap()
}
fn doc(t: &str) -> String {
    json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":t}]}]}).to_string()
}
pub(super) fn chapter(c: &Connection, book: &str, body: &str) -> String {
    let ch = create_chapter(c, book, "chapter", None, "Chapter", None).unwrap();
    save_chapter_content(c, &ch.id, &doc(body), 300).unwrap();
    ch.id
}
pub(super) fn entry(c: &Connection, w: &str, ty: &str, name: &str) -> String {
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
pub(super) const MONTHS: &str = r#"[{"name":"M","days":30}]"#;
pub(super) fn calendar(c: &Connection, w: &str, default: bool) -> String {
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
fn choice_for_an_entry_outside_the_book_is_refused() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let m = entry(&c, &old, "character", "Mara");
    let err = join_series(&c, &book, &target, &keep(&["not-an-entry"]), None).unwrap_err();
    assert!(matches!(err, DbError::Invalid(_)), "{err}");
    assert_eq!(s(&c, "SELECT world_id FROM entries WHERE id=?1", [&m]), old);
    assert_eq!(s(&c, "SELECT world_id FROM books WHERE id=?1", [&book]), old);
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
pub(super) fn snapshot(c: &Connection) -> Vec<String> {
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

#[test]
fn incoming_redirect_with_the_same_old_slug_as_a_target_redirect_is_dropped() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let t = entry(&c, &target, "character", "Tess");
    let i = entry(&c, &old, "character", "Ivo");
    c.execute("INSERT INTO slug_redirects (world_id, old_slug, entry_id) VALUES (?1,'ghost',?2)", params![target, t]).unwrap();
    c.execute("INSERT INTO slug_redirects (world_id, old_slug, entry_id) VALUES (?1,'ghost',?2)", params![old, i]).unwrap();
    join(&c, &book, &target);
    assert_eq!(s(&c, "SELECT entry_id FROM slug_redirects WHERE world_id=?1 AND old_slug='ghost'", [&target]), t, "the target's redirect survives");
    assert_eq!(n(&c, "SELECT count(*) FROM slug_redirects WHERE old_slug='ghost'", []), 1);
    assert_eq!(s(&c, "SELECT world_id FROM entries WHERE id=?1", [&i]), target);
}

// ---------------------------------------------------------------
// merge
// ---------------------------------------------------------------

use crate::commands::entries::{add_alias, get_entry};
use crate::commands::links::resolve_slug;
use crate::commands::tags::add_entry_tag;

fn merge(inc: &str, into: &str) -> JoinChoice {
    JoinChoice { incoming_id: inc.to_string(), merge_into: Some(into.to_string()) }
}
/// An entry with a chosen id (to control the order of ids), with its primary alias like `create_entry` makes.
fn raw_entry(c: &Connection, w: &str, id: &str, ty: &str, name: &str) -> String {
    c.execute(
        "INSERT INTO entries (id, world_id, type, name, slug, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?6)",
        params![id, w, ty, name, crate::commands::entries::slugify(name), now()],
    )
    .unwrap();
    c.execute("INSERT INTO aliases (id, entry_id, alias, kind) VALUES (?1,?2,?3,'primary')", params![new_id(), id, name]).unwrap();
    id.to_string()
}
fn set_body(c: &Connection, id: &str, text: &str) {
    update_entry(c, id, EntryUpdate { body: Some(doc(text)), ..Default::default() }).unwrap();
}
/// The top-level nodes of a TipTap doc as text: a horizontal rule is `---`, anything else its text.
fn nodes(docstr: &str) -> Vec<String> {
    fn text(v: &serde_json::Value) -> String {
        if let Some(t) = v.get("text").and_then(|t| t.as_str()) {
            return t.to_string();
        }
        v.get("content").and_then(|c| c.as_array()).map(|a| a.iter().map(text).collect::<String>()).unwrap_or_default()
    }
    let v: serde_json::Value = serde_json::from_str(docstr).unwrap();
    v.get("content")
        .and_then(|c| c.as_array())
        .map(|a| a.iter().map(|n| if n["type"] == "horizontalRule" { "---".to_string() } else { text(n) }).collect())
        .unwrap_or_default()
}
fn image(c: &Connection, w: &str) -> String {
    let id = new_id();
    c.execute(
        "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, alt_text, created_at)
         VALUES (?1,?2,'p','f.png','image/png',1,'h','alt',?3)",
        params![id, w, now()],
    )
    .unwrap();
    id
}
fn strings(c: &Connection, sql: &str, p: impl rusqlite::Params) -> Vec<String> {
    c.prepare(sql).unwrap().query_map(p, |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
}
fn entry_fk_columns(c: &Connection) -> Vec<(String, String)> {
    c.prepare(
        "SELECT m.name, p.\"from\" FROM sqlite_master m, pragma_foreign_key_list(m.name) p
         WHERE m.type='table' AND p.\"table\"='entries' ORDER BY 1, 2",
    )
    .unwrap()
    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
    .unwrap()
    .collect::<Result<_, _>>()
    .unwrap()
}

#[test]
fn merge_appends_body_and_keeps_series_fields() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let group = new_id();
    c.execute("INSERT INTO entry_groups (id, world_id, entry_type, name, sort_order) VALUES (?1,?2,'character','Crew',1)", params![group, target]).unwrap();
    let s_img = image(&c, &target);
    let i_img = image(&c, &old);
    let sm = entry(&c, &target, "character", "Mara");
    update_entry(
        &c,
        &sm,
        EntryUpdate {
            summary: Some(Some("A captain".into())),
            fields: Some(json!({"role": "captain", "age": "30"})),
            body: Some(doc("Series body")),
            notes: Some(doc("series notes")),
            profile_asset_id: Some(Some(s_img.clone())),
            ..Default::default()
        },
    )
    .unwrap();
    c.execute("UPDATE entries SET group_id=?1 WHERE id=?2", params![group, sm]).unwrap();
    let im = entry(&c, &old, "character", "Mara");
    update_entry(
        &c,
        &im,
        EntryUpdate {
            summary: Some(Some("A pilot".into())),
            fields: Some(json!({"role": "pilot", "age": "30", "eyes": "green", "quirks": [{"text": "hums", "note": "off-key"}], "blank": ""})),
            body: Some(doc("Book body")),
            notes: Some(doc("book notes")),
            profile_asset_id: Some(Some(i_img.clone())),
            ..Default::default()
        },
    )
    .unwrap();
    // a series entry with an empty body, and an incoming entry with nothing new to add
    let s2 = entry(&c, &target, "item", "Lamp");
    let i2 = entry(&c, &old, "item", "Lamp");
    set_body(&c, &i2, "It glows");
    let s3 = entry(&c, &target, "place", "Port");
    set_body(&c, &s3, "Harbour");
    let s3_body = s(&c, "SELECT body FROM entries WHERE id=?1", [&s3]);
    let i3 = entry(&c, &old, "place", "Port");

    join_series(&c, &book, &target, &[merge(&im, &sm), merge(&i2, &s2), merge(&i3, &s3)], None).unwrap();

    assert_eq!(n(&c, "SELECT count(*) FROM entries WHERE id IN (?1,?2,?3)", params![im, i2, i3]), 0, "merged-away entries are gone");
    let e = get_entry(&c, &sm).unwrap();
    assert_eq!(e.world_id, target);
    assert_eq!(e.summary.name, "Mara");
    assert_eq!(e.summary.summary.as_deref(), Some("A captain"));
    assert_eq!(e.fields, json!({"role": "captain", "age": "30"}));
    assert_eq!(e.profile_asset_id, Some(s_img));
    assert_eq!(s(&c, "SELECT group_id FROM entries WHERE id=?1", [&sm]), group);
    assert_eq!(
        nodes(&e.body),
        ["Series body", "---", "From Solo", "Book body", "Summary: A pilot", "eyes: green", "quirks: hums (off-key)", "role: pilot"]
    );
    assert_eq!(nodes(&e.notes), ["series notes", "---", "From Solo", "book notes"]);
    let body_text = s(&c, "SELECT body_text FROM entries WHERE id=?1", [&sm]);
    assert!(body_text.contains("Book body") && body_text.contains("A pilot"), "{body_text}");
    assert_eq!(s(&c, "SELECT world_id FROM assets WHERE id=?1", [&i_img]), target, "the incoming image is kept in the series");
    assert_eq!(nodes(&s(&c, "SELECT body FROM entries WHERE id=?1", [&s2])), ["---", "From Solo", "It glows"]);
    assert_eq!(s(&c, "SELECT body FROM entries WHERE id=?1", [&s3]), s3_body, "nothing to add: no divider");
    assert!(fk_clean(&c));
}

#[test]
fn merge_folds_aliases_and_tags() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let sm = entry(&c, &target, "character", "Mara");
    add_alias(&c, &sm, "Captain", "alias", false, false).unwrap();
    add_entry_tag(&c, &sm, "Villain").unwrap();
    let i1 = entry(&c, &old, "character", "Marra");
    add_alias(&c, &i1, "captain", "alias", false, false).unwrap();
    add_alias(&c, &i1, "Grey", "title", false, false).unwrap();
    add_entry_tag(&c, &i1, "villain").unwrap();
    add_entry_tag(&c, &i1, "Pilot").unwrap();
    // a second incoming entry merged into the same series entry
    let i2 = entry(&c, &old, "character", "mara");
    add_alias(&c, &i2, "Red", "nickname", false, false).unwrap();
    add_entry_tag(&c, &i2, "Pilot").unwrap();

    join_series(&c, &book, &target, &[merge(&i1, &sm), merge(&i2, &sm)], None).unwrap();

    let aliases: Vec<(String, String)> = c
        .prepare("SELECT alias, kind FROM aliases WHERE entry_id=?1 ORDER BY alias")
        .unwrap()
        .query_map([&sm], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let want: Vec<(String, String)> = [("Captain", "alias"), ("Grey", "title"), ("Mara", "primary"), ("Marra", "alias"), ("Red", "nickname")]
        .iter()
        .map(|(a, k)| (a.to_string(), k.to_string()))
        .collect();
    assert_eq!(aliases, want, "the incoming name becomes an alias, duplicates are skipped, one primary");
    let tags = strings(&c, "SELECT t.name FROM entry_tags et JOIN tags t ON t.id=et.tag_id WHERE et.entry_id=?1 ORDER BY t.name", [&sm]);
    assert_eq!(tags, ["Pilot", "Villain"]);
    assert_eq!(strings(&c, "SELECT name FROM tags WHERE world_id=?1 ORDER BY name", [&target]), ["Pilot", "Villain"]);
    let hits = search(&c, &target, "grey", SearchScope::All, 10).unwrap();
    assert_eq!(hits.entries.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), [sm.as_str()]);
    assert!(fk_clean(&c));
}

/// Seeds a row whose `table.col` points at the incoming entry `inc` (named "Marra", in world `old`, whose book is
/// `book`). Returns a query and its first parameter: after the merge the query must count 1 with ?2 = the survivor,
/// meaning that same row (or, for derived tables, its rebuilt equivalent) now points at the survivor. Panics on a
/// column it doesn't know, so a new reference to entries must be taught here (and its merge rule decided).
fn seed_ref(c: &Connection, table: &str, col: &str, inc: &str, old: &str, book: &str) -> (String, String) {
    let ts = now();
    let by_id = |id: String| (format!("SELECT count(*) FROM {table} WHERE id=?1 AND {col}=?2"), id);
    let map = || {
        let m = new_id();
        c.execute("INSERT INTO maps (id, world_id, name, created_at, updated_at) VALUES (?1,?2,'M',?3,?3)", params![m, old, ts]).unwrap();
        m
    };
    let event = || {
        let cal = calendar(c, old, false);
        let ev = new_id();
        c.execute(
            "INSERT INTO timeline_events (id, world_id, calendar_id, title, start_year, created_at, updated_at) VALUES (?1,?2,?3,'E',1,?4,?4)",
            params![ev, old, cal, ts],
        )
        .unwrap();
        ev
    };
    match (table, col) {
        ("aliases", "entry_id") => {
            add_alias(c, inc, "Greyling", "alias", false, false).unwrap();
            ("SELECT count(*) FROM aliases WHERE alias=?1 AND entry_id=?2".into(), "Greyling".into())
        }
        ("board_items", "entry_id") => {
            let b = new_id();
            c.execute("INSERT INTO boards (id, world_id, name, created_at, updated_at) VALUES (?1,?2,'B',?3,?3)", params![b, old, ts]).unwrap();
            let id = new_id();
            c.execute(
                "INSERT INTO board_items (id, board_id, kind, x, y, width, height, entry_id, created_at, updated_at) VALUES (?1,?2,'entry',0,0,1,1,?3,?4,?4)",
                params![id, b, inc, ts],
            )
            .unwrap();
            by_id(id)
        }
        ("chapters", "location_entry_id") | ("chapters", "pov_entry_id") => {
            let ch = chapter(c, book, "quiet");
            c.execute(&format!("UPDATE chapters SET {col}=?1 WHERE id=?2"), params![inc, ch]).unwrap();
            by_id(ch)
        }
        ("entries", "parent_id") => {
            let child = entry(c, old, "character", "Kidling");
            c.execute("UPDATE entries SET parent_id=?1 WHERE id=?2", params![inc, child]).unwrap();
            by_id(child)
        }
        ("entry_book_states", "entry_id") => {
            let id = new_id();
            c.execute(
                "INSERT INTO entry_book_states (id, entry_id, book_id, role, created_at, updated_at) VALUES (?1,?2,?3,'lead',?4,?4)",
                params![id, inc, book, ts],
            )
            .unwrap();
            by_id(id)
        }
        ("entry_links", "source_entry_id") => {
            entry(c, old, "concept", "Anchorite");
            set_body(c, inc, "see [[Anchorite]]");
            ("SELECT count(*) FROM entry_links WHERE target_text=?1 AND source_entry_id=?2".into(), "Anchorite".into())
        }
        ("entry_links", "target_entry_id") => {
            let linker = entry(c, old, "concept", "Linker");
            set_body(c, &linker, "about [[Marra]]");
            ("SELECT count(*) FROM entry_links WHERE source_entry_id=?1 AND target_entry_id=?2".into(), linker)
        }
        ("entry_tags", "entry_id") => {
            add_entry_tag(c, inc, "Brave").unwrap();
            ("SELECT count(*) FROM entry_tags et JOIN tags t ON t.id=et.tag_id WHERE t.name=?1 AND et.entry_id=?2".into(), "Brave".into())
        }
        ("fact_knowledge", "entry_id") | ("facts", "about_entry_id") => {
            let f = new_id();
            let about = if table == "facts" { Some(inc) } else { None };
            c.execute(
                "INSERT INTO facts (id, world_id, about_entry_id, text, created_at, updated_at) VALUES (?1,?2,?3,'a secret',?4,?4)",
                params![f, old, about, ts],
            )
            .unwrap();
            if table == "facts" {
                return by_id(f);
            }
            let id = new_id();
            c.execute("INSERT INTO fact_knowledge (id, fact_id, entry_id, created_at, updated_at) VALUES (?1,?2,?3,?4,?4)", params![id, f, inc, ts]).unwrap();
            by_id(id)
        }
        ("family_links", _) => {
            let other = entry(c, old, "character", if col == "parent_id" { "Child" } else { "Elder" });
            let (p, ch) = if col == "parent_id" { (inc.to_string(), other) } else { (other, inc.to_string()) };
            let id = new_id();
            c.execute("INSERT INTO family_links (id, parent_id, child_id) VALUES (?1,?2,?3)", params![id, p, ch]).unwrap();
            by_id(id)
        }
        ("map_paths", "entry_id") => {
            let id = new_id();
            c.execute("INSERT INTO map_paths (id, map_id, entry_id, points) VALUES (?1,?2,?3,'[]')", params![id, map(), inc]).unwrap();
            by_id(id)
        }
        ("map_pins", "entry_id") => {
            let id = new_id();
            c.execute("INSERT INTO map_pins (id, map_id, entry_id, label, x, y) VALUES (?1,?2,?3,'p',0.5,0.5)", params![id, map(), inc]).unwrap();
            by_id(id)
        }
        ("map_regions", "entry_id") => {
            let id = new_id();
            c.execute("INSERT INTO map_regions (id, map_id, entry_id, label, points) VALUES (?1,?2,?3,'r','[]')", params![id, map(), inc]).unwrap();
            by_id(id)
        }
        ("maps", "entry_id") => {
            let id = map();
            c.execute("UPDATE maps SET entry_id=?1 WHERE id=?2", params![inc, id]).unwrap();
            by_id(id)
        }
        ("memberships", _) => {
            let other = entry(c, old, if col == "character_id" { "faction" } else { "character" }, if col == "character_id" { "Guild" } else { "Zed" });
            let (ch, g) = if col == "character_id" { (inc.to_string(), other) } else { (other, inc.to_string()) };
            let id = new_id();
            c.execute("INSERT INTO memberships (id, character_id, group_id) VALUES (?1,?2,?3)", params![id, ch, g]).unwrap();
            by_id(id)
        }
        ("mentions", "entry_id") => {
            let ch = chapter(c, book, "Marra waved");
            ("SELECT count(*) FROM mentions WHERE chapter_id=?1 AND entry_id=?2".into(), ch)
        }
        ("partnerships", _) => {
            let other = entry(c, old, "character", if col == "entry_a_id" { "Quin" } else { "Rhea" });
            let (a, b) = if col == "entry_a_id" { (inc.to_string(), other) } else { (other, inc.to_string()) };
            let id = new_id();
            c.execute("INSERT INTO partnerships (id, entry_a_id, entry_b_id) VALUES (?1,?2,?3)", params![id, a, b]).unwrap();
            by_id(id)
        }
        ("relationships", _) => {
            let other = entry(c, old, "character", if col == "from_entry_id" { "Xeno" } else { "Yara" });
            let (f, t) = if col == "from_entry_id" { (inc.to_string(), other) } else { (other, inc.to_string()) };
            let id = new_id();
            c.execute(
                "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, created_at) VALUES (?1,?2,?3,?4,'ally',?5)",
                params![id, old, f, t, ts],
            )
            .unwrap();
            by_id(id)
        }
        ("sibling_links", _) => {
            // the other sibling's id sorts after (column a) or before (column b) the incoming id
            let (oid, name) = if col == "entry_a_id" { ("fffffffe-0000-7000-8000-000000000000", "Hisib") } else { ("00000000-0000-7000-8000-000000000001", "Losib") };
            let other = raw_entry(c, old, oid, "character", name);
            let (a, b) = if col == "entry_a_id" { (inc.to_string(), other) } else { (other, inc.to_string()) };
            assert!(a < b);
            let id = new_id();
            c.execute("INSERT INTO sibling_links (id, entry_a_id, entry_b_id) VALUES (?1,?2,?3)", params![id, a, b]).unwrap();
            ("SELECT count(*) FROM sibling_links WHERE id=?1 AND ?2 IN (entry_a_id, entry_b_id) AND entry_a_id < entry_b_id".into(), id)
        }
        ("slug_redirects", "entry_id") => {
            c.execute("INSERT INTO slug_redirects (world_id, old_slug, entry_id) VALUES (?1,'marra-once',?2)", params![old, inc]).unwrap();
            ("SELECT count(*) FROM slug_redirects WHERE old_slug=?1 AND entry_id=?2".into(), "marra-once".into())
        }
        ("timeline_event_participants", "entry_id") => {
            let ev = event();
            c.execute("INSERT INTO timeline_event_participants (event_id, entry_id) VALUES (?1,?2)", params![ev, inc]).unwrap();
            ("SELECT count(*) FROM timeline_event_participants WHERE event_id=?1 AND entry_id=?2".into(), ev)
        }
        ("timeline_events", "entry_id") => {
            let ev = event();
            c.execute("UPDATE timeline_events SET entry_id=?1 WHERE id=?2", params![inc, ev]).unwrap();
            by_id(ev)
        }
        ("view_layouts", "node_key") => {
            c.execute("INSERT INTO view_layouts (world_id, view, node_key, x, y) VALUES (?1,'family',?2,1,2)", params![old, inc]).unwrap();
            ("SELECT count(*) FROM view_layouts WHERE view=?1 AND node_key=?2".into(), "family".into())
        }
        _ => panic!("{table}.{col} references entries(id) but has no fixture: teach seed_ref about it and decide its merge rule"),
    }
}

#[test]
fn merge_repoints_every_entry_reference() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let sm = entry(&c, &target, "character", "Mara");
    let inc = entry(&c, &old, "character", "Marra");
    let cols = entry_fk_columns(&c);
    assert!(cols.len() >= 30, "{cols:?}");
    let checks: Vec<((String, String), (String, String))> =
        cols.iter().map(|(t, col)| ((t.clone(), col.clone()), seed_ref(&c, t, col, &inc, &old, &book))).collect();
    for ((t, col), _) in &checks {
        assert!(n(&c, &format!("SELECT count(*) FROM {t} WHERE {col}=?1"), [&inc]) >= 1, "{t}.{col} is seeded");
    }

    join_series(&c, &book, &target, &[merge(&inc, &sm)], None).unwrap();

    for ((t, col), (sql, key)) in &checks {
        assert_eq!(n(&c, sql, params![key, sm]), 1, "{t}.{col}: the row now points at the series entry");
        assert_eq!(n(&c, &format!("SELECT count(*) FROM {t} WHERE {col}=?1"), [&inc]), 0, "{t}.{col}");
    }
    assert_eq!(n(&c, "SELECT count(*) FROM entries WHERE id=?1", [&inc]), 0);
    assert!(fk_clean(&c));
}

#[test]
fn merge_collapses_duplicate_relationships_and_links() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let ts = now();
    let rel = |w: &str, f: &str, t: &str, kind: &str, label: Option<&str>, desc: Option<&str>| {
        let id = new_id();
        c.execute(
            "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, label, description, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![id, w, f, t, kind, label, desc, ts],
        )
        .unwrap();
        id
    };
    let member = |ch: &str, g: &str, role: &str| {
        c.execute("INSERT INTO memberships (id, character_id, group_id, role) VALUES (?1,?2,?3,?4)", params![new_id(), ch, g, role]).unwrap();
    };
    let partner = |a: &str, b: &str, notes: &str| {
        c.execute("INSERT INTO partnerships (id, entry_a_id, entry_b_id, notes) VALUES (?1,?2,?3,?4)", params![new_id(), a, b, notes]).unwrap();
    };
    let family = |p: &str, ch: &str, notes: Option<&str>| {
        c.execute("INSERT INTO family_links (id, parent_id, child_id, notes) VALUES (?1,?2,?3,?4)", params![new_id(), p, ch, notes]).unwrap();
    };
    let sm = entry(&c, &target, "character", "Mara");
    let bob = entry(&c, &target, "character", "Bob");
    let guild = entry(&c, &target, "faction", "Guild");
    let elder = entry(&c, &target, "character", "Elder");
    rel(&target, &sm, &bob, "ally", None, Some("old friends"));
    member(&sm, &guild, "captain");
    partner(&sm, &bob, "wed in spring");
    family(&elder, &sm, None);
    let im = entry(&c, &old, "character", "Mara");
    let bob2 = entry(&c, &old, "character", "Bob");
    let guild2 = entry(&c, &old, "faction", "Guild");
    let elder2 = entry(&c, &old, "character", "Elder");
    rel(&old, &im, &bob2, "ally", Some("shipmate"), Some("met at sea"));
    rel(&old, &im, &bob2, "rival", None, None);
    member(&im, &guild2, "pilot");
    // the same marriage, recorded the other way round: identical, so it collapses
    partner(&bob2, &im, "wed in spring");
    // a second marriage in the joining book ended in death: different, so it is kept as its own row
    c.execute("INSERT INTO partnerships (id, entry_a_id, entry_b_id, end_reason) VALUES (?1,?2,?3,'death')", params![new_id(), im, bob2]).unwrap();
    family(&elder2, &im, Some("adopted at five"));

    join_series(&c, &book, &target, &[merge(&im, &sm), merge(&bob2, &bob), merge(&guild2, &guild), merge(&elder2, &elder)], None).unwrap();

    let kinds = strings(&c, "SELECT kind FROM relationships WHERE from_entry_id=?1 AND to_entry_id=?2 ORDER BY kind", [&sm, &bob]);
    assert_eq!(kinds, ["ally", "rival"], "the duplicate ally collapses, the rival stays");
    assert_eq!(n(&c, "SELECT count(*) FROM relationships", []), 2);
    let (label, desc): (Option<String>, String) = c
        .query_row("SELECT label, description FROM relationships WHERE kind='ally'", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!(label.as_deref(), Some("shipmate"), "an empty value is filled from the duplicate");
    assert_eq!(desc, "old friends\n\nFrom Solo: met at sea", "differing text is kept");
    let (role, notes): (String, String) =
        c.query_row("SELECT role, notes FROM memberships WHERE character_id=?1 AND group_id=?2", [&sm, &guild], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(n(&c, "SELECT count(*) FROM memberships", []), 1);
    assert_eq!((role.as_str(), notes.as_str()), ("captain", "From Solo, role: pilot"));
    assert_eq!(n(&c, "SELECT count(*) FROM partnerships", []), 2, "the identical marriage collapsed, the one that ended is kept");
    assert_eq!(s(&c, "SELECT notes FROM partnerships WHERE end_reason IS NULL", []), "wed in spring", "identical text is not repeated");
    assert_eq!(
        n(&c, "SELECT count(*) FROM partnerships WHERE end_reason='death' AND ?1 IN (entry_a_id, entry_b_id) AND ?2 IN (entry_a_id, entry_b_id)", [&sm, &bob]),
        1,
        "the joining book's ended marriage survives, re-pointed"
    );
    assert_eq!(n(&c, "SELECT count(*) FROM family_links", []), 1);
    assert_eq!(s(&c, "SELECT notes FROM family_links WHERE parent_id=?1 AND child_id=?2", [&elder, &sm]), "adopted at five");
    assert!(fk_clean(&c));
}

#[test]
fn merge_that_would_make_someone_their_own_ancestor_is_refused() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let family = |p: &str, ch: &str| {
        c.execute("INSERT INTO family_links (id, parent_id, child_id) VALUES (?1,?2,?3)", params![new_id(), p, ch]).unwrap();
    };
    let t1 = entry(&c, &target, "character", "Ada");
    let t2 = entry(&c, &target, "character", "Ben");
    family(&t1, &t2);
    let a = entry(&c, &old, "character", "Ben");
    let b = entry(&c, &old, "character", "Ada");
    family(&a, &b);
    let err = join_series(&c, &book, &target, &[merge(&a, &t2), merge(&b, &t1)], None).unwrap_err();
    assert!(matches!(err, DbError::Invalid(_)), "{err}");
    assert!(err.to_string().contains("own ancestor"), "{err}");
    assert_eq!(s(&c, "SELECT world_id FROM books WHERE id=?1", [&book]), old, "nothing changed");
    assert_eq!(n(&c, "SELECT count(*) FROM entries WHERE id IN (?1,?2)", [&a, &b]), 2);
}

#[test]
fn merge_keeps_incoming_book_states() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let state = |e: &str, b: &str, role: &str, summary: &str| {
        let id = new_id();
        c.execute(
            "INSERT INTO entry_book_states (id, entry_id, book_id, role, summary, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?6)",
            params![id, e, b, role, summary, now()],
        )
        .unwrap();
        id
    };
    let one = s(&c, "SELECT id FROM books WHERE world_id=?1 ORDER BY series_order LIMIT 1", [&target]);
    let sm = entry(&c, &target, "character", "Mara");
    state(&sm, &one, "cameo", "");
    let im = entry(&c, &old, "character", "Mara");
    let kept = state(&im, &book, "lead", "starts on the quayside");
    crate::commands::entries::reindex_entry(&c, &im).unwrap();

    join_series(&c, &book, &target, &[merge(&im, &sm)], None).unwrap();

    assert_eq!(n(&c, "SELECT count(*) FROM entry_book_states WHERE entry_id=?1", [&sm]), 2);
    assert_eq!(s(&c, "SELECT entry_id FROM entry_book_states WHERE id=?1", [&kept]), sm, "the incoming state is re-pointed, not copied");
    let hits = search(&c, &target, "quayside", SearchScope::All, 10).unwrap();
    assert_eq!(hits.entries.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), [sm.as_str()], "the survivor's index includes the state");

    // the series entry already has a state for the joining book: can't happen through the app, but must not drop text
    let (target2, book2, old2) = series_and_solo(&c);
    let s2 = entry(&c, &target2, "character", "Mara");
    state(&s2, &book2, "villain", "series text");
    let i2 = entry(&c, &old2, "character", "Mara");
    state(&i2, &book2, "lead", "book text");
    let err = join_series(&c, &book2, &target2, &[merge(&i2, &s2)], None).unwrap_err();
    assert!(matches!(err, DbError::Invalid(_)), "{err}");
    assert_eq!(s(&c, "SELECT world_id FROM books WHERE id=?1", [&book2]), old2, "nothing changed");
    assert_eq!(n(&c, "SELECT count(*) FROM entry_book_states WHERE book_id=?1", [&book2]), 2);
}

#[test]
fn merge_renormalises_sibling_links() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let sib = |a: &str, b: &str, kind: &str, notes: Option<&str>| {
        let (a, b) = if a < b { (a, b) } else { (b, a) };
        c.execute("INSERT INTO sibling_links (id, entry_a_id, entry_b_id, kind, notes) VALUES (?1,?2,?3,?4,?5)", params![new_id(), a, b, kind, notes])
            .unwrap();
    };
    // the series Mara's id sorts after every other id
    let sm = raw_entry(&c, &target, "ffffffff-ffff-7fff-bfff-ffffffffffff", "character", "Mara");
    let xan = raw_entry(&c, &target, "eeeeeeee-0000-7000-8000-000000000000", "character", "Xan");
    sib(&xan, &sm, "full", Some("twins?"));
    let im = entry(&c, &old, "character", "Mara");
    let xan2 = entry(&c, &old, "character", "Xan");
    let vale = entry(&c, &old, "character", "Mara Vale");
    let low = raw_entry(&c, &old, "00000000-0000-7000-8000-000000000001", "character", "Lowen");
    let kit = raw_entry(&c, &old, "fffffffe-0000-7000-8000-000000000000", "character", "Kit");
    sib(&im, &xan2, "half", Some("half-twins"));
    sib(&im, &vale, "full", None);
    sib(&low, &im, "full", None);
    assert!(im < kit);
    sib(&im, &kit, "step", None); // becomes (survivor, kit), which must flip to (kit, survivor)

    join_series(&c, &book, &target, &[merge(&im, &sm), merge(&xan2, &xan), merge(&vale, &sm)], None).unwrap();

    let rows: Vec<(String, String, String)> = c
        .prepare("SELECT entry_a_id, entry_b_id, kind FROM sibling_links ORDER BY entry_a_id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let want: Vec<(String, String, String)> =
        [(&low, "full"), (&xan, "full"), (&kit, "step")].iter().map(|(o, k)| (o.to_string(), sm.clone(), k.to_string())).collect();
    assert_eq!(rows, want, "ordered pairs, the duplicate collapsed, the self-pair dropped");
    assert_eq!(s(&c, "SELECT notes FROM sibling_links WHERE entry_a_id=?1", [&xan]), "twins?\n\nFrom Solo, kind: half\n\nFrom Solo: half-twins", "the differing kind is noted");
    assert!(fk_clean(&c));
}

#[test]
fn merge_choice_with_an_entry_of_another_type_or_world_is_refused() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let sm = entry(&c, &target, "character", "Mara");
    let place = entry(&c, &target, "place", "Mara");
    let im = entry(&c, &old, "character", "Mara");
    let jo = entry(&c, &old, "character", "Jo");
    let other = create_standalone_book(&c, "Other", None, None).unwrap();
    let elsewhere = entry(&c, &other.world_id, "character", "Mara");
    let bad: Vec<Vec<JoinChoice>> = vec![
        vec![merge(&im, &place)],
        vec![merge(&im, &elsewhere)],
        vec![merge(&im, &jo)],
        vec![merge(&im, "nope")],
        vec![merge(&elsewhere, &sm)],
        vec![merge(&im, &sm), JoinChoice { incoming_id: im.clone(), merge_into: None }],
    ];
    for choices in bad {
        let err = join_series(&c, &book, &target, &choices, None).unwrap_err();
        assert!(matches!(err, DbError::Invalid(_)), "{choices:?}: {err}");
        assert_eq!(s(&c, "SELECT world_id FROM books WHERE id=?1", [&book]), old, "{choices:?}: nothing changed");
        assert_eq!(n(&c, "SELECT count(*) FROM entries WHERE world_id=?1", [&old]), 2);
    }
    join_series(&c, &book, &target, &[merge(&im, &sm)], None).unwrap();
}

#[test]
fn merge_of_a_series_with_both_entries_in_a_relationship_removes_the_self_relationship() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let ts = now();
    let sm = entry(&c, &target, "character", "Mara");
    let i1 = entry(&c, &old, "character", "Mara");
    let i2 = entry(&c, &old, "character", "Mara Vale");
    let bob = entry(&c, &old, "character", "Bob");
    let guild = entry(&c, &old, "faction", "Guild");
    for (f, t, kind) in [(&i1, &i2, "alter ego"), (&i1, &bob, "ally")] {
        c.execute(
            "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
            params![new_id(), old, f, t, kind, ts],
        )
        .unwrap();
    }
    c.execute("INSERT INTO partnerships (id, entry_a_id, entry_b_id) VALUES (?1,?2,?3)", params![new_id(), i1, i2]).unwrap();
    c.execute("INSERT INTO family_links (id, parent_id, child_id) VALUES (?1,?2,?3)", params![new_id(), i2, i1]).unwrap();
    let (a, b) = if i1 < i2 { (&i1, &i2) } else { (&i2, &i1) };
    c.execute("INSERT INTO sibling_links (id, entry_a_id, entry_b_id) VALUES (?1,?2,?3)", params![new_id(), a, b]).unwrap();
    c.execute("INSERT INTO memberships (id, character_id, group_id) VALUES (?1,?2,?3)", params![new_id(), i1, guild]).unwrap();

    join_series(&c, &book, &target, &[merge(&i1, &sm), merge(&i2, &sm)], None).unwrap();

    let rels: Vec<(String, String, String)> = c
        .prepare("SELECT from_entry_id, to_entry_id, kind FROM relationships")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(rels, [(sm.clone(), bob.clone(), "ally".to_string())], "the self-relationship is gone, the other kept");
    for t in ["partnerships", "family_links", "sibling_links"] {
        assert_eq!(n(&c, &format!("SELECT count(*) FROM {t}"), []), 0, "{t}: the self-link is gone");
    }
    assert_eq!(n(&c, "SELECT count(*) FROM memberships WHERE character_id=?1 AND group_id=?2", [&sm, &guild]), 1);
    assert!(fk_clean(&c));
}

#[test]
fn merge_rolls_back_with_the_join_on_failure() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    for t in world_scoped_tables(&c).unwrap() {
        seed_row(&c, &t, &old, "inq");
        seed_row(&c, &t, &target, "tgq");
    }
    let sm = entry(&c, &target, "character", "Mara");
    set_body(&c, &sm, "series body");
    let im = entry(&c, &old, "character", "Marra");
    set_body(&c, &im, "book body");
    add_alias(&c, &im, "Grey", "alias", false, false).unwrap();
    let hero = s(&c, "SELECT id FROM entries WHERE name='inqhero'", []);
    let t_hero = s(&c, "SELECT id FROM entries WHERE name='tgqhero'", []);
    let (a, b) = if im < hero { (&im, &hero) } else { (&hero, &im) };
    c.execute("INSERT INTO sibling_links (id, entry_a_id, entry_b_id) VALUES (?1,?2,?3)", params![new_id(), a, b]).unwrap();
    c.execute("INSERT INTO settings (key, value) VALUES ('chapters_pov', ?1)", [&im]).unwrap();
    chapter(&c, &book, "Marra and inqhero");
    let before = snapshot(&c);

    let choices = [merge(&im, &sm), merge(&hero, &t_hero)];
    let err = join_series_with(&c, &book, &target, &choices, None, Some("after_merge")).unwrap_err();
    assert!(err.to_string().contains("after_merge"), "{err}");
    assert_eq!(snapshot(&c), before, "nothing changed");
    join_series(&c, &book, &target, &choices, None).unwrap();
    assert_eq!(n(&c, "SELECT count(*) FROM entries WHERE id IN (?1,?2)", [&im, &hero]), 0);
    assert!(fk_clean(&c));
}

#[test]
fn merged_entry_is_found_by_search_and_old_name_resolves_as_alias() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let sm = entry(&c, &target, "character", "Mara");
    let im = entry(&c, &old, "character", "Marra");
    set_body(&c, &im, "zephyrine waters");
    // a series entry links to the name only the joining book uses
    let linker = entry(&c, &target, "concept", "Linker");
    set_body(&c, &linker, "see [[Marra]]");
    // a joining entry and chapter link to the incoming entry by id, under a text that matches nothing
    let by_id = json!({"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"text","text":"Marra waved to "},{"type":"wikiLink","attrs":{"target":"the pilot","entryId":im}}]}]})
    .to_string();
    let hinted = entry(&c, &old, "concept", "Hinted");
    update_entry(&c, &hinted, EntryUpdate { body: Some(by_id.clone()), ..Default::default() }).unwrap();
    let ch = create_chapter(&c, &book, "chapter", None, "Chapter", None).unwrap().id;
    save_chapter_content(&c, &ch, &by_id, 300).unwrap();
    c.execute("INSERT INTO settings (key, value) VALUES ('chapters_pov', ?1)", [&im]).unwrap();
    c.execute("INSERT INTO audit_dismissals VALUES (?1,'broken_links',?2,'t')", params![old, format!("{im}|Nowhere")]).unwrap();
    c.execute("INSERT INTO audit_dismissals VALUES (?1,'unmentioned_entry',?2,'t')", params![old, im]).unwrap();

    join_series(&c, &book, &target, &[merge(&im, &sm)], None).unwrap();

    let ids = |q: &str| search(&c, &target, q, SearchScope::All, 10).unwrap().entries.into_iter().map(|h| h.id).collect::<Vec<_>>();
    // (the linking entries' own text says "Marra" too; the survivor's text doesn't, so only its alias can match)
    assert!(!s(&c, "SELECT body_text FROM entries WHERE id=?1", [&sm]).contains("Marra"));
    assert!(ids("Marra").contains(&sm), "found by the old name");
    assert_eq!(ids("zephyrine"), std::slice::from_ref(&sm), "found by the appended body");
    assert_eq!(n(&c, "SELECT count(*) FROM entries_fts WHERE entry_id=?1", [&sm]), 1);
    assert_eq!(n(&c, "SELECT count(*) FROM entries_fts WHERE entry_id=?1", [&im]), 0);
    let link = |src: &str| -> Option<String> { c.query_row("SELECT target_entry_id FROM entry_links WHERE source_entry_id=?1", [src], |r| r.get(0)).unwrap() };
    assert_eq!(link(&linker), Some(sm.clone()), "[[Marra]] resolves to the survivor through the alias");
    assert_eq!(link(&hinted), Some(sm.clone()), "a link by id follows the merge");
    for (table, id) in [("entries", &hinted), ("chapters", &ch)] {
        let col = if table == "entries" { "body" } else { "content" };
        let stored = s(&c, &format!("SELECT {col} FROM {table} WHERE id=?1"), [id]);
        assert!(stored.contains(&sm) && !stored.contains(&im), "{table}: {stored}");
    }
    let r = resolve_slug(&c, &target, "marra").unwrap().unwrap();
    assert_eq!((r.entry_id.as_str(), r.redirected), (sm.as_str(), true), "the old slug redirects to the survivor");
    assert_eq!(n(&c, "SELECT count(*) FROM mentions WHERE chapter_id=?1 AND entry_id=?2", [&ch, &sm]), 1);
    assert_eq!(s(&c, "SELECT value FROM settings WHERE key='chapters_pov'", []), sm, "the POV filter follows the merge");
    let keys = strings(&c, "SELECT subject_key FROM audit_dismissals WHERE world_id=?1 ORDER BY subject_key", [&target]);
    assert_eq!(keys, [format!("{sm}|Nowhere")], "a broken-link dismissal follows the body; a whole-entry one is dropped");
    assert!(fk_clean(&c));
}

#[test]
fn merge_keeps_the_incoming_subtype_and_place() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let place = |w: &str, name: &str, subtype: Option<&str>, parent: Option<&str>| {
        let id = entry(&c, w, "place", name);
        c.execute("UPDATE entries SET subtype=?1, parent_id=?2 WHERE id=?3", params![subtype, parent, id]).unwrap();
        id
    };
    // the series Port has no region; the joining book puts its Port in the Reach, and calls it a city
    let port = place(&target, "Port", Some("town"), None);
    let reach = place(&old, "Reach", None, None);
    let port2 = place(&old, "Port", Some("city"), Some(&reach));
    // the series Fort is already in the Vale; the joining book puts its Fort in the Wilds
    let vale = place(&target, "Vale", None, None);
    let fort = place(&target, "Fort", None, Some(&vale));
    let wilds = place(&old, "Wilds", None, None);
    let fort2 = place(&old, "Fort", None, Some(&wilds));

    join_series(&c, &book, &target, &[merge(&port2, &port), merge(&fort2, &fort)], None).unwrap();

    assert_eq!(s(&c, "SELECT subtype FROM entries WHERE id=?1", [&port]), "town", "the series subtype is kept");
    assert_eq!(s(&c, "SELECT parent_id FROM entries WHERE id=?1", [&port]), reach, "a series entry with no place takes the incoming one");
    assert_eq!(nodes(&s(&c, "SELECT body FROM entries WHERE id=?1", [&port])), ["---", "From Solo", "Subtype: city"]);
    assert_eq!(s(&c, "SELECT parent_id FROM entries WHERE id=?1", [&fort]), vale);
    assert_eq!(nodes(&s(&c, "SELECT body FROM entries WHERE id=?1", [&fort])), ["---", "From Solo", "Inside: Wilds"]);
    assert!(fk_clean(&c));
}

#[test]
fn merge_that_would_put_a_place_inside_itself_is_refused() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let place = |w: &str, name: &str, parent: Option<&str>| {
        let id = entry(&c, w, "place", name);
        c.execute("UPDATE entries SET parent_id=?1 WHERE id=?2", params![parent, id]).unwrap();
        id
    };
    // series: the Keep is in the Realm (which has no parent); book: the Realm is in the Keep
    let realm = place(&target, "Realm", None);
    let keep_ = place(&target, "Keep", Some(&realm));
    let keep2 = place(&old, "Keep", None);
    let realm2 = place(&old, "Realm", Some(&keep2));
    let err = join_series(&c, &book, &target, &[merge(&realm2, &realm), merge(&keep2, &keep_)], None).unwrap_err();
    assert!(matches!(err, DbError::Invalid(_)), "{err}");
    assert!(err.to_string().contains("inside itself"), "{err}");
    assert_eq!(s(&c, "SELECT world_id FROM books WHERE id=?1", [&book]), old, "nothing changed");
}

#[test]
fn merge_notes_differing_life_dates() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    use crate::calendar::Date;
    use crate::commands::timeline::{get_life_dates, set_life_dates};
    let year = |y: i64| Date { era: None, year: y, month: None, day: None };
    let sm = entry(&c, &target, "character", "Mara");
    set_life_dates(&c, &sm, None, Some(year(300)), None).unwrap();
    let im = entry(&c, &old, "character", "Mara");
    set_life_dates(&c, &im, None, Some(year(301)), Some(year(350))).unwrap();
    let born = get_life_dates(&c, &im).unwrap().born.unwrap().label;
    let died = get_life_dates(&c, &im).unwrap().died.unwrap().label;
    let series_born = get_life_dates(&c, &sm).unwrap().born.unwrap();

    join_series(&c, &book, &target, &[merge(&im, &sm)], None).unwrap();

    let after = get_life_dates(&c, &sm).unwrap();
    assert_eq!(after.born.unwrap().label, series_born.label, "the series dates are kept");
    assert!(after.died.is_none());
    assert_eq!(nodes(&s(&c, "SELECT body FROM entries WHERE id=?1", [&sm])), ["---".to_string(), "From Solo".into(), format!("Born: {born}"), format!("Died: {died}")]);
}

#[test]
fn merge_keeps_distinct_incoming_links_apart() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let sm = entry(&c, &target, "character", "Mara");
    let im = entry(&c, &old, "character", "Mara");
    let bob = entry(&c, &old, "character", "Bob");
    let ch = chapter(&c, &book, "years pass");
    // the joining book records two marriages to Bob (divorced, then wed again); the series Mara has none with him
    c.execute(
        "INSERT INTO partnerships (id, entry_a_id, entry_b_id, end_chapter_id, end_reason) VALUES (?1,?2,?3,?4,'divorce')",
        params![new_id(), im, bob, ch],
    )
    .unwrap();
    c.execute("INSERT INTO partnerships (id, entry_a_id, entry_b_id) VALUES (?1,?2,?3)", params![new_id(), bob, im]).unwrap();

    join_series(&c, &book, &target, &[merge(&im, &sm)], None).unwrap();

    assert_eq!(n(&c, "SELECT count(*) FROM partnerships WHERE ?1 IN (entry_a_id, entry_b_id) AND ?2 IN (entry_a_id, entry_b_id)", [&sm, &bob]), 2);
    assert_eq!(n(&c, "SELECT count(*) FROM partnerships WHERE end_reason='divorce' AND end_chapter_id=?1", [&ch]), 1);
    assert_eq!(n(&c, "SELECT count(*) FROM partnerships WHERE end_reason IS NULL AND end_chapter_id IS NULL", []), 1);
}

#[test]
fn merge_keeps_differing_relationships_and_memberships_as_their_own_rows() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let ts = now();
    let sm = entry(&c, &target, "character", "Mara");
    let bob = entry(&c, &target, "character", "Bob");
    let guild = entry(&c, &target, "faction", "Guild");
    let im = entry(&c, &old, "character", "Mara");
    let bob2 = entry(&c, &old, "character", "Bob");
    let guild2 = entry(&c, &old, "faction", "Guild");
    let ch = chapter(&c, &book, "they fall out");
    let rel = |w: &str, f: &str, t: &str, end: Option<&str>, vis: &str| {
        c.execute(
            "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, end_chapter_id, visibility, created_at) VALUES (?1,?2,?3,?4,'ally',?5,?6,?7)",
            params![new_id(), w, f, t, end, vis, ts],
        )
        .unwrap();
    };
    rel(&target, &sm, &bob, None, "private");
    rel(&old, &im, &bob2, Some(&ch), "private"); // the alliance ends in the joining book
    rel(&old, &im, &bob2, None, "public"); // and one differs only in visibility
    c.execute("INSERT INTO memberships (id, character_id, group_id, role) VALUES (?1,?2,?3,'captain')", params![new_id(), sm, guild]).unwrap();
    c.execute(
        "INSERT INTO memberships (id, character_id, group_id, role, start_chapter_id) VALUES (?1,?2,?3,'pilot',?4)",
        params![new_id(), im, guild2, ch],
    )
    .unwrap();

    join_series(&c, &book, &target, &[merge(&im, &sm), merge(&bob2, &bob), merge(&guild2, &guild)], None).unwrap();

    assert_eq!(n(&c, "SELECT count(*) FROM relationships WHERE from_entry_id=?1 AND to_entry_id=?2", [&sm, &bob]), 3, "nothing collapses");
    assert_eq!(n(&c, "SELECT count(*) FROM relationships WHERE end_chapter_id=?1", [&ch]), 1, "the end chapter survives");
    assert_eq!(n(&c, "SELECT count(*) FROM relationships WHERE visibility='public'", []), 1);
    let roles = strings(&c, "SELECT role FROM memberships WHERE character_id=?1 AND group_id=?2 ORDER BY role", [&sm, &guild]);
    assert_eq!(roles, ["captain", "pilot"], "a membership with its own chapter range is kept");
    assert!(fk_clean(&c));
}

#[test]
fn merge_notes_a_differing_family_link_kind() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let sm = entry(&c, &target, "character", "Mara");
    let elder = entry(&c, &target, "character", "Elder");
    c.execute("INSERT INTO family_links (id, parent_id, child_id, kind) VALUES (?1,?2,?3,'biological')", params![new_id(), elder, sm]).unwrap();
    let im = entry(&c, &old, "character", "Mara");
    let elder2 = entry(&c, &old, "character", "Elder");
    let ch = create_chapter(&c, &book, "chapter", None, "The Orphanage", None).unwrap().id;
    c.execute(
        "INSERT INTO family_links (id, parent_id, child_id, kind, child_order, start_chapter_id, notes) VALUES (?1,?2,?3,'adoptive',2,?4,'adopted at five')",
        params![new_id(), elder2, im, ch],
    )
    .unwrap();

    join_series(&c, &book, &target, &[merge(&im, &sm), merge(&elder2, &elder)], None).unwrap();

    assert_eq!(n(&c, "SELECT count(*) FROM family_links", []), 1, "the unique pair collapses");
    let (kind, notes): (String, String) = c.query_row("SELECT kind, notes FROM family_links", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(kind, "biological", "the series row stays");
    assert_eq!(notes, "From Solo, kind: adoptive\n\nFrom Solo, child order: 2\n\nFrom Solo, start chapter: The Orphanage\n\nFrom Solo: adopted at five");
    assert!(fk_clean(&c));
}

#[test]
fn check_join_gives_the_same_refusals_as_the_join_and_changes_nothing() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let family = |p: &str, ch: &str| {
        c.execute("INSERT INTO family_links (id, parent_id, child_id) VALUES (?1,?2,?3)", params![new_id(), p, ch]).unwrap();
    };
    let t1 = entry(&c, &target, "character", "Ada");
    let t2 = entry(&c, &target, "character", "Ben");
    family(&t1, &t2);
    let a = entry(&c, &old, "character", "Ben");
    let b = entry(&c, &old, "character", "Ada");
    family(&a, &b);
    let place = entry(&c, &target, "place", "Ada");
    chapter(&c, &book, "Ada and Ben");
    let lone = create_standalone_book(&c, "Lone", None, None).unwrap();
    let before = snapshot(&c);
    // found during the merges (after rows moved), before anything is written, and a Combine with no series name
    let cases: Vec<(String, Vec<JoinChoice>)> =
        vec![(target.clone(), vec![merge(&a, &t2), merge(&b, &t1)]), (target.clone(), vec![merge(&a, &place)]), (lone.world_id.clone(), vec![])];
    for (to, choices) in cases {
        let dry = check_join(&c, &book, &to, &choices, None).unwrap_err();
        assert_eq!(snapshot(&c), before, "{choices:?}: the dry run changed nothing");
        let real = join_series(&c, &book, &to, &choices, None).unwrap_err();
        assert_eq!(dry.to_string(), real.to_string());
    }
    assert_eq!(snapshot(&c), before);
}

#[test]
fn check_join_of_a_valid_join_is_ok_and_changes_nothing() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    for t in world_scoped_tables(&c).unwrap() {
        seed_row(&c, &t, &old, "inq");
        seed_row(&c, &t, &target, "tgq");
    }
    let sm = entry(&c, &target, "character", "Mara");
    let im = entry(&c, &old, "character", "Mara");
    calendar(&c, &target, true);
    calendar(&c, &old, true);
    chapter(&c, &book, "inqhero and Mara");
    let before = snapshot(&c);
    check_join(&c, &book, &target, &[merge(&im, &sm)], None).unwrap();
    assert_eq!(snapshot(&c), before, "nothing changed");
    join_series(&c, &book, &target, &[merge(&im, &sm)], None).unwrap();
    assert_eq!(n(&c, "SELECT count(*) FROM worlds WHERE id=?1", [&old]), 0);
}

#[test]
fn merge_repoints_entry_link_fields() {
    let c = open_in_memory().unwrap();
    let (target, book, old) = series_and_solo(&c);
    let survivor = entry(&c, &target, "character", "Anna");
    let incoming = entry(&c, &old, "character", "Anna");
    let fort = entry(&c, &old, "place", "Fort");
    c.execute("UPDATE entries SET fields=?1 WHERE id=?2", [&json!({"ruler": incoming, "note": "old"}).to_string(), &fort]).unwrap();
    join_series(&c, &book, &target, &[merge(&incoming, &survivor)], None).unwrap();
    let fields: serde_json::Value = serde_json::from_str(&s(&c, "SELECT fields FROM entries WHERE id=?1", [&fort])).unwrap();
    assert_eq!(fields, json!({"ruler": survivor, "note": "old"}), "the entry-link follows the merge");
}
