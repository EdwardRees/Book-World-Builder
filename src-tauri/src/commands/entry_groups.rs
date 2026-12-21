//! Writer-made groups of entries inside one type (e.g. a family of characters). See the design in
//! docs/superpowers/specs/2026-12-20-entry-groups-design.md.
use super::entries::check_type;
use crate::db::{new_id, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

const MAX_NAME: usize = 80;

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct EntryGroup {
    pub id: String,
    pub world_id: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    pub name: String,
    pub sort_order: i64,
    pub collapsed: bool,
}

const COLS: &str = "id, world_id, entry_type, name, sort_order, collapsed";

fn row(r: &rusqlite::Row) -> rusqlite::Result<EntryGroup> {
    Ok(EntryGroup { id: r.get(0)?, world_id: r.get(1)?, entry_type: r.get(2)?, name: r.get(3)?, sort_order: r.get(4)?, collapsed: r.get::<_, i64>(5)? != 0 })
}

fn clean_group_name(name: &str) -> DbResult<String> {
    let n = name.trim();
    if n.is_empty() {
        return Err(DbError::Invalid("A group needs a name.".into()));
    }
    if n.chars().count() > MAX_NAME {
        return Err(DbError::Invalid(format!("A group name can be at most {MAX_NAME} characters.")));
    }
    Ok(n.to_string())
}

fn get_group(conn: &Connection, id: &str) -> DbResult<EntryGroup> {
    conn.query_row(&format!("SELECT {COLS} FROM entry_groups WHERE id=?1"), [id], row)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("entry group {id}")))
}

pub fn list_entry_groups(conn: &Connection, world_id: &str) -> DbResult<Vec<EntryGroup>> {
    let mut st = conn.prepare(&format!("SELECT {COLS} FROM entry_groups WHERE world_id=?1 ORDER BY entry_type, sort_order, id"))?;
    let out = st.query_map([world_id], row)?.collect::<Result<_, _>>()?;
    Ok(out)
}

pub fn create_entry_group(conn: &Connection, world_id: &str, entry_type: &str, name: &str) -> DbResult<EntryGroup> {
    check_type(entry_type)?;
    let name = clean_group_name(name)?;
    let last: Option<i64> = conn.query_row(
        "SELECT max(sort_order) FROM entry_groups WHERE world_id=?1 AND entry_type=?2",
        params![world_id, entry_type],
        |r| r.get(0),
    )?;
    let id = new_id();
    conn.execute(
        "INSERT INTO entry_groups (id, world_id, entry_type, name, sort_order) VALUES (?1,?2,?3,?4,?5)",
        params![id, world_id, entry_type, name, last.unwrap_or(0) + 1],
    )?;
    get_group(conn, &id)
}

pub fn rename_entry_group(conn: &Connection, id: &str, name: &str) -> DbResult<EntryGroup> {
    let name = clean_group_name(name)?;
    get_group(conn, id)?;
    conn.execute("UPDATE entry_groups SET name=?1 WHERE id=?2", params![name, id])?;
    get_group(conn, id)
}

/// Members become ungrouped (`ON DELETE SET NULL`); no entry is deleted.
pub fn delete_entry_group(conn: &Connection, id: &str) -> DbResult<()> {
    get_group(conn, id)?;
    conn.execute("DELETE FROM entry_groups WHERE id=?1", [id])?;
    Ok(())
}

pub fn set_entry_group_collapsed(conn: &Connection, id: &str, collapsed: bool) -> DbResult<EntryGroup> {
    get_group(conn, id)?;
    conn.execute("UPDATE entry_groups SET collapsed=?1 WHERE id=?2", params![collapsed as i64, id])?;
    get_group(conn, id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::{ensure_default_book, BookInfo};
    use crate::commands::entries::{create_entry, get_entry, update_entry, EntryUpdate};
    use crate::db::open_in_memory;
    use rusqlite::Connection;

    fn setup() -> (Connection, BookInfo) {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        (conn, b)
    }

    #[test]
    fn create_numbers_groups_per_type() {
        let (conn, b) = setup();
        let a = create_entry_group(&conn, &b.world_id, "character", "Smith").unwrap();
        let c = create_entry_group(&conn, &b.world_id, "character", "Harrow").unwrap();
        let p = create_entry_group(&conn, &b.world_id, "place", "North").unwrap();
        assert_eq!((a.sort_order, c.sort_order, p.sort_order), (1, 2, 1));
        assert_eq!(a.entry_type, "character");
        assert!(!a.collapsed);
        let all = list_entry_groups(&conn, &b.world_id).unwrap();
        assert_eq!(all.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Smith", "Harrow", "North"]);
    }

    #[test]
    fn create_rejects_blank_overlong_and_unknown_type() {
        let (conn, b) = setup();
        assert!(create_entry_group(&conn, &b.world_id, "character", "   ").is_err());
        assert!(create_entry_group(&conn, &b.world_id, "character", &"x".repeat(81)).is_err());
        assert!(create_entry_group(&conn, &b.world_id, "zzz", "Ok").is_err());
        assert_eq!(create_entry_group(&conn, &b.world_id, "character", "  Padded  ").unwrap().name, "Padded");
        assert_eq!(create_entry_group(&conn, &b.world_id, "character", &"x".repeat(80)).unwrap().name.len(), 80);
    }

    #[test]
    fn rename_and_collapse_round_trip() {
        let (conn, b) = setup();
        let g = create_entry_group(&conn, &b.world_id, "character", "Smith").unwrap();
        let r = rename_entry_group(&conn, &g.id, " Smiths ").unwrap();
        assert_eq!(r.name, "Smiths");
        assert!(rename_entry_group(&conn, &g.id, "").is_err());
        assert!(rename_entry_group(&conn, "missing", "X").is_err());
        assert!(set_entry_group_collapsed(&conn, &g.id, true).unwrap().collapsed);
        assert!(list_entry_groups(&conn, &b.world_id).unwrap()[0].collapsed);
        assert!(!set_entry_group_collapsed(&conn, &g.id, false).unwrap().collapsed);
    }

    fn put_in(conn: &Connection, entry: &str, group: &str) {
        conn.execute("UPDATE entries SET group_id=?1 WHERE id=?2", [group, entry]).unwrap();
    }

    #[test]
    fn delete_group_ungroups_members_and_keeps_entries() {
        let (conn, b) = setup();
        let g = create_entry_group(&conn, &b.world_id, "character", "Smith").unwrap();
        let e = create_entry(&conn, &b.world_id, "character", "Anna").unwrap().summary.id;
        conn.execute("UPDATE entries SET sort_order=7 WHERE id=?1", [&e]).unwrap();
        put_in(&conn, &e, &g.id);
        delete_entry_group(&conn, &g.id).unwrap();
        let after = get_entry(&conn, &e).unwrap().summary;
        assert_eq!(after.group_id, None);
        assert_eq!(after.sort_order, Some(7));
        assert!(list_entry_groups(&conn, &b.world_id).unwrap().is_empty());
        assert!(delete_entry_group(&conn, &g.id).is_err());
    }

    #[test]
    fn type_change_clears_group() {
        let (conn, b) = setup();
        let g = create_entry_group(&conn, &b.world_id, "character", "Smith").unwrap();
        let e = create_entry(&conn, &b.world_id, "character", "Anna").unwrap().summary.id;
        put_in(&conn, &e, &g.id);
        let kept = update_entry(&conn, &e, EntryUpdate { name: Some("Anna S".into()), ..Default::default() }).unwrap();
        assert_eq!(kept.summary.group_id.as_deref(), Some(g.id.as_str()));
        let moved = update_entry(&conn, &e, EntryUpdate { entry_type: Some("faction".into()), ..Default::default() }).unwrap();
        assert_eq!(moved.summary.group_id, None);
    }

    #[test]
    fn summaries_carry_group_id_and_new_entries_are_ungrouped() {
        let (conn, b) = setup();
        let g = create_entry_group(&conn, &b.world_id, "character", "Smith").unwrap();
        let e = create_entry(&conn, &b.world_id, "character", "Anna").unwrap();
        assert_eq!(e.summary.group_id, None);
        put_in(&conn, &e.summary.id, &g.id);
        let l = crate::commands::entries::list_entries(&conn, &b.world_id, Some("character")).unwrap();
        assert_eq!(l[0].group_id.as_deref(), Some(g.id.as_str()));
    }
}
