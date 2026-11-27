use super::*;
use crate::commands::books::{create_book, delete_book};
use crate::commands::chapters::{create_chapter, delete_chapter, ensure_default_book};
use crate::commands::entries::{create_entry, delete_entry, update_entry, EntryUpdate};
use crate::db::open_in_memory;

struct F {
    c: Connection,
    world: String,
    b2: String,
    /// Story order: c1 < c2 < c3 (book one), d1 (book two).
    c1: String,
    c2: String,
    c3: String,
    d1: String,
    aria: String,
    bram: String,
    tower: String,
}

fn fixture() -> F {
    let c = open_in_memory().unwrap();
    let b = ensure_default_book(&c).unwrap();
    let mk = |book: &str, n: &str| create_chapter(&c, book, "chapter", Some(n.into()), n, None).unwrap().id;
    let (c1, c2, c3) = (mk(&b.book_id, "1"), mk(&b.book_id, "2"), mk(&b.book_id, "3"));
    let b2 = create_book(&c, &b.world_id, "Book Two", None, None).unwrap().book_id;
    let d1 = mk(&b2, "4");
    let e = |t: &str, n: &str| create_entry(&c, &b.world_id, t, n).unwrap().summary.id;
    let (aria, bram, tower) = (e("character", "Aria"), e("character", "Bram"), e("place", "Tower"));
    F { world: b.world_id, c, b2, c1, c2, c3, d1, aria, bram, tower }
}

fn s(v: &str) -> Option<String> {
    Some(v.to_string())
}
fn err<T: std::fmt::Debug>(r: DbResult<T>) -> String {
    r.unwrap_err().to_string()
}
fn fact(text: &str, from: Option<&str>, reveal: Option<&str>) -> FactEdit {
    FactEdit { text: text.into(), about_entry_id: None, is_true: true, from_chapter_id: from.map(Into::into), reveal_chapter_id: reveal.map(Into::into) }
}
fn edit(chapter: Option<&str>, stance: &str) -> KnowledgeEdit {
    KnowledgeEdit { learned_chapter_id: chapter.map(Into::into), stance: stance.into(), how: None, notes: None }
}
fn count(c: &Connection, t: &str) -> i64 {
    c.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0)).unwrap()
}
fn texts(v: &[CharacterKnowledge]) -> Vec<String> {
    v.iter().map(|k| format!("{}:{}", k.fact.text, k.record.stance)).collect()
}

#[test]
fn fact_crud_trims_and_replaces() {
    let f = fixture();
    let mut e = fact("  The queen is alive  ", Some(&f.c1), Some(&f.c3));
    e.about_entry_id = Some(f.aria.clone());
    let a = create_fact(&f.c, &f.world, e).unwrap();
    assert_eq!((a.text.as_str(), a.is_true, a.about_entry_name.as_deref(), a.knower_count), ("The queen is alive", true, Some("Aria"), 0));
    let mut e2 = fact("Rumour: the queen is dead", None, None);
    e2.is_true = false;
    let b = update_fact(&f.c, &a.id, e2).unwrap();
    assert_eq!((b.id.as_str(), b.is_true, b.about_entry_id, b.from_chapter_id, b.reveal_chapter_id), (a.id.as_str(), false, None, None, None));
    assert_eq!(b.created_at, a.created_at);
    assert_eq!(list_facts(&f.c, &f.world).unwrap().len(), 1);
    delete_fact(&f.c, &a.id).unwrap();
    assert!(err(delete_fact(&f.c, &a.id)).contains("not found"));
    assert!(err(update_fact(&f.c, &a.id, fact("x", None, None))).contains("not found"));
}

#[test]
fn fact_validation_limits_and_references() {
    let f = fixture();
    assert!(err(create_fact(&f.c, &f.world, fact("  ", None, None))).contains("Write the fact"));
    assert!(err(create_fact(&f.c, &f.world, fact(&"x".repeat(MAX_FACT_TEXT + 1), None, None))).contains("too long"));
    assert!(create_fact(&f.c, &f.world, fact(&"é".repeat(MAX_FACT_TEXT), None, None)).is_ok(), "limit counts characters");
    assert!(err(create_fact(&f.c, &f.world, fact("a\u{0}b", None, None))).contains("not allowed"));
    assert!(create_fact(&f.c, &f.world, fact("two\nlines\tok", None, None)).is_ok());
    assert!(err(create_fact(&f.c, &f.world, fact("x", Some("nope"), None))).contains("starts-to-exist"));
    assert!(err(create_fact(&f.c, &f.world, fact("x", None, Some("nope")))).contains("reader-reveal"));
    assert!(err(create_fact(&f.c, "no-world", fact("x", None, None))).contains("not found"));
    let mut e = fact("x", None, None);
    e.about_entry_id = Some("ghost".into());
    assert!(err(create_fact(&f.c, &f.world, e)).contains("not found"));
    // another world's entry or chapter
    f.c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
    f.c.execute("INSERT INTO entries (id, world_id, type, name, slug, fields, created_at, updated_at) VALUES ('x2','w2','character','Zed','zed','{}','t','t')", []).unwrap();
    let mut e = fact("x", None, None);
    e.about_entry_id = Some("x2".into());
    assert!(err(create_fact(&f.c, &f.world, e)).contains("different world"));
    let k = create_fact(&f.c, &f.world, fact("ok", None, None)).unwrap();
    assert!(err(create_knowledge(&f.c, &k.id, "x2", edit(None, "knows"))).contains("different worlds"));
}

#[test]
fn knowledge_validation() {
    let f = fixture();
    let k = create_fact(&f.c, &f.world, fact("secret", None, None)).unwrap();
    assert!(err(create_knowledge(&f.c, &k.id, &f.tower, edit(None, "knows"))).contains("Only a character"));
    assert!(err(create_knowledge(&f.c, &k.id, "ghost", edit(None, "knows"))).contains("not found"));
    assert!(err(create_knowledge(&f.c, "ghost", &f.aria, edit(None, "knows"))).contains("not found"));
    assert!(err(create_knowledge(&f.c, &k.id, &f.aria, edit(None, "certain"))).contains("Stance"));
    assert!(err(create_knowledge(&f.c, &k.id, &f.aria, edit(Some("nope"), "knows"))).contains("learned-at"));
    let mut e = edit(None, "knows");
    e.how = Some("h".repeat(MAX_HOW + 1));
    assert!(err(create_knowledge(&f.c, &k.id, &f.aria, e.clone())).contains("How is too long"));
    e.how = Some("h".repeat(MAX_HOW));
    e.notes = Some("n".repeat(MAX_NOTES + 1));
    assert!(err(create_knowledge(&f.c, &k.id, &f.aria, e.clone())).contains("Notes is too long"));
    e.notes = Some("n".repeat(MAX_NOTES));
    assert!(create_knowledge(&f.c, &k.id, &f.aria, e).is_ok());
    let mut e = edit(None, "knows");
    e.how = s("line\nbreak");
    assert!(err(create_knowledge(&f.c, &k.id, &f.aria, e)).contains("not allowed"));
    let mut e = edit(None, "believes");
    e.notes = s("multi\nline notes");
    e.how = s("  overheard  ");
    let r = create_knowledge(&f.c, &k.id, &f.bram, e).unwrap();
    assert_eq!((r.how.as_deref(), r.stance.as_str(), r.entry_name.as_str()), (Some("overheard"), "believes", "Bram"));
    // the schema rejects a bad stance too
    assert!(f.c.execute("UPDATE fact_knowledge SET stance='x'", []).is_err());
    assert!(f.c.execute("UPDATE facts SET is_true=2", []).is_err());
}

#[test]
fn update_and_delete_knowledge() {
    let f = fixture();
    let k = create_fact(&f.c, &f.world, fact("secret", None, None)).unwrap();
    let r = create_knowledge(&f.c, &k.id, &f.aria, edit(Some(&f.c2), "suspects")).unwrap();
    let u = update_knowledge(&f.c, &r.id, KnowledgeEdit { learned_chapter_id: None, stance: "knows".into(), how: s("told"), notes: None }).unwrap();
    assert_eq!((u.id.as_str(), u.learned_chapter_id, u.stance.as_str(), u.how.as_deref()), (r.id.as_str(), None, "knows", Some("told")));
    assert!(err(update_knowledge(&f.c, &r.id, edit(Some("nope"), "knows"))).contains("learned-at"));
    assert!(err(update_knowledge(&f.c, "ghost", edit(None, "knows"))).contains("not found"));
    delete_knowledge(&f.c, &r.id).unwrap();
    assert!(err(delete_knowledge(&f.c, &r.id)).contains("not found"));
}

#[test]
fn character_lens_is_inclusive_with_open_start_and_latest_wins() {
    let f = fixture();
    let a = create_fact(&f.c, &f.world, fact("A", None, None)).unwrap();
    let b = create_fact(&f.c, &f.world, fact("B", None, None)).unwrap();
    let always = create_fact(&f.c, &f.world, fact("Always", None, None)).unwrap();
    create_knowledge(&f.c, &a.id, &f.aria, edit(Some(&f.c2), "suspects")).unwrap();
    create_knowledge(&f.c, &a.id, &f.aria, edit(Some(&f.c3), "knows")).unwrap();
    create_knowledge(&f.c, &b.id, &f.aria, edit(Some(&f.d1), "knows")).unwrap();
    create_knowledge(&f.c, &always.id, &f.aria, edit(None, "believes")).unwrap();
    let at = |ch: Option<&str>| texts(&character_knowledge(&f.c, &f.aria, ch).unwrap());
    assert_eq!(at(Some(&f.c1)), ["Always:believes"], "NULL learned-at is open: known from the start");
    assert_eq!(at(Some(&f.c2)), ["Always:believes", "A:suspects"], "inclusive: learned at c2 counts at c2");
    assert_eq!(at(Some(&f.c3)), ["Always:believes", "A:knows"], "the later record replaces the earlier one");
    assert_eq!(at(Some(&f.d1)), ["Always:believes", "A:knows", "B:knows"], "across books in story order");
    assert_eq!(at(None), at(Some(&f.d1)), "no chapter means the end of the story");
    assert!(texts(&character_knowledge(&f.c, &f.bram, None).unwrap()).is_empty());
    assert!(err(character_knowledge(&f.c, &f.tower, None)).contains("Only a character"));
    assert!(err(character_knowledge(&f.c, &f.aria, Some("nope"))).contains("does not exist"));
    // the full history on the entry page keeps both records for A
    assert_eq!(list_entry_knowledge(&f.c, &f.aria).unwrap().len(), 4);
}

#[test]
fn same_chapter_ties_go_to_the_latest_created() {
    let f = fixture();
    let a = create_fact(&f.c, &f.world, fact("A", None, None)).unwrap();
    create_knowledge(&f.c, &a.id, &f.aria, edit(Some(&f.c2), "suspects")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3));
    create_knowledge(&f.c, &a.id, &f.aria, edit(Some(&f.c2), "knows")).unwrap();
    assert_eq!(texts(&character_knowledge(&f.c, &f.aria, Some(&f.c2)).unwrap()), ["A:knows"]);
}

#[test]
fn fact_lens_lists_knowers_and_reader_state() {
    let f = fixture();
    let a = create_fact(&f.c, &f.world, fact("A", Some(&f.c1), Some(&f.c3))).unwrap();
    create_knowledge(&f.c, &a.id, &f.bram, edit(Some(&f.c2), "knows")).unwrap();
    create_knowledge(&f.c, &a.id, &f.aria, edit(Some(&f.c3), "believes")).unwrap();
    create_knowledge(&f.c, &a.id, &f.aria, edit(Some(&f.d1), "knows")).unwrap();
    let names = |ch: Option<&str>| {
        let r = fact_knowers(&f.c, &a.id, ch).unwrap();
        (r.reader_knows, r.knowers.iter().map(|k| format!("{}:{}", k.entry_name, k.stance)).collect::<Vec<_>>())
    };
    assert_eq!(names(Some(&f.c1)), (false, vec![]));
    assert_eq!(names(Some(&f.c2)), (false, vec!["Bram:knows".into()]));
    assert_eq!(names(Some(&f.c3)), (true, vec!["Bram:knows".into(), "Aria:believes".into()]), "reveal chapter is inclusive");
    assert_eq!(names(None), (true, vec!["Bram:knows".into(), "Aria:knows".into()]));
    assert_eq!(list_facts(&f.c, &f.world).unwrap()[0].knower_count, 2);
    assert!(err(fact_knowers(&f.c, "ghost", None)).contains("not found"));
    assert!(err(fact_knowers(&f.c, &a.id, Some("nope"))).contains("does not exist"));
}

#[test]
fn irony_gaps_use_reveal_existence_and_stance() {
    let f = fixture();
    let open = create_fact(&f.c, &f.world, fact("Reader knows from the start", None, None)).unwrap();
    let late = create_fact(&f.c, &f.world, fact("Revealed at c3", Some(&f.c1), Some(&f.c3))).unwrap();
    let mut lie = fact("A lie", None, Some(&f.c2));
    lie.is_true = false;
    let lie = create_fact(&f.c, &f.world, lie).unwrap();
    create_fact(&f.c, &f.world, fact("Not yet true", Some(&f.d1), Some(&f.c1))).unwrap();
    create_knowledge(&f.c, &lie.id, &f.aria, edit(Some(&f.c1), "believes")).unwrap();
    create_knowledge(&f.c, &late.id, &f.aria, edit(Some(&f.c3), "knows")).unwrap();
    let gaps = |ch: Option<&str>| irony_gaps(&f.c, &f.aria, ch).unwrap().into_iter().map(|g| format!("{}:{}", g.fact.text, g.stance.unwrap_or_else(|| "-".into()))).collect::<Vec<_>>();
    assert_eq!(gaps(Some(&f.c1)), ["Reader knows from the start:-"], "lie not revealed yet; late not revealed; future does not exist");
    assert_eq!(gaps(Some(&f.c2)), ["A lie:believes", "Reader knows from the start:-"], "a revealed lie she only believes is a gap");
    assert_eq!(gaps(Some(&f.c3)), ["A lie:believes", "Reader knows from the start:-"], "late is known by her at c3 (inclusive)");
    assert_eq!(gaps(Some(&f.d1)), ["A lie:believes", "Not yet true:-", "Reader knows from the start:-"], "future exists at d1 (inclusive)");
    create_knowledge(&f.c, &open.id, &f.aria, edit(None, "knows")).unwrap();
    assert_eq!(gaps(Some(&f.c1)), Vec::<String>::new());
    assert!(err(irony_gaps(&f.c, &f.tower, None)).contains("Only a character"));
    assert!(err(irony_gaps(&f.c, &f.aria, Some("nope"))).contains("does not exist"));
}

#[test]
fn consistency_before_reveal_before_fact_and_boundaries() {
    let f = fixture();
    let a = create_fact(&f.c, &f.world, fact("A", Some(&f.c2), Some(&f.c3))).unwrap();
    let kinds = |f: &F| consistency_problems(&f.c, &f.world).unwrap().into_iter().map(|p| format!("{}:{}", p.entry_name, p.kind)).collect::<Vec<_>>();
    create_knowledge(&f.c, &a.id, &f.aria, edit(Some(&f.c2), "knows")).unwrap(); // at the existence chapter: ok; before reveal
    create_knowledge(&f.c, &a.id, &f.bram, edit(Some(&f.c3), "knows")).unwrap(); // at the reveal chapter: ok
    assert_eq!(kinds(&f), ["Aria:before_reveal"]);
    let r = create_knowledge(&f.c, &a.id, &f.bram, edit(Some(&f.c1), "suspects")).unwrap();
    assert_eq!(kinds(&f), ["Aria:before_reveal", "Bram:before_fact", "Bram:before_reveal"]);
    delete_knowledge(&f.c, &r.id).unwrap();
    // NULL bounds are open: a fact with no existence or reveal chapter never triggers either check, and a plain
    // NULL learned-at (from the start) is not compared.
    let open = create_fact(&f.c, &f.world, fact("open", None, None)).unwrap();
    create_knowledge(&f.c, &open.id, &f.aria, edit(Some(&f.c1), "knows")).unwrap();
    let dated = create_fact(&f.c, &f.world, fact("dated", Some(&f.c3), Some(&f.d1))).unwrap();
    create_knowledge(&f.c, &dated.id, &f.aria, edit(None, "knows")).unwrap();
    assert_eq!(kinds(&f), ["Aria:before_reveal"]);
    assert!(err(consistency_problems(&f.c, "no-world")).contains("not found"));
}

#[test]
fn deleting_a_chapter_or_a_book_clears_the_chapter_and_marks_the_record() {
    let f = fixture();
    let a = create_fact(&f.c, &f.world, fact("A", Some(&f.d1), Some(&f.d1))).unwrap();
    let in_book = create_knowledge(&f.c, &a.id, &f.aria, edit(Some(&f.d1), "knows")).unwrap();
    let in_chapter = create_knowledge(&f.c, &a.id, &f.bram, edit(Some(&f.c2), "knows")).unwrap();
    let kept = create_knowledge(&f.c, &a.id, &f.bram, edit(Some(&f.c1), "suspects")).unwrap();
    let state = |id: &str| f.c.query_row("SELECT learned_chapter_id, learned_cleared FROM fact_knowledge WHERE id=?1", [id], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, bool>(1)?))).unwrap();
    delete_book(&f.c, &f.b2, true).unwrap();
    assert_eq!(state(&in_book.id), (None, true), "the trigger fires for chapters removed by the book's cascade");
    assert_eq!(count(&f.c, "fact_knowledge"), 3, "records are kept");
    let fa = list_facts(&f.c, &f.world).unwrap().remove(0);
    assert_eq!((fa.from_chapter_id, fa.reveal_chapter_id), (None, None), "fact references are cleared like other chapter links");
    delete_chapter(&f.c, &f.c2).unwrap();
    assert_eq!(state(&in_chapter.id), (None, true));
    assert_eq!(state(&kept.id), (s(&f.c1), false));
    let probs = consistency_problems(&f.c, &f.world).unwrap();
    assert_eq!(probs.iter().map(|p| (p.entry_name.as_str(), p.kind)).collect::<Vec<_>>(), [("Aria", PROBLEM_CHAPTER_CLEARED), ("Bram", PROBLEM_CHAPTER_CLEARED)]);
    // as-of queries treat the cleared record as known from the start
    assert_eq!(texts(&character_knowledge(&f.c, &f.aria, Some(&f.c1)).unwrap()), ["A:knows"]);
    // saving again clears the marker, with a new chapter or without one
    update_knowledge(&f.c, &in_book.id, edit(Some(&f.c3), "knows")).unwrap();
    update_knowledge(&f.c, &in_chapter.id, edit(None, "knows")).unwrap();
    assert!(consistency_problems(&f.c, &f.world).unwrap().is_empty());
}

#[test]
fn reveal_in_a_deleted_book_reads_as_revealed_from_the_start() {
    let f = fixture();
    let a = create_fact(&f.c, &f.world, fact("A", None, Some(&f.d1))).unwrap();
    assert!(!fact_knowers(&f.c, &a.id, Some(&f.c3)).unwrap().reader_knows);
    delete_book(&f.c, &f.b2, true).unwrap();
    assert!(fact_knowers(&f.c, &a.id, Some(&f.c1)).unwrap().reader_knows, "known gap: NULL reveal means from the start");
}

#[test]
fn cascades_for_entry_fact_world() {
    let f = fixture();
    let mut e = fact("A", None, None);
    e.about_entry_id = Some(f.aria.clone());
    let a = create_fact(&f.c, &f.world, e).unwrap();
    let b = create_fact(&f.c, &f.world, fact("B", None, None)).unwrap();
    create_knowledge(&f.c, &a.id, &f.bram, edit(None, "knows")).unwrap();
    create_knowledge(&f.c, &b.id, &f.bram, edit(None, "knows")).unwrap();
    create_knowledge(&f.c, &b.id, &f.aria, edit(None, "knows")).unwrap();
    delete_entry(&f.c, &f.aria).unwrap();
    let kept = get_fact(&f.c, &a.id).unwrap();
    assert_eq!((kept.about_entry_id, kept.text.as_str()), (None, "A"), "the fact stays, only its subject is cleared");
    assert_eq!(count(&f.c, "fact_knowledge"), 2, "the deleted character's record went");
    delete_entry(&f.c, &f.bram).unwrap();
    assert_eq!(count(&f.c, "fact_knowledge"), 0);
    let aria2 = create_entry(&f.c, &f.world, "character", "Cora").unwrap().summary.id;
    create_knowledge(&f.c, &b.id, &aria2, edit(None, "knows")).unwrap();
    delete_fact(&f.c, &b.id).unwrap();
    assert_eq!(count(&f.c, "fact_knowledge"), 0);
    f.c.execute("DELETE FROM worlds WHERE id=?1", [&f.world]).unwrap();
    assert_eq!(count(&f.c, "facts"), 0);
}

#[test]
fn facts_are_not_in_entry_search_text() {
    let f = fixture();
    let mut e = fact("Zxqv secret about her", None, None);
    e.about_entry_id = Some(f.aria.clone());
    create_fact(&f.c, &f.world, e).unwrap();
    update_entry(&f.c, &f.aria, EntryUpdate::default()).ok();
    let body_text: String = f.c.query_row("SELECT body_text FROM entries WHERE id=?1", [&f.aria], |r| r.get(0)).unwrap();
    assert!(!body_text.contains("Zxqv"));
}
