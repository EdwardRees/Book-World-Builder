//! Leaving a series: what a book takes with it.

use super::ids;
use crate::db::{DbError, DbResult};
use rusqlite::Connection;
use serde_json::Value;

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
    let books: i64 = conn
        .query_row("SELECT count(*) FROM books WHERE world_id=(SELECT world_id FROM books WHERE id=?1)", [book_id], |r| r.get(0))?;
    match books {
        0 => return Err(DbError::NotFound(format!("book {book_id}"))),
        1 => return Err(DbError::Invalid("This is the only book of its world, so it has no series to leave.".into())),
        _ => {}
    }
    // The ids of `table` that `inner` picks, sorted; going through the table drops NULLs and duplicates.
    let q = |table: &str, inner: &str| ids(conn, &format!("{CTE} SELECT id FROM {table} WHERE id IN ({inner}) ORDER BY id"), [book_id]);
    let both = |table: &str, a: &str, b: &str| q(table, &format!("SELECT id FROM {table} WHERE {a} IN used AND {b} IN used"));
    let pairs = |sql: &str| -> DbResult<Vec<(String, String)>> {
        Ok(conn.prepare(&format!("{CTE} {sql} ORDER BY 1, 2"))?.query_map([book_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
    };
    let of_maps = |table: &str| q(table, &format!("SELECT id FROM {table} WHERE map_id IN mp"));
    Ok(LeaveClosure {
        entry_ids: q("entries", "SELECT id FROM used")?,
        alias_ids: q("aliases", "SELECT id FROM aliases WHERE entry_id IN used")?,
        tag_ids: q("tags", "SELECT tag_id FROM entry_tags WHERE entry_id IN used")?,
        entry_tags: pairs("SELECT entry_id, tag_id FROM entry_tags WHERE entry_id IN used")?,
        group_ids: q("entry_groups", "SELECT group_id FROM entries WHERE id IN used")?,
        template_ids: q("entry_templates", "SELECT template_id FROM entries WHERE id IN used")?,
        asset_ids: assets(conn, book_id, q(
            "assets",
            "SELECT profile_asset_id FROM entries WHERE id IN used UNION SELECT image_asset_id FROM maps WHERE id IN mp
             UNION SELECT cover_asset_id FROM books WHERE id=?1",
        )?)?,
        relationship_ids: both("relationships", "from_entry_id", "to_entry_id")?,
        membership_ids: both("memberships", "character_id", "group_id")?,
        family_link_ids: both("family_links", "parent_id", "child_id")?,
        sibling_link_ids: both("sibling_links", "entry_a_id", "entry_b_id")?,
        partnership_ids: both("partnerships", "entry_a_id", "entry_b_id")?,
        timeline_event_ids: q("timeline_events", "SELECT id FROM ev")?,
        event_participants: pairs("SELECT event_id, entry_id FROM timeline_event_participants WHERE event_id IN ev AND entry_id IN used")?,
        calendar_ids: q("calendars", "SELECT calendar_id FROM timeline_events WHERE id IN ev")?,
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

/// Adds to `ids` the assets of the book's world that its own text embeds: any node with `attrs.assetId` (inline
/// images, scene-break ornaments) in its chapters' content and notes, and the book style's ornament
/// (`scene_break.asset_id` in `book_styles.config`), as `asset_usage` finds them.
fn assets(conn: &Connection, book_id: &str, mut ids: Vec<String>) -> DbResult<Vec<String>> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        out.extend(v.pointer("/attrs/assetId").and_then(Value::as_str).map(String::from));
        for x in v.get("content").and_then(Value::as_array).into_iter().flatten() {
            walk(x, out);
        }
    }
    let mut found = Vec::new();
    let docs = super::ids(
        conn,
        "SELECT content FROM chapters WHERE book_id=?1 UNION ALL SELECT notes FROM chapters WHERE book_id=?1
         UNION ALL SELECT config FROM book_styles WHERE book_id=?1",
        [book_id],
    )?;
    for d in docs {
        let v: Value = serde_json::from_str(&d).unwrap_or(Value::Null);
        walk(&v, &mut found);
        found.extend(v.pointer("/scene_break/asset_id").and_then(Value::as_str).map(String::from));
    }
    let mut in_world = conn.prepare("SELECT count(*) FROM assets WHERE id=?1 AND world_id=(SELECT world_id FROM books WHERE id=?2)")?;
    for id in found {
        if !ids.contains(&id) && in_world.query_row([&id, book_id], |r| r.get::<_, i64>(0))? > 0 {
            ids.push(id);
        }
    }
    ids.sort();
    Ok(ids)
}


#[cfg(test)]
mod tests;