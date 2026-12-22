//! Leaving a series: what a book takes with it.

use super::{ids, remap_ids};
use crate::commands::books::{ShelfWorld, shelf_world};
use crate::commands::links::{LinkRef, Resolver, normalize_target};
use crate::db::{DbError, DbResult, new_id, now};
use crate::mentions;
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

/// The rows of the series a leaving book takes a copy of. Each list holds ids of one table (sorted); the two
/// junction tables without an id hold (left, right) pairs.
///
/// Copying (Task 2): a column on [`CLEARED_LINKS`] in a copied row is remapped to the copy when its target is
/// copied, kept when it is a chapter of the leaving book, and otherwise set to NULL in the copy (the row is kept).
/// Every other link of a copied row (its required ends, `entry_id` of aliases and taggings, `calendar_id`, `fact_id`,
/// `map_id`, `tag_id`) always points at a copied row and is simply remapped. Asset ids embedded in JSON (chapter
/// content and notes `attrs.assetId`, `book_styles.config` `scene_break.asset_id`) are in `asset_ids` and must be
/// rewritten to the copies in that JSON. A cleared `fact_knowledge.learned_chapter_id` also sets
/// `learned_cleared = 1`, as deleting the chapter would.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct LeaveClosure {
    pub entry_ids: Vec<String>,
    pub alias_ids: Vec<String>,
    pub tag_ids: Vec<String>,
    /// (entry id, tag id)
    pub entry_tags: Vec<(String, String)>,
    pub group_ids: Vec<String>,
    pub template_ids: Vec<String>,
    pub asset_ids: Vec<String>,
    pub relationship_ids: Vec<String>,
    pub membership_ids: Vec<String>,
    pub family_link_ids: Vec<String>,
    pub sibling_link_ids: Vec<String>,
    pub partnership_ids: Vec<String>,
    pub timeline_event_ids: Vec<String>,
    /// (event id, entry id)
    pub event_participants: Vec<(String, String)>,
    pub calendar_ids: Vec<String>,
    pub fact_ids: Vec<String>,
    pub fact_knowledge_ids: Vec<String>,
    pub map_ids: Vec<String>,
    pub map_pin_ids: Vec<String>,
    pub map_region_ids: Vec<String>,
    pub map_path_ids: Vec<String>,
    pub glossary_term_ids: Vec<String>,
}

/// (table, column, target table) of every optional link (ON DELETE SET NULL) in a copied table: the columns that may
/// point outside the closure. A test checks this against the schema.
pub const CLEARED_LINKS: [(&str, &str, &str); 26] = [
    ("entries", "parent_id", "entries"),
    ("entries", "group_id", "entry_groups"),
    ("entries", "template_id", "entry_templates"),
    ("entries", "profile_asset_id", "assets"),
    ("entries", "reveal_chapter_id", "chapters"),
    ("relationships", "start_chapter_id", "chapters"),
    ("relationships", "end_chapter_id", "chapters"),
    ("relationships", "reveal_chapter_id", "chapters"),
    ("memberships", "start_chapter_id", "chapters"),
    ("memberships", "end_chapter_id", "chapters"),
    ("family_links", "start_chapter_id", "chapters"),
    ("family_links", "end_chapter_id", "chapters"),
    ("partnerships", "start_chapter_id", "chapters"),
    ("partnerships", "end_chapter_id", "chapters"),
    ("timeline_events", "entry_id", "entries"),
    ("timeline_events", "chapter_id", "chapters"),
    ("facts", "about_entry_id", "entries"),
    ("facts", "from_chapter_id", "chapters"),
    ("facts", "reveal_chapter_id", "chapters"),
    ("fact_knowledge", "learned_chapter_id", "chapters"),
    ("maps", "parent_map_id", "maps"),
    ("maps", "entry_id", "entries"),
    ("maps", "image_asset_id", "assets"),
    ("map_pins", "entry_id", "entries"),
    ("map_regions", "entry_id", "entries"),
    ("map_paths", "entry_id", "entries"),
];

/// Shared by every closure query (?1 is the book): `ch` its chapters, `used` the entries it uses, `ev`/`fa` the
/// timeline events and facts it takes, `mp` the maps it references.
/// - An event or fact is taken when it is tied to one of the book's chapters, or when it has no chapter and every
///   entry it is tied to (at least one) is used. One shown in another book's chapter stays with that book.
/// - `used` holds no NULL (a chapter without a POV), so `NOT IN used` is safe.
/// - A map is referenced when it depicts a used entry or a pin, region or path on it points at one.
const CTE: &str = "WITH ch(id) AS (SELECT id FROM chapters WHERE book_id=?1),
 used(id) AS (SELECT id FROM entries WHERE id IN (SELECT entry_id FROM mentions WHERE chapter_id IN ch
   UNION SELECT pov_entry_id FROM chapters WHERE book_id=?1
   UNION SELECT location_entry_id FROM chapters WHERE book_id=?1
   UNION SELECT entry_id FROM entry_book_states WHERE book_id=?1)),
 ev(id) AS (SELECT e.id FROM timeline_events e WHERE e.chapter_id IN ch
   OR (e.chapter_id IS NULL AND (e.entry_id IN used OR (e.entry_id IS NULL
       AND EXISTS (SELECT 1 FROM timeline_event_participants p WHERE p.event_id=e.id)))
     AND NOT EXISTS (SELECT 1 FROM timeline_event_participants p WHERE p.event_id=e.id AND p.entry_id NOT IN used))),
 fa(id) AS (SELECT id FROM facts WHERE from_chapter_id IN ch OR reveal_chapter_id IN ch
   OR (from_chapter_id IS NULL AND reveal_chapter_id IS NULL AND about_entry_id IN used)),
 mp(id) AS (SELECT id FROM maps WHERE entry_id IN used
   UNION SELECT map_id FROM map_pins WHERE entry_id IN used
   UNION SELECT map_id FROM map_regions WHERE entry_id IN used
   UNION SELECT map_id FROM map_paths WHERE entry_id IN used) ";

/// Lists what a leaving book takes a copy of. Read-only. Refuses the only book of its world (nothing to leave).
/// Entries' parents that the book doesn't use are not taken (the copy has no parent); per-book states are not
/// listed (the leaving book's are re-pointed to the copies, other books' stay with the originals).
pub fn leave_closure(conn: &Connection, book_id: &str) -> DbResult<LeaveClosure> {
    let books: i64 = conn.query_row(
        "SELECT count(*) FROM books WHERE world_id=(SELECT world_id FROM books WHERE id=?1)",
        [book_id],
        |r| r.get(0),
    )?;
    match books {
        0 => return Err(DbError::NotFound(format!("book {book_id}"))),
        1 => {
            return Err(DbError::Invalid(
                "This is the only book of its world, so it has no series to leave.".into(),
            ));
        }
        _ => {}
    }
    // The ids of `table` that `inner` picks, sorted; going through the table drops NULLs and duplicates.
    let q = |table: &str, inner: &str| {
        ids(
            conn,
            &format!("{CTE} SELECT id FROM {table} WHERE id IN ({inner}) ORDER BY id"),
            [book_id],
        )
    };
    let both = |table: &str, a: &str, b: &str| q(table, &format!("SELECT id FROM {table} WHERE {a} IN used AND {b} IN used"));
    let pairs = |sql: &str| -> DbResult<Vec<(String, String)>> {
        Ok(conn
            .prepare(&format!("{CTE} {sql} ORDER BY 1, 2"))?
            .query_map([book_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?)
    };
    let of_maps = |table: &str| q(table, &format!("SELECT id FROM {table} WHERE map_id IN mp"));
    Ok(LeaveClosure {
        entry_ids: q("entries", "SELECT id FROM used")?,
        alias_ids: q("aliases", "SELECT id FROM aliases WHERE entry_id IN used")?,
        tag_ids: q("tags", "SELECT tag_id FROM entry_tags WHERE entry_id IN used")?,
        entry_tags: pairs("SELECT entry_id, tag_id FROM entry_tags WHERE entry_id IN used")?,
        group_ids: q("entry_groups", "SELECT group_id FROM entries WHERE id IN used")?,
        template_ids: q("entry_templates", "SELECT template_id FROM entries WHERE id IN used")?,
        asset_ids: in_json(
            conn,
            book_id,
            "assets",
            ASSET_DOCS,
            asset_refs,
            q(
                "assets",
                "SELECT profile_asset_id FROM entries WHERE id IN used UNION SELECT image_asset_id FROM maps WHERE id IN mp
             UNION SELECT cover_asset_id FROM books WHERE id=?1",
            )?,
        )?,
        relationship_ids: both("relationships", "from_entry_id", "to_entry_id")?,
        membership_ids: both("memberships", "character_id", "group_id")?,
        family_link_ids: both("family_links", "parent_id", "child_id")?,
        sibling_link_ids: both("sibling_links", "entry_a_id", "entry_b_id")?,
        partnership_ids: both("partnerships", "entry_a_id", "entry_b_id")?,
        timeline_event_ids: q("timeline_events", "SELECT id FROM ev")?,
        event_participants: pairs("SELECT event_id, entry_id FROM timeline_event_participants WHERE event_id IN ev AND entry_id IN used")?,
        calendar_ids: in_json(
            conn,
            book_id,
            "calendars",
            "SELECT fields FROM entries WHERE id IN used",
            life_date_refs,
            q("calendars", "SELECT calendar_id FROM timeline_events WHERE id IN ev")?,
        )?,
        fact_ids: q("facts", "SELECT id FROM fa")?,
        fact_knowledge_ids: q("fact_knowledge", "SELECT id FROM fact_knowledge WHERE fact_id IN fa AND entry_id IN used")?,
        map_ids: q("maps", "SELECT id FROM mp")?,
        map_pin_ids: of_maps("map_pins")?,
        map_region_ids: of_maps("map_regions")?,
        map_path_ids: of_maps("map_paths")?,
        // A term is referenced when it appears (any case) in the book's text.
        glossary_term_ids: q(
            "glossary_terms",
            "SELECT g.id FROM glossary_terms g JOIN books b ON b.id=?1 AND g.world_id=b.world_id
             WHERE EXISTS (SELECT 1 FROM chapters c WHERE c.book_id=?1 AND instr(lower(c.plain_text), lower(g.term)) > 0)
               AND trim(g.term) <> ''",
        )?,
    })
}

/// Documents that can embed images: the book's chapters' content and notes, their saved revisions (so restoring one
/// keeps its pictures), its style (`scene_break.asset_id`), and the used entries' bodies and notes.
const ASSET_DOCS: &str = "SELECT content FROM chapters WHERE book_id=?1 UNION ALL SELECT notes FROM chapters WHERE book_id=?1
 UNION ALL SELECT content FROM chapter_revisions WHERE chapter_id IN ch
 UNION ALL SELECT config FROM book_styles WHERE book_id=?1
 UNION ALL SELECT body FROM entries WHERE id IN used UNION ALL SELECT notes FROM entries WHERE id IN used";

/// Asset ids in a document: any node's `attrs.assetId` (inline images, scene-break ornaments) and a style's ornament.
fn asset_refs(v: &Value, out: &mut Vec<String>) {
    out.extend(v.pointer("/attrs/assetId").and_then(Value::as_str).map(String::from));
    out.extend(v.pointer("/scene_break/asset_id").and_then(Value::as_str).map(String::from));
    for x in v.get("content").and_then(Value::as_array).into_iter().flatten() {
        asset_refs(x, out);
    }
}

/// Calendar ids of an entry's structured life dates (`fields._born` / `_died`).
fn life_date_refs(v: &Value, out: &mut Vec<String>) {
    for key in [crate::commands::timeline::BORN_KEY, crate::commands::timeline::DIED_KEY] {
        out.extend(v.get(key).and_then(|d| d.get("calendar_id")).and_then(Value::as_str).map(String::from));
    }
}

/// Adds to `ids` the rows of `table` in the book's world that the JSON documents `docs` (SQL after the shared CTE)
/// name through `pick`; ids of other worlds and missing ids are dropped. Returns them sorted.
fn in_json(
    conn: &Connection,
    book_id: &str,
    table: &str,
    docs: &str,
    pick: fn(&Value, &mut Vec<String>),
    mut ids: Vec<String>,
) -> DbResult<Vec<String>> {
    let mut found = Vec::new();
    for d in super::ids(conn, &format!("{CTE} {docs}"), [book_id])? {
        pick(&serde_json::from_str(&d).unwrap_or(Value::Null), &mut found);
    }
    let mut in_world = conn.prepare(&format!(
        "SELECT count(*) FROM {table} WHERE id=?1 AND world_id=(SELECT world_id FROM books WHERE id=?2)"
    ))?;
    for id in found {
        if !ids.contains(&id) && in_world.query_row([&id, book_id], |r| r.get::<_, i64>(0))? > 0 {
            ids.push(id);
        }
    }
    ids.sort();
    Ok(ids)
}

// ---------------------------------------------------------------
// Leaving
// ---------------------------------------------------------------

/// Takes a book out of its series into a new standalone world (named after the book, `is_series=0`), with copies of
/// what it uses (see [`LeaveClosure`]), in one transaction. Nothing of the series is deleted: its rows that were
/// bound to the departing chapters become open-ended, and its remaining books are renumbered 1..n. Returns the new
/// world's shelf entry.
pub fn leave_series(conn: &Connection, book_id: &str) -> DbResult<ShelfWorld> {
    leave_series_with(conn, book_id, None)
}

/// `failpoint` is a test hook: `before_commit` fails after all the work, so a test can check nothing is kept.
fn leave_series_with(conn: &Connection, book_id: &str, failpoint: Option<&str>) -> DbResult<ShelfWorld> {
    let tx = conn.unchecked_transaction()?;
    let world = leave_in_tx(&tx, book_id)?;
    let name: String = tx.query_row("SELECT name FROM worlds WHERE id=?1", [&world], |r| r.get(0))?;
    let shelf = shelf_world(&tx, &world, name, false)?;
    if failpoint == Some("before_commit") {
        return Err(DbError::Invalid("leave failed at failpoint before_commit".into()));
    }
    tx.commit()?;
    Ok(shelf)
}

/// How [`Leave::remap`] rewrites a column.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// An id: the copy's id, or NULL when its row isn't copied.
    Id,
    /// JSON: every string that is the id of a copied row becomes the copy's id.
    Json,
    /// A rich-text document: as `Json`, after links to entries that aren't copied became plain text (typed
    /// `[[...]]` too when `typed`).
    Doc { typed: bool },
    /// An entry's infobox fields: as `Json`, after an entry-link (a field holding an entry id) to an entry of the
    /// series that isn't copied is removed, which is how the app stores an empty field.
    Fields,
}

struct Leave<'a> {
    tx: &'a Connection,
    world: String,
    /// The leaving book's chapters: links to them are kept.
    chapters: HashSet<String>,
    /// Old id -> new id, for every copied row.
    map: HashMap<String, String>,
    /// Resolves links as the series sees them.
    resolver: Resolver,
    /// The series' entries.
    series_entries: HashSet<String>,
}

fn leave_in_tx(tx: &Connection, book_id: &str) -> DbResult<String> {
    let k = leave_closure(tx, book_id)?;
    let (series, title): (String, String) =
        tx.query_row("SELECT world_id, title FROM books WHERE id=?1", [book_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    // Rows with an id, parents first (foreign keys are deferred, so self-links such as a parent map need no order).
    let by_id: [(&str, &Vec<String>); 20] = [
        ("assets", &k.asset_ids),
        ("entry_templates", &k.template_ids),
        ("entry_groups", &k.group_ids),
        ("tags", &k.tag_ids),
        ("calendars", &k.calendar_ids),
        ("entries", &k.entry_ids),
        ("aliases", &k.alias_ids),
        ("relationships", &k.relationship_ids),
        ("memberships", &k.membership_ids),
        ("family_links", &k.family_link_ids),
        ("sibling_links", &k.sibling_link_ids),
        ("partnerships", &k.partnership_ids),
        ("timeline_events", &k.timeline_event_ids),
        ("facts", &k.fact_ids),
        ("fact_knowledge", &k.fact_knowledge_ids),
        ("maps", &k.map_ids),
        ("map_pins", &k.map_pin_ids),
        ("map_regions", &k.map_region_ids),
        ("map_paths", &k.map_path_ids),
        ("glossary_terms", &k.glossary_term_ids),
    ];
    let lv = Leave {
        tx,
        world: new_id(),
        chapters: ids(tx, "SELECT id FROM chapters WHERE book_id=?1", [book_id])?.into_iter().collect(),
        map: by_id.iter().flat_map(|(_, v)| v.iter()).map(|id| (id.clone(), new_id())).collect(),
        resolver: Resolver::load(tx, &series)?,
        series_entries: ids(tx, "SELECT id FROM entries WHERE world_id=?1", [&series])?.into_iter().collect(),
    };
    let stated = ids(tx, "SELECT entry_id FROM entry_book_states WHERE book_id=?1", [book_id])?;
    let ts = now();
    tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
    tx.execute(
        "INSERT INTO worlds (id, name, is_series, created_at, updated_at) VALUES (?1, ?2, 0, ?3, ?3)",
        params![lv.world, title, ts],
    )?;

    // 1. Copy the closure.
    let one = |v: &Vec<String>| v.iter().map(|x| vec![x.clone()]).collect::<Vec<_>>();
    let two = |v: &Vec<(String, String)>| v.iter().map(|(a, b)| vec![a.clone(), b.clone()]).collect::<Vec<_>>();
    for (t, v) in by_id {
        lv.copy(t, &["id"], &one(v))?;
    }
    lv.copy("asset_blobs", &["asset_id"], &one(&k.asset_ids))?;
    lv.copy("entry_tags", &["entry_id", "tag_id"], &two(&k.entry_tags))?;
    lv.copy("timeline_event_participants", &["event_id", "entry_id"], &two(&k.event_participants))?;
    // Old slugs of copied entries still lead to them (typed links may use one).
    let redirects: Vec<Vec<String>> = tx
        .prepare("SELECT world_id, old_slug, entry_id FROM slug_redirects WHERE world_id=?1")?
        .query_map([&series], |r| Ok([r.get(0)?, r.get(1)?, r.get::<_, String>(2)?]))?
        .filter_map(|r| r.map(|[w, s, e]| lv.map.contains_key(&e).then(|| vec![w, s])).transpose())
        .collect::<Result<_, _>>()?;
    lv.copy("slug_redirects", &["world_id", "old_slug"], &redirects)?;
    let w = lv.world.as_str();
    lv.remap("entries", "body", "world_id=?1", w, Kind::Doc { typed: true })?;
    lv.remap("entries", "notes", "world_id=?1", w, Kind::Doc { typed: false })?;
    lv.remap("entries", "fields", "world_id=?1", w, Kind::Fields)?;

    // 2. Move the book; its own references now point at the copies.
    tx.execute(
        "UPDATE books SET world_id=?1, series_order=1, updated_at=?2 WHERE id=?3",
        params![w, ts, book_id],
    )?;
    let of_book = "chapter_id IN (SELECT id FROM chapters WHERE book_id=?1)";
    for (t, col, scope, kind) in [
        ("books", "cover_asset_id", "id=?1", Kind::Id),
        ("chapters", "pov_entry_id", "book_id=?1", Kind::Id),
        ("chapters", "location_entry_id", "book_id=?1", Kind::Id),
        ("entry_book_states", "entry_id", "book_id=?1", Kind::Id),
        ("chapters", "content", "book_id=?1", Kind::Doc { typed: false }),
        ("chapters", "notes", "book_id=?1", Kind::Doc { typed: false }),
        ("chapter_revisions", "content", of_book, Kind::Doc { typed: false }),
        ("book_styles", "config", "book_id=?1", Kind::Json),
    ] {
        lv.remap(t, col, scope, book_id, kind)?;
    }
    // The chapter list's point-of-view filter (an entry id, or a word such as `none`) follows the active book.
    use super::super::settings::get_setting;
    if get_setting(tx, super::super::books::ACTIVE_BOOK_KEY)?.as_deref() == Some(book_id)
        && let Some(new) = get_setting(tx, "chapters_pov")?.and_then(|v| lv.map.get(&v))
    {
        tx.execute("UPDATE settings SET value=?1 WHERE key='chapters_pov'", [new])?;
    }

    // 3. The series: what was bound to the departing chapters is open-ended (as deleting them would leave it); the
    // copies keep those bounds. Its remaining books close up.
    let copies: HashSet<&String> = lv.map.values().collect();
    for (t, col, _) in CLEARED_LINKS.iter().filter(|l| l.2 == "chapters") {
        let flag = if *t == "fact_knowledge" { ", learned_cleared=1" } else { "" };
        for id in ids(
            tx,
            &format!("SELECT id FROM {t} WHERE {col} IN (SELECT id FROM chapters WHERE book_id=?1)"),
            [book_id],
        )? {
            if !copies.contains(&id) {
                tx.execute(&format!("UPDATE {t} SET {col}=NULL{flag} WHERE id=?1"), [&id])?;
            }
        }
    }
    let rest = ids(
        tx,
        "SELECT id FROM books WHERE world_id=?1 ORDER BY series_order, created_at, id",
        [&series],
    )?;
    for (i, id) in rest.iter().enumerate() {
        tx.execute("UPDATE books SET series_order=?1 WHERE id=?2", params![(i + 1) as i64, id])?;
    }
    tx.execute("UPDATE worlds SET updated_at=?1 WHERE id=?2", params![ts, series])?;
    // The series' default calendar may stay behind: then the oldest copied one is the new world's default.
    tx.execute(
        "UPDATE calendars SET is_default=1 WHERE id=(SELECT id FROM calendars WHERE world_id=?1 ORDER BY created_at, id LIMIT 1)
         AND NOT EXISTS (SELECT 1 FROM calendars WHERE world_id=?1 AND is_default=1)",
        [w],
    )?;

    // 4. Derived data. Entry search text includes per-book notes, which moved from the originals to the copies; the
    // insert triggers indexed the copies, but a world change doesn't reindex chapters.
    for id in stated.iter().chain(&ids(tx, "SELECT id FROM entries WHERE world_id=?1", [w])?) {
        super::super::entries::reindex_entry(tx, id)?;
    }
    tx.execute(
        "DELETE FROM chapters_fts WHERE chapter_id IN (SELECT id FROM chapters WHERE book_id=?1)",
        [book_id],
    )?;
    tx.execute(
        "INSERT INTO chapters_fts (chapter_id, world_id, title, body) SELECT id, ?2, title, plain_text FROM chapters WHERE book_id=?1",
        params![book_id, w],
    )?;
    mentions::rescan_world(tx, w)?;
    super::super::links::rebuild_world_links(tx, w)?;
    Ok(lv.world)
}

impl Leave<'_> {
    /// Copies the rows of `table` whose `keys` columns hold each of `rows`, column by column from the schema: the id
    /// and every link go to the copies; a link to one of the leaving book's chapters is kept; an optional link
    /// ([`CLEARED_LINKS`]) to anything else becomes NULL, and a required one stops the leave.
    fn copy(&self, table: &str, keys: &[&str], rows: &[Vec<String>]) -> DbResult<()> {
        let tx = self.tx;
        let cols = ids(tx, "SELECT name FROM pragma_table_info(?1) ORDER BY cid", [table])?;
        let links: HashMap<String, String> = tx
            .prepare("SELECT \"from\", \"table\" FROM pragma_foreign_key_list(?1)")?
            .query_map([table], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let list = cols.join(", ");
        let cond: Vec<String> = keys.iter().enumerate().map(|(i, k)| format!("{k}=?{}", i + 1)).collect();
        let mut sel = tx.prepare(&format!("SELECT {list} FROM {table} WHERE {}", cond.join(" AND ")))?;
        let mut ins = tx.prepare(&format!("INSERT INTO {table} ({list}) VALUES ({})", vec!["?"; cols.len()].join(", ")))?;
        let cleared_flag = cols.iter().position(|c| table == "fact_knowledge" && c == "learned_cleared");
        for key in rows {
            let row = sel
                .query_row(params_from_iter(key), |r| {
                    (0..cols.len()).map(|i| r.get::<_, Sql>(i)).collect::<Result<Vec<_>, _>>()
                })
                .optional()?;
            let Some(mut row) = row else { continue };
            for (i, col) in cols.iter().enumerate() {
                let Sql::Text(old) = &row[i] else { continue };
                let target = if col == "id" {
                    table
                } else if let Some(t) = links.get(col) {
                    t.as_str()
                } else {
                    continue;
                };
                row[i] = match (target, self.map.get(old)) {
                    ("worlds", _) => Sql::Text(self.world.clone()),
                    (_, Some(new)) => Sql::Text(new.clone()),
                    ("chapters", None) if self.chapters.contains(old) => continue,
                    (t, None) if CLEARED_LINKS.contains(&(table, col.as_str(), t)) => {
                        if let (Some(f), "learned_chapter_id") = (cleared_flag, col.as_str()) {
                            row[f] = Sql::Integer(1);
                        }
                        Sql::Null
                    }
                    _ => {
                        return Err(DbError::Invalid(format!(
                            "Leaving stopped: {table}.{col} points at something the book doesn't take."
                        )));
                    }
                };
            }
            ins.execute(params_from_iter(row.iter()))?;
        }
        Ok(())
    }

    /// Rewrites `col` of the rows of `table` that `scope` picks (its ?1 is `param`), as `kind` says.
    fn remap(&self, table: &str, col: &str, scope: &str, param: &str, kind: Kind) -> DbResult<()> {
        let rows: Vec<(i64, String)> = self
            .tx
            .prepare(&format!("SELECT rowid, {col} FROM {table} WHERE {scope} AND {col} IS NOT NULL"))?
            .query_map([param], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (rowid, old) in rows {
            let new = match kind {
                Kind::Id => Some(self.map.get(&old).cloned()),
                Kind::Json | Kind::Doc { .. } | Kind::Fields => {
                    let Ok(mut v) = serde_json::from_str::<Value>(&old) else { continue };
                    let unlinked = match (kind, v.as_object_mut()) {
                        (Kind::Doc { typed }, _) => self.unlink(&mut v, typed),
                        (Kind::Fields, Some(o)) => {
                            let before = o.len();
                            o.retain(|_, x| {
                                !x.as_str()
                                    .is_some_and(|id| self.series_entries.contains(id) && !self.map.contains_key(id))
                            });
                            o.len() < before
                        }
                        _ => false,
                    };
                    (remap_ids(&mut v, &self.map) | unlinked).then(|| Some(v.to_string()))
                }
            };
            if let Some(new) = new.filter(|n| n.as_deref() != Some(old.as_str())) {
                self.tx
                    .execute(&format!("UPDATE {table} SET {col}=?1 WHERE rowid=?2"), params![new, rowid])?;
            }
        }
        Ok(())
    }

    /// True when a link resolves (in the series) to an entry that isn't copied. Broken links stay as they are.
    fn gone(&self, target: &str, entry_id: Option<String>) -> bool {
        let target = normalize_target(target);
        !target.is_empty()
            && self
                .resolver
                .resolve(&LinkRef { target, entry_id })
                .is_some_and(|id| !self.map.contains_key(&id))
    }

    /// Turns links to entries that aren't copied into plain text: a `wikiLink` node becomes a text node of its
    /// target (keeping its marks), and with `typed` a typed `[[text]]` loses its brackets (one inside a single text
    /// node; one split across differently marked runs is left alone).
    fn unlink(&self, v: &mut Value, typed: bool) -> bool {
        let mut changed = false;
        match v {
            Value::Object(o) => {
                let ty = o.get("type").and_then(Value::as_str).unwrap_or("");
                let attr = |k: &str| o.get("attrs").and_then(|a| a.get(k)).and_then(Value::as_str).map(String::from);
                if ty == "wikiLink" {
                    let target = attr("target").unwrap_or_default();
                    if self.gone(&target, attr("entryId")) {
                        let mut text = Map::new();
                        text.insert("type".into(), "text".into());
                        text.insert("text".into(), target.into());
                        if let Some(m) = o.remove("marks") {
                            text.insert("marks".into(), m);
                        }
                        *o = text;
                        return true;
                    }
                }
                if typed && ty == "text" {
                    if let Some(Value::String(t)) = o.get_mut("text") {
                        if let Some(plain) = strip_links(t, |x| self.gone(x, None)) {
                            *t = plain;
                            changed = true;
                        }
                    }
                }
                for x in o.values_mut() {
                    changed |= self.unlink(x, typed);
                }
            }
            Value::Array(a) => {
                for x in a {
                    changed |= self.unlink(x, typed);
                }
            }
            _ => {}
        }
        changed
    }
}

/// `text` with the brackets removed from each typed `[[link]]` that `drop` picks (the same scan as
/// `links::scan_text_links`); None when nothing changed.
fn strip_links(text: &str, drop: impl Fn(&str) -> bool) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut i, mut changed) = (String::new(), 0, false);
    while i < chars.len() {
        if chars[i] == '[' && chars.get(i + 1) == Some(&'[') {
            let mut j = i + 2;
            while j < chars.len() && !matches!(chars[j], '[' | ']' | '\n') {
                j += 1;
            }
            if j > i + 2 && chars.get(j) == Some(&']') && chars.get(j + 1) == Some(&']') {
                let inner: String = chars[i + 2..j].iter().collect();
                if drop(&inner) {
                    out.push_str(&inner);
                    changed = true;
                } else {
                    out.extend(&chars[i..j + 2]);
                }
                i = j + 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    changed.then_some(out)
}

#[cfg(test)]
mod tests;
