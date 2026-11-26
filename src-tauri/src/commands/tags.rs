//! Tags (world-level labels) and the wiki index queries: by type, by tag, A-Z and recently edited.
//!
//! Tag names are unique per world ignoring case. The column is `COLLATE NOCASE`, which only folds ASCII, so
//! uniqueness is enforced here with full Unicode lowercasing as well.

use super::entries::ENTRY_TYPES;
use crate::db::{new_id, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;

const MAX_TAG: usize = 50;

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Tag {
    pub id: String,
    pub name: String,
    /// Entries carrying the tag.
    pub count: i64,
}

fn bad(m: impl Into<String>) -> DbError {
    DbError::Invalid(m.into())
}

/// Trims, collapses spaces and drops a leading `#`.
pub fn clean_tag(name: &str) -> DbResult<String> {
    let t = name.trim().trim_start_matches('#');
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        return Err(bad("A tag can't be empty"));
    }
    if t.chars().count() > MAX_TAG {
        return Err(bad(format!("A tag can be at most {MAX_TAG} characters")));
    }
    Ok(t)
}

fn entry_world(conn: &Connection, entry_id: &str) -> DbResult<String> {
    conn.query_row("SELECT world_id FROM entries WHERE id=?1", [entry_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("entry {entry_id}")))
}

fn tag_world(conn: &Connection, tag_id: &str) -> DbResult<String> {
    conn.query_row("SELECT world_id FROM tags WHERE id=?1", [tag_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("tag {tag_id}")))
}

fn find_tag(conn: &Connection, world_id: &str, name: &str) -> DbResult<Option<(String, String)>> {
    let lower = name.to_lowercase();
    let mut st = conn.prepare("SELECT id, name FROM tags WHERE world_id=?1")?;
    for row in st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (id, n) = row?;
        if n.to_lowercase() == lower {
            return Ok(Some((id, n)));
        }
    }
    Ok(None)
}

/// Every tag in the world with its usage count, A-Z.
pub fn list_tags(conn: &Connection, world_id: &str) -> DbResult<Vec<Tag>> {
    let mut st = conn.prepare(
        "SELECT t.id, t.name, (SELECT count(*) FROM entry_tags et WHERE et.tag_id = t.id)
         FROM tags t WHERE t.world_id=?1 ORDER BY t.name COLLATE NOCASE, t.id",
    )?;
    let rows = st.query_map([world_id], |r| Ok(Tag { id: r.get(0)?, name: r.get(1)?, count: r.get(2)? }))?;
    Ok(sorted(rows.collect::<Result<_, _>>()?))
}

/// SQLite's NOCASE only folds ASCII; order by full Unicode lowercase instead.
fn sorted(mut tags: Vec<Tag>) -> Vec<Tag> {
    tags.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    tags
}

pub fn entry_tags(conn: &Connection, entry_id: &str) -> DbResult<Vec<Tag>> {
    entry_world(conn, entry_id)?;
    let mut st = conn.prepare(
        "SELECT t.id, t.name, (SELECT count(*) FROM entry_tags x WHERE x.tag_id = t.id)
         FROM entry_tags et JOIN tags t ON t.id = et.tag_id WHERE et.entry_id=?1 ORDER BY t.name COLLATE NOCASE, t.id",
    )?;
    let rows = st.query_map([entry_id], |r| Ok(Tag { id: r.get(0)?, name: r.get(1)?, count: r.get(2)? }))?;
    Ok(sorted(rows.collect::<Result<_, _>>()?))
}

/// Tags the entry, creating the tag if the world has none by that name (ignoring case). Idempotent.
/// Returns the entry's tags.
pub fn add_entry_tag(conn: &Connection, entry_id: &str, name: &str) -> DbResult<Vec<Tag>> {
    let name = clean_tag(name)?;
    let world_id = entry_world(conn, entry_id)?;
    let tx = conn.unchecked_transaction()?;
    let tag_id = match find_tag(&tx, &world_id, &name)? {
        Some((id, _)) => id,
        None => {
            let id = new_id();
            tx.execute("INSERT INTO tags (id, world_id, name) VALUES (?1,?2,?3)", params![id, world_id, name])?;
            id
        }
    };
    tx.execute("INSERT OR IGNORE INTO entry_tags (entry_id, tag_id) VALUES (?1,?2)", params![entry_id, tag_id])?;
    tx.commit()?;
    entry_tags(conn, entry_id)
}

/// Removes the tag from the entry. A tag nothing uses any more is deleted. Returns the entry's tags.
pub fn remove_entry_tag(conn: &Connection, entry_id: &str, tag_id: &str) -> DbResult<Vec<Tag>> {
    entry_world(conn, entry_id)?;
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM entry_tags WHERE entry_id=?1 AND tag_id=?2", params![entry_id, tag_id])?;
    tx.execute("DELETE FROM tags WHERE id=?1 AND NOT EXISTS (SELECT 1 FROM entry_tags WHERE tag_id=?1)", [tag_id])?;
    tx.commit()?;
    entry_tags(conn, entry_id)
}

/// Renames a tag; a name another tag already has (ignoring case) is refused. Changing only the case is fine.
pub fn rename_tag(conn: &Connection, tag_id: &str, name: &str) -> DbResult<Tag> {
    let name = clean_tag(name)?;
    let world_id = tag_world(conn, tag_id)?;
    if let Some((other, _)) = find_tag(conn, &world_id, &name)? {
        if other != tag_id {
            return Err(bad(format!("There is already a tag called “{name}”.")));
        }
    }
    conn.execute("UPDATE tags SET name=?1 WHERE id=?2", params![name, tag_id])?;
    list_tags(conn, &world_id)?.into_iter().find(|t| t.id == tag_id).ok_or_else(|| DbError::NotFound(format!("tag {tag_id}")))
}

/// Deletes the tag everywhere (entries keep everything else).
pub fn delete_tag(conn: &Connection, tag_id: &str) -> DbResult<()> {
    tag_world(conn, tag_id)?;
    conn.execute("DELETE FROM tags WHERE id=?1", [tag_id])?;
    Ok(())
}

// ---------------------------------------------------------------
// Index pages
// ---------------------------------------------------------------

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct IndexEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    pub name: String,
    pub slug: String,
    pub subtype: Option<String>,
    pub summary: Option<String>,
    pub updated_at: String,
    pub tags: Vec<Tag>,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IndexSort {
    /// A-Z by name.
    Name,
    /// Most recently edited first.
    Recent,
}

/// Entries for a wiki index view: optionally only one type and/or one tag; A-Z or recently edited.
/// `limit` caps the result (None = all).
pub fn wiki_index(
    conn: &Connection,
    world_id: &str,
    entry_type: Option<&str>,
    tag_id: Option<&str>,
    sort: IndexSort,
    limit: Option<usize>,
) -> DbResult<Vec<IndexEntry>> {
    if let Some(t) = entry_type {
        if !ENTRY_TYPES.contains(&t) {
            return Err(bad(format!("unknown entry type '{t}'")));
        }
    }
    let order = match sort {
        IndexSort::Name => "e.name COLLATE NOCASE, e.id",
        IndexSort::Recent => "e.updated_at DESC, e.name COLLATE NOCASE, e.id",
    };
    let mut st = conn.prepare(&format!(
        "SELECT e.id, e.type, e.name, e.slug, e.subtype, e.summary, e.updated_at FROM entries e
         WHERE e.world_id=?1 AND (?2 IS NULL OR e.type=?2)
           AND (?3 IS NULL OR EXISTS (SELECT 1 FROM entry_tags et WHERE et.entry_id = e.id AND et.tag_id = ?3))
         ORDER BY {order} LIMIT ?4"
    ))?;
    let lim: i64 = limit.map(|l| l as i64).unwrap_or(-1);
    let mut out: Vec<IndexEntry> = st
        .query_map(params![world_id, entry_type, tag_id, lim], |r| {
            Ok(IndexEntry {
                id: r.get(0)?,
                entry_type: r.get(1)?,
                name: r.get(2)?,
                slug: r.get(3)?,
                subtype: r.get(4)?,
                summary: r.get(5)?,
                updated_at: r.get(6)?,
                tags: vec![],
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut by_entry: HashMap<String, Vec<Tag>> = HashMap::new();
    let mut st = conn.prepare(
        "SELECT et.entry_id, t.id, t.name FROM entry_tags et JOIN tags t ON t.id = et.tag_id
         WHERE t.world_id=?1 ORDER BY t.name COLLATE NOCASE",
    )?;
    for row in st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, Tag { id: r.get(1)?, name: r.get(2)?, count: 0 })))? {
        let (e, t) = row?;
        by_entry.entry(e).or_default().push(t);
    }
    for e in &mut out {
        e.tags = by_entry.remove(&e.id).unwrap_or_default();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::ensure_default_book;
    use crate::commands::entries::*;
    use crate::db::open_in_memory;

    fn setup() -> (Connection, String) {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        (conn, b.world_id)
    }
    fn names(t: &[Tag]) -> Vec<&str> {
        t.iter().map(|t| t.name.as_str()).collect()
    }

    #[test]
    fn tag_names_are_cleaned() {
        assert_eq!(clean_tag("  #Main   cast ").unwrap(), "Main cast");
        assert!(clean_tag("  ").is_err());
        assert!(clean_tag("#").is_err());
        assert!(clean_tag(&"x".repeat(51)).is_err());
    }

    #[test]
    fn names_are_unique_ignoring_case_including_unicode() {
        let (conn, w) = setup();
        let a = create_entry(&conn, &w, "character", "Ann").unwrap().summary.id;
        let b = create_entry(&conn, &w, "character", "Bob").unwrap().summary.id;
        add_entry_tag(&conn, &a, "Villain").unwrap();
        let t = add_entry_tag(&conn, &b, "villain").unwrap();
        assert_eq!(names(&t), vec!["Villain"], "reuses the existing tag and keeps its spelling");
        add_entry_tag(&conn, &a, "Élan").unwrap();
        add_entry_tag(&conn, &b, "élan").unwrap();
        let all = list_tags(&conn, &w).unwrap();
        assert_eq!(all.len(), 2, "Élan and élan are one tag");
        assert!(all.iter().all(|t| t.count == 2));
        // adding twice is harmless
        assert_eq!(add_entry_tag(&conn, &a, "VILLAIN").unwrap().len(), 2);
        assert!(add_entry_tag(&conn, "nope", "x").is_err());
    }

    #[test]
    fn remove_deletes_unused_tags() {
        let (conn, w) = setup();
        let a = create_entry(&conn, &w, "character", "Ann").unwrap().summary.id;
        let b = create_entry(&conn, &w, "character", "Bob").unwrap().summary.id;
        let t = add_entry_tag(&conn, &a, "x").unwrap()[0].id.clone();
        add_entry_tag(&conn, &b, "x").unwrap();
        assert!(remove_entry_tag(&conn, &a, &t).unwrap().is_empty());
        assert_eq!(list_tags(&conn, &w).unwrap().len(), 1, "still used by Bob");
        remove_entry_tag(&conn, &b, &t).unwrap();
        assert!(list_tags(&conn, &w).unwrap().is_empty());
    }

    #[test]
    fn rename_and_delete() {
        let (conn, w) = setup();
        let a = create_entry(&conn, &w, "character", "Ann").unwrap().summary.id;
        let t1 = add_entry_tag(&conn, &a, "one").unwrap()[0].id.clone();
        let t2 = add_entry_tag(&conn, &a, "two").unwrap().iter().find(|t| t.name == "two").unwrap().id.clone();
        assert!(rename_tag(&conn, &t1, "TWO").is_err());
        assert_eq!(rename_tag(&conn, &t1, "ONE").unwrap().name, "ONE", "case-only change is allowed");
        assert_eq!(rename_tag(&conn, &t2, "three").unwrap().name, "three");
        assert!(rename_tag(&conn, "nope", "x").is_err());
        delete_tag(&conn, &t1).unwrap();
        assert_eq!(names(&entry_tags(&conn, &a).unwrap()), vec!["three"]);
        assert!(delete_tag(&conn, &t1).is_err());
    }

    #[test]
    fn deleting_an_entry_drops_its_tag_links() {
        let (conn, w) = setup();
        let a = create_entry(&conn, &w, "character", "Ann").unwrap().summary.id;
        add_entry_tag(&conn, &a, "x").unwrap();
        delete_entry(&conn, &a).unwrap();
        let n: i64 = conn.query_row("SELECT count(*) FROM entry_tags", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
        assert_eq!(list_tags(&conn, &w).unwrap()[0].count, 0);
    }

    #[test]
    fn index_by_type_tag_az_and_recent() {
        let (conn, w) = setup();
        let zed = create_entry(&conn, &w, "character", "zed").unwrap().summary.id;
        let amy = create_entry(&conn, &w, "character", "Amy").unwrap().summary.id;
        let rome = create_entry(&conn, &w, "place", "Rome").unwrap().summary.id;
        add_entry_tag(&conn, &zed, "cast").unwrap();
        let tag = add_entry_tag(&conn, &amy, "cast").unwrap()[0].id.clone();
        add_entry_tag(&conn, &rome, "cities").unwrap();
        let n = |v: &[IndexEntry]| v.iter().map(|e| e.name.clone()).collect::<Vec<_>>();

        assert_eq!(n(&wiki_index(&conn, &w, None, None, IndexSort::Name, None).unwrap()), vec!["Amy", "Rome", "zed"]);
        assert_eq!(n(&wiki_index(&conn, &w, Some("character"), None, IndexSort::Name, None).unwrap()), vec!["Amy", "zed"]);
        assert_eq!(n(&wiki_index(&conn, &w, None, Some(&tag), IndexSort::Name, None).unwrap()), vec!["Amy", "zed"]);
        assert_eq!(n(&wiki_index(&conn, &w, Some("place"), Some(&tag), IndexSort::Name, None).unwrap()), Vec::<String>::new());
        assert!(wiki_index(&conn, &w, Some("monster"), None, IndexSort::Name, None).is_err());

        conn.execute("UPDATE entries SET updated_at='2030-01-01T00:00:00.000Z' WHERE id=?1", [&rome]).unwrap();
        conn.execute("UPDATE entries SET updated_at='2029-01-01T00:00:00.000Z' WHERE id=?1", [&zed]).unwrap();
        let recent = wiki_index(&conn, &w, None, None, IndexSort::Recent, Some(2)).unwrap();
        assert_eq!(n(&recent), vec!["Rome", "zed"]);
        let all = wiki_index(&conn, &w, None, None, IndexSort::Name, None).unwrap();
        assert_eq!(names(&all[0].tags), vec!["cast"]);
    }
}
