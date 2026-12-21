//! Writer-made groups of entries inside one type (e.g. a family of characters). See the design in
//! docs/superpowers/specs/2026-12-20-entry-groups-design.md.
use super::entries::{check_type, list_entries, EntrySummary};
use crate::db::{new_id, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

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

/// One block of a type's arrangement: a group (or `None` for the ungrouped entries) and its members in order.
#[derive(Debug, Deserialize, Clone)]
pub struct EntryLayoutSlot {
    pub group_id: Option<String>,
    pub entry_ids: Vec<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct EntryLayout {
    pub entries: Vec<EntrySummary>,
    pub groups: Vec<EntryGroup>,
}

/// Stores the whole arrangement of one type in one transaction: the order of its groups (the order of the group
/// slots), each entry's group, and every entry's position (1..n across the slots in order). The slots must name every
/// group of that type exactly once (empty ones included), at most one ungrouped slot, and every entry of the type
/// exactly once; otherwise nothing changes.
pub fn save_entry_layout(conn: &Connection, world_id: &str, entry_type: &str, slots: &[EntryLayoutSlot]) -> DbResult<EntryLayout> {
    check_type(entry_type)?;
    let type_groups: Vec<String> = list_entry_groups(conn, world_id)?
        .into_iter()
        .filter(|g| g.entry_type == entry_type)
        .map(|g| g.id)
        .collect();
    let mut seen_groups: HashSet<&str> = HashSet::new();
    let mut ungrouped = 0;
    for s in slots {
        match &s.group_id {
            None => ungrouped += 1,
            Some(g) => {
                if !type_groups.contains(g) {
                    return Err(DbError::Invalid("That group does not belong to this list.".into()));
                }
                if !seen_groups.insert(g.as_str()) {
                    return Err(DbError::Invalid("A group appears twice in the layout.".into()));
                }
            }
        }
    }
    if ungrouped > 1 || seen_groups.len() != type_groups.len() {
        return Err(DbError::Invalid("The layout must list every group of that type exactly once.".into()));
    }
    let mut want: Vec<String> = conn
        .prepare("SELECT id FROM entries WHERE world_id=?1 AND type=?2")?
        .query_map(params![world_id, entry_type], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut got: Vec<String> = slots.iter().flat_map(|s| s.entry_ids.iter().cloned()).collect();
    want.sort_unstable();
    got.sort_unstable();
    if want != got {
        return Err(DbError::Invalid("reorder list must contain every entry of that type exactly once".into()));
    }
    let tx = conn.unchecked_transaction()?;
    let mut group_pos = 0;
    let mut entry_pos = 0;
    for s in slots {
        if let Some(g) = &s.group_id {
            group_pos += 1;
            tx.execute("UPDATE entry_groups SET sort_order=?1 WHERE id=?2", params![group_pos, g])?;
        }
        for id in &s.entry_ids {
            entry_pos += 1;
            tx.execute("UPDATE entries SET sort_order=?1, group_id=?2 WHERE id=?3", params![entry_pos, s.group_id, id])?;
        }
    }
    tx.commit()?;
    let groups = list_entry_groups(conn, world_id)?.into_iter().filter(|g| g.entry_type == entry_type).collect();
    Ok(EntryLayout { entries: list_entries(conn, world_id, Some(entry_type))?, groups })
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

    fn mk(conn: &Connection, w: &str, ty: &str, names: &[&str]) -> Vec<String> {
        names.iter().map(|n| create_entry(conn, w, ty, n).unwrap().summary.id).collect()
    }
    fn slot(g: Option<&str>, ids: &[&str]) -> EntryLayoutSlot {
        EntryLayoutSlot { group_id: g.map(String::from), entry_ids: ids.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn layout_sets_groups_positions_and_group_order() {
        let (conn, b) = setup();
        let g1 = create_entry_group(&conn, &b.world_id, "character", "Smith").unwrap().id;
        let g2 = create_entry_group(&conn, &b.world_id, "character", "Harrow").unwrap().id;
        let e = mk(&conn, &b.world_id, "character", &["A", "B", "C", "D"]);
        let out = save_entry_layout(
            &conn,
            &b.world_id,
            "character",
            &[slot(Some(&g2), &[&e[0], &e[1]]), slot(Some(&g1), &[&e[2]]), slot(None, &[&e[3]])],
        )
        .unwrap();
        let by = |id: &str| out.entries.iter().find(|x| x.id == id).unwrap().clone();
        assert_eq!((by(&e[0]).sort_order, by(&e[1]).sort_order, by(&e[2]).sort_order, by(&e[3]).sort_order), (Some(1), Some(2), Some(3), Some(4)));
        assert_eq!(by(&e[0]).group_id.as_deref(), Some(g2.as_str()));
        assert_eq!(by(&e[2]).group_id.as_deref(), Some(g1.as_str()));
        assert_eq!(by(&e[3]).group_id, None);
        let order = |id: &str| out.groups.iter().find(|g| g.id == id).unwrap().sort_order;
        assert_eq!((order(&g2), order(&g1)), (1, 2));
        assert_eq!(list_entry_groups(&conn, &b.world_id).unwrap(), {
            let mut v = out.groups.clone();
            v.sort_by_key(|g| (g.entry_type.clone(), g.sort_order));
            v
        });
    }

    #[test]
    fn layout_with_no_groups_matches_reorder_entries() {
        let (conn, b) = setup();
        let e = mk(&conn, &b.world_id, "character", &["A", "B", "C"]);
        let want: Vec<String> = vec![e[2].clone(), e[0].clone(), e[1].clone()];
        let via_layout = save_entry_layout(&conn, &b.world_id, "character", &[EntryLayoutSlot { group_id: None, entry_ids: want.clone() }]).unwrap();
        let via_reorder = crate::commands::entries::reorder_entries(&conn, &b.world_id, "character", &want).unwrap();
        let key = |v: &[crate::commands::entries::EntrySummary]| {
            let mut k = v.iter().map(|x| (x.id.clone(), x.sort_order)).collect::<Vec<_>>();
            k.sort();
            k
        };
        assert_eq!(key(&via_layout.entries), key(&via_reorder));
    }

    #[test]
    fn layout_rejects_missing_or_duplicate_entries_with_the_refresh_message() {
        let (conn, b) = setup();
        let e = mk(&conn, &b.world_id, "character", &["A", "B"]);
        let missing = save_entry_layout(&conn, &b.world_id, "character", &[slot(None, &[&e[0]])]).unwrap_err().to_string();
        assert!(missing.contains("reorder list must contain every entry"), "{missing}");
        let dup = save_entry_layout(&conn, &b.world_id, "character", &[slot(None, &[&e[0], &e[1], &e[0]])]).unwrap_err().to_string();
        assert!(dup.contains("reorder list must contain every entry"), "{dup}");
    }

    #[test]
    fn layout_rejects_entry_of_another_type_and_foreign_groups() {
        let (conn, b) = setup();
        let e = mk(&conn, &b.world_id, "character", &["A"]);
        let p = mk(&conn, &b.world_id, "place", &["Hall"]);
        let place_group = create_entry_group(&conn, &b.world_id, "place", "North").unwrap().id;
        assert!(save_entry_layout(&conn, &b.world_id, "character", &[slot(None, &[&e[0], &p[0]])]).is_err());
        assert!(save_entry_layout(&conn, &b.world_id, "character", &[slot(Some(&place_group), &[&e[0]])]).is_err());
        assert!(save_entry_layout(&conn, &b.world_id, "character", &[slot(Some("nope"), &[&e[0]])]).is_err());
    }

    #[test]
    fn layout_requires_every_group_once_and_allows_empty_ones() {
        let (conn, b) = setup();
        let g1 = create_entry_group(&conn, &b.world_id, "character", "Smith").unwrap().id;
        let g2 = create_entry_group(&conn, &b.world_id, "character", "Empty").unwrap().id;
        let e = mk(&conn, &b.world_id, "character", &["A"]);
        assert!(save_entry_layout(&conn, &b.world_id, "character", &[slot(Some(&g1), &[&e[0]]), slot(None, &[])]).is_err(), "g2 left out");
        assert!(save_entry_layout(&conn, &b.world_id, "character", &[slot(Some(&g1), &[&e[0]]), slot(Some(&g1), &[]), slot(Some(&g2), &[])]).is_err(), "g1 twice");
        assert!(save_entry_layout(&conn, &b.world_id, "character", &[slot(Some(&g1), &[&e[0]]), slot(Some(&g2), &[]), slot(None, &[]), slot(None, &[])]).is_err(), "two ungrouped slots");
        let ok = save_entry_layout(&conn, &b.world_id, "character", &[slot(Some(&g1), &[&e[0]]), slot(Some(&g2), &[])]).unwrap();
        assert_eq!(ok.groups.len(), 2);
    }

    #[test]
    fn a_rejected_layout_changes_nothing() {
        let (conn, b) = setup();
        let g1 = create_entry_group(&conn, &b.world_id, "character", "Smith").unwrap().id;
        let e = mk(&conn, &b.world_id, "character", &["A", "B"]);
        save_entry_layout(&conn, &b.world_id, "character", &[slot(Some(&g1), &[&e[1], &e[0]])]).unwrap();
        assert!(save_entry_layout(&conn, &b.world_id, "character", &[slot(Some(&g1), &[&e[0]]), slot(None, &[&e[1], "ghost"])]).is_err());
        let a = get_entry(&conn, &e[0]).unwrap().summary;
        let bb = get_entry(&conn, &e[1]).unwrap().summary;
        assert_eq!((a.sort_order, bb.sort_order), (Some(2), Some(1)));
        assert_eq!((a.group_id.as_deref(), bb.group_id.as_deref()), (Some(g1.as_str()), Some(g1.as_str())));
    }
}
