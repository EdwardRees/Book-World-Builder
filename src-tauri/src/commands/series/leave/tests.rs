use super::*;
use crate::commands::books::{create_book, create_standalone_book};
use crate::commands::series::tests::{calendar, chapter, entry, n};
use crate::db::{new_id, open_in_memory};
use rusqlite::types::ToSql;

/// Inserts a row whose ?1 is a fresh id and ?2.. are `rest`; returns the id.
fn add(c: &Connection, sql: &str, rest: &[&str]) -> String {
    let id = new_id();
    let mut v: Vec<&dyn ToSql> = vec![&id];
    v.extend(rest.iter().map(|r| r as &dyn ToSql));
    c.execute(sql, &v[..]).unwrap();
    id
}
fn uses(c: &Connection, book: &str, e: &str) {
    add(
        c,
        "INSERT INTO entry_book_states (id, entry_id, book_id, created_at, updated_at) VALUES (?1,?2,?3,'t','t')",
        &[e, book],
    );
}
fn asset(c: &Connection, w: &str) -> String {
    add(
        c,
        "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, created_at) VALUES (?1,?2,'p','f','image/png',1,'h','t')",
        &[w],
    )
}
fn tag(c: &Connection, w: &str, name: &str, on: &[&str]) -> String {
    let t = add(c, "INSERT INTO tags (id, world_id, name) VALUES (?1,?2,?3)", &[w, name]);
    for e in on {
        c.execute("INSERT INTO entry_tags (entry_id, tag_id) VALUES (?1,?2)", [e, &t.as_str()])
            .unwrap();
    }
    t
}
fn sorted(v: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = v.iter().map(|s| s.to_string()).collect();
    v.sort();
    v
}
fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    v.sort();
    v
}
/// A series "One", "Two"; returns (world, book One, book Two). Two is the book that leaves.
fn series(c: &Connection) -> (String, String, String) {
    let one = create_standalone_book(c, "One", None, None).unwrap();
    let two = create_book(c, &one.world_id, "Two", None, None).unwrap();
    (one.world_id, one.book_id, two.book_id)
}

#[test]
fn closure_includes_mentioned_pov_location_and_stated_entries() {
    let c = open_in_memory().unwrap();
    let (w, _, two) = series(&c);
    let mira = entry(&c, &w, "character", "Mira");
    let pov = entry(&c, &w, "character", "Povo");
    let loc = entry(&c, &w, "place", "Harbor");
    let stated = entry(&c, &w, "character", "Stated");
    let parent = entry(&c, &w, "place", "Nowhere");
    let ch = chapter(&c, &two, "Mira walks.");
    assert_eq!(
        n(&c, "SELECT count(*) FROM mentions WHERE chapter_id=?1 AND entry_id=?2", [&ch, &mira]),
        1
    );
    c.execute("UPDATE chapters SET pov_entry_id=?1, location_entry_id=?2 WHERE id=?3", [&pov, &loc, &ch])
        .unwrap();
    uses(&c, &two, &stated);
    // What Mira brings with her; her parent place is not used by the book, so the copy will lose it.
    let al = add(&c, "INSERT INTO aliases (id, entry_id, alias) VALUES (?1,?2,'Mi')", &[&mira]);
    let t = tag(&c, &w, "crew", &[&mira]);
    let g = add(
        &c,
        "INSERT INTO entry_groups (id, world_id, entry_type, name, sort_order) VALUES (?1,?2,'character','Crew',1)",
        &[&w],
    );
    let tpl = add(
        &c,
        "INSERT INTO entry_templates (id, world_id, type, name, definition, created_at, updated_at) VALUES (?1,?2,'character','T','{}','t','t')",
        &[&w],
    );
    let face = asset(&c, &w);
    let cover = asset(&c, &w);
    asset(&c, &w);
    c.execute(
        "UPDATE entries SET group_id=?1, template_id=?2, profile_asset_id=?3, parent_id=?4 WHERE id=?5",
        [&g, &tpl, &face, &parent, &mira],
    )
    .unwrap();
    c.execute("UPDATE books SET cover_asset_id=?1 WHERE id=?2", [&cover, &two]).unwrap();

    let k = leave_closure(&c, &two).unwrap();
    assert_eq!(k.entry_ids, sorted(&[&mira, &pov, &loc, &stated]));
    assert!(k.alias_ids.contains(&al));
    let entries_aliases = n(
        &c,
        "SELECT count(*) FROM aliases WHERE entry_id IN (?1,?2,?3,?4)",
        [&mira, &pov, &loc, &stated],
    );
    assert_eq!(k.alias_ids.len() as i64, entries_aliases);
    assert_eq!(k.tag_ids, vec![t.clone()]);
    assert_eq!(k.entry_tags, pairs(&[(&mira, &t)]));
    assert_eq!(k.group_ids, vec![g]);
    assert_eq!(k.template_ids, vec![tpl]);
    assert_eq!(k.asset_ids, sorted(&[&face, &cover]));
}

#[test]
fn closure_excludes_entries_only_other_books_use() {
    let c = open_in_memory().unwrap();
    let (w, one, two) = series(&c);
    let orla = entry(&c, &w, "character", "Orla");
    let pim = entry(&c, &w, "character", "Pim");
    let sly = entry(&c, &w, "character", "Sly");
    let mira = entry(&c, &w, "character", "Mira");
    let ch1 = chapter(&c, &one, "Orla sails.");
    c.execute("UPDATE chapters SET pov_entry_id=?1, location_entry_id=?1 WHERE id=?2", [&pim, &ch1])
        .unwrap();
    uses(&c, &one, &sly);
    uses(&c, &one, &mira);
    chapter(&c, &two, "Mira waits.");
    assert_eq!(n(&c, "SELECT count(*) FROM mentions WHERE entry_id=?1", [&orla]), 1);
    let k = leave_closure(&c, &two).unwrap();
    assert_eq!(k.entry_ids, vec![mira]);
    assert!(!k.entry_ids.contains(&sly));
}

#[test]
fn closure_keeps_only_links_with_both_ends_inside() {
    let c = open_in_memory().unwrap();
    let (w, _, two) = series(&c);
    let a = entry(&c, &w, "character", "Ann");
    let b = entry(&c, &w, "character", "Ben");
    let guild = entry(&c, &w, "faction", "Guild");
    let u = entry(&c, &w, "character", "Una");
    for e in [&a, &b, &guild] {
        uses(&c, &two, e);
    }
    let rel = |x: &str, y: &str| {
        add(
            &c,
            "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, created_at) VALUES (?1,?2,?3,?4,'ally','t')",
            &[&w, x, y],
        )
    };
    let r_in = rel(&a, &b);
    rel(&a, &u);
    rel(&u, &b);
    let mem = |x: &str| add(&c, "INSERT INTO memberships (id, character_id, group_id) VALUES (?1,?2,?3)", &[x, &guild]);
    let m_in = mem(&a);
    mem(&u);
    let fam = |x: &str, y: &str| add(&c, "INSERT INTO family_links (id, parent_id, child_id) VALUES (?1,?2,?3)", &[x, y]);
    let f_in = fam(&a, &b);
    fam(&a, &u);
    let sib = |x: &str, y: &str| {
        let (lo, hi) = if x < y { (x, y) } else { (y, x) };
        add(&c, "INSERT INTO sibling_links (id, entry_a_id, entry_b_id) VALUES (?1,?2,?3)", &[lo, hi])
    };
    let s_in = sib(&a, &b);
    sib(&a, &u);
    let par = |x: &str, y: &str| add(&c, "INSERT INTO partnerships (id, entry_a_id, entry_b_id) VALUES (?1,?2,?3)", &[x, y]);
    let p_in = par(&a, &b);
    par(&b, &u);
    // Una's own aliases and tags stay; a tag Ann shares with her is copied, but only Ann's tagging.
    add(&c, "INSERT INTO aliases (id, entry_id, alias) VALUES (?1,?2,'U')", &[&u]);
    tag(&c, &w, "lonely", &[&u]);
    let shared = tag(&c, &w, "shared", &[&a, &u]);

    let k = leave_closure(&c, &two).unwrap();
    assert_eq!(k.entry_ids, sorted(&[&a, &b, &guild]));
    assert_eq!(k.relationship_ids, vec![r_in]);
    assert_eq!(k.membership_ids, vec![m_in]);
    assert_eq!(k.family_link_ids, vec![f_in]);
    assert_eq!(k.sibling_link_ids, vec![s_in]);
    assert_eq!(k.partnership_ids, vec![p_in]);
    assert!(n(&c, "SELECT count(*) FROM aliases WHERE entry_id=?1", [&u]) > 0);
    assert!(
        k.alias_ids
            .iter()
            .all(|id| n(&c, "SELECT count(*) FROM aliases WHERE id=?1 AND entry_id=?2", [id, &u]) == 0)
    );
    assert_eq!(k.tag_ids, vec![shared.clone()]);
    assert_eq!(k.entry_tags, pairs(&[(&a, &shared)]));
}

#[test]
fn closure_takes_events_and_facts_tied_to_the_book_or_only_to_copied_entries() {
    let c = open_in_memory().unwrap();
    let (w, one, two) = series(&c);
    let a = entry(&c, &w, "character", "Ann");
    let u = entry(&c, &w, "character", "Una");
    uses(&c, &two, &a);
    let ch1 = chapter(&c, &one, "x");
    let ch2 = chapter(&c, &two, "y");
    let (cal1, cal2, cal3) = (calendar(&c, &w, true), calendar(&c, &w, false), calendar(&c, &w, false));
    let ev = |cal: &str, ch: Option<&str>, ent: Option<&str>, who: &[&str]| {
        let id = add(
            &c,
            "INSERT INTO timeline_events (id, world_id, calendar_id, title, start_year, chapter_id, entry_id, created_at, updated_at)
             VALUES (?1,?2,?3,'E',1,NULLIF(?4,''),NULLIF(?5,''),'t','t')",
            &[&w, cal, ch.unwrap_or(""), ent.unwrap_or("")],
        );
        for p in who {
            c.execute(
                "INSERT INTO timeline_event_participants (event_id, entry_id) VALUES (?1,?2)",
                [&id.as_str(), p],
            )
            .unwrap();
        }
        id
    };
    let e_ch = ev(&cal1, Some(&ch2), None, &[&u]); // shown in the book: in, without Una
    let e_only = ev(&cal2, None, None, &[&a]); // only copied entries: in
    let e_entry = ev(&cal1, None, Some(&a), &[]); // its event entry is copied: in
    ev(&cal3, None, None, &[&a, &u]); // also Una: out
    ev(&cal3, Some(&ch1), None, &[&a]); // shown in another book: out
    ev(&cal3, None, None, &[]); // tied to nothing: out
    let fact = |about: Option<&str>, from: Option<&str>, reveal: Option<&str>| {
        add(
            &c,
            "INSERT INTO facts (id, world_id, about_entry_id, text, from_chapter_id, reveal_chapter_id, created_at, updated_at)
             VALUES (?1,?2,NULLIF(?3,''),'F',NULLIF(?4,''),NULLIF(?5,''),'t','t')",
            &[&w, about.unwrap_or(""), from.unwrap_or(""), reveal.unwrap_or("")],
        )
    };
    let f_about = fact(Some(&a), None, None);
    let f_ch = fact(Some(&u), Some(&ch2), None);
    let f_u = fact(Some(&u), None, None);
    fact(Some(&a), None, Some(&ch1));
    let knows = |f: &str, e: &str| {
        add(
            &c,
            "INSERT INTO fact_knowledge (id, fact_id, entry_id, created_at, updated_at) VALUES (?1,?2,?3,'t','t')",
            &[f, e],
        )
    };
    let k_in = knows(&f_about, &a);
    knows(&f_about, &u);
    knows(&f_u, &a);

    let k = leave_closure(&c, &two).unwrap();
    assert_eq!(k.timeline_event_ids, sorted(&[&e_ch, &e_only, &e_entry]));
    assert_eq!(k.event_participants, pairs(&[(&e_only, &a)]));
    assert_eq!(k.calendar_ids, sorted(&[&cal1, &cal2]));
    assert_eq!(k.fact_ids, sorted(&[&f_about, &f_ch]));
    assert_eq!(k.fact_knowledge_ids, vec![k_in]);
}

#[test]
fn closure_takes_maps_and_glossary_terms_the_book_references() {
    let c = open_in_memory().unwrap();
    let (w, one, two) = series(&c);
    let a = entry(&c, &w, "place", "Akra");
    let u = entry(&c, &w, "place", "Umber");
    uses(&c, &two, &a);
    chapter(&c, &two, "They found the vexstone at dawn.");
    chapter(&c, &one, "The Orb glowed.");
    let img = asset(&c, &w);
    let map = |ent: &str, image: &str| {
        add(
            &c,
            "INSERT INTO maps (id, world_id, name, entry_id, image_asset_id, created_at, updated_at) VALUES (?1,?2,'M',NULLIF(?3,''),NULLIF(?4,''),'t','t')",
            &[&w, ent, image],
        )
    };
    let m_place = map(&a, &img);
    let m_pin = map("", "");
    let m_none = map("", "");
    let pin = |m: &str, e: &str| {
        add(
            &c,
            "INSERT INTO map_pins (id, map_id, entry_id, label, x, y) VALUES (?1,?2,?3,'P',0,0)",
            &[m, e],
        )
    };
    let pin_u = pin(&m_place, &u); // comes with its map
    let pin_a = pin(&m_pin, &a);
    pin(&m_none, &u);
    let region = add(
        &c,
        "INSERT INTO map_regions (id, map_id, label, points) VALUES (?1,?2,'R','[]')",
        &[&m_pin],
    );
    add(&c, "INSERT INTO map_paths (id, map_id, points) VALUES (?1,?2,'[]')", &[&m_none]);
    let path = add(&c, "INSERT INTO map_paths (id, map_id, points) VALUES (?1,?2,'[]')", &[&m_place]);
    let term = |t: &str| {
        add(
            &c,
            "INSERT INTO glossary_terms (id, world_id, term, created_at) VALUES (?1,?2,?3,'t')",
            &[&w, t],
        )
    };
    let vex = term("Vexstone");
    term("Orb");
    term("Nimbus");
    term("  "); // blank: matches nothing

    let k = leave_closure(&c, &two).unwrap();
    assert_eq!(k.map_ids, sorted(&[&m_place, &m_pin]));
    assert_eq!(k.map_pin_ids, sorted(&[&pin_u, &pin_a]));
    assert_eq!(k.map_region_ids, vec![region]);
    assert_eq!(k.map_path_ids, vec![path]);
    assert_eq!(k.asset_ids, vec![img]);
    assert_eq!(k.glossary_term_ids, vec![vex]);
}

#[test]
fn closure_refuses_the_only_book_of_a_world() {
    let c = open_in_memory().unwrap();
    let solo = create_standalone_book(&c, "Solo", None, None).unwrap();
    let err = leave_closure(&c, &solo.book_id).unwrap_err();
    assert!(matches!(err, DbError::Invalid(_)), "{err}");
    assert!(err.to_string().contains("only book"), "{err}");
    assert!(matches!(leave_closure(&c, "nope"), Err(DbError::NotFound(_))));
}

#[test]
fn closure_takes_assets_the_book_embeds_in_its_text_and_style() {
    let c = open_in_memory().unwrap();
    let (w, _, two) = series(&c);
    let elsewhere = create_standalone_book(&c, "Else", None, None).unwrap();
    let (img, brk, note, style, foreign) = (asset(&c, &w), asset(&c, &w), asset(&c, &w), asset(&c, &w), asset(&c, &elsewhere.world_id));
    asset(&c, &w); // not used
    let ch = chapter(&c, &two, "x");
    let content = serde_json::json!({"type":"doc","content":[
        {"type":"paragraph","content":[{"type":"image","attrs":{"assetId": img, "alt":"a"}}]},
        {"type":"sceneBreak","attrs":{"style":"asset","assetId": brk}},
        {"type":"image","attrs":{"assetId": foreign}},
        {"type":"image","attrs":{"assetId": "missing"}}]});
    crate::commands::chapters::save_chapter_content(&c, &ch, &content.to_string(), 300).unwrap();
    let notes = serde_json::json!({"type":"doc","content":[{"type":"image","attrs":{"assetId": note}}]});
    c.execute("UPDATE chapters SET notes=?1 WHERE id=?2", [&notes.to_string(), &ch]).unwrap();
    let cfg = serde_json::json!({"scene_break":{"style":"asset","asset_id": style}});
    c.execute("UPDATE book_styles SET config=?2 WHERE book_id=?1", [&two, &cfg.to_string()])
        .unwrap();
    let k = leave_closure(&c, &two).unwrap();
    assert_eq!(k.asset_ids, sorted(&[&img, &brk, &note, &style]));
}

#[test]
fn cleared_links_are_every_optional_link_of_a_copied_table() {
    let c = open_in_memory().unwrap();
    let tables = [
        "entries",
        "aliases",
        "tags",
        "entry_tags",
        "entry_groups",
        "entry_templates",
        "assets",
        "relationships",
        "memberships",
        "family_links",
        "sibling_links",
        "partnerships",
        "timeline_events",
        "timeline_event_participants",
        "calendars",
        "facts",
        "fact_knowledge",
        "maps",
        "map_pins",
        "map_regions",
        "map_paths",
        "glossary_terms",
    ];
    let mut schema = Vec::new();
    for t in tables {
        let mut st = c
            .prepare("SELECT \"from\", \"table\", on_delete FROM pragma_foreign_key_list(?1) WHERE \"table\" <> 'worlds'")
            .unwrap();
        for r in st
            .query_map([t], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .unwrap()
        {
            let (col, target, on_delete) = r.unwrap();
            if on_delete == "SET NULL" {
                schema.push((t.to_string(), col, target));
            } else {
                assert_eq!(on_delete, "CASCADE", "{t}.{col}: a required link must point inside the closure");
            }
        }
    }
    schema.sort();
    let mut listed: Vec<(String, String, String)> = CLEARED_LINKS
        .iter()
        .map(|(t, c, x)| (t.to_string(), c.to_string(), x.to_string()))
        .collect();
    listed.sort();
    assert_eq!(listed, schema);
}

// ---------------------------------------------------------------
// leave_series
// ---------------------------------------------------------------

use crate::commands::books::{list_books, list_shelf, name_series};
use crate::commands::entries::{EntryUpdate, update_entry};
use crate::commands::entry_groups::{create_entry_group, list_entry_groups, rename_entry_group};
use crate::commands::search::{SearchScope, search};
use crate::commands::series::tests::snapshot;
use serde_json::json;

fn s(c: &Connection, sql: &str, p: impl rusqlite::Params) -> String {
    c.query_row(sql, p, |r| r.get(0)).unwrap()
}
fn opt(c: &Connection, sql: &str, p: impl rusqlite::Params) -> Option<String> {
    c.query_row(sql, p, |r| r.get(0)).unwrap()
}
fn strs(c: &Connection, sql: &str, p: impl rusqlite::Params) -> Vec<String> {
    c.prepare(sql)
        .unwrap()
        .query_map(p, |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}
/// The copy of `original` in world `w` (an entry keeps its slug).
fn copy_of(c: &Connection, w: &str, original: &str) -> String {
    s(
        c,
        "SELECT id FROM entries WHERE world_id=?1 AND slug=(SELECT slug FROM entries WHERE id=?2)",
        [w, original],
    )
}

/// A series One, Two. Two (which leaves) mentions Mira and Ben, has Povo as POV (also POV in One) and the Harbor as
/// location, and has notes on Ben. Orla and Una belong to One only.
struct Fx {
    w: String,
    one: String,
    two: String,
    ch1: String,
    ch2: String,
    mira: String,
    ben: String,
    una: String,
    povo: String,
    harbor: String,
    orla: String,
}
fn fixture(c: &Connection) -> Fx {
    let (w, one, two) = series(c);
    let mira = entry(c, &w, "character", "Mira");
    let ben = entry(c, &w, "character", "Ben");
    let una = entry(c, &w, "character", "Una");
    let povo = entry(c, &w, "character", "Povo");
    let harbor = entry(c, &w, "place", "Harbor");
    let orla = entry(c, &w, "character", "Orla");
    let ch1 = chapter(c, &one, "Orla sails and Una waits.");
    let ch2 = chapter(c, &two, "Mira meets Ben by the quay.");
    c.execute("UPDATE chapters SET pov_entry_id=?1 WHERE id IN (?2, ?3)", [&povo, &ch1, &ch2])
        .unwrap();
    c.execute("UPDATE chapters SET location_entry_id=?1 WHERE id=?2", [&harbor, &ch2])
        .unwrap();
    uses(c, &two, &ben);
    Fx {
        w,
        one,
        two,
        ch1,
        ch2,
        mira,
        ben,
        una,
        povo,
        harbor,
        orla,
    }
}

#[test]
fn leave_copies_the_closure_into_a_new_world_with_new_ids() {
    let c = open_in_memory().unwrap();
    let f = fixture(&c);
    add(&c, "INSERT INTO aliases (id, entry_id, alias) VALUES (?1,?2,'Mi')", &[&f.mira]);
    tag(&c, &f.w, "crew", &[&f.mira, &f.una]);
    for (old, e) in [("mira-old", &f.mira), ("una-old", &f.una)] {
        c.execute(
            "INSERT INTO slug_redirects (world_id, old_slug, entry_id) VALUES (?1,?2,?3)",
            [&f.w, old, e],
        )
        .unwrap();
    }
    let g = add(
        &c,
        "INSERT INTO entry_groups (id, world_id, entry_type, name, sort_order) VALUES (?1,?2,'character','Crew',3)",
        &[&f.w],
    );
    let tpl = add(
        &c,
        "INSERT INTO entry_templates (id, world_id, type, name, definition, created_at, updated_at) VALUES (?1,?2,'character','T','{}','t','t')",
        &[&f.w],
    );
    let face = asset(&c, &f.w);
    c.execute(
        "UPDATE entries SET group_id=?1, template_id=?2, profile_asset_id=?3, sort_order=7, parent_id=?4 WHERE id=?5",
        [&g, &tpl, &face, &f.una, &f.mira],
    )
    .unwrap();
    add(
        &c,
        "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, created_at) VALUES (?1,?2,?3,?4,'ally','t')",
        &[&f.w, &f.mira, &f.ben],
    );
    let k = leave_closure(&c, &f.two).unwrap();

    let shelf = leave_series(&c, &f.two).unwrap();
    let nw = shelf.world_id.clone();
    assert_ne!(nw, f.w);
    assert_eq!((shelf.name.as_str(), shelf.is_series), ("Two", false));
    assert_eq!(
        shelf.books.iter().map(|b| (b.book_id.as_str(), b.series_order)).collect::<Vec<_>>(),
        [(f.two.as_str(), 1)]
    );
    assert_eq!(n(&c, "SELECT is_series FROM worlds WHERE id=?1", [&nw]), 0);

    let names = |w: &str, ids: &str| strs(&c, &format!("SELECT name FROM entries WHERE {ids} ORDER BY name"), [w]);
    let copied = names(&nw, "world_id=?1");
    assert_eq!(copied, ["Ben", "Harbor", "Mira", "Povo"]);
    assert_eq!(copied.len(), k.entry_ids.len());
    let copy_ids = strs(&c, "SELECT id FROM entries WHERE world_id=?1", [&nw]);
    assert!(copy_ids.iter().all(|id| !k.entry_ids.contains(id)), "fresh ids");
    let m = copy_of(&c, &nw, &f.mira);
    assert_eq!(
        n(
            &c,
            "SELECT count(*) FROM aliases a JOIN entries e ON e.id=a.entry_id WHERE e.world_id=?1",
            [&nw]
        ) as usize,
        k.alias_ids.len()
    );
    assert_eq!(n(&c, "SELECT count(*) FROM aliases WHERE entry_id=?1 AND alias='Mi'", [&m]), 1);
    assert_eq!(
        strs(
            &c,
            "SELECT t.name FROM entry_tags et JOIN tags t ON t.id=et.tag_id WHERE et.entry_id=?1",
            [&m]
        ),
        ["crew"]
    );
    assert_eq!(n(&c, "SELECT count(*) FROM tags WHERE world_id=?1", [&nw]), 1);
    let (group, order): (String, i64) = c
        .query_row(
            "SELECT g.name, g.sort_order FROM entries e JOIN entry_groups g ON g.id=e.group_id AND g.world_id=?2 WHERE e.id=?1",
            [&m, &nw],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((group.as_str(), order), ("Crew", 3), "group recreated with its order");
    assert_eq!(n(&c, "SELECT sort_order FROM entries WHERE id=?1", [&m]), 7);
    assert_eq!(
        opt(&c, "SELECT parent_id FROM entries WHERE id=?1", [&m]),
        None,
        "the unused parent is not taken"
    );
    assert_eq!(
        s(
            &c,
            "SELECT t.world_id FROM entries e JOIN entry_templates t ON t.id=e.template_id WHERE e.id=?1",
            [&m]
        ),
        nw
    );
    assert_eq!(
        s(
            &c,
            "SELECT a.world_id FROM entries e JOIN assets a ON a.id=e.profile_asset_id WHERE e.id=?1",
            [&m]
        ),
        nw
    );
    assert_eq!(
        n(&c, "SELECT count(*) FROM relationships WHERE world_id=?1 AND from_entry_id=?2", [&nw, &m]),
        1
    );
    assert_eq!(
        strs(&c, "SELECT old_slug || entry_id FROM slug_redirects WHERE world_id=?1", [&nw]),
        [format!("mira-old{m}")]
    );
    assert_eq!(n(&c, "SELECT count(*) FROM slug_redirects WHERE world_id=?1", [&f.w]), 2);
    // The original keeps its own links.
    assert_eq!(s(&c, "SELECT group_id FROM entries WHERE id=?1", [&f.mira]), g);
}

#[test]
fn leaving_book_references_point_at_copies() {
    let c = open_in_memory().unwrap();
    let f = fixture(&c);
    let (cover, img, note, ornament) = (asset(&c, &f.w), asset(&c, &f.w), asset(&c, &f.w), asset(&c, &f.w));
    c.execute("INSERT INTO asset_blobs (asset_id, bytes) VALUES (?1, x'89504e47')", [&cover])
        .unwrap();
    c.execute("UPDATE books SET cover_asset_id=?1 WHERE id=?2", [&cover, &f.two]).unwrap();
    let content = json!({"type":"doc","content":[
        {"type":"paragraph","content":[{"type":"text","text":"Mira meets Ben by the quay."}]},
        {"type":"image","attrs":{"assetId": img}},
        {"type":"sceneBreak","attrs":{"style":"asset","assetId": img}}]});
    crate::commands::chapters::save_chapter_content(&c, &f.ch2, &content.to_string(), 300).unwrap();
    crate::commands::chapters::create_manual_revision(&c, &f.ch2).unwrap();
    let notes = json!({"type":"doc","content":[{"type":"image","attrs":{"assetId": note}}]});
    c.execute("UPDATE chapters SET notes=?1 WHERE id=?2", [&notes.to_string(), &f.ch2])
        .unwrap();
    c.execute(
        "UPDATE book_styles SET config=?2 WHERE book_id=?1",
        [&f.two, &json!({"scene_break":{"style":"asset","asset_id": ornament}}).to_string()],
    )
    .unwrap();
    crate::commands::books::set_active_book(&c, &f.two).unwrap();
    c.execute("INSERT INTO settings (key, value) VALUES ('chapters_pov', ?1)", [&f.povo])
        .unwrap();

    let nw = leave_series(&c, &f.two).unwrap().world_id;
    let (pov, loc): (String, String) = c
        .query_row("SELECT pov_entry_id, location_entry_id FROM chapters WHERE id=?1", [&f.ch2], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((pov, loc), (copy_of(&c, &nw, &f.povo), copy_of(&c, &nw, &f.harbor)));
    assert_eq!(
        strs(&c, "SELECT entry_id FROM entry_book_states WHERE book_id=?1", [&f.two]),
        [copy_of(&c, &nw, &f.ben)]
    );
    assert_eq!(
        n(&c, "SELECT count(*) FROM entry_book_states WHERE entry_id=?1", [&f.ben]),
        0,
        "the original's notes went with the book"
    );
    let in_new = |id: &str| n(&c, "SELECT count(*) FROM assets WHERE id=?1 AND world_id=?2", [id, &nw]) == 1;
    let new_cover = s(&c, "SELECT cover_asset_id FROM books WHERE id=?1", [&f.two]);
    assert!(in_new(&new_cover));
    assert_eq!(
        n(&c, "SELECT count(*) FROM asset_blobs WHERE asset_id IN (?1, ?2)", [&cover, &new_cover]),
        2,
        "bytes copied"
    );
    // Embedded asset ids are rewritten to the copies.
    let ids_in = |sql: &str| -> Vec<String> {
        let mut out = vec![];
        for d in strs(&c, sql, [&f.ch2]) {
            let v: serde_json::Value = serde_json::from_str(&d).unwrap();
            fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
                out.extend(v.pointer("/attrs/assetId").and_then(|x| x.as_str()).map(String::from));
                for x in v.get("content").and_then(|x| x.as_array()).into_iter().flatten() {
                    walk(x, out);
                }
            }
            walk(&v, &mut out);
        }
        out
    };
    let body = ids_in("SELECT content FROM chapters WHERE id=?1");
    assert_eq!(body.len(), 2);
    assert!(body.iter().all(|a| in_new(a) && *a != img));
    assert!(ids_in("SELECT notes FROM chapters WHERE id=?1").iter().all(|a| in_new(a)));
    assert!(
        ids_in("SELECT content FROM chapter_revisions WHERE chapter_id=?1")
            .iter()
            .all(|a| in_new(a))
    );
    let cfg: serde_json::Value = serde_json::from_str(&s(&c, "SELECT config FROM book_styles WHERE book_id=?1", [&f.two])).unwrap();
    assert!(in_new(cfg.pointer("/scene_break/asset_id").unwrap().as_str().unwrap()));
    assert_eq!(
        s(&c, "SELECT value FROM settings WHERE key='chapters_pov'", []),
        copy_of(&c, &nw, &f.povo),
        "the active book's POV filter follows"
    );
}

#[test]
fn an_image_only_an_old_revision_shows_is_copied_and_remapped() {
    let c = open_in_memory().unwrap();
    let f = fixture(&c);
    let old = asset(&c, &f.w);
    let with = json!({"type":"doc","content":[{"type":"image","attrs":{"assetId": old}}]});
    crate::commands::chapters::save_chapter_content(&c, &f.ch2, &with.to_string(), 300).unwrap();
    crate::commands::chapters::create_manual_revision(&c, &f.ch2).unwrap();
    let without = json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Mira meets Ben."}]}]});
    crate::commands::chapters::save_chapter_content(&c, &f.ch2, &without.to_string(), 300).unwrap();
    assert!(leave_closure(&c, &f.two).unwrap().asset_ids.contains(&old));
    let nw = leave_series(&c, &f.two).unwrap().world_id;
    let revs = strs(&c, "SELECT content FROM chapter_revisions WHERE chapter_id=?1", [&f.ch2]);
    assert!(revs.iter().any(|r| r.contains("assetId")), "the revision still shows an image");
    assert!(revs.iter().all(|r| !r.contains(&old)), "the revision names the copy, not the series image");
    let copy = s(&c, "SELECT id FROM assets WHERE world_id=?1", [&nw]);
    assert!(revs.iter().any(|r| r.contains(&copy)));
    assert_eq!(n(&c, "SELECT count(*) FROM assets WHERE id=?1", [&old]), 1, "the series keeps its image");
}

#[test]
fn pov_filter_that_is_not_copied_stays() {
    // An entry of another book, or a word: the leave doesn't touch it (and doesn't fail on it).
    for which in ["entry", "none"] {
        let c = open_in_memory().unwrap();
        let f = fixture(&c);
        let v = if which == "entry" { f.una.clone() } else { which.to_string() };
        crate::commands::books::set_active_book(&c, &f.two).unwrap();
        c.execute("INSERT INTO settings (key, value) VALUES ('chapters_pov', ?1)", [&v]).unwrap();
        leave_series(&c, &f.two).unwrap();
        assert_eq!(s(&c, "SELECT value FROM settings WHERE key='chapters_pov'", []), v);
    }
}

#[test]
fn series_keeps_all_originals() {
    let c = open_in_memory().unwrap();
    let f = fixture(&c);
    add(
        &c,
        "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, created_at) VALUES (?1,?2,?3,?4,'ally','t')",
        &[&f.w, &f.mira, &f.ben],
    );
    tag(&c, &f.w, "crew", &[&f.mira]);
    let every_id = |c: &Connection| -> Vec<String> {
        let mut out = vec![];
        for t in strs(
            c,
            "SELECT m.name FROM sqlite_master m WHERE m.type='table' AND m.name NOT LIKE '%fts%' AND EXISTS (SELECT 1 FROM pragma_table_info(m.name) WHERE name='id') ORDER BY 1",
            [],
        ) {
            out.extend(strs(c, &format!("SELECT '{t}:' || id FROM {t}"), []));
        }
        out.sort();
        out
    };
    let before = every_id(&c);
    let series_entries = strs(&c, "SELECT id || name || slug FROM entries WHERE world_id=?1 ORDER BY id", [&f.w]);
    leave_series(&c, &f.two).unwrap();
    let after = every_id(&c);
    let lost: Vec<&String> = before.iter().filter(|id| !after.contains(id)).collect();
    assert!(lost.is_empty(), "nothing is deleted: {lost:?}");
    assert!(after.len() > before.len());
    assert_eq!(
        strs(&c, "SELECT id || name || slug FROM entries WHERE world_id=?1 ORDER BY id", [&f.w]),
        series_entries
    );
    assert_eq!(n(&c, "SELECT count(*) FROM books WHERE world_id=?1", [&f.w]), 1);
    assert_eq!(n(&c, "SELECT count(*) FROM relationships WHERE world_id=?1", [&f.w]), 1);
}

#[test]
fn series_rows_bound_to_departing_chapters_are_open_ended() {
    let c = open_in_memory().unwrap();
    let f = fixture(&c);
    let (ch1, ch2) = (f.ch1.as_str(), f.ch2.as_str());
    let rel = |a: &str, b: &str, start: &str, end: &str, reveal: &str| {
        add(
            &c,
            "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, start_chapter_id, end_chapter_id, reveal_chapter_id, created_at)
             VALUES (?1,?2,?3,?4,'ally',?5,?6,?7,'t')",
            &[&f.w, a, b, start, end, reveal],
        )
    };
    let r_in = rel(&f.mira, &f.ben, ch2, ch1, ch2);
    let r_out = rel(&f.mira, &f.una, ch2, ch2, ch2);
    let mem = add(
        &c,
        "INSERT INTO memberships (id, character_id, group_id, start_chapter_id) VALUES (?1,?2,?3,?4)",
        &[&f.orla, &f.una, ch2],
    );
    c.execute("UPDATE entries SET reveal_chapter_id=?1 WHERE id IN (?2, ?3)", [ch2, &f.orla, &f.mira])
        .unwrap();
    let cal = calendar(&c, &f.w, true);
    let ev = add(
        &c,
        "INSERT INTO timeline_events (id, world_id, calendar_id, title, start_year, chapter_id, created_at, updated_at) VALUES (?1,?2,?3,'E',1,?4,'t','t')",
        &[&f.w, &cal, ch2],
    );
    let fact = add(
        &c,
        "INSERT INTO facts (id, world_id, about_entry_id, text, from_chapter_id, created_at, updated_at) VALUES (?1,?2,?3,'F',?4,'t','t')",
        &[&f.w, &f.una, ch2],
    );
    let knows = |e: &str, ch: &str| {
        add(
            &c,
            "INSERT INTO fact_knowledge (id, fact_id, entry_id, learned_chapter_id, created_at, updated_at) VALUES (?1,?2,?3,?4,'t','t')",
            &[&fact, e, ch],
        )
    };
    let k_una = knows(&f.una, ch2);
    let k_mira = knows(&f.mira, ch1);

    let nw = leave_series(&c, &f.two).unwrap().world_id;
    let cols = |t: &str, cols: &str, id: &str| -> Vec<Option<String>> {
        let n = cols.split(',').count();
        c.query_row(&format!("SELECT {cols} FROM {t} WHERE id=?1"), [id], |r| {
            (0..n).map(|i| r.get(i)).collect()
        })
        .unwrap()
    };
    let none = None::<String>;
    let some = |x: &str| Some(x.to_string());
    // Originals: what pointed at the departing chapters is open-ended; other bounds stay.
    assert_eq!(
        cols("relationships", "start_chapter_id,end_chapter_id,reveal_chapter_id", &r_in),
        [none.clone(), some(ch1), none.clone()]
    );
    assert_eq!(
        cols("relationships", "start_chapter_id,end_chapter_id,reveal_chapter_id", &r_out),
        [none.clone(), none.clone(), none.clone()]
    );
    assert_eq!(cols("memberships", "start_chapter_id", &mem), [none.clone()]);
    assert_eq!(cols("entries", "reveal_chapter_id", &f.orla), [none.clone()]);
    assert_eq!(cols("entries", "reveal_chapter_id", &f.mira), [none.clone()]);
    assert_eq!(cols("timeline_events", "chapter_id", &ev), [none.clone()]);
    assert_eq!(cols("facts", "from_chapter_id", &fact), [none.clone()]);
    assert_eq!(cols("fact_knowledge", "learned_chapter_id", &k_una), [none.clone()]);
    assert_eq!(n(&c, "SELECT learned_cleared FROM fact_knowledge WHERE id=?1", [&k_una]), 1);
    assert_eq!(
        cols("fact_knowledge", "learned_chapter_id", &k_mira),
        [some(ch1)],
        "a bound in a staying chapter is kept"
    );
    // Copies keep the leaving book's chapters and lose the series' chapters.
    let m = copy_of(&c, &nw, &f.mira);
    let r_copy = s(&c, "SELECT id FROM relationships WHERE world_id=?1", [&nw]);
    assert_eq!(
        cols("relationships", "start_chapter_id,end_chapter_id,reveal_chapter_id", &r_copy),
        [some(ch2), none.clone(), some(ch2)]
    );
    assert_eq!(cols("entries", "reveal_chapter_id", &m), [some(ch2)]);
    assert_eq!(strs(&c, "SELECT chapter_id FROM timeline_events WHERE world_id=?1", [&nw]), [ch2]);
    let f_copy = s(&c, "SELECT id FROM facts WHERE world_id=?1", [&nw]);
    assert_eq!(
        cols("facts", "from_chapter_id,about_entry_id", &f_copy),
        [some(ch2), none.clone()],
        "Una isn't copied"
    );
    let k_copy = s(&c, "SELECT id FROM fact_knowledge WHERE fact_id=?1", [&f_copy]);
    assert_eq!(cols("fact_knowledge", "entry_id,learned_chapter_id", &k_copy), [Some(m), none]);
    assert_eq!(n(&c, "SELECT learned_cleared FROM fact_knowledge WHERE id=?1", [&k_copy]), 1);
}

#[test]
fn mentions_rebuilt_in_new_world() {
    let c = open_in_memory().unwrap();
    let f = fixture(&c);
    let before1 = strs(
        &c,
        "SELECT entry_id || mention_count FROM mentions WHERE chapter_id=?1 ORDER BY 1",
        [&f.ch1],
    );
    let nw = leave_series(&c, &f.two).unwrap().world_id;
    let mut want = vec![copy_of(&c, &nw, &f.mira), copy_of(&c, &nw, &f.ben)];
    want.sort();
    assert_eq!(strs(&c, "SELECT entry_id FROM mentions WHERE chapter_id=?1 ORDER BY 1", [&f.ch2]), want);
    assert_eq!(
        strs(
            &c,
            "SELECT entry_id || mention_count FROM mentions WHERE chapter_id=?1 ORDER BY 1",
            [&f.ch1]
        ),
        before1
    );
    assert_eq!(
        n(&c, "SELECT count(*) FROM mentions WHERE entry_id IN (?1, ?2)", [&f.mira, &f.ben]),
        0,
        "the originals are no longer mentioned"
    );
}

#[test]
fn search_works_in_both_worlds() {
    let c = open_in_memory().unwrap();
    let (w, one, two) = series(&c);
    let q = entry(&c, &w, "character", "Quixotal");
    crate::commands::entries::add_alias(&c, &q, "Zanthor", "alias", false, false).unwrap();
    let ch2 = chapter(&c, &two, "Quixotal finds a glimmerword.");
    let ch1 = chapter(&c, &one, "Quixotal sleeps through the murkword.");
    let nw = leave_series(&c, &two).unwrap().world_id;
    let qc = copy_of(&c, &nw, &q);
    let ids = |w: &str, t: &str| -> (Vec<String>, Vec<String>) {
        let r = search(&c, w, t, SearchScope::All, 10).unwrap();
        (
            r.entries.into_iter().map(|h| h.id).collect(),
            r.chapters.into_iter().map(|h| h.chapter_id).collect(),
        )
    };
    assert_eq!(ids(&nw, "zanthor").0, [qc.clone()]);
    assert_eq!(ids(&w, "zanthor").0, [q.clone()]);
    assert_eq!(ids(&nw, "glimmerword").1, [ch2.clone()]);
    assert!(ids(&w, "glimmerword").1.is_empty());
    assert_eq!(ids(&w, "murkword").1, [ch1]);
    assert!(ids(&nw, "murkword").1.is_empty());
    for id in [&q, &qc] {
        assert_eq!(
            n(&c, "SELECT count(*) FROM entries_fts WHERE entry_id=?1", [id]),
            1,
            "one index row per entry"
        );
    }
    assert_eq!(s(&c, "SELECT world_id FROM chapters_fts WHERE chapter_id=?1", [&ch2]), nw);
}

#[test]
fn leave_renumbers_remaining_books() {
    let c = open_in_memory().unwrap();
    let a = create_standalone_book(&c, "A", None, None).unwrap();
    let b = create_book(&c, &a.world_id, "B", None, None).unwrap();
    create_book(&c, &a.world_id, "C", None, None).unwrap();
    name_series(&c, &a.world_id, "Saga").unwrap();
    let w = leave_series(&c, &b.book_id).unwrap();
    let left: Vec<(String, i64)> = list_books(&c, &a.world_id)
        .unwrap()
        .into_iter()
        .map(|b| (b.title, b.series_order))
        .collect();
    assert_eq!(left, [("A".to_string(), 1), ("C".to_string(), 2)]);
    assert_eq!(n(&c, "SELECT series_order FROM books WHERE id=?1", [&b.book_id]), 1);
    assert_eq!(
        n(&c, "SELECT is_series FROM worlds WHERE id=?1", [&a.world_id]),
        1,
        "the series stays a series"
    );
    assert_eq!((w.name.as_str(), w.is_series), ("B", false));
}

#[test]
fn leave_rolls_back_on_failure() {
    let c = open_in_memory().unwrap();
    let f = fixture(&c);
    tag(&c, &f.w, "crew", &[&f.mira]);
    let pic = asset(&c, &f.w);
    c.execute("INSERT INTO asset_blobs (asset_id, bytes) VALUES (?1, x'00')", [&pic]).unwrap();
    c.execute("UPDATE entries SET profile_asset_id=?1 WHERE id=?2", [&pic, &f.mira]).unwrap();
    crate::commands::books::set_active_book(&c, &f.two).unwrap();
    c.execute("INSERT INTO settings (key, value) VALUES ('chapters_pov', ?1)", [&f.povo])
        .unwrap();
    c.execute(
        "INSERT INTO slug_redirects (world_id, old_slug, entry_id) VALUES (?1,'mira-old',?2)",
        [&f.w, &f.mira],
    )
    .unwrap();
    let cal = calendar(&c, &f.w, true);
    add(
        &c,
        "INSERT INTO timeline_events (id, world_id, calendar_id, title, start_year, chapter_id, created_at, updated_at) VALUES (?1,?2,?3,'E',1,?4,'t','t')",
        &[&f.w, &cal, &f.ch2],
    );
    add(
        &c,
        "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, start_chapter_id, created_at) VALUES (?1,?2,?3,?4,'ally',?5,'t')",
        &[&f.w, &f.mira, &f.una, &f.ch2],
    );
    let before = snapshot(&c);
    let err = leave_series_with(&c, &f.two, Some("before_commit")).unwrap_err();
    assert!(err.to_string().contains("before_commit"), "{err}");
    assert_eq!(snapshot(&c), before, "nothing changed");
    leave_series(&c, &f.two).unwrap();
    assert_eq!(n(&c, "SELECT count(*) FROM worlds", []), 2);
}

/// SQL for the world a row of `table` (as `alias`) belongs to: its own `world_id`, or the world of the row a required
/// link points at (a chapter through its book, an alias through its entry, ...). None for a table outside any world.
fn world_of(c: &Connection, table: &str, alias: &str) -> Option<String> {
    if table == "worlds" {
        return Some(format!("{alias}.id"));
    }
    if n(c, "SELECT count(*) FROM pragma_table_info(?1) WHERE name='world_id'", [table]) > 0 {
        return Some(format!("{alias}.world_id"));
    }
    let required: Vec<(String, String, String)> = c
        .prepare(
            "SELECT f.\"from\", f.\"table\", COALESCE(f.\"to\", 'id') FROM pragma_foreign_key_list(?1) f
             JOIN pragma_table_info(?1) i ON i.name = f.\"from\" WHERE i.\"notnull\" = 1 AND f.\"table\" <> ?1 ORDER BY f.id",
        )
        .unwrap()
        .query_map([table], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    required.into_iter().find_map(|(from, target, to)| {
        let inner = format!("{alias}x");
        world_of(c, &target, &inner).map(|w| format!("(SELECT {w} FROM {target} {inner} WHERE {inner}.{to} = {alias}.{from})"))
    })
}

/// Every link of every row, by the schema: both ends belong to the same world.
fn links_stay_inside_one_world(c: &Connection) {
    let tables = strs(
        c,
        "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND sql NOT LIKE 'CREATE VIRTUAL%'",
        [],
    );
    let mut checked = 0;
    for t in &tables {
        let Some(own) = world_of(c, t, "r") else { continue };
        let fks: Vec<(String, String, String)> = c
            .prepare("SELECT \"from\", \"table\", COALESCE(\"to\", 'id') FROM pragma_foreign_key_list(?1)")
            .unwrap()
            .query_map([t], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for (from, target, to) in fks {
            let Some(theirs) = world_of(c, &target, "p") else { continue };
            let bad = n(
                c,
                &format!(
                    "SELECT count(*) FROM {t} r WHERE r.{from} IS NOT NULL AND (SELECT {theirs} FROM {target} p WHERE p.{to} = r.{from}) IS NOT {own}"
                ),
                [],
            );
            assert_eq!(bad, 0, "{t}.{from} -> {target}: rows linking into another world");
            checked += 1;
        }
    }
    assert!(checked > 40, "{checked}");
}

#[test]
fn after_leave_every_link_stays_inside_one_world() {
    let c = open_in_memory().unwrap();
    let f = fixture(&c);
    let (ch1, ch2) = (f.ch1.as_str(), f.ch2.as_str());
    // A bit of everything, linking used entries with unused ones and both books' chapters.
    tag(&c, &f.w, "crew", &[&f.mira, &f.una]);
    let g = add(
        &c,
        "INSERT INTO entry_groups (id, world_id, entry_type, name, sort_order) VALUES (?1,?2,'character','Crew',1)",
        &[&f.w],
    );
    let face = asset(&c, &f.w);
    c.execute(
        "UPDATE entries SET group_id=?1, profile_asset_id=?2, parent_id=?3, reveal_chapter_id=?4 WHERE id=?5",
        [&g, &face, &f.harbor, ch1, &f.mira],
    )
    .unwrap();
    c.execute("UPDATE entries SET parent_id=?1 WHERE id=?2", [&f.orla, &f.ben]).unwrap();
    for (a, b) in [(&f.mira, &f.ben), (&f.mira, &f.una)] {
        add(
            &c,
            "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, start_chapter_id, end_chapter_id, created_at) VALUES (?1,?2,?3,?4,'ally',?5,?6,'t')",
            &[&f.w, a, b, ch2, ch1],
        );
        add(
            &c,
            "INSERT INTO memberships (id, character_id, group_id, start_chapter_id) VALUES (?1,?2,?3,?4)",
            &[a, b, ch1],
        );
        add(
            &c,
            "INSERT INTO family_links (id, parent_id, child_id, end_chapter_id) VALUES (?1,?2,?3,?4)",
            &[a, b, ch2],
        );
        add(
            &c,
            "INSERT INTO partnerships (id, entry_a_id, entry_b_id, start_chapter_id) VALUES (?1,?2,?3,?4)",
            &[a, b, ch1],
        );
    }
    let cal = calendar(&c, &f.w, true);
    let ev = add(
        &c,
        "INSERT INTO timeline_events (id, world_id, calendar_id, title, start_year, chapter_id, entry_id, created_at, updated_at) VALUES (?1,?2,?3,'E',1,?4,?5,'t','t')",
        &[&f.w, &cal, ch2, &f.orla],
    );
    for e in [&f.mira, &f.una] {
        c.execute("INSERT INTO timeline_event_participants (event_id, entry_id) VALUES (?1,?2)", [&ev, e])
            .unwrap();
    }
    let fact = add(
        &c,
        "INSERT INTO facts (id, world_id, about_entry_id, text, from_chapter_id, reveal_chapter_id, created_at, updated_at) VALUES (?1,?2,?3,'F',?4,?5,'t','t')",
        &[&f.w, &f.una, ch2, ch1],
    );
    for e in [&f.mira, &f.una] {
        add(
            &c,
            "INSERT INTO fact_knowledge (id, fact_id, entry_id, learned_chapter_id, created_at, updated_at) VALUES (?1,?2,?3,?4,'t','t')",
            &[&fact, e, ch1],
        );
    }
    let img = asset(&c, &f.w);
    let parent_map = add(
        &c,
        "INSERT INTO maps (id, world_id, name, created_at, updated_at) VALUES (?1,?2,'World','t','t')",
        &[&f.w],
    );
    let map = add(
        &c,
        "INSERT INTO maps (id, world_id, name, entry_id, image_asset_id, parent_map_id, created_at, updated_at) VALUES (?1,?2,'M',?3,?4,?5,'t','t')",
        &[&f.w, &f.harbor, &img, &parent_map],
    );
    add(
        &c,
        "INSERT INTO map_pins (id, map_id, entry_id, label, x, y) VALUES (?1,?2,?3,'P',0,0)",
        &[&map, &f.orla],
    );
    add(
        &c,
        "INSERT INTO map_regions (id, map_id, entry_id, label, points) VALUES (?1,?2,?3,'R','[]')",
        &[&map, &f.una],
    );
    add(
        &c,
        "INSERT INTO map_paths (id, map_id, entry_id, points) VALUES (?1,?2,?3,'[]')",
        &[&map, &f.mira],
    );
    add(
        &c,
        "INSERT INTO glossary_terms (id, world_id, term, created_at) VALUES (?1,?2,'quay','t')",
        &[&f.w],
    );
    let board = add(
        &c,
        "INSERT INTO boards (id, world_id, name, created_at, updated_at) VALUES (?1,?2,'B','t','t')",
        &[&f.w],
    );
    add(
        &c,
        "INSERT INTO board_items (id, board_id, kind, x, y, width, height, entry_id, created_at, updated_at) VALUES (?1,?2,'entry',0,0,1,1,?3,'t','t')",
        &[&board, &f.mira],
    );
    c.execute(
        "INSERT INTO view_layouts (world_id, view, node_key, x, y) VALUES (?1,'graph',?2,0,0)",
        [&f.w, &f.mira],
    )
    .unwrap();
    c.execute(
        "UPDATE entries SET fields=?1 WHERE id=?2",
        [&json!({"_born": {"calendar_id": cal, "year": 3}}).to_string(), &f.ben],
    )
    .unwrap();
    uses(&c, &f.one, &f.mira);
    // Entry-link infobox fields: one to an entry left behind, one to a copied entry.
    c.execute(
        "UPDATE entries SET fields=?1 WHERE id=?2",
        [&json!({"rival": f.una, "ally": f.ben, "role": "pilot"}).to_string(), &f.mira],
    )
    .unwrap();
    crate::commands::chapters::create_manual_revision(&c, &f.ch2).unwrap();
    links_stay_inside_one_world(&c);

    let nw = leave_series(&c, &f.two).unwrap().world_id;
    links_stay_inside_one_world(&c);
    assert_eq!(n(&c, "SELECT count(*) FROM pragma_foreign_key_check", []), 0);
    // No id of a row in the series is left in the new world's text.
    let mut text = strs(&c, "SELECT body || notes || fields FROM entries WHERE world_id=?1", [&nw]);
    text.extend(strs(&c, "SELECT content || notes FROM chapters WHERE book_id=?1", [&f.two]));
    text.extend(strs(&c, "SELECT config FROM book_styles WHERE book_id=?1", [&f.two]));
    text.extend(strs(
        &c,
        "SELECT content FROM chapter_revisions WHERE chapter_id IN (SELECT id FROM chapters WHERE book_id=?1)",
        [&f.two],
    ));
    assert!(n(&c, "SELECT count(*) FROM chapter_revisions WHERE chapter_id=?1", [&f.ch2]) > 0);
    let fields: serde_json::Value = serde_json::from_str(&s(&c, "SELECT fields FROM entries WHERE id=?1", [&copy_of(&c, &nw, &f.mira)])).unwrap();
    assert_eq!(
        fields,
        json!({"ally": copy_of(&c, &nw, &f.ben), "role": "pilot"}),
        "a link to an entry left behind is cleared"
    );
    let text = text.join("\n");
    for t in strs(
        &c,
        "SELECT name FROM sqlite_master m WHERE type='table' AND EXISTS (SELECT 1 FROM pragma_table_info(m.name) WHERE name='world_id') AND EXISTS (SELECT 1 FROM pragma_table_info(m.name) WHERE name='id')",
        [],
    ) {
        for id in strs(&c, &format!("SELECT id FROM {t} WHERE world_id=?1"), [&f.w]) {
            assert!(!text.contains(&id), "{t} {id} is named in the new world");
        }
    }
}

#[test]
fn pov_entry_of_another_book_too_is_copied_and_the_series_entry_untouched() {
    let c = open_in_memory().unwrap();
    let f = fixture(&c);
    let before = strs(
        &c,
        "SELECT world_id || name || slug || body || fields FROM entries WHERE id=?1",
        [&f.povo],
    );
    let nw = leave_series(&c, &f.two).unwrap().world_id;
    let copy = copy_of(&c, &nw, &f.povo);
    assert_ne!(copy, f.povo);
    assert_eq!(s(&c, "SELECT name FROM entries WHERE id=?1", [&copy]), "Povo");
    assert_eq!(s(&c, "SELECT pov_entry_id FROM chapters WHERE id=?1", [&f.ch2]), copy);
    assert_eq!(s(&c, "SELECT pov_entry_id FROM chapters WHERE id=?1", [&f.ch1]), f.povo);
    assert_eq!(
        strs(
            &c,
            "SELECT world_id || name || slug || body || fields FROM entries WHERE id=?1",
            [&f.povo]
        ),
        before
    );
}

#[test]
fn leaving_a_series_of_two_leaves_two_usable_worlds() {
    for named in [false, true] {
        let c = open_in_memory().unwrap();
        let f = fixture(&c);
        if named {
            name_series(&c, &f.w, "Saga").unwrap();
        }
        let nw = leave_series(&c, &f.two).unwrap().world_id;
        let shelf = list_shelf(&c).unwrap();
        let of = |w: &str| shelf.iter().find(|s| s.world_id == w).unwrap();
        assert_eq!(of(&f.w).books.len(), 1);
        assert_eq!(of(&f.w).is_series, named, "a series only if it was named one");
        assert_eq!(of(&nw).books.len(), 1);
        assert!(!of(&nw).is_series);
        // Both worlds work: new entries are mentioned in new chapters of each book.
        for (w, book) in [(&f.w, &f.one), (&nw, &f.two)] {
            let e = entry(&c, w, "character", "Zed");
            let ch = chapter(&c, book, "Zed and Mira.");
            assert!(n(&c, "SELECT count(*) FROM mentions WHERE chapter_id=?1 AND entry_id=?2", [&ch, &e]) == 1);
        }
        assert!(leave_closure(&c, &f.one).is_err(), "a standalone book has no series to leave");
        links_stay_inside_one_world(&c);
    }
}

#[test]
fn same_group_name_in_both_worlds_does_not_collide() {
    let c = open_in_memory().unwrap();
    let f = fixture(&c);
    let g = create_entry_group(&c, &f.w, "character", "Crew").unwrap();
    c.execute("UPDATE entries SET group_id=?1 WHERE id=?2", [&g.id, &f.mira]).unwrap();
    let nw = leave_series(&c, &f.two).unwrap().world_id;
    let names = |w: &str| list_entry_groups(&c, w).unwrap().into_iter().map(|g| (g.id, g.name)).collect::<Vec<_>>();
    let copy = names(&nw);
    assert_eq!(copy.len(), 1);
    assert_eq!(copy[0].1, "Crew");
    assert_ne!(copy[0].0, g.id);
    rename_entry_group(&c, &g.id, "Sailors").unwrap();
    assert_eq!(names(&nw)[0].1, "Crew", "renaming one leaves the other");
    create_entry_group(&c, &nw, "character", "Sailors").unwrap();
    assert_eq!(names(&f.w).len(), 1);
}

#[test]
fn wiki_link_to_an_uncopied_entry_becomes_plain_text() {
    let c = open_in_memory().unwrap();
    let f = fixture(&c);
    let body = json!({"type":"doc","content":[{"type":"paragraph","content":[
        {"type":"text","text":"See "},
        {"type":"wikiLink","attrs":{"target":"Una","entryId": f.una}},
        {"type":"text","text":" and "},
        {"type":"wikiLink","attrs":{"target":"Ben","entryId": f.ben}},
        {"type":"text","text":", or [[Una]], [[Ben]] and [[Nobody]]."}]}]})
    .to_string();
    update_entry(
        &c,
        &f.mira,
        EntryUpdate {
            body: Some(body.clone()),
            ..Default::default()
        },
    )
    .unwrap();
    let nw = leave_series(&c, &f.two).unwrap().world_id;
    let m = copy_of(&c, &nw, &f.mira);
    let b = copy_of(&c, &nw, &f.ben);
    let v: serde_json::Value = serde_json::from_str(&s(&c, "SELECT body FROM entries WHERE id=?1", [&m])).unwrap();
    let para = v.pointer("/content/0/content").unwrap().as_array().unwrap();
    assert_eq!(para[1], json!({"type":"text","text":"Una"}));
    assert_eq!(para[3], json!({"type":"wikiLink","attrs":{"target":"Ben","entryId": b}}));
    assert_eq!(para[4]["text"], ", or Una, [[Ben]] and [[Nobody]].", "a broken link stays as typed");
    let links: Vec<(String, Option<String>)> = c
        .prepare("SELECT target_text, target_entry_id FROM entry_links WHERE source_entry_id=?1 ORDER BY 1")
        .unwrap()
        .query_map([&m], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(links, [("Ben".to_string(), Some(b)), ("Nobody".to_string(), None)]);
    assert_eq!(
        s(&c, "SELECT body FROM entries WHERE id=?1", [&f.mira]),
        body,
        "the original is untouched"
    );
    assert_eq!(
        n(
            &c,
            "SELECT count(*) FROM entry_links WHERE source_entry_id=?1 AND target_entry_id=?2",
            [&f.mira, &f.una]
        ),
        1
    );
}

#[test]
fn leave_copies_what_entry_text_and_life_dates_point_at() {
    let c = open_in_memory().unwrap();
    let f = fixture(&c);
    calendar(&c, &f.w, true); // the series' default stays behind
    let cal = calendar(&c, &f.w, false);
    let pic = asset(&c, &f.w);
    c.execute(
        "UPDATE entries SET fields=?1 WHERE id=?2",
        [&json!({"_born": {"calendar_id": cal, "year": 3}}).to_string(), &f.mira],
    )
    .unwrap();
    let body = json!({"type":"doc","content":[{"type":"image","attrs":{"assetId": pic}}]}).to_string();
    c.execute("UPDATE entries SET notes=?1 WHERE id=?2", [&body, &f.ben]).unwrap();
    let k = leave_closure(&c, &f.two).unwrap();
    assert_eq!(k.calendar_ids, vec![cal.clone()]);
    assert_eq!(k.asset_ids, vec![pic.clone()]);
    let nw = leave_series(&c, &f.two).unwrap().world_id;
    let m = copy_of(&c, &nw, &f.mira);
    let fields: serde_json::Value = serde_json::from_str(&s(&c, "SELECT fields FROM entries WHERE id=?1", [&m])).unwrap();
    let new_cal = fields.pointer("/_born/calendar_id").unwrap().as_str().unwrap().to_string();
    assert_eq!(s(&c, "SELECT world_id FROM calendars WHERE id=?1", [&new_cal]), nw);
    assert_eq!(n(&c, "SELECT is_default FROM calendars WHERE id=?1", [&new_cal]), 1);
    crate::commands::timeline::validate_life_fields(&c, &nw, &fields).unwrap();
    let notes = s(&c, "SELECT notes FROM entries WHERE id=?1", [&copy_of(&c, &nw, &f.ben)]);
    let new_pic = s(&c, "SELECT id FROM assets WHERE world_id=?1", [&nw]);
    assert!(notes.contains(&new_pic) && !notes.contains(&pic));
}
