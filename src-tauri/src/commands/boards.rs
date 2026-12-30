//! Canvas boards (IDEA.md V1.5): a free-form board of sticky notes, entry cards and images with connectors.
//! Coordinates are in "board units" (one unit is one pixel at zoom 1), unbounded but kept within +-MAX_COORD.
//!
//! Deleting an entry or an image removes the board items that show it (and their connectors), see migration 0004.
//! Free-text colour values end up in CSS in the UI, so colours are a fixed list of names. Images are only ever
//! referenced by asset id from the asset store (never by path).
use super::chapters::double_option;
use crate::db::{new_id, now, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const MAX_COORD: f64 = 100_000.0;
pub const MIN_SIZE: f64 = 40.0;
pub const MAX_SIZE: f64 = 2000.0;
pub const MIN_ZOOM: f64 = 0.1;
pub const MAX_ZOOM: f64 = 4.0;
const MAX_NAME: usize = 200;
const MAX_TEXT: usize = 5000;
const MAX_LABEL: usize = 120;
const MAX_ITEMS: i64 = 2000;
const MAX_BATCH: usize = 1000;
pub const KINDS: &[&str] = &["note", "entry", "image"];
pub const DIRECTIONS: &[&str] = &["none", "forward", "back", "both"];
pub const COLORS: &[&str] = &["yellow", "green", "blue", "pink", "orange", "purple", "gray", "white"];

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BoardRecord {
    pub id: String,
    pub world_id: String,
    pub name: String,
    pub view_cx: f64,
    pub view_cy: f64,
    pub view_zoom: f64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BoardSummary {
    pub id: String,
    pub name: String,
    pub item_count: i64,
    pub link_count: i64,
    pub updated_at: String,
}

/// Omitted keys are unchanged. The view is saved as a whole (centre and zoom together).
#[derive(Debug, Deserialize, Default)]
pub struct BoardUpdate {
    pub name: Option<String>,
    pub view_cx: Option<f64>,
    pub view_cy: Option<f64>,
    pub view_zoom: Option<f64>,
}

/// An item with what the UI needs to draw it: for an entry card the entry's name, type and summary, for an image
/// the asset's alt text and size.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BoardItem {
    pub id: String,
    pub board_id: String,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub z: i64,
    pub pinned: bool,
    pub text: Option<String>,
    pub color: Option<String>,
    pub entry_id: Option<String>,
    pub entry_name: Option<String>,
    pub entry_type: Option<String>,
    pub entry_slug: Option<String>,
    pub entry_summary: Option<String>,
    pub asset_id: Option<String>,
    pub asset_alt: Option<String>,
    pub asset_width: Option<i64>,
    pub asset_height: Option<i64>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BoardLink {
    pub id: String,
    pub board_id: String,
    pub from_item_id: String,
    pub to_item_id: String,
    pub label: Option<String>,
    /// Arrowheads, read from the `from` item to the `to` item: "none", "forward" (at `to`), "back" (at `from`) or "both".
    pub direction: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BoardDetail {
    pub board: BoardRecord,
    /// In stacking order (back to front).
    pub items: Vec<BoardItem>,
    pub links: Vec<BoardLink>,
}

#[derive(Debug, Deserialize)]
pub struct BoardItemInput {
    /// "note", "entry" or "image".
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub text: Option<String>,
    pub color: Option<String>,
    pub entry_id: Option<String>,
    pub asset_id: Option<String>,
}

/// Omitted keys are unchanged; null clears text or colour. Kind, entry and image cannot change.
#[derive(Debug, Deserialize, Default)]
pub struct BoardItemUpdate {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub z: Option<i64>,
    pub pinned: Option<bool>,
    #[serde(default, deserialize_with = "double_option")]
    pub text: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub color: Option<Option<String>>,
}

/// A position change; a resize sends the new size too (both or neither is not required: each is optional).
#[derive(Debug, Deserialize, Clone)]
pub struct ItemMove {
    pub id: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub width: Option<f64>,
    #[serde(default)]
    pub height: Option<f64>,
}

/// An item as it was, to put back (undo of a delete, redo of a create): the same id and stacking order, and every
/// stored field. The entry or image must still exist, in this board's world.
#[derive(Debug, Deserialize, Clone)]
pub struct BoardItemRestore {
    pub id: String,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub z: i64,
    pub text: Option<String>,
    pub color: Option<String>,
    pub entry_id: Option<String>,
    pub asset_id: Option<String>,
    #[serde(default)]
    pub pinned: bool,
}

/// A connector as it was, to put back. Both ends must be on the board once the items of the same call are back.
#[derive(Debug, Deserialize, Clone)]
pub struct BoardLinkRestore {
    pub id: String,
    pub from_item_id: String,
    pub to_item_id: String,
    pub label: Option<String>,
    /// Omitted means "none".
    #[serde(default)]
    pub direction: Option<String>,
}

/// What `restore_items` put back, as the UI draws it (entry and image details joined in again).
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BoardRestored {
    pub items: Vec<BoardItem>,
    pub links: Vec<BoardLink>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct EntryBoardRef {
    pub id: String,
    pub name: String,
}

// ---------------------------------------------------------------
// Validation
// ---------------------------------------------------------------

fn clean_name(s: &str, what: &str, max: usize) -> DbResult<String> {
    let t = s.trim();
    if t.is_empty() {
        return Err(DbError::Invalid(format!("{what} can't be empty.")));
    }
    if t.chars().count() > max {
        return Err(DbError::Invalid(format!("{what} is too long (at most {max} characters).")));
    }
    if t.chars().any(char::is_control) {
        return Err(DbError::Invalid(format!("{what} can't contain control characters.")));
    }
    Ok(t.to_string())
}

/// Item text may be several lines (newlines and tabs allowed); other control characters are rejected.
fn clean_text(s: Option<String>) -> DbResult<Option<String>> {
    let Some(v) = s else { return Ok(None) };
    if v.chars().count() > MAX_TEXT {
        return Err(DbError::Invalid(format!("Text is too long (at most {MAX_TEXT} characters).")));
    }
    if v.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r')) {
        return Err(DbError::Invalid("Text can't contain control characters.".into()));
    }
    Ok(if v.trim().is_empty() { None } else { Some(v) })
}

fn clean_color(s: Option<String>) -> DbResult<Option<String>> {
    let Some(v) = s else { return Ok(None) };
    let t = v.trim().to_ascii_lowercase();
    if t.is_empty() {
        return Ok(None);
    }
    if COLORS.contains(&t.as_str()) {
        Ok(Some(t))
    } else {
        Err(DbError::Invalid(format!("Colour must be one of: {}.", COLORS.join(", "))))
    }
}

fn check_coord(v: f64, what: &str) -> DbResult<()> {
    if v.is_finite() && v.abs() <= MAX_COORD {
        Ok(())
    } else {
        Err(DbError::Invalid(format!("{what} must be a number between -{MAX_COORD} and {MAX_COORD}.")))
    }
}

fn check_size(v: f64, what: &str) -> DbResult<()> {
    if v.is_finite() && (MIN_SIZE..=MAX_SIZE).contains(&v) {
        Ok(())
    } else {
        Err(DbError::Invalid(format!("{what} must be between {MIN_SIZE} and {MAX_SIZE}.")))
    }
}

fn board_world(conn: &Connection, id: &str) -> DbResult<String> {
    conn.query_row("SELECT world_id FROM boards WHERE id=?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("board {id}")))
}

fn touch(conn: &Connection, board_id: &str) -> DbResult<()> {
    conn.execute("UPDATE boards SET updated_at=?1 WHERE id=?2", params![now(), board_id])?;
    Ok(())
}

// ---------------------------------------------------------------
// Boards
// ---------------------------------------------------------------

const BOARD_COLS: &str = "id, world_id, name, view_cx, view_cy, view_zoom, created_at, updated_at";

fn row_board(r: &rusqlite::Row) -> rusqlite::Result<BoardRecord> {
    Ok(BoardRecord {
        id: r.get(0)?,
        world_id: r.get(1)?,
        name: r.get(2)?,
        view_cx: r.get(3)?,
        view_cy: r.get(4)?,
        view_zoom: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

fn get_board_record(conn: &Connection, id: &str) -> DbResult<BoardRecord> {
    conn.query_row(&format!("SELECT {BOARD_COLS} FROM boards WHERE id=?1"), [id], row_board)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("board {id}")))
}

pub fn create_board(conn: &Connection, world_id: &str, name: &str) -> DbResult<BoardRecord> {
    let exists: i64 = conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    if exists == 0 {
        return Err(DbError::NotFound(format!("world {world_id}")));
    }
    let name = clean_name(name, "Board name", MAX_NAME)?;
    let (id, ts) = (new_id(), now());
    conn.execute(
        "INSERT INTO boards (id, world_id, name, created_at, updated_at) VALUES (?1,?2,?3,?4,?4)",
        params![id, world_id, name, ts],
    )?;
    get_board_record(conn, &id)
}

pub fn update_board(conn: &Connection, id: &str, u: BoardUpdate) -> DbResult<BoardRecord> {
    let cur = get_board_record(conn, id)?;
    let name = match u.name {
        Some(n) => clean_name(&n, "Board name", MAX_NAME)?,
        None => cur.name,
    };
    let (cx, cy, zoom) = (u.view_cx.unwrap_or(cur.view_cx), u.view_cy.unwrap_or(cur.view_cy), u.view_zoom.unwrap_or(cur.view_zoom));
    check_coord(cx, "View x")?;
    check_coord(cy, "View y")?;
    if !(zoom.is_finite() && (MIN_ZOOM..=MAX_ZOOM).contains(&zoom)) {
        return Err(DbError::Invalid(format!("Zoom must be between {MIN_ZOOM} and {MAX_ZOOM}.")));
    }
    conn.execute(
        "UPDATE boards SET name=?1, view_cx=?2, view_cy=?3, view_zoom=?4, updated_at=?5 WHERE id=?6",
        params![name, cx, cy, zoom, now(), id],
    )?;
    get_board_record(conn, id)
}

/// Deletes the board with its items and connectors. Entries and images themselves are untouched.
pub fn delete_board(conn: &Connection, id: &str) -> DbResult<()> {
    board_world(conn, id)?;
    conn.execute("DELETE FROM boards WHERE id=?1", [id])?;
    Ok(())
}

pub fn list_boards(conn: &Connection, world_id: &str) -> DbResult<Vec<BoardSummary>> {
    let mut st = conn.prepare(
        "SELECT b.id, b.name, (SELECT count(*) FROM board_items WHERE board_id=b.id),
                (SELECT count(*) FROM board_links WHERE board_id=b.id), b.updated_at
         FROM boards b WHERE b.world_id=?1 ORDER BY b.name COLLATE NOCASE, b.id",
    )?;
    let rows = st.query_map([world_id], |r| {
        Ok(BoardSummary { id: r.get(0)?, name: r.get(1)?, item_count: r.get(2)?, link_count: r.get(3)?, updated_at: r.get(4)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

const ITEM_SELECT: &str = "SELECT i.id, i.board_id, i.kind, i.x, i.y, i.width, i.height, i.z, i.text, i.color,
        i.entry_id, e.name, e.type, e.slug, e.summary, i.asset_id, a.alt_text, a.width, a.height, i.pinned
     FROM board_items i LEFT JOIN entries e ON e.id = i.entry_id LEFT JOIN assets a ON a.id = i.asset_id";

fn row_item(r: &rusqlite::Row) -> rusqlite::Result<BoardItem> {
    Ok(BoardItem {
        id: r.get(0)?,
        board_id: r.get(1)?,
        kind: r.get(2)?,
        x: r.get(3)?,
        y: r.get(4)?,
        width: r.get(5)?,
        height: r.get(6)?,
        z: r.get(7)?,
        text: r.get(8)?,
        color: r.get(9)?,
        entry_id: r.get(10)?,
        entry_name: r.get(11)?,
        entry_type: r.get(12)?,
        entry_slug: r.get(13)?,
        entry_summary: r.get(14)?,
        asset_id: r.get(15)?,
        asset_alt: r.get(16)?,
        asset_width: r.get(17)?,
        asset_height: r.get(18)?,
        pinned: r.get::<_, i64>(19)? != 0,
    })
}

fn get_item(conn: &Connection, id: &str) -> DbResult<BoardItem> {
    conn.query_row(&format!("{ITEM_SELECT} WHERE i.id=?1"), [id], row_item)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("board item {id}")))
}

pub fn get_board(conn: &Connection, id: &str) -> DbResult<BoardDetail> {
    let board = get_board_record(conn, id)?;
    let items = conn
        .prepare(&format!("{ITEM_SELECT} WHERE i.board_id=?1 ORDER BY i.z, i.rowid"))?
        .query_map([id], row_item)?
        .collect::<Result<_, _>>()?;
    let links = conn
        .prepare(&format!("SELECT {LINK_COLS} FROM board_links WHERE board_id=?1 ORDER BY rowid"))?
        .query_map([id], row_link)?
        .collect::<Result<_, _>>()?;
    Ok(BoardDetail { board, items, links })
}

// ---------------------------------------------------------------
// Items
// ---------------------------------------------------------------

pub fn create_item(conn: &Connection, board_id: &str, i: BoardItemInput) -> DbResult<BoardItem> {
    insert_item(conn, board_id, i, None)
}

/// The shared insert behind `create_item` and `restore_items`. With `restore` (an id and a stacking order) the item
/// keeps that id and z, and a note's colour is taken as given (null stays "default"); otherwise a new id is made, the
/// item goes to the front and a note starts yellow. Every other rule (kind, limits, same world, one card per entry)
/// is the same for both.
fn insert_item(conn: &Connection, board_id: &str, i: BoardItemInput, restore: Option<(&str, i64, bool)>) -> DbResult<BoardItem> {
    let world = board_world(conn, board_id)?;
    let kind = i.kind.trim().to_ascii_lowercase();
    if !KINDS.contains(&kind.as_str()) {
        return Err(DbError::Invalid(format!("Item kind must be one of: {}.", KINDS.join(", "))));
    }
    check_coord(i.x, "x")?;
    check_coord(i.y, "y")?;
    let count: i64 = conn.query_row("SELECT count(*) FROM board_items WHERE board_id=?1", [board_id], |r| r.get(0))?;
    if count >= MAX_ITEMS {
        return Err(DbError::Invalid(format!("A board can have at most {MAX_ITEMS} items.")));
    }
    let text = clean_text(i.text)?;
    let color = clean_color(i.color)?;
    if kind != "entry" && i.entry_id.is_some() {
        return Err(DbError::Invalid("Only an entry card can refer to an entry.".into()));
    }
    if kind != "image" && i.asset_id.is_some() {
        return Err(DbError::Invalid("Only an image can refer to an image file.".into()));
    }
    let (mut w, mut h) = match kind.as_str() {
        "note" => (200.0, 160.0),
        "entry" => (240.0, 120.0),
        _ => (240.0, 180.0),
    };
    match kind.as_str() {
        "entry" => {
            let Some(eid) = &i.entry_id else { return Err(DbError::Invalid("An entry card needs an entry.".into())) };
            let ew: String = conn
                .query_row("SELECT world_id FROM entries WHERE id=?1", [eid], |r| r.get(0))
                .optional()?
                .ok_or_else(|| DbError::NotFound(format!("entry {eid}")))?;
            if ew != world {
                return Err(DbError::Invalid("That entry belongs to a different world.".into()));
            }
            let dup: i64 = conn.query_row("SELECT count(*) FROM board_items WHERE board_id=?1 AND entry_id=?2", params![board_id, eid], |r| r.get(0))?;
            if dup > 0 {
                return Err(DbError::Invalid("That entry is already on this board.".into()));
            }
        }
        "image" => {
            let Some(aid) = &i.asset_id else { return Err(DbError::Invalid("An image item needs an image.".into())) };
            let (aw, mime, pw, ph): (String, String, Option<i64>, Option<i64>) = conn
                .query_row("SELECT world_id, mime_type, width, height FROM assets WHERE id=?1", [aid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .optional()?
                .ok_or_else(|| DbError::NotFound(format!("image {aid}")))?;
            if aw != world {
                return Err(DbError::Invalid("That image belongs to a different world.".into()));
            }
            if !mime.starts_with("image/") {
                return Err(DbError::Invalid("A board image must be an image file.".into()));
            }
            if let (Some(pw), Some(ph)) = (pw.filter(|v| *v > 0), ph.filter(|v| *v > 0)) {
                h = (w * ph as f64 / pw as f64).clamp(MIN_SIZE, MAX_SIZE);
                if h == MAX_SIZE || h == MIN_SIZE {
                    w = (h * pw as f64 / ph as f64).clamp(MIN_SIZE, MAX_SIZE);
                }
            }
        }
        _ => {}
    }
    if let Some(v) = i.width {
        check_size(v, "Width")?;
        w = v;
    }
    if let Some(v) = i.height {
        check_size(v, "Height")?;
        h = v;
    }
    let color = if restore.is_none() && kind == "note" && color.is_none() { Some("yellow".to_string()) } else { color };
    let (id, z, pinned) = match restore {
        Some((id, z, pinned)) => (id.to_string(), z, pinned),
        None => (new_id(), conn.query_row("SELECT coalesce(max(z), -1) + 1 FROM board_items WHERE board_id=?1", [board_id], |r| r.get(0))?, false),
    };
    let ts = now();
    conn.execute(
        "INSERT INTO board_items (id, board_id, kind, x, y, width, height, z, text, color, entry_id, asset_id, pinned, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?14)",
        params![id, board_id, kind, i.x, i.y, w, h, z, text, color, i.entry_id, i.asset_id, pinned, ts],
    )?;
    touch(conn, board_id)?;
    get_item(conn, &id)
}

fn pinned_err() -> DbError {
    DbError::Invalid("This item is pinned. Unpin it first.".into())
}

pub fn update_item(conn: &Connection, id: &str, u: BoardItemUpdate) -> DbResult<BoardItem> {
    let cur = get_item(conn, id)?;
    if cur.pinned && u.pinned != Some(false) && (u.x.is_some() || u.y.is_some() || u.width.is_some() || u.height.is_some()) {
        return Err(pinned_err());
    }
    let (x, y) = (u.x.unwrap_or(cur.x), u.y.unwrap_or(cur.y));
    let (w, h) = (u.width.unwrap_or(cur.width), u.height.unwrap_or(cur.height));
    check_coord(x, "x")?;
    check_coord(y, "y")?;
    check_size(w, "Width")?;
    check_size(h, "Height")?;
    let text = match u.text {
        Some(t) => clean_text(t)?,
        None => cur.text,
    };
    let color = match u.color {
        Some(c) => clean_color(c)?,
        None => cur.color,
    };
    let pinned = u.pinned.unwrap_or(cur.pinned);
    let z = u.z.unwrap_or(cur.z);
    if z.abs() > 1_000_000 {
        return Err(DbError::Invalid("Stacking order is out of range.".into()));
    }
    conn.execute(
        "UPDATE board_items SET x=?1, y=?2, width=?3, height=?4, z=?5, text=?6, color=?7, pinned=?8, updated_at=?9 WHERE id=?10",
        params![x, y, w, h, z, text, color, pinned, now(), id],
    )?;
    touch(conn, &cur.board_id)?;
    get_item(conn, id)
}

/// Moves (and optionally resizes) several items of one board in one transaction (a drag, a resize, or a keyboard
/// nudge flushed after a pause). All or nothing: one bad id, position or size rejects the whole batch.
pub fn move_items(conn: &Connection, board_id: &str, moves: &[ItemMove]) -> DbResult<Vec<String>> {
    board_world(conn, board_id)?;
    if moves.len() > MAX_BATCH {
        return Err(DbError::Invalid(format!("At most {MAX_BATCH} items can be moved at once.")));
    }
    for m in moves {
        check_coord(m.x, "x")?;
        check_coord(m.y, "y")?;
        if let Some(w) = m.width {
            check_size(w, "Width")?;
        }
        if let Some(h) = m.height {
            check_size(h, "Height")?;
        }
    }
    let tx = conn.unchecked_transaction()?;
    let ts = now();
    let mut skipped = Vec::new();
    let mut applied = 0;
    for m in moves {
        let pinned: Option<i64> = tx
            .query_row("SELECT pinned FROM board_items WHERE id=?1 AND board_id=?2", params![m.id, board_id], |r| r.get(0))
            .optional()?;
        match pinned {
            None => return Err(DbError::NotFound(format!("board item {} on this board", m.id))),
            Some(p) if p != 0 => {
                skipped.push(m.id.clone());
                continue;
            }
            Some(_) => {}
        }
        applied += 1;
        let n = tx.execute(
            "UPDATE board_items SET x=?1, y=?2, width=coalesce(?3, width), height=coalesce(?4, height), updated_at=?5
             WHERE id=?6 AND board_id=?7",
            params![m.x, m.y, m.width, m.height, ts, m.id, board_id],
        )?;
        if n == 0 {
            return Err(DbError::NotFound(format!("board item {} on this board", m.id)));
        }
    }
    if applied > 0 {
        touch(&tx, board_id)?;
    }
    tx.commit()?;
    Ok(skipped)
}

/// Deletes an item and the connectors attached to it.
pub fn delete_item(conn: &Connection, id: &str) -> DbResult<()> {
    let cur = get_item(conn, id)?;
    if cur.pinned {
        return Err(pinned_err());
    }
    conn.execute("DELETE FROM board_items WHERE id=?1", [id])?;
    touch(conn, &cur.board_id)?;
    Ok(())
}

/// Deletes several items of one board (and their connectors) in one transaction: all or nothing, so a group delete
/// never leaves half of the group behind. An id that is not on this board rejects the whole batch.
pub fn delete_items(conn: &Connection, board_id: &str, ids: &[String]) -> DbResult<Vec<String>> {
    board_world(conn, board_id)?;
    if ids.len() > MAX_BATCH {
        return Err(DbError::Invalid(format!("At most {MAX_BATCH} items can be deleted at once.")));
    }
    let tx = conn.unchecked_transaction()?;
    let mut skipped = Vec::new();
    let mut deleted = 0;
    for id in ids {
        let pinned: Option<i64> = tx
            .query_row("SELECT pinned FROM board_items WHERE id=?1 AND board_id=?2", params![id, board_id], |r| r.get(0))
            .optional()?;
        match pinned {
            None => return Err(DbError::NotFound(format!("board item {id} on this board"))),
            Some(p) if p != 0 => {
                skipped.push(id.clone());
                continue;
            }
            Some(_) => {}
        }
        deleted += 1;
        let n = tx.execute("DELETE FROM board_items WHERE id=?1 AND board_id=?2", params![id, board_id])?;
        if n == 0 {
            return Err(DbError::NotFound(format!("board item {id} on this board")));
        }
    }
    if deleted > 0 {
        touch(&tx, board_id)?;
    }
    tx.commit()?;
    Ok(skipped)
}

/// A layering change: all the way to the front or back, or one step past the nearest item that is not selected.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LayerOp {
    Front,
    Back,
    Forward,
    Backward,
}

/// An item's stacking order after a reorder.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct ItemZ {
    pub id: String,
    pub z: i64,
}

/// Restacks the board: moves the chosen items as `op` says (they keep their order relative to each other), then
/// renumbers every item's `z` as 0..n in stacking order, so values never drift toward the limit. Returns the items
/// whose `z` changed, back to front; nothing changed means no write. Pinned items can be reordered (a pin locks
/// position and size, not stacking).
pub fn reorder_items(conn: &Connection, board_id: &str, ids: &[String], op: LayerOp) -> DbResult<Vec<ItemZ>> {
    board_world(conn, board_id)?;
    if ids.len() > MAX_BATCH {
        return Err(DbError::Invalid(format!("At most {MAX_BATCH} items can be reordered at once.")));
    }
    if ids.is_empty() {
        return Err(DbError::Invalid("Select at least one item.".into()));
    }
    let tx = conn.unchecked_transaction()?;
    let current: Vec<(String, i64)> = tx
        .prepare("SELECT id, z FROM board_items WHERE board_id=?1 ORDER BY z, rowid")?
        .query_map([board_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for id in ids {
        if !current.iter().any(|(i, _)| i == id) {
            return Err(DbError::NotFound(format!("board item {id} on this board")));
        }
    }
    let chosen = |id: &str| ids.iter().any(|i| i == id);
    let mut order: Vec<&(String, i64)> = current.iter().collect();
    match op {
        LayerOp::Front => order.sort_by_key(|(id, _)| chosen(id)),
        LayerOp::Back => order.sort_by_key(|(id, _)| !chosen(id)),
        LayerOp::Forward => {
            for i in (0..order.len().saturating_sub(1)).rev() {
                if chosen(&order[i].0) && !chosen(&order[i + 1].0) {
                    order.swap(i, i + 1);
                }
            }
        }
        LayerOp::Backward => {
            for i in 1..order.len() {
                if chosen(&order[i].0) && !chosen(&order[i - 1].0) {
                    order.swap(i, i - 1);
                }
            }
        }
    }
    let mut changed = Vec::new();
    for (z, (id, old)) in order.iter().enumerate() {
        let z = z as i64;
        if *old != z {
            tx.execute("UPDATE board_items SET z=?1 WHERE id=?2", params![z, id])?;
            changed.push(ItemZ { id: id.clone(), z });
        }
    }
    if !changed.is_empty() {
        touch(&tx, board_id)?;
    }
    tx.commit()?;
    Ok(changed)
}

fn check_id(id: &str, what: &str) -> DbResult<()> {
    if !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        Ok(())
    } else {
        Err(DbError::Invalid(format!("{what} id is not valid.")))
    }
}

/// Puts items (and connectors) back with the ids, positions, sizes and stacking order they had: the undo of a delete
/// and the redo of a create. Everything goes through the same checks as a new item or connector, in one transaction
/// (all or nothing), and an id that is already in use is refused, so a stale undo cannot overwrite anything.
pub fn restore_items(conn: &Connection, board_id: &str, items: &[BoardItemRestore], links: &[BoardLinkRestore]) -> DbResult<BoardRestored> {
    board_world(conn, board_id)?;
    if items.len() > MAX_BATCH || links.len() > MAX_BATCH {
        return Err(DbError::Invalid(format!("At most {MAX_BATCH} items or connectors can be restored at once.")));
    }
    let tx = conn.unchecked_transaction()?;
    let mut done = BoardRestored { items: Vec::new(), links: Vec::new() };
    for i in items {
        check_id(&i.id, "Item")?;
        check_size(i.width, "Width")?;
        check_size(i.height, "Height")?;
        if i.z.abs() > 1_000_000 {
            return Err(DbError::Invalid("Stacking order is out of range.".into()));
        }
        let used: i64 = tx.query_row("SELECT count(*) FROM board_items WHERE id=?1", [&i.id], |r| r.get(0))?;
        if used > 0 {
            return Err(DbError::Invalid("That item already exists.".into()));
        }
        let input = BoardItemInput {
            kind: i.kind.clone(),
            x: i.x,
            y: i.y,
            width: Some(i.width),
            height: Some(i.height),
            text: i.text.clone(),
            color: i.color.clone(),
            entry_id: i.entry_id.clone(),
            asset_id: i.asset_id.clone(),
        };
        done.items.push(insert_item(&tx, board_id, input, Some((&i.id, i.z, i.pinned)))?);
    }
    for l in links {
        check_id(&l.id, "Connector")?;
        let used: i64 = tx.query_row("SELECT count(*) FROM board_links WHERE id=?1", [&l.id], |r| r.get(0))?;
        if used > 0 {
            return Err(DbError::Invalid("That connector already exists.".into()));
        }
        done.links.push(insert_link(&tx, board_id, Some(&l.id), &l.from_item_id, &l.to_item_id, l.label.clone(), l.direction.as_deref())?);
    }
    tx.commit()?;
    Ok(done)
}

// ---------------------------------------------------------------
// Connectors
// ---------------------------------------------------------------

const LINK_COLS: &str = "id, board_id, from_item_id, to_item_id, label, direction";

fn row_link(r: &rusqlite::Row) -> rusqlite::Result<BoardLink> {
    Ok(BoardLink { id: r.get(0)?, board_id: r.get(1)?, from_item_id: r.get(2)?, to_item_id: r.get(3)?, label: r.get(4)?, direction: r.get(5)? })
}

fn get_link(conn: &Connection, id: &str) -> DbResult<BoardLink> {
    conn.query_row(&format!("SELECT {LINK_COLS} FROM board_links WHERE id=?1"), [id], row_link)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("connector {id}")))
}

/// A direction name, or "none" when it is omitted or blank. Anything else outside the list is refused.
fn clean_direction(d: Option<&str>) -> DbResult<String> {
    let t = d.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).unwrap_or_else(|| "none".into());
    if DIRECTIONS.contains(&t.as_str()) {
        Ok(t)
    } else {
        Err(DbError::Invalid(format!("Arrowheads must be one of: {}.", DIRECTIONS.join(", "))))
    }
}

/// A plain connector (no arrowheads); the command goes through `create_link_with_direction`.
#[cfg(test)]
pub fn create_link(conn: &Connection, board_id: &str, from: &str, to: &str, label: Option<String>) -> DbResult<BoardLink> {
    insert_link(conn, board_id, None, from, to, label, None)
}

/// Like `create_link`, with the arrowheads chosen at creation (omitted means none).
pub fn create_link_with_direction(conn: &Connection, board_id: &str, from: &str, to: &str, label: Option<String>, direction: Option<String>) -> DbResult<BoardLink> {
    insert_link(conn, board_id, None, from, to, label, direction.as_deref())
}

/// The shared insert behind `create_link` and `restore_items` (which passes the id the connector had).
fn insert_link(conn: &Connection, board_id: &str, restore_id: Option<&str>, from: &str, to: &str, label: Option<String>, direction: Option<&str>) -> DbResult<BoardLink> {
    board_world(conn, board_id)?;
    let direction = clean_direction(direction)?;
    if from == to {
        return Err(DbError::Invalid("An item can't be connected to itself.".into()));
    }
    for id in [from, to] {
        let ok: i64 = conn.query_row("SELECT count(*) FROM board_items WHERE id=?1 AND board_id=?2", params![id, board_id], |r| r.get(0))?;
        if ok == 0 {
            return Err(DbError::Invalid("Both items must be on this board.".into()));
        }
    }
    let dup: i64 = conn.query_row(
        "SELECT count(*) FROM board_links WHERE (from_item_id=?1 AND to_item_id=?2) OR (from_item_id=?2 AND to_item_id=?1)",
        params![from, to],
        |r| r.get(0),
    )?;
    if dup > 0 {
        return Err(DbError::Invalid("Those two items are already connected.".into()));
    }
    let label = match label {
        Some(l) if !l.trim().is_empty() => Some(clean_name(&l, "Label", MAX_LABEL)?),
        _ => None,
    };
    let id = restore_id.map(str::to_string).unwrap_or_else(new_id);
    conn.execute(
        "INSERT INTO board_links (id, board_id, from_item_id, to_item_id, label, direction, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![id, board_id, from, to, label, direction, now()],
    )?;
    touch(conn, board_id)?;
    get_link(conn, &id)
}

/// Sets a connector's arrowheads: "none", "forward" (towards its `to` item), "back" (towards `from`) or "both".
pub fn set_link_direction(conn: &Connection, id: &str, direction: &str) -> DbResult<BoardLink> {
    let cur = get_link(conn, id)?;
    let direction = clean_direction(Some(direction))?;
    conn.execute("UPDATE board_links SET direction=?1 WHERE id=?2", params![direction, id])?;
    touch(conn, &cur.board_id)?;
    get_link(conn, id)
}

/// Sets or clears (null or blank) a connector's label.
pub fn update_link_label(conn: &Connection, id: &str, label: Option<String>) -> DbResult<BoardLink> {
    let cur = get_link(conn, id)?;
    let label = match label {
        Some(l) if !l.trim().is_empty() => Some(clean_name(&l, "Label", MAX_LABEL)?),
        _ => None,
    };
    conn.execute("UPDATE board_links SET label=?1 WHERE id=?2", params![label, id])?;
    touch(conn, &cur.board_id)?;
    get_link(conn, id)
}

pub fn delete_link(conn: &Connection, id: &str) -> DbResult<()> {
    let cur = get_link(conn, id)?;
    conn.execute("DELETE FROM board_links WHERE id=?1", [id])?;
    touch(conn, &cur.board_id)?;
    Ok(())
}

/// Boards that show this entry as a card, by board name.
pub fn boards_for_entry(conn: &Connection, entry_id: &str) -> DbResult<Vec<EntryBoardRef>> {
    let mut st = conn.prepare(
        "SELECT DISTINCT b.id, b.name FROM board_items i JOIN boards b ON b.id=i.board_id
         WHERE i.entry_id=?1 ORDER BY b.name COLLATE NOCASE, b.id",
    )?;
    let rows = st.query_map([entry_id], |r| Ok(EntryBoardRef { id: r.get(0)?, name: r.get(1)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests;
