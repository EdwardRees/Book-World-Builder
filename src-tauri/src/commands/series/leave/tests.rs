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
    add(c, "INSERT INTO entry_book_states (id, entry_id, book_id, created_at, updated_at) VALUES (?1,?2,?3,'t','t')", &[e, book]);
}
fn asset(c: &Connection, w: &str) -> String {
    add(c, "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, created_at) VALUES (?1,?2,'p','f','image/png',1,'h','t')", &[w])
}
fn tag(c: &Connection, w: &str, name: &str, on: &[&str]) -> String {
    let t = add(c, "INSERT INTO tags (id, world_id, name) VALUES (?1,?2,?3)", &[w, name]);
    for e in on {
        c.execute("INSERT INTO entry_tags (entry_id, tag_id) VALUES (?1,?2)", [e, &t.as_str()]).unwrap();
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
    assert_eq!(n(&c, "SELECT count(*) FROM mentions WHERE chapter_id=?1 AND entry_id=?2", [&ch, &mira]), 1);
    c.execute("UPDATE chapters SET pov_entry_id=?1, location_entry_id=?2 WHERE id=?3", [&pov, &loc, &ch]).unwrap();
    uses(&c, &two, &stated);
    // What Mira brings with her; her parent place is not used by the book, so the copy will lose it.
    let al = add(&c, "INSERT INTO aliases (id, entry_id, alias) VALUES (?1,?2,'Mi')", &[&mira]);
    let t = tag(&c, &w, "crew", &[&mira]);
    let g = add(&c, "INSERT INTO entry_groups (id, world_id, entry_type, name, sort_order) VALUES (?1,?2,'character','Crew',1)", &[&w]);
    let tpl = add(&c, "INSERT INTO entry_templates (id, world_id, type, name, definition, created_at, updated_at) VALUES (?1,?2,'character','T','{}','t','t')", &[&w]);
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
    c.execute("UPDATE chapters SET pov_entry_id=?1, location_entry_id=?1 WHERE id=?2", [&pim, &ch1]).unwrap();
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
        add(&c, "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, created_at) VALUES (?1,?2,?3,?4,'ally','t')", &[&w, x, y])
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
    assert!(k.alias_ids.iter().all(|id| n(&c, "SELECT count(*) FROM aliases WHERE id=?1 AND entry_id=?2", [id, &u]) == 0));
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
            c.execute("INSERT INTO timeline_event_participants (event_id, entry_id) VALUES (?1,?2)", [&id.as_str(), p]).unwrap();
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
        add(&c, "INSERT INTO fact_knowledge (id, fact_id, entry_id, created_at, updated_at) VALUES (?1,?2,?3,'t','t')", &[f, e])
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
    let pin = |m: &str, e: &str| add(&c, "INSERT INTO map_pins (id, map_id, entry_id, label, x, y) VALUES (?1,?2,?3,'P',0,0)", &[m, e]);
    let pin_u = pin(&m_place, &u); // comes with its map
    let pin_a = pin(&m_pin, &a);
    pin(&m_none, &u);
    let region = add(&c, "INSERT INTO map_regions (id, map_id, label, points) VALUES (?1,?2,'R','[]')", &[&m_pin]);
    add(&c, "INSERT INTO map_paths (id, map_id, points) VALUES (?1,?2,'[]')", &[&m_none]);
    let path = add(&c, "INSERT INTO map_paths (id, map_id, points) VALUES (?1,?2,'[]')", &[&m_place]);
    let term = |t: &str| add(&c, "INSERT INTO glossary_terms (id, world_id, term, created_at) VALUES (?1,?2,?3,'t')", &[&w, t]);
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
    c.execute("UPDATE book_styles SET config=?2 WHERE book_id=?1", [&two, &cfg.to_string()]).unwrap();
    let k = leave_closure(&c, &two).unwrap();
    assert_eq!(k.asset_ids, sorted(&[&img, &brk, &note, &style]));
}

#[test]
fn cleared_links_are_every_optional_link_of_a_copied_table() {
    let c = open_in_memory().unwrap();
    let tables = [
        "entries", "aliases", "tags", "entry_tags", "entry_groups", "entry_templates", "assets", "relationships", "memberships",
        "family_links", "sibling_links", "partnerships", "timeline_events", "timeline_event_participants", "calendars", "facts",
        "fact_knowledge", "maps", "map_pins", "map_regions", "map_paths", "glossary_terms",
    ];
    let mut schema = Vec::new();
    for t in tables {
        let mut st = c.prepare("SELECT \"from\", \"table\", on_delete FROM pragma_foreign_key_list(?1) WHERE \"table\" <> 'worlds'").unwrap();
        for r in st.query_map([t], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).unwrap() {
            let (col, target, on_delete) = r.unwrap();
            if on_delete == "SET NULL" {
                schema.push((t.to_string(), col, target));
            } else {
                assert_eq!(on_delete, "CASCADE", "{t}.{col}: a required link must point inside the closure");
            }
        }
    }
    schema.sort();
    let mut listed: Vec<(String, String, String)> =
        CLEARED_LINKS.iter().map(|(t, c, x)| (t.to_string(), c.to_string(), x.to_string())).collect();
    listed.sort();
    assert_eq!(listed, schema);
}
