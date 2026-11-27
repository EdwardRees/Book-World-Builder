use super::*;
use crate::commands::books::{create_book, delete_book};
use crate::commands::chapters::{create_chapter, ensure_default_book, save_chapter_content, BookInfo};
use crate::commands::entries::{add_alias, create_entry, delete_entry, update_entry, EntryUpdate};
use crate::commands::search::{search, SearchScope};
use crate::db::open_in_memory;
use serde_json::json;

fn setup() -> (Connection, BookInfo) {
    let c = open_in_memory().unwrap();
    let b = ensure_default_book(&c).unwrap();
    (c, b)
}

fn entry(c: &Connection, w: &str, t: &str, name: &str) -> String {
    create_entry(c, w, t, name).unwrap().summary.id
}

fn write(c: &Connection, book: &str, title: &str, text: &str) -> String {
    let ch = create_chapter(c, book, "chapter", None, title, None).unwrap();
    let doc = json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":text}]}]}).to_string();
    save_chapter_content(c, &ch.id, &doc, 300).unwrap();
    ch.id
}

fn s(v: &str) -> Option<String> {
    Some(v.to_string())
}

fn err<T: std::fmt::Debug>(r: DbResult<T>) -> String {
    r.unwrap_err().to_string()
}

fn hits(c: &Connection, w: &str, q: &str) -> Vec<String> {
    search(c, w, q, SearchScope::Entries, 20).unwrap().entries.into_iter().map(|h| h.name).collect()
}

#[test]
fn upsert_creates_then_replaces_one_state_per_entry_and_book() {
    let (c, b) = setup();
    let aria = entry(&c, &b.world_id, "character", "Aria");
    let first = upsert_book_state(&c, &aria, &b.book_id, s("  protagonist "), s("A scribe."), s("alive")).unwrap();
    assert_eq!((first.role.as_deref(), first.summary.as_deref(), first.status.as_deref()), (Some("protagonist"), Some("A scribe."), Some("alive")));
    assert_eq!(first.book_title, b.title);
    let second = upsert_book_state(&c, &aria, &b.book_id, None, s("Now a queen."), None).unwrap();
    assert_eq!(second.id, first.id, "same row");
    assert_eq!((second.role, second.status), (None, None), "blank clears");
    assert_eq!(second.created_at, first.created_at);
    assert_eq!(list_entry_states(&c, &aria).unwrap().len(), 1);
    assert_eq!(c.query_row("SELECT count(*) FROM entry_book_states", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
}

#[test]
fn unique_constraint_is_enforced_by_the_schema_too() {
    let (c, b) = setup();
    let aria = entry(&c, &b.world_id, "character", "Aria");
    upsert_book_state(&c, &aria, &b.book_id, s("lead"), None, None).unwrap();
    let dup = c.execute(
        "INSERT INTO entry_book_states (id, entry_id, book_id, role, created_at, updated_at) VALUES ('x',?1,?2,'r','t','t')",
        params![aria, b.book_id],
    );
    assert!(dup.is_err());
}

#[test]
fn validation_limits_blank_and_control_characters() {
    let (c, b) = setup();
    let aria = entry(&c, &b.world_id, "character", "Aria");
    assert!(err(upsert_book_state(&c, &aria, &b.book_id, s("  "), None, s(""))).contains("Enter a role"));
    assert!(err(upsert_book_state(&c, &aria, &b.book_id, Some("x".repeat(MAX_ROLE + 1)), None, None)).contains("Role is too long"));
    assert!(err(upsert_book_state(&c, &aria, &b.book_id, None, None, Some("y".repeat(MAX_STATUS + 1)))).contains("Status is too long"));
    assert!(err(upsert_book_state(&c, &aria, &b.book_id, None, Some("z".repeat(MAX_SUMMARY + 1)), None)).contains("Summary is too long"));
    assert!(upsert_book_state(&c, &aria, &b.book_id, Some("é".repeat(MAX_ROLE)), Some("z".repeat(MAX_SUMMARY)), None).is_ok(), "limits count characters");
    assert!(err(upsert_book_state(&c, &aria, &b.book_id, s("a\nb"), None, None)).contains("not allowed"));
    assert!(err(upsert_book_state(&c, &aria, &b.book_id, None, s("nul\u{0}"), None)).contains("not allowed"));
    assert!(upsert_book_state(&c, &aria, &b.book_id, None, s("line one\n\tline two"), None).is_ok(), "summary may be multi-line");
}

#[test]
fn unknown_entry_or_book_and_cross_world_are_rejected() {
    let (c, b) = setup();
    let aria = entry(&c, &b.world_id, "character", "Aria");
    c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
    c.execute("INSERT INTO books (id, world_id, title, created_at, updated_at) VALUES ('ob','w2','Other book','t','t')", []).unwrap();
    let other_entry = entry(&c, "w2", "place", "Elsewhere");
    assert!(err(upsert_book_state(&c, &aria, "ob", s("x"), None, None)).contains("different worlds"));
    assert!(err(upsert_book_state(&c, &other_entry, &b.book_id, s("x"), None, None)).contains("different worlds"));
    assert!(err(upsert_book_state(&c, "nope", &b.book_id, s("x"), None, None)).contains("not found"));
    assert!(err(upsert_book_state(&c, &aria, "nope", s("x"), None, None)).contains("not found"));
    assert!(err(list_entry_states(&c, "nope")).contains("not found"));
    assert!(err(list_book_states(&c, "nope")).contains("not found"));
    assert!(err(delete_book_state(&c, &aria, &b.book_id)).contains("not found"), "nothing to delete");
    assert_eq!(c.query_row("SELECT count(*) FROM entry_book_states", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn lists_follow_story_order_and_name_order() {
    let (c, b) = setup();
    let b2 = create_book(&c, &b.world_id, "Two", None, None).unwrap();
    let b3 = create_book(&c, &b.world_id, "Three", None, None).unwrap();
    let aria = entry(&c, &b.world_id, "character", "Aria");
    let bram = entry(&c, &b.world_id, "character", "bram");
    // Inserted out of order on purpose.
    upsert_book_state(&c, &aria, &b3.book_id, s("c"), None, None).unwrap();
    upsert_book_state(&c, &aria, &b.book_id, s("a"), None, None).unwrap();
    upsert_book_state(&c, &aria, &b2.book_id, s("b"), None, None).unwrap();
    upsert_book_state(&c, &bram, &b.book_id, s("side"), None, None).unwrap();
    let roles: Vec<_> = list_entry_states(&c, &aria).unwrap().into_iter().map(|x| x.role.unwrap()).collect();
    assert_eq!(roles, ["a", "b", "c"]);
    let names: Vec<_> = list_book_states(&c, &b.book_id).unwrap().into_iter().map(|x| x.entry_name).collect();
    assert_eq!(names, ["Aria", "bram"]);
    assert!(list_book_states(&c, &b2.book_id).unwrap().iter().all(|x| x.entry_name == "Aria"));
}

#[test]
fn delete_removes_one_state_and_entry_or_book_delete_cascades() {
    let (c, b) = setup();
    let b2 = create_book(&c, &b.world_id, "Two", None, None).unwrap();
    let aria = entry(&c, &b.world_id, "character", "Aria");
    let bram = entry(&c, &b.world_id, "character", "Bram");
    for (e, bk) in [(&aria, &b.book_id), (&aria, &b2.book_id), (&bram, &b.book_id), (&bram, &b2.book_id)] {
        upsert_book_state(&c, e, bk, s("r"), None, None).unwrap();
    }
    delete_book_state(&c, &aria, &b.book_id).unwrap();
    assert_eq!(list_entry_states(&c, &aria).unwrap().len(), 1);
    delete_entry(&c, &bram).unwrap();
    assert_eq!(list_book_states(&c, &b2.book_id).unwrap().len(), 1, "only Aria's state remains");
    delete_book(&c, &b2.book_id, true).unwrap();
    assert!(list_entry_states(&c, &aria).unwrap().is_empty());
    assert_eq!(c.query_row("SELECT count(*) FROM entry_book_states", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn state_text_is_searchable_and_follows_edits_deletes_and_entry_updates() {
    let (c, b) = setup();
    let b2 = create_book(&c, &b.world_id, "Two", None, None).unwrap();
    let aria = entry(&c, &b.world_id, "character", "Aria");
    assert!(hits(&c, &b.world_id, "ferryman").is_empty());
    upsert_book_state(&c, &aria, &b.book_id, s("cameo"), s("Works as a ferryman."), s("missing")).unwrap();
    upsert_book_state(&c, &aria, &b2.book_id, None, s("Crowned in secret."), None).unwrap();
    assert_eq!(hits(&c, &b.world_id, "ferryman"), ["Aria"]);
    assert_eq!(hits(&c, &b.world_id, "crowned"), ["Aria"]);
    assert_eq!(hits(&c, &b.world_id, "missing"), ["Aria"]);
    assert_eq!(hits(&c, &b.world_id, "cameo"), ["Aria"]);

    // An unrelated entry update (body change) keeps the state text in the index.
    let body = json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Born in the marsh."}]}]}).to_string();
    update_entry(&c, &aria, EntryUpdate { body: Some(body), ..Default::default() }).unwrap();
    assert_eq!(hits(&c, &b.world_id, "marsh"), ["Aria"]);
    assert_eq!(hits(&c, &b.world_id, "ferryman"), ["Aria"], "state text survives a body rewrite");

    upsert_book_state(&c, &aria, &b.book_id, s("cameo"), s("Works as a boatwright."), None).unwrap();
    assert!(hits(&c, &b.world_id, "ferryman").is_empty());
    assert_eq!(hits(&c, &b.world_id, "boatwright"), ["Aria"]);
    delete_book_state(&c, &aria, &b2.book_id).unwrap();
    assert!(hits(&c, &b.world_id, "crowned").is_empty());
    assert_eq!(hits(&c, &b.world_id, "boatwright"), ["Aria"]);
    delete_book(&c, &b.book_id, true).unwrap(); // the states of that book cascade away, and so must their search text
    assert!(hits(&c, &b.world_id, "boatwright").is_empty(), "deleting a book removes its state text from search");
    assert!(hits(&c, &b.world_id, "cameo").is_empty());
    assert_eq!(hits(&c, &b.world_id, "marsh"), ["Aria"], "the body is still indexed");
    let rows: i64 = c.query_row("SELECT count(*) FROM entries_fts WHERE entry_id=?1", [&aria], |r| r.get(0)).unwrap();
    assert_eq!(rows, 1, "one index row, never duplicated");
}

#[test]
fn bible_assembles_three_books_with_counts_states_and_first_appearance() {
    let (c, b) = setup();
    let b2 = create_book(&c, &b.world_id, "Two", None, None).unwrap();
    let b3 = create_book(&c, &b.world_id, "Three", None, None).unwrap();
    let aria = entry(&c, &b.world_id, "character", "Aria");
    let bram = entry(&c, &b.world_id, "character", "Bram");
    entry(&c, &b.world_id, "place", "Tower");
    entry(&c, &b.world_id, "item", "Unused");
    add_alias(&c, &aria, "the Ferrywoman", "nickname", false, false).unwrap();

    write(&c, &b.book_id, "One A", "Aria met Bram. Aria left.");
    write(&c, &b.book_id, "One B", "Aria returned to the Tower.");
    write(&c, &b2.book_id, "Two A", "Bram alone.");
    write(&c, &b3.book_id, "Three A", "The Ferrywoman arrived. Bram too.");

    upsert_book_state(&c, &aria, &b.book_id, s("protagonist"), s("A scribe."), s("alive")).unwrap();
    // Book 2: a state with no mentions at all; book 3: a state alongside mentions.
    upsert_book_state(&c, &aria, &b2.book_id, s("offstage"), None, s("missing")).unwrap();
    upsert_book_state(&c, &bram, &b3.book_id, None, s("Old and tired."), None).unwrap();

    let bible = series_bible(&c, &b.world_id).unwrap();
    let ids: Vec<_> = bible.books.iter().map(|x| x.book_id.clone()).collect();
    assert_eq!(ids, [b.book_id.clone(), b2.book_id.clone(), b3.book_id.clone()]);
    let names: Vec<_> = bible.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Aria", "Bram", "Tower", "Unused"]);

    let cell = |row: &BibleRow, book: &str| row.cells.iter().find(|x| x.book_id == book).cloned();
    let a = &bible.rows[0];
    assert_eq!(a.entry_id, aria);
    assert_eq!(a.aliases, ["the Ferrywoman"]);
    let a1 = cell(a, &b.book_id).unwrap();
    assert_eq!((a1.mention_count, a1.chapter_count, a1.role.as_deref(), a1.status.as_deref(), a1.has_summary), (3, 2, Some("protagonist"), Some("alive"), true));
    let a2 = cell(a, &b2.book_id).unwrap();
    assert_eq!((a2.mention_count, a2.role.as_deref(), a2.status.as_deref(), a2.has_summary), (0, Some("offstage"), Some("missing"), false));
    let a3 = cell(a, &b3.book_id).unwrap();
    assert_eq!((a3.mention_count, a3.role), (1, None), "mentioned through an alias, no state");
    assert_eq!(a.cells.iter().map(|x| x.book_id.clone()).collect::<Vec<_>>(), ids, "cells follow book order");
    assert_eq!(a.first.as_ref().map(|f| (f.title.as_str(), f.rank)), Some(("One A", 0)));

    let br = &bible.rows[1];
    assert_eq!(br.first.as_ref().unwrap().title, "One A");
    assert!(cell(br, &b3.book_id).unwrap().has_summary);
    assert_eq!(cell(br, &b2.book_id).unwrap().mention_count, 1);
    let t = &bible.rows[2];
    assert_eq!((t.cells.len(), t.first.as_ref().unwrap().title.as_str()), (1, "One B"));
    let u = &bible.rows[3];
    assert!(u.cells.is_empty() && u.first.is_none());
    // Ranks follow story order across books: One A < One B < Two A < Three A.
    let rank = |r: &BibleRow| r.first.as_ref().unwrap().rank;
    assert!(rank(&bible.rows[0]) < rank(&bible.rows[2]));
    assert!(err(series_bible(&c, "nope")).contains("not found"));
}

#[test]
fn bible_ranks_use_story_order_after_books_are_reordered() {
    let (c, b) = setup();
    let b2 = create_book(&c, &b.world_id, "Two", None, None).unwrap();
    let aria = entry(&c, &b.world_id, "character", "Aria");
    let bram = entry(&c, &b.world_id, "character", "Bram");
    write(&c, &b.book_id, "One", "Aria");
    write(&c, &b2.book_id, "Two", "Bram");
    let before = series_bible(&c, &b.world_id).unwrap();
    let first = |bible: &SeriesBible, id: &str| bible.rows.iter().find(|r| r.entry_id == id).unwrap().first.clone().unwrap();
    assert!(first(&before, &aria).rank < first(&before, &bram).rank);
    crate::commands::books::reorder_books(&c, &b.world_id, &[b2.book_id.clone(), b.book_id.clone()]).unwrap();
    let after = series_bible(&c, &b.world_id).unwrap();
    assert!(first(&after, &bram).rank < first(&after, &aria).rank);
    assert_eq!(after.books[0].book_id, b2.book_id);
}

#[test]
fn reveal_point_reports_the_chapter_and_its_book_or_none() {
    let (c, b) = setup();
    let e = entry(&c, &b.world_id, "character", "Aria");
    assert_eq!(entry_reveal_point(&c, &e).unwrap(), None);
    let ch = write(&c, &b.book_id, "Twist", "x");
    crate::commands::entries::set_entry_reveal(&c, &e, Some(&ch)).unwrap();
    let p = entry_reveal_point(&c, &e).unwrap().unwrap();
    assert_eq!((p.chapter_id.as_str(), p.book_id.as_str(), p.title.as_str()), (ch.as_str(), b.book_id.as_str(), "Twist"));
    crate::commands::entries::set_entry_reveal(&c, &e, None).unwrap();
    assert_eq!(entry_reveal_point(&c, &e).unwrap(), None);
    assert!(entry_reveal_point(&c, "nope").is_err());
}

struct Tmp(std::path::PathBuf);
impl Tmp {
    fn new() -> Tmp {
        let p = std::env::temp_dir().join(format!("wf-bible-csv-{}", crate::db::new_id()));
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn v(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|s| s.to_string()).collect()
}

#[test]
fn csv_fields_follow_rfc_4180() {
    assert_eq!(csv_field("plain"), "plain");
    assert_eq!(csv_field(""), "");
    assert_eq!(csv_field("a,b"), "\"a,b\"");
    assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(csv_field("l1\nl2"), "\"l1\nl2\"");
    assert_eq!(csv_field("a\r\nb"), "\"a\r\nb\"");
    assert_eq!(csv_field(" padded"), "\" padded\"");
    assert_eq!(csv_field("padded "), "\"padded \"");
    assert_eq!(csv_field("Zoë, 名前"), "\"Zoë, 名前\"");
}

#[test]
fn csv_fields_that_could_be_formulas_get_a_leading_quote() {
    for s in ["=1+1", "+SUM(A1)", "-2+3", "@cmd", "\tx", "\rx"] {
        let f = csv_field(s);
        assert!(f.trim_start_matches('"').starts_with('\''), "{s:?} -> {f:?}");
    }
    assert_eq!(csv_field("=HYPERLINK(\"http://x\",\"y\")"), "\"'=HYPERLINK(\"\"http://x\"\",\"\"y\"\")\"");
    assert_eq!(csv_field("a=b+c-d@e"), "a=b+c-d@e");
    assert_eq!(csv_field("'=already"), "'=already");
}

#[test]
fn csv_text_has_crlf_after_every_line_and_checks_row_widths() {
    let t = csv_text(&v(&["A", "B"]), &[v(&["1", "x,y"]), v(&["=2", ""])]).unwrap();
    assert_eq!(t, "A,B\r\n1,\"x,y\"\r\n'=2,\r\n");
    assert_eq!(csv_text(&v(&["A"]), &[]).unwrap(), "A\r\n");
    assert!(csv_text(&v(&["A", "B"]), &[v(&["only"])]).is_err());
}

#[test]
fn bible_csv_is_written_atomically_with_a_bom_and_replaces_a_file() {
    let t = Tmp::new();
    let dest = t.0.join("bible.CSV");
    let n = write_bible_csv(&dest, &v(&["Entry", "Type"]), &[v(&["A, B", "x"])]).unwrap();
    let bytes = std::fs::read(&dest).unwrap();
    assert_eq!(n as usize, bytes.len());
    assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);
    assert_eq!(std::str::from_utf8(&bytes[3..]).unwrap(), "Entry,Type\r\n\"A, B\",x\r\n");
    write_bible_csv(&dest, &v(&["second"]), &[]).unwrap();
    assert_eq!(std::fs::read(&dest).unwrap()[3..], *b"second\r\n");
    // no temporary file is left behind
    let names: Vec<String> = std::fs::read_dir(&t.0).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["bible.CSV".to_string()]);
}

#[test]
fn bible_csv_destination_is_validated() {
    let t = Tmp::new();
    let h = v(&["x"]);
    assert!(write_bible_csv(std::path::Path::new("relative.csv"), &h, &[]).is_err());
    assert!(write_bible_csv(&t.0.join("bible.txt"), &h, &[]).is_err());
    assert!(write_bible_csv(&t.0.join(".csv"), &h, &[]).is_err());
    assert!(write_bible_csv(&t.0.join("missing").join("b.csv"), &h, &[]).is_err());
    assert!(write_bible_csv(&t.0.join("a").join("..").join("b.csv"), &h, &[]).is_err());
    std::fs::create_dir(t.0.join("dir.csv")).unwrap();
    assert!(write_bible_csv(&t.0.join("dir.csv"), &h, &[]).is_err());
    assert!(write_bible_csv(&t.0.join("nul.csv"), &h, &[v(&["a\0b"])]).is_err());
    assert!(!t.0.join("nul.csv").exists());
    assert!(write_bible_csv(&t.0.join("ragged.csv"), &v(&["a", "b"]), &[v(&["1"])]).is_err());
    assert!(!t.0.join("ragged.csv").exists());
    let big_rows = vec![vec!["x".repeat(1024 * 1024)]; 17]; // 17 MB of cells
    assert!(write_bible_csv(&t.0.join("big.csv"), &h, &big_rows).is_err());
    assert!(!t.0.join("big.csv").exists());
}
