//! Manual node positions for the relationship graph and the family tree (migration 0008).
//!
//! `graph`: x, y are the pinned position of a node (graph units). `family`: x, y are an offset on top of the computed
//! layout. In both views the node key is an entry id, so deleting an entry (or the world) removes its positions.
//! Everything is validated here: finite numbers within +-MAX_COORD, a bounded batch, and entries that must exist in
//! the world named.
use crate::db::{DbError, DbResult};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

pub const MAX_COORD: f64 = 100_000.0;
pub const MAX_BATCH: usize = 500;
pub const MAX_PER_VIEW: i64 = 5000;
pub const VIEWS: &[&str] = &["graph", "family"];

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct NodePosition {
    pub node_key: String,
    pub x: f64,
    pub y: f64,
}

fn check_view(view: &str) -> DbResult<()> {
    if VIEWS.contains(&view) {
        Ok(())
    } else {
        Err(DbError::Invalid(format!("The view must be one of: {}.", VIEWS.join(", "))))
    }
}

fn check_coord(v: f64, what: &str) -> DbResult<()> {
    if v.is_finite() && v.abs() <= MAX_COORD {
        Ok(())
    } else {
        Err(DbError::Invalid(format!("{what} must be a number between -{MAX_COORD} and {MAX_COORD}.")))
    }
}

fn check_world(conn: &Connection, world_id: &str) -> DbResult<()> {
    let n: i64 = conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    if n == 0 {
        return Err(DbError::NotFound(format!("world {world_id}")));
    }
    Ok(())
}

/// Saved positions of a view, in a stable order (by key).
pub fn list_view_layout(conn: &Connection, world_id: &str, view: &str) -> DbResult<Vec<NodePosition>> {
    check_view(view)?;
    let mut st = conn.prepare("SELECT node_key, x, y FROM view_layouts WHERE world_id=?1 AND view=?2 ORDER BY node_key")?;
    let rows = st
        .query_map(params![world_id, view], |r| Ok(NodePosition { node_key: r.get(0)?, x: r.get(1)?, y: r.get(2)? }))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Saves (inserts or replaces) several positions in one transaction: all or nothing. Every key must be an entry of
/// this world, a key may appear only once in a batch, and a view holds at most `MAX_PER_VIEW` positions.
pub fn save_view_layout(conn: &Connection, world_id: &str, view: &str, positions: &[NodePosition]) -> DbResult<()> {
    check_view(view)?;
    check_world(conn, world_id)?;
    if positions.len() > MAX_BATCH {
        return Err(DbError::Invalid(format!("At most {MAX_BATCH} positions can be saved at once.")));
    }
    let mut seen = std::collections::HashSet::new();
    for p in positions {
        check_coord(p.x, "x")?;
        check_coord(p.y, "y")?;
        if !seen.insert(p.node_key.as_str()) {
            return Err(DbError::Invalid(format!("Entry {} appears twice in one save.", p.node_key)));
        }
    }
    let tx = conn.unchecked_transaction()?;
    for p in positions {
        let ok: i64 = tx.query_row("SELECT count(*) FROM entries WHERE id=?1 AND world_id=?2", params![p.node_key, world_id], |r| r.get(0))?;
        if ok == 0 {
            return Err(DbError::NotFound(format!("entry {} in this world", p.node_key)));
        }
        tx.execute(
            "INSERT INTO view_layouts (world_id, view, node_key, x, y) VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT(world_id, view, node_key) DO UPDATE SET x=excluded.x, y=excluded.y",
            params![world_id, view, p.node_key, p.x, p.y],
        )?;
    }
    let total: i64 = tx.query_row("SELECT count(*) FROM view_layouts WHERE world_id=?1 AND view=?2", params![world_id, view], |r| r.get(0))?;
    if total > MAX_PER_VIEW {
        return Err(DbError::Invalid(format!("A view can hold at most {MAX_PER_VIEW} saved positions.")));
    }
    tx.commit()?;
    Ok(())
}

/// Deletes every saved position of one view of the world (the reset button). Returns how many were removed.
pub fn reset_view_layout(conn: &Connection, world_id: &str, view: &str) -> DbResult<usize> {
    check_view(view)?;
    Ok(conn.execute("DELETE FROM view_layouts WHERE world_id=?1 AND view=?2", params![world_id, view])?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::ensure_default_book;
    use crate::commands::entries::{create_entry, delete_entry};
    use crate::db::open_in_memory;

    fn setup() -> (Connection, String) {
        let c = open_in_memory().unwrap();
        let b = ensure_default_book(&c).unwrap();
        (c, b.world_id)
    }

    fn entry(c: &Connection, w: &str, name: &str) -> String {
        c.execute(
            "INSERT INTO entries (id, world_id, type, name, slug, fields, created_at, updated_at) VALUES (?1,?2,'character',?3,?1,'{}','t','t')",
            params![name.to_lowercase(), w, name],
        )
        .unwrap();
        name.to_lowercase()
    }

    fn pos(k: &str, x: f64, y: f64) -> NodePosition {
        NodePosition { node_key: k.into(), x, y }
    }

    fn err<T: std::fmt::Debug>(r: DbResult<T>) -> String {
        r.unwrap_err().to_string()
    }

    #[test]
    fn saves_lists_and_replaces_positions_per_view() {
        let (c, w) = setup();
        let a = entry(&c, &w, "Mira");
        let b = entry(&c, &w, "Tobias");
        assert!(list_view_layout(&c, &w, "graph").unwrap().is_empty());
        save_view_layout(&c, &w, "graph", &[pos(&a, 10.5, -20.0), pos(&b, 1.0, 2.0)]).unwrap();
        save_view_layout(&c, &w, "family", &[pos(&a, 5.0, 6.0)]).unwrap();
        save_view_layout(&c, &w, "graph", &[pos(&a, 99.0, 98.0)]).unwrap(); // replaces
        assert_eq!(list_view_layout(&c, &w, "graph").unwrap(), vec![pos(&a, 99.0, 98.0), pos(&b, 1.0, 2.0)]);
        assert_eq!(list_view_layout(&c, &w, "family").unwrap(), vec![pos(&a, 5.0, 6.0)]);
    }

    #[test]
    fn reset_deletes_only_that_view() {
        let (c, w) = setup();
        let a = entry(&c, &w, "Mira");
        save_view_layout(&c, &w, "graph", &[pos(&a, 1.0, 1.0)]).unwrap();
        save_view_layout(&c, &w, "family", &[pos(&a, 2.0, 2.0)]).unwrap();
        assert_eq!(reset_view_layout(&c, &w, "graph").unwrap(), 1);
        assert!(list_view_layout(&c, &w, "graph").unwrap().is_empty());
        assert_eq!(list_view_layout(&c, &w, "family").unwrap().len(), 1);
        assert_eq!(reset_view_layout(&c, &w, "graph").unwrap(), 0);
    }

    #[test]
    fn rejects_bad_numbers_views_and_batches_without_writing_anything() {
        let (c, w) = setup();
        let a = entry(&c, &w, "Mira");
        let b = entry(&c, &w, "Tobias");
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, MAX_COORD + 1.0, -MAX_COORD - 1.0] {
            assert!(err(save_view_layout(&c, &w, "graph", &[pos(&a, 1.0, 1.0), pos(&b, bad, 0.0)])).contains("between"));
            assert!(err(save_view_layout(&c, &w, "graph", &[pos(&a, 0.0, bad)])).contains("between"));
        }
        save_view_layout(&c, &w, "graph", &[pos(&a, MAX_COORD, -MAX_COORD)]).unwrap(); // the bounds themselves are fine
        reset_view_layout(&c, &w, "graph").unwrap();
        assert!(err(save_view_layout(&c, &w, "board", &[])).contains("view must be"));
        assert!(err(list_view_layout(&c, &w, "x")).contains("view must be"));
        assert!(err(reset_view_layout(&c, &w, "")).contains("view must be"));
        assert!(err(save_view_layout(&c, &w, "graph", &[pos(&a, 1.0, 1.0), pos(&a, 2.0, 2.0)])).contains("twice"));
        assert!(err(save_view_layout(&c, &w, "graph", &[pos(&a, 1.0, 1.0), pos("nope", 2.0, 2.0)])).contains("not found"));
        assert!(err(save_view_layout(&c, "nope", "graph", &[])).contains("not found"));
        assert!(list_view_layout(&c, &w, "graph").unwrap().is_empty(), "a rejected batch writes nothing");
    }

    #[test]
    fn batch_size_is_bounded() {
        let (c, w) = setup();
        let many: Vec<NodePosition> = (0..=MAX_BATCH).map(|i| pos(&format!("k{i}"), 0.0, 0.0)).collect();
        assert!(err(save_view_layout(&c, &w, "graph", &many)).contains("At most"));
    }

    #[test]
    fn entries_of_another_world_cannot_be_positioned() {
        let (c, w) = setup();
        c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
        let foreign = entry(&c, "w2", "Elsewhere");
        assert!(err(save_view_layout(&c, &w, "graph", &[pos(&foreign, 1.0, 1.0)])).contains("not found"));
        assert!(list_view_layout(&c, "w2", "graph").unwrap().is_empty());
    }

    #[test]
    fn deleting_an_entry_or_a_world_removes_its_positions() {
        let (c, w) = setup();
        let a = create_entry(&c, &w, "character", "Mira").unwrap().summary.id;
        let b = create_entry(&c, &w, "character", "Tobias").unwrap().summary.id;
        save_view_layout(&c, &w, "graph", &[pos(&a, 1.0, 1.0), pos(&b, 2.0, 2.0)]).unwrap();
        save_view_layout(&c, &w, "family", &[pos(&a, 3.0, 3.0)]).unwrap();
        delete_entry(&c, &a).unwrap();
        assert_eq!(list_view_layout(&c, &w, "graph").unwrap(), vec![pos(&b, 2.0, 2.0)]);
        assert!(list_view_layout(&c, &w, "family").unwrap().is_empty());
        c.execute("DELETE FROM worlds WHERE id=?1", [&w]).unwrap();
        let n: i64 = c.query_row("SELECT count(*) FROM view_layouts", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }
}
