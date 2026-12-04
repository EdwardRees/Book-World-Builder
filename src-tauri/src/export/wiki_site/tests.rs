//! Spoiler-aware static wiki tests. The core check is a grep of the whole file map (paths and contents) for markers that
//! belong to withheld material, with a positive control (move the horizon and the markers must appear), so an empty
//! site cannot pass.

use super::*;
use crate::calendar::Date;
use crate::commands::book_states::upsert_book_state;
use crate::commands::books::{create_book, delete_book};
use crate::commands::chapters::{create_chapter, ensure_default_book, save_chapter_content};
use crate::commands::entries::{add_alias, create_entry, set_entry_reveal, update_entry, EntryUpdate};
use crate::commands::relationships::{create_membership, create_relationship, MembershipInput, RelationshipInput};
use crate::commands::tags::add_entry_tag;
use crate::commands::timeline::{create_timeline_event, TimelineEventInput};
use crate::db::open_in_memory;
use rusqlite::params;
use serde_json::json;

const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0];

struct Imgs;
impl ImageSource for Imgs {
    fn image(&mut self, id: &str) -> Option<Rc<ImageData>> {
        id.ends_with("asset").then(|| Rc::new(ImageData { bytes: PNG.to_vec(), ext: "png", alt: "An image".into(), width: Some(1), height: Some(1) }))
    }
}

struct F {
    c: Connection,
    world: String,
    b1: String,
    b2: String,
    ch1: String,
    ch2: String,
    ch3: String,
    mira: String,
    zorb: String,
    vorp: String,
    harbor: String,
}

fn doc(blocks: Vec<Value>) -> String {
    json!({"type":"doc","content":blocks}).to_string()
}
fn para(text: &str) -> Value {
    json!({"type":"paragraph","content":[{"type":"text","text":text}]})
}
fn text_doc(t: &str) -> String {
    doc(vec![para(t)])
}
fn theme() -> Theme {
    resolve_theme(Path::new("/nonexistent"), "light").unwrap()
}
fn opts(h: Horizon) -> WikiSiteOptions {
    WikiSiteOptions { horizon: h, include_states: false, include_relationships: true, include_timeline: true, theme: "light".into() }
}
fn ch(id: &str) -> Horizon {
    Horizon::Chapter { id: id.into() }
}

fn fixture() -> F {
    let c = open_in_memory().unwrap();
    let b = ensure_default_book(&c).unwrap();
    let world = b.world_id.clone();
    let b1 = b.book_id.clone();
    c.execute("UPDATE books SET title='Book One' WHERE id=?1", [&b1]).unwrap();
    let b2 = create_book(&c, &world, "Book SECRETBOOKTWO", None, None).unwrap().book_id;
    let mk = |book: &str, n: &str, title: &str, text: &str| {
        let id = create_chapter(&c, book, "chapter", Some(n.into()), title, None).unwrap().id;
        save_chapter_content(&c, &id, &text_doc(text), 300).unwrap();
        id
    };
    let ch1 = mk(&b1, "1", "The Ferry", "Mira poled the ferry.");
    let ch2 = mk(&b1, "2", "The Stranger", "Mira met Zorblax at the dock.");
    let ch3 = mk(&b2, "3", "SECRETCHAPTERTHREE", "Mira reached Vorpalcity.");
    let new = |t: &str, n: &str| create_entry(&c, &world, t, n).unwrap().summary.id;
    let mira = new("character", "Mira");
    let zorb = new("character", "Zorblax");
    let vorp = new("place", "Vorpalcity");
    let harbor = new("place", "Harbor");
    let guild = new("faction", "River Guild");
    add_alias(&c, &mira, "Ferrywoman", "nickname", false, false).unwrap();
    add_alias(&c, &zorb, "Quuxwhisper", "nickname", false, false).unwrap();
    add_entry_tag(&c, &zorb, "secrettagzorb").unwrap();
    add_entry_tag(&c, &mira, "pilot").unwrap();
    let upd = |id: &str, f: &dyn Fn(&mut EntryUpdate)| {
        let mut u = EntryUpdate::default();
        f(&mut u);
        update_entry(&c, id, u).unwrap();
    };
    upd(&mira, &|u| {
        u.summary = Some(Some("A ferry pilot.".into()));
        u.fields = Some(json!({"role":"Ferry pilot","home":vorp,"appearance":"Tall","orphan_secret":"ORPHANSECRET" }));
        u.notes = Some(text_doc("SECRETNOTES about Mira"));
        // a hidden entry linked with neutral text, a visible one by name, and an image
        u.body = Some(doc(vec![
            json!({"type":"paragraph","content":[
                {"type":"text","text":"She fears "},
                {"type":"wikiLink","attrs":{"target":"the old foe","entryId":zorb}},
                {"type":"text","text":" and docks at [[Harbor]]. "},
                {"type":"text","text":"Bold","marks":[{"type":"bold"}]}]}),
            json!({"type":"image","attrs":{"assetId":"visasset","alt":"","caption":"A ferry"}}),
        ]));
    });
    upd(&zorb, &|u| {
        u.summary = Some(Some("SECRETSUMMARYZORB".into()));
        u.fields = Some(json!({"role":"SECRETROLEZORB"}));
        u.body = Some(doc(vec![para("SECRETBODYZORB"), json!({"type":"image","attrs":{"assetId":"hiddenasset","alt":"","caption":""}})]));
        u.notes = Some(text_doc("SECRETZORBNOTES"));
    });
    upd(&vorp, &|u| u.summary = Some(Some("SECRETCITYSUMMARY".into())));
    upd(&harbor, &|u| {
        u.parent_id = Some(Some(vorp.clone()));
        u.summary = Some(Some("A busy harbor.".into()));
    });
    c.execute("UPDATE entries SET fields=json_set(fields,'$._born',json('{\"year\":3}')) WHERE id=?1", [&mira]).unwrap();
    set_entry_reveal(&c, &zorb, Some(&ch2)).unwrap();
    set_entry_reveal(&c, &vorp, Some(&ch3)).unwrap();

    let rel = |a: &str, b: &str, kind: &str, desc: &str, s: Option<&str>, e: Option<&str>| {
        create_relationship(&c, RelationshipInput {
            from_entry_id: a.into(), to_entry_id: b.into(), kind: kind.into(), label: None, directional: true,
            description: Some(desc.into()), start_chapter_id: s.map(Into::into), end_chapter_id: e.map(Into::into),
        }).unwrap();
    };
    rel(&mira, &zorb, "enemy", "SECRETRELDESC", None, None);
    rel(&mira, &harbor, "keeper", "Keeps the ferry there.", None, Some(&ch1));
    rel(&mira, &guild, "ally", "Allied later.", Some(&ch3), None);
    let mem = |ch: &str, s: Option<&str>, e: Option<&str>, role: &str| {
        create_membership(&c, MembershipInput {
            character_id: ch.into(), group_id: guild.clone(), role: Some(role.into()), rank: None,
            start_chapter_id: s.map(Into::into), end_chapter_id: e.map(Into::into), notes: Some("SECRETMEMNOTES".into()),
        }).unwrap();
    };
    mem(&mira, None, Some(&ch1), "apprentice");
    mem(&zorb, None, None, "SECRETMEMBERROLE");

    upsert_book_state(&c, &mira, &b1, Some("protagonist".into()), Some("STATEBOOKONE".into()), None).unwrap();
    upsert_book_state(&c, &mira, &b2, Some("queen".into()), Some("STATEBOOKTWO".into()), None).unwrap();
    upsert_book_state(&c, &zorb, &b1, None, Some("STATEZORB".into()), None).unwrap();

    let ev = |title: &str, chapter: Option<&str>, entry: Option<&str>, who: Vec<String>| {
        create_timeline_event(&c, &world, TimelineEventInput {
            title: title.into(), summary: Some(format!("{title} summary")), start: Date::year(10), chapter_id: chapter.map(Into::into),
            entry_id: entry.map(Into::into), participant_ids: who, ..Default::default()
        }).unwrap();
    };
    ev("Early feast", Some(&ch1), None, vec![mira.clone(), zorb.clone()]);
    ev("SECRETBATTLE", Some(&ch3), None, vec![mira.clone()]);
    ev("UNANCHOREDEVENT", None, None, vec![]);
    F { c, world, b1, b2, ch1, ch2, ch3, mira, zorb, vorp, harbor }
}

fn build(f: &F, o: &WikiSiteOptions) -> SiteBuild {
    build_site(&f.c, &f.world, o, &theme(), &mut Imgs).unwrap()
}

fn all_text(b: &SiteBuild) -> String {
    b.files.iter().map(|(k, v)| format!("{k}\n{}\n", String::from_utf8_lossy(v))).collect::<Vec<_>>().join("\n").to_lowercase()
}

fn assert_absent(b: &SiteBuild, markers: &[&str]) {
    let text = all_text(b);
    for m in markers {
        assert!(!text.contains(&m.to_lowercase()), "{m:?} leaked into the site");
    }
}
fn assert_present(b: &SiteBuild, markers: &[&str]) {
    let text = all_text(b);
    for m in markers {
        assert!(text.contains(&m.to_lowercase()), "{m:?} should be in the site");
    }
}
fn page(b: &SiteBuild, path: &str) -> String {
    String::from_utf8(b.files.get(path).unwrap_or_else(|| panic!("no {path}; have {:?}", b.files.keys().collect::<Vec<_>>())).clone()).unwrap()
}

#[test]
fn facts_and_who_knows_them_are_never_published() {
    use crate::commands::knowledge::{create_fact, create_knowledge, FactEdit, KnowledgeEdit};
    let f = fixture();
    // Every kind of fact text, aimed at entries that ARE visible at every horizon, with how and notes filled in.
    let fact = create_fact(&f.c, &f.world, FactEdit {
        text: "FACTSECRETTEXT Mira is the lost heir".into(), about_entry_id: Some(f.mira.clone()), is_true: true,
        from_chapter_id: Some(f.ch1.clone()), reveal_chapter_id: Some(f.ch1.clone()),
    }).unwrap();
    let lie = create_fact(&f.c, &f.world, FactEdit { text: "FACTLIETEXT the harbor is cursed".into(), about_entry_id: Some(f.harbor.clone()), is_true: false, ..Default::default() }).unwrap();
    for (fact_id, who) in [(&fact.id, &f.mira), (&lie.id, &f.mira), (&fact.id, &f.zorb)] {
        create_knowledge(&f.c, fact_id, who, KnowledgeEdit {
            learned_chapter_id: Some(f.ch1.clone()), stance: "suspects".into(), how: Some("KNOWHOWMARKER overheard".into()), notes: Some("KNOWNOTESMARKER".into()),
        }).unwrap();
    }
    const MARKERS: &[&str] = &["FACTSECRETTEXT", "lost heir", "FACTLIETEXT", "is cursed", "KNOWHOWMARKER", "KNOWNOTESMARKER", "suspects"];
    // The fact text really is in the search index (so a leak through the index path would be caught below), and it is
    // reachable only through the fact search.
    use crate::commands::search::{search, SearchScope};
    let found = search(&f.c, &f.world, "FACTSECRETTEXT", SearchScope::Facts, 10).unwrap();
    assert_eq!(found.facts.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), [fact.id.as_str()]);
    assert_eq!(search(&f.c, &f.world, "FACTLIETEXT cursed", SearchScope::Facts, 10).unwrap().facts.len(), 1);
    let all = search(&f.c, &f.world, "FACTSECRETTEXT", SearchScope::All, 10).unwrap();
    assert!(all.entries.is_empty() && all.chapters.is_empty(), "fact text is not in the entry or chapter indexes");
    let mut ents = f.c.prepare("SELECT body_text, summary FROM entries WHERE world_id=?1").unwrap();
    let texts: Vec<(String, Option<String>)> = ents.query_map([&f.world], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|x| x.unwrap()).collect();
    assert!(texts.iter().all(|(b, s)| !b.contains("FACTSECRETTEXT") && !s.clone().unwrap_or_default().contains("FACTSECRETTEXT")), "body_text never holds fact text");
    for h in [Horizon::Everything, ch(&f.ch1), ch(&f.ch3)] {
        let mut o = opts(h);
        o.include_states = true;
        let b = build(&f, &o);
        assert_present(&b, &["Mira"]);
        assert_absent(&b, MARKERS);
        assert_absent(&b, &[&fact.id, &lie.id]);
    }
}

const ZORB: &[&str] = &["Zorblax", "Quuxwhisper", "SECRETSUMMARYZORB", "SECRETBODYZORB", "SECRETROLEZORB", "secrettagzorb", "SECRETRELDESC", "SECRETMEMBERROLE", "STATEZORB", "hiddenasset"];
const VORP: &[&str] = &["Vorpalcity", "SECRETCITYSUMMARY"];
const LATE: &[&str] = &["SECRETBOOKTWO", "SECRETCHAPTERTHREE", "SECRETBATTLE", "STATEBOOKTWO"];
const NEVER: &[&str] = &["SECRETNOTES", "SECRETZORBNOTES", "SECRETMEMNOTES", "ORPHANSECRET"];

#[test]
fn nothing_withheld_appears_anywhere_at_the_first_chapter() {
    let f = fixture();
    let mut o = opts(ch(&f.ch1));
    o.include_states = true;
    let b = build(&f, &o);
    assert_absent(&b, ZORB);
    assert_absent(&b, VORP);
    assert_absent(&b, LATE);
    assert_absent(&b, NEVER);
    assert_absent(&b, &[&f.zorb, &f.vorp, "UNANCHOREDEVENT"]);
    assert_present(&b, &["Mira", "Ferrywoman", "Harbor", "STATEBOOKONE", "Early feast", "The Ferry"]);
    assert_eq!((b.report.included, b.report.withheld), (3, 2));
    assert!(!b.files.keys().any(|k| k.contains("zorblax") || k.contains("vorpalcity")), "no page or asset for withheld entries");
    assert!(b.files.contains_key("assets/visasset.png") && !b.files.contains_key("assets/hiddenasset.png"));
    assert!(!b.files.contains_key("types/place.html") || !page(&b, "types/place.html").contains("Vorpal"));
}

#[test]
fn moving_the_horizon_reveals_material_in_order() {
    let f = fixture();
    let mut o = opts(ch(&f.ch2));
    o.include_states = true;
    let b = build(&f, &o);
    assert_present(&b, &["Zorblax", "Quuxwhisper", "SECRETSUMMARYZORB", "SECRETBODYZORB", "SECRETROLEZORB", "secrettagzorb", "STATEZORB", "SECRETMEMBERROLE", "assets/hiddenasset.png"]);
    assert_absent(&b, VORP);
    assert_absent(&b, LATE);
    assert_absent(&b, NEVER);
    // the enemy relationship appears once Zorblax is revealed
    assert!(page(&b, "entries/mira.html").contains("SECRETRELDESC"));

    let mut o = opts(ch(&f.ch3));
    o.include_states = true;
    let b = build(&f, &o);
    assert_present(&b, &["Vorpalcity", "SECRETSUMMARYZORB", "SECRETBOOKTWO", "SECRETCHAPTERTHREE", "SECRETBATTLE", "STATEBOOKTWO"]);
    assert_absent(&b, NEVER);
    assert_absent(&b, &["UNANCHOREDEVENT"]);

    let b = build(&f, &opts(Horizon::Everything));
    assert_present(&b, &["Vorpalcity", "Zorblax", "UNANCHOREDEVENT", "SECRETBATTLE"]);
    assert_absent(&b, NEVER);
    assert_eq!(b.report.withheld, 0);
}

#[test]
fn book_horizons_match_their_last_chapter_and_empty_books_are_handled() {
    let f = fixture();
    let by_book = build(&f, &opts(Horizon::Book { id: f.b1.clone() }));
    let by_chapter = build(&f, &opts(ch(&f.ch2)));
    assert_eq!(by_book.files.keys().collect::<Vec<_>>(), by_chapter.files.keys().collect::<Vec<_>>());
    assert_absent(&by_book, VORP);
    assert_absent(&by_book, LATE);
    assert!(by_book.report.horizon_label.contains("Book One"));
    let through_two = build(&f, &opts(Horizon::Book { id: f.b2.clone() }));
    assert_present(&through_two, &["Vorpalcity", "SECRETBATTLE"]);

    // a book with no chapters resolves to the last chapter before it
    let b3 = create_book(&f.c, &f.world, "Empty", None, None).unwrap().book_id;
    f.c.execute("DELETE FROM chapters WHERE book_id=?1", [&b3]).unwrap();
    let after = build(&f, &opts(Horizon::Book { id: b3.clone() }));
    assert_present(&after, &["Vorpalcity"]);
    // an empty first book reveals no chapter at all: only entries without a reveal point
    f.c.execute("UPDATE books SET series_order=0 WHERE id=?1", [&b3]).unwrap();
    let first = build(&f, &opts(Horizon::Book { id: b3 }));
    assert_absent(&first, ZORB);
    assert_absent(&first, VORP);
    assert_present(&first, &["Mira"]);
    assert_absent(&first, &["Chapter 1. The Ferry"]);
}

#[test]
fn unknown_or_foreign_horizons_are_errors_not_everything() {
    let f = fixture();
    let e = |h| build_site(&f.c, &f.world, &opts(h), &theme(), &mut Imgs).err().unwrap().to_string();
    assert!(e(ch("nope")).contains("not found"));
    assert!(e(Horizon::Book { id: "nope".into() }).contains("not found"));
    assert!(build_site(&f.c, "no-world", &opts(Horizon::Everything), &theme(), &mut Imgs).is_err());
    // a chapter of another world is not accepted
    let w2 = f.c.query_row("SELECT 1", [], |_| Ok(())).map(|_| "w2").unwrap();
    f.c.execute("INSERT INTO worlds (id,name,created_at,updated_at) VALUES (?1,'Other','t','t')", [w2]).unwrap();
    assert!(build_site(&f.c, w2, &opts(ch(&f.ch1)), &theme(), &mut Imgs).is_err());
}

#[test]
fn deleting_a_book_clears_reveals_and_the_horizon_must_still_exist() {
    let f = fixture();
    delete_book(&f.c, &f.b2, true).unwrap();
    // the horizon chapter is gone: an error, never "everything"
    assert!(build_site(&f.c, &f.world, &opts(ch(&f.ch3)), &theme(), &mut Imgs).is_err());
    assert!(build_site(&f.c, &f.world, &opts(Horizon::Book { id: f.b2.clone() }), &theme(), &mut Imgs).is_err());
    let b = build(&f, &opts(ch(&f.ch1)));
    assert_absent(&b, ZORB);
    assert_absent(&b, LATE);
    assert_absent(&b, &["SECRETBATTLE", "UNANCHOREDEVENT"]);
    // KNOWN GAP (pinned so a change is noticed): deleting a book sets reveal points inside it to NULL, which means
    // "revealed from the start", so Vorpalcity (revealed in the deleted book) is now public at chapter 1.
    assert_present(&b, &["Vorpalcity"]);
}

#[test]
fn relationships_and_memberships_use_inclusive_bounds_and_both_ends() {
    let f = fixture();
    let at1 = build(&f, &opts(ch(&f.ch1)));
    let mira1 = page(&at1, "entries/mira.html");
    // keeper ends at chapter 1 (inclusive): still current there
    let rel_h = mira1.find("<h2>Relationships</h2>").expect("current relationships");
    assert!(mira1[rel_h..].contains("keeper"));
    assert!(!mira1.contains("Former relationships"));
    assert!(mira1.contains("<h2>Member of</h2>") && mira1.contains("apprentice"), "membership ending at the horizon is current");
    assert!(!mira1.contains("Allied later"), "starts after the horizon");

    let at2 = build(&f, &opts(ch(&f.ch2)));
    let mira2 = page(&at2, "entries/mira.html");
    assert!(mira2.contains("<h2>Former relationships</h2>"));
    assert!(mira2.contains("<h2>Formerly member of</h2>"));
    assert!(!mira2.contains("<h2>Member of</h2>"));
    let guild = page(&at2, "entries/river-guild.html");
    assert!(guild.contains("<h2>Former members</h2>") && guild.contains("<h2>Members</h2>"));

    // NULL start and NULL end are open: Zorblax's membership and the enemy relationship have neither
    let at3 = build(&f, &opts(ch(&f.ch3)));
    assert!(page(&at3, "entries/zorblax.html").contains("<h2>Member of</h2>"));
    assert!(page(&at3, "entries/mira.html").contains("Allied later"));

    // counts: 3 relationships, 2 memberships; at chapter 1 only the harbor relationship and Mira's membership pass
    assert_eq!((at1.report.relationships_included, at1.report.relationships_withheld), (1, 2));
    assert_eq!((at1.report.memberships_included, at1.report.memberships_withheld), (1, 1));
    // switched off: nothing is listed
    let mut o = opts(Horizon::Everything);
    o.include_relationships = false;
    let off = build(&f, &o);
    assert!(!page(&off, "entries/mira.html").contains("Relationships") && !page(&off, "entries/river-guild.html").contains("Members"));
    assert_absent(&off, &["SECRETRELDESC"]);
}

#[test]
fn a_relationship_with_its_own_reveal_point_waits_for_it() {
    let f = fixture();
    let id: String = f.c.query_row("SELECT id FROM relationships WHERE kind='keeper'", [], |r| r.get(0)).unwrap();
    f.c.execute("UPDATE relationships SET reveal_chapter_id=?1, end_chapter_id=NULL WHERE id=?2", params![f.ch2, id]).unwrap();
    assert!(!page(&build(&f, &opts(ch(&f.ch1))), "entries/mira.html").contains("keeper"));
    assert!(page(&build(&f, &opts(ch(&f.ch2))), "entries/mira.html").contains("keeper"));
}

#[test]
fn per_book_states_are_off_by_default_and_follow_the_horizon_when_on() {
    let f = fixture();
    let off = build(&f, &opts(Horizon::Everything));
    assert_absent(&off, &["STATEBOOKONE", "STATEBOOKTWO", "STATEZORB", "In each book"]);
    assert_eq!(off.report.states_included, 0);
    let mut o = opts(ch(&f.ch1));
    o.include_states = true;
    let on1 = build(&f, &o);
    assert_present(&on1, &["STATEBOOKONE"]);
    assert_absent(&on1, &["STATEBOOKTWO", "STATEZORB"]);
    o.horizon = Horizon::Everything;
    let all = build(&f, &o);
    assert_present(&all, &["STATEBOOKONE", "STATEBOOKTWO", "STATEZORB"]);
    // toggling back off removes them again
    assert_absent(&build(&f, &opts(Horizon::Everything)), &["STATEBOOKONE"]);
    // the search index is built from the body text, never from entries.body_text (which holds state text)
    let search = page(&off, "search.html");
    assert!(!search.contains("STATEBOOKONE"));
}

#[test]
fn hidden_links_become_plain_text_without_ids_slugs_or_backlinks() {
    let f = fixture();
    let b = build(&f, &opts(ch(&f.ch1)));
    let mira = page(&b, "entries/mira.html");
    assert!(mira.contains("She fears the old foe and docks at <a href=\"harbor.html\">Harbor</a>."), "{mira}");
    assert!(!mira.contains("zorblax") && !mira.contains(&f.zorb));
    // the infobox row for a hidden entry-link field is dropped, not blanked
    assert!(!mira.contains("<dt>Home</dt>") && mira.contains("Ferry pilot"));
    // a hidden parent is not shown
    let harbor = page(&b, "entries/harbor.html");
    assert!(!harbor.contains("Part of"));
    assert!(harbor.contains("Linked from") && harbor.contains(">Mira<"));
    // revealed: the link becomes real, with a backlink
    let b = build(&f, &opts(ch(&f.ch2)));
    assert!(page(&b, "entries/mira.html").contains("She fears <a href=\"zorblax.html\">the old foe</a>"));
    assert!(page(&b, "entries/zorblax.html").contains("Linked from"));
    assert!(page(&b, "entries/harbor.html").contains("Linked from"));
}

#[test]
fn typed_link_text_stays_as_prose_and_is_reported_but_never_linked() {
    let f = fixture();
    let mut u = EntryUpdate::default();
    u.body = Some(text_doc("Beware [[Zorblax]] and [[Quuxwhisper]]."));
    update_entry(&f.c, &f.harbor, u).unwrap();
    let b = build(&f, &opts(ch(&f.ch1)));
    let harbor = page(&b, "entries/harbor.html");
    assert!(harbor.contains("Beware Zorblax and Quuxwhisper."), "the author's own words remain");
    assert!(!harbor.contains("<a href=\"zorblax") && !b.files.keys().any(|k| k.contains("zorblax")));
    assert!(!harbor.contains("[["));
    // the author is warned about exactly this
    let m = b.report.name_mentions.iter().find(|m| m.withheld_name == "Zorblax").expect("warned");
    assert!(m.pages.contains(&"Harbor".to_string()));
    assert!(b.report.warnings.iter().any(|w| w.contains("still named")));
    // search index still has no hidden entry as a result row
    let idx = search_index(&b);
    assert!(idx.iter().all(|e| e["n"] != "Zorblax"));
}

fn search_index(b: &SiteBuild) -> Vec<Value> {
    let s = page(b, "search.html");
    let start = s.find("id=\"search-data\">").unwrap() + "id=\"search-data\">".len();
    let end = s[start..].find("</script>").unwrap() + start;
    serde_json::from_str(&s[start..end]).unwrap()
}

#[test]
fn search_index_holds_only_visible_entries_and_is_safe_to_embed() {
    let f = fixture();
    let mut u = EntryUpdate::default();
    u.name = Some("</script><img src=x onerror=alert(1)> & \u{2028}".into());
    update_entry(&f.c, &f.harbor, u).unwrap();
    let b = build(&f, &opts(ch(&f.ch1)));
    let idx = search_index(&b);
    let names: Vec<&str> = idx.iter().filter_map(|e| e["n"].as_str()).collect();
    assert_eq!(idx.len(), 3, "{names:?}");
    assert!(names.contains(&"Mira") && !names.contains(&"Zorblax"));
    let search = page(&b, "search.html");
    // exactly one closing script for the data block and one for the code; nothing the author typed can add one
    assert_eq!(search.matches("</script>").count(), 2);
    assert!(!search.contains("<img src=x") && !search.contains('\u{2028}'));
    for (k, v) in &b.files {
        if k.ends_with(".html") {
            assert!(!String::from_utf8_lossy(v).contains("<img src=x onerror"), "{k}");
        }
    }
}

#[test]
fn pages_are_offline_and_locked_down() {
    let f = fixture();
    let b = build(&f, &opts(Horizon::Everything));
    for (k, v) in &b.files {
        if !k.ends_with(".html") {
            continue;
        }
        let h = String::from_utf8_lossy(v);
        assert!(h.starts_with("<!doctype html>"), "{k}");
        assert!(h.contains("http-equiv=\"Content-Security-Policy\"") && h.contains("default-src &apos;none&apos;"), "{k}");
        assert!(!h.contains("<link") && !h.contains("@import") && !h.contains("url("), "{k}");
        assert!(!h.contains("src=\"http") && !h.contains("src=\"//"), "{k}");
        assert!(!h.contains("onclick") && !h.contains("javascript:"), "{k}");
        let scripts = h.matches("<script").count();
        assert_eq!(scripts, if k == "search.html" { 2 } else { 0 }, "{k}");
        assert!(!h.contains("<script src"));
    }
    // the inline code is allowed by its own hash, and the style block by its hash
    let s = page(&b, "search.html");
    assert!(s.contains(&format!("&apos;sha256-{}&apos;", sha256_b64(SEARCH_JS))));
    assert!(s.contains(&format!("style-src &apos;sha256-{}&apos;", sha256_b64(&theme_css(&theme())))));
    // every internal href/src points at a file in the map
    for (k, v) in &b.files {
        if !k.ends_with(".html") {
            continue;
        }
        let h = String::from_utf8_lossy(v).to_string();
        for attr in ["href=\"", "src=\"", "action=\""] {
            for part in h.split(attr).skip(1) {
                let target = part.split('"').next().unwrap();
                if target.starts_with("http") || target.starts_with('#') || target.starts_with("mailto:") {
                    continue;
                }
                let target = target.split(['#', '?']).next().unwrap();
                let base = Path::new(k).parent().unwrap();
                let mut p = base.to_path_buf();
                for c in Path::new(target).components() {
                    match c {
                        Component::ParentDir => {
                            p.pop();
                        }
                        Component::Normal(n) => p.push(n),
                        _ => {}
                    }
                }
                // Keys use `/`; PathBuf joins with `\` on Windows.
                let key = p.to_string_lossy().replace('\\', "/");
                assert!(b.files.contains_key(&key), "{k}: dead link {target}");
            }
        }
    }
}

#[test]
fn infobox_uses_the_template_and_skips_orphans_and_reserved_fields() {
    let f = fixture();
    let b = build(&f, &opts(Horizon::Everything));
    let mira = page(&b, "entries/mira.html");
    assert!(mira.contains("<dt>Role</dt><dd>Ferry pilot</dd>"));
    assert!(mira.contains("<dt>Home</dt><dd><a href=\"vorpalcity.html\">Vorpalcity</a></dd>"));
    assert!(mira.contains("<dt>Appearance</dt><dd>Tall</dd>"));
    assert!(!mira.contains("ORPHANSECRET") && !mira.contains("_born"));
    assert!(mira.contains("Also known as:") && mira.contains("Ferrywoman"));
}

#[test]
fn timeline_follows_the_horizon_and_drops_hidden_participants_and_events() {
    let f = fixture();
    let b = build(&f, &opts(ch(&f.ch1)));
    let t = page(&b, "timeline.html");
    assert!(t.contains("Early feast") && t.contains(">Mira<"));
    assert!(!t.contains("Zorblax") && !t.contains("SECRETBATTLE") && !t.contains("UNANCHORED"));
    assert_eq!((b.report.events_included, b.report.events_withheld), (1, 2));
    assert!(b.report.warnings.iter().any(|w| w.contains("no chapter link")));
    assert!(page(&b, "index.html").contains("timeline.html"));
    let mut o = opts(ch(&f.ch1));
    o.include_timeline = false;
    let off = build(&f, &o);
    assert!(!off.files.contains_key("timeline.html") && !page(&off, "index.html").contains("timeline.html"));
    // an event whose own entry is hidden is hidden even when its chapter is revealed
    let ev_entry = create_entry(&f.c, &f.world, "event", "Hiddenbattle").unwrap().summary.id;
    set_entry_reveal(&f.c, &ev_entry, Some(&f.ch3)).unwrap();
    f.c.execute("UPDATE timeline_events SET entry_id=?1 WHERE title='Early feast'", [&ev_entry]).unwrap();
    let b = build(&f, &opts(ch(&f.ch1)));
    assert!(!b.files.contains_key("timeline.html"));
    assert_absent(&b, &["Hiddenbattle", "Early feast"]);
}

#[test]
fn appears_in_lists_only_chapters_up_to_the_horizon() {
    let f = fixture();
    let m1 = page(&build(&f, &opts(ch(&f.ch1))), "entries/mira.html");
    assert!(m1.contains("Chapter 1. The Ferry") && !m1.contains("The Stranger"));
    let m2 = page(&build(&f, &opts(ch(&f.ch2))), "entries/mira.html");
    assert!(m2.contains("The Stranger") && !m2.contains("SECRETCHAPTERTHREE"));
    assert!(page(&build(&f, &opts(Horizon::Everything)), "entries/mira.html").contains("SECRETCHAPTERTHREE"));
}

#[test]
fn entries_without_any_reveal_point_are_always_published_and_notes_never_are() {
    let f = fixture();
    set_entry_reveal(&f.c, &f.zorb, None).unwrap();
    let b = build(&f, &opts(ch(&f.ch1)));
    assert_present(&b, &["Zorblax"]);
    assert_absent(&b, NEVER);
    // visibility stays unused: a 'private' entry (the default) is published
    let vis: String = f.c.query_row("SELECT visibility FROM entries WHERE id=?1", [&f.mira], |r| r.get(0)).unwrap();
    assert_eq!(vis, "private");
    assert!(b.files.contains_key("entries/mira.html"));
}

#[test]
fn set_entry_reveal_validates_the_chapter_and_the_entry() {
    let f = fixture();
    assert!(set_entry_reveal(&f.c, "nope", None).is_err());
    assert!(set_entry_reveal(&f.c, &f.mira, Some("nope")).is_err());
    f.c.execute("INSERT INTO worlds (id,name,created_at,updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
    f.c.execute("INSERT INTO books (id,world_id,title,created_at,updated_at) VALUES ('ob','w2','B','t','t')", []).unwrap();
    f.c.execute("INSERT INTO chapters (id,book_id,position,title,created_at,updated_at) VALUES ('oc','ob',1,'x','t','t')", []).unwrap();
    assert!(set_entry_reveal(&f.c, &f.mira, Some("oc")).unwrap_err().to_string().contains("isn't in this entry's world"));
    set_entry_reveal(&f.c, &f.mira, Some(&f.ch3)).unwrap();
    assert!(!build(&f, &opts(ch(&f.ch1))).files.contains_key("entries/mira.html"));
    set_entry_reveal(&f.c, &f.mira, None).unwrap();
    assert!(build(&f, &opts(ch(&f.ch1))).files.contains_key("entries/mira.html"));
}

#[test]
fn report_names_withheld_entries_for_the_author_only() {
    let f = fixture();
    let b = build(&f, &opts(ch(&f.ch1)));
    let withheld: Vec<&str> = b.report.entries.iter().filter(|e| !e.included).map(|e| e.name.as_str()).collect();
    assert_eq!(withheld, vec!["Vorpalcity", "Zorblax"]);
    assert_eq!(b.report.entries.iter().find(|e| e.name == "Zorblax").unwrap().reveal_chapter_id.as_deref(), Some(f.ch2.as_str()));
    assert_absent(&b, &["Zorblax", "Vorpalcity"]); // the report is not part of the files
    assert_eq!(b.report.files, b.files.len());
}

#[test]
fn page_names_are_ascii_safe_and_unique() {
    let f = fixture();
    for (i, n) in ["Ünïcode Ñame", "日本語", "index", "Mira!"].iter().enumerate() {
        let _ = i;
        create_entry(&f.c, &f.world, "other", n).unwrap();
    }
    let b = build(&f, &opts(Horizon::Everything));
    for k in b.files.keys() {
        assert!(k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '/' | '.' | '_')), "{k}");
    }
    assert!(b.files.keys().any(|k| k.starts_with("entries/entry-")), "a name with no ASCII letters falls back to the id");
    assert!(b.files.contains_key("entries/index.html") && b.files.contains_key("index.html"), "an entry called 'index' cannot replace the home page");
    assert_eq!(b.files.keys().filter(|k| k.starts_with("entries/mira")).count(), 2);
}

#[test]
fn theme_values_are_whitelisted() {
    let mut t = theme();
    t.variables.insert("--accent".into(), "url(http://evil.example/x)".into());
    t.variables.insert("--evil".into(), "red".into());
    t.variables.insert("--bg".into(), "#112233".into());
    let css = theme_css(&t);
    assert!(css.contains("--bg:#112233;"));
    assert!(!css.contains("evil") && !css.contains("url("));
    assert!(css.contains("--accent:#"), "a rejected value falls back to the light theme");
    assert!(resolve_theme(Path::new("/nonexistent"), "dark").is_ok());
    assert!(resolve_theme(Path::new("/nonexistent"), "../../etc").unwrap_err().to_string().contains("Unknown theme"));
}

fn tmpdir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("wf-wiki-{}", new_id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn site_paths_are_validated() {
    let mk = |k: &str| BTreeMap::from([(k.to_string(), vec![1u8])]);
    for bad in ["../x.html", "/x.html", "a\\b.html", "a/../b.html", "", ".hidden", "c:/x", "a//..", "a/.b"] {
        assert!(validate_site_paths(&mk(bad)).is_err(), "{bad:?}");
    }
    for good in ["index.html", "entries/a-b.html", "assets/x.png"] {
        assert!(validate_site_paths(&mk(good)).is_ok(), "{good:?}");
    }
}

#[test]
#[cfg(unix)] // uses a Unix symlink
fn folder_export_needs_a_new_or_empty_folder_and_never_overwrites() {
    let f = fixture();
    let b = build(&f, &opts(ch(&f.ch1)));
    let root = tmpdir();
    let dest = root.join("site");
    write_site_folder(&b.files, &dest).unwrap();
    assert!(dest.join("index.html").is_file() && dest.join("entries/mira.html").is_file() && dest.join("assets/visasset.png").is_file());
    assert!(!dest.join("entries/zorblax.html").exists());
    let on_disk: String = walk(&dest).iter().map(|p| std::fs::read_to_string(p).unwrap_or_default().to_lowercase()).collect();
    assert!(!on_disk.contains("zorblax"));
    // not empty now
    assert!(write_site_folder(&b.files, &dest).unwrap_err().to_string().contains("not empty"));
    // an existing empty folder is fine
    let empty = root.join("empty");
    std::fs::create_dir(&empty).unwrap();
    write_site_folder(&b.files, &empty).unwrap();
    // a file, a missing parent, a relative path and `..` are refused
    let file = root.join("file.txt");
    std::fs::write(&file, "x").unwrap();
    assert!(write_site_folder(&b.files, &file).is_err());
    assert!(write_site_folder(&b.files, &root.join("missing/deeper")).is_err());
    assert!(write_site_folder(&b.files, Path::new("relative/site")).is_err());
    assert!(write_site_folder(&b.files, &root.join("a").join("..").join("b")).is_err());
    #[cfg(unix)]
    {
        let link = root.join("link");
        std::os::unix::fs::symlink(&dest, &link).unwrap();
        assert!(write_site_folder(&b.files, &link).is_err(), "a symlink is not a folder to fill");
    }
    // no temp folder left behind in the parent
    assert!(std::fs::read_dir(&root).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")));
    std::fs::remove_dir_all(root).unwrap();
}

fn walk(d: &Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(d).unwrap().flatten() {
        if e.path().is_dir() {
            out.extend(walk(&e.path()));
        } else {
            out.push(e.path());
        }
    }
    out
}

#[test]
fn zip_export_round_trips_and_goes_through_the_file_checks() {
    let f = fixture();
    let root = tmpdir();
    let dest = root.join("wiki.zip");
    let r = export_wiki_site(&f.c, &mut Imgs, &f.world, &dest, &opts(ch(&f.ch1)), &theme()).unwrap();
    assert_eq!((r.kind.as_str(), r.included, r.withheld), ("zip", 3, 2));
    let mut z = zip::ZipArchive::new(std::fs::File::open(&dest).unwrap()).unwrap();
    let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().into_owned()).collect();
    assert!(names.contains(&"index.html".to_string()) && names.contains(&"search.html".to_string()));
    assert!(names.iter().all(|n| !n.contains("zorblax") && !n.starts_with('/') && !n.contains("..")));
    let mut all = String::new();
    for i in 0..z.len() {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut z.by_index(i).unwrap(), &mut s).ok();
        all.push_str(&s.to_lowercase());
    }
    assert!(!all.contains("zorblax") && all.contains("mira"));
    // a folder export through the same entry point
    let dir = root.join("as-folder");
    let r = export_wiki_site(&f.c, &mut Imgs, &f.world, &dir, &opts(ch(&f.ch1)), &theme()).unwrap();
    assert_eq!(r.kind, "folder");
    // bad destinations
    assert!(export_wiki_site(&f.c, &mut Imgs, &f.world, Path::new("rel.zip"), &opts(Horizon::Everything), &theme()).is_err());
    assert!(export_wiki_site(&f.c, &mut Imgs, &f.world, &root.join("nodir/x.zip"), &opts(Horizon::Everything), &theme()).is_err());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_build_is_deterministic() {
    let f = fixture();
    let a = build(&f, &opts(Horizon::Everything));
    let b = build(&f, &opts(Horizon::Everything));
    assert_eq!(a.files, b.files);
    assert_eq!(site_zip_bytes(&a.files).unwrap(), site_zip_bytes(&b.files).unwrap());
}

#[test]
fn builtin_template_list_covers_every_template_file() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/templates");
    let mut on_disk: Vec<String> = std::fs::read_dir(dir).unwrap().flatten().filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".json")).map(|n| format!("builtin:{n}"))).collect();
    on_disk.sort();
    let mut listed: Vec<String> = BUILTIN_TEMPLATES.iter().map(|(id, _)| id.to_string()).collect();
    listed.sort();
    assert_eq!(on_disk, listed);
    assert_eq!(builtin_defs().len(), BUILTIN_TEMPLATES.len());
}

#[test]
fn preview_without_images_reports_the_same_counts() {
    let f = fixture();
    let with = build(&f, &opts(ch(&f.ch1)));
    let without = build_site(&f.c, &f.world, &opts(ch(&f.ch1)), &theme(), &mut NoImages).unwrap();
    assert_eq!((with.report.included, with.report.withheld, with.report.events_included), (without.report.included, without.report.withheld, without.report.events_included));
    assert!(!without.files.keys().any(|k| k.starts_with("assets/")));
}

/// Manual aid: `WF_WIKI_DUMP=/some/new/folder cargo test dump_sample_site -- --ignored` writes the fixture site
/// (horizon: chapter 2, per-book states on) so it can be opened in a real browser from `file://`.
#[test]
#[ignore]
fn dump_sample_site() {
    let Ok(dest) = std::env::var("WF_WIKI_DUMP") else { return };
    let f = fixture();
    let mut o = opts(ch(&f.ch2));
    o.include_states = true;
    write_site_folder(&build(&f, &o).files, Path::new(&dest)).unwrap();
}
