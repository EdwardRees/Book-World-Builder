//! 2D maps (IDEA.md 4.8): an optional image plus pins, regions (polygons) and paths, each optionally
//! linked to an entry. All coordinates are normalized 0..1. Free-text style values end up in SVG
//! attributes in the UI, so colours and icons are restricted to a fixed whitelist here.
use super::chapters::double_option;
use crate::db::{new_id, now, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

const MAX_LABEL: usize = 200;
const MAX_NOTE: usize = 1000;
const MAX_POINTS: usize = 5000;

pub const PATH_KINDS: &[&str] = &["road", "river", "border", "route", "other"];
pub const PIN_ICONS: &[&str] = &["pin", "city", "town", "castle", "tower", "ruin", "cave", "mountain", "port", "camp", "star", "flag"];
const COLOR_NAMES: &[&str] = &[
    "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink", "brown", "gray", "black", "white",
];

pub type Point = [f64; 2];

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct MapRecord {
    pub id: String,
    pub world_id: String,
    pub name: String,
    pub parent_map_id: Option<String>,
    pub entry_id: Option<String>,
    pub image_asset_id: Option<String>,
    pub scale_note: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct MapInput {
    pub name: String,
    pub image_asset_id: Option<String>,
    pub parent_map_id: Option<String>,
    pub entry_id: Option<String>,
    pub scale_note: Option<String>,
}

/// Omitted keys are unchanged; null clears a nullable field.
#[derive(Debug, Deserialize, Default)]
pub struct MapUpdate {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub image_asset_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub parent_map_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub entry_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub scale_note: Option<Option<String>>,
}

/// One row of the map list: enough to draw the tree and the counts.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct MapSummary {
    pub id: String,
    pub name: String,
    pub parent_map_id: Option<String>,
    pub entry_id: Option<String>,
    pub entry_name: Option<String>,
    pub image_asset_id: Option<String>,
    pub pin_count: i64,
    pub region_count: i64,
    pub path_count: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct MapPin {
    pub id: String,
    pub map_id: String,
    pub entry_id: Option<String>,
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub icon: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PinInput {
    pub label: String,
    pub x: f64,
    pub y: f64,
    pub icon: Option<String>,
    pub entry_id: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct PinUpdate {
    pub label: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    #[serde(default, deserialize_with = "double_option")]
    pub icon: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub entry_id: Option<Option<String>>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct MapRegion {
    pub id: String,
    pub map_id: String,
    pub entry_id: Option<String>,
    pub label: String,
    pub points: Vec<Point>,
    pub fill: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RegionInput {
    pub label: String,
    pub points: Vec<Point>,
    pub fill: Option<String>,
    pub entry_id: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct RegionUpdate {
    pub label: Option<String>,
    pub points: Option<Vec<Point>>,
    #[serde(default, deserialize_with = "double_option")]
    pub fill: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub entry_id: Option<Option<String>>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct MapPath {
    pub id: String,
    pub map_id: String,
    pub entry_id: Option<String>,
    pub label: Option<String>,
    pub kind: String,
    pub points: Vec<Point>,
    pub style: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PathInput {
    pub label: Option<String>,
    pub kind: String,
    pub points: Vec<Point>,
    pub style: Option<String>,
    pub entry_id: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct PathUpdate {
    #[serde(default, deserialize_with = "double_option")]
    pub label: Option<Option<String>>,
    pub kind: Option<String>,
    pub points: Option<Vec<Point>>,
    #[serde(default, deserialize_with = "double_option")]
    pub style: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub entry_id: Option<Option<String>>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct MapDetail {
    pub map: MapRecord,
    pub pins: Vec<MapPin>,
    pub regions: Vec<MapRegion>,
    pub paths: Vec<MapPath>,
}

/// Where an entry shows up on a map (a pin, region or path), with a representative location.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct EntryMapItem {
    pub map_id: String,
    pub map_name: String,
    /// "pin", "region" or "path".
    pub kind: String,
    pub item_id: String,
    pub label: Option<String>,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct EntryMapRef {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize, Clone, PartialEq, Default)]
pub struct EntryMaps {
    /// Maps attached to the entry (`maps.entry_id`).
    pub maps: Vec<EntryMapRef>,
    pub items: Vec<EntryMapItem>,
}

// ---------------------------------------------------------------
// Validation helpers
// ---------------------------------------------------------------

fn clean_text(s: &str, what: &str, max: usize, required: bool) -> DbResult<Option<String>> {
    let t = s.trim();
    if t.is_empty() {
        return if required { Err(DbError::Invalid(format!("{what} can't be empty."))) } else { Ok(None) };
    }
    if t.chars().count() > max {
        return Err(DbError::Invalid(format!("{what} is too long (at most {max} characters).")));
    }
    if t.chars().any(char::is_control) {
        return Err(DbError::Invalid(format!("{what} can't contain control characters.")));
    }
    Ok(Some(t.to_string()))
}

fn clean_required(s: &str, what: &str, max: usize) -> DbResult<String> {
    Ok(clean_text(s, what, max, true)?.unwrap_or_default())
}

fn clean_optional(s: Option<String>, what: &str, max: usize) -> DbResult<Option<String>> {
    match s {
        Some(v) => clean_text(&v, what, max, false),
        None => Ok(None),
    }
}

/// Accepts `#rgb`, `#rrggbb` or one of a few colour names (case-insensitive); returns the lowercase form.
fn clean_color(s: Option<String>, what: &str) -> DbResult<Option<String>> {
    let Some(v) = s else { return Ok(None) };
    let t = v.trim().to_ascii_lowercase();
    if t.is_empty() {
        return Ok(None);
    }
    let hex = t.strip_prefix('#').is_some_and(|h| (h.len() == 3 || h.len() == 6) && h.chars().all(|c| c.is_ascii_hexdigit()));
    if hex || COLOR_NAMES.contains(&t.as_str()) {
        Ok(Some(t))
    } else {
        Err(DbError::Invalid(format!("{what} must be a colour like #aa3366 or a name such as red, blue or green.")))
    }
}

fn clean_icon(s: Option<String>) -> DbResult<Option<String>> {
    let Some(v) = s else { return Ok(None) };
    let t = v.trim().to_ascii_lowercase();
    if t.is_empty() {
        return Ok(None);
    }
    if PIN_ICONS.contains(&t.as_str()) {
        Ok(Some(t))
    } else {
        Err(DbError::Invalid(format!("Unknown pin icon '{t}'. Use one of: {}.", PIN_ICONS.join(", "))))
    }
}

fn check_unit(v: f64, what: &str) -> DbResult<()> {
    if v.is_finite() && (0.0..=1.0).contains(&v) {
        Ok(())
    } else {
        Err(DbError::Invalid(format!("{what} must be between 0 and 1.")))
    }
}

fn check_points(points: &[Point], min: usize, what: &str) -> DbResult<()> {
    if points.len() < min {
        return Err(DbError::Invalid(format!("A {what} needs at least {min} points.")));
    }
    if points.len() > MAX_POINTS {
        return Err(DbError::Invalid(format!("A {what} can have at most {MAX_POINTS} points.")));
    }
    for (i, p) in points.iter().enumerate() {
        check_unit(p[0], &format!("Point {} x", i + 1))?;
        check_unit(p[1], &format!("Point {} y", i + 1))?;
    }
    Ok(())
}

fn check_kind(kind: &str) -> DbResult<String> {
    let k = kind.trim().to_ascii_lowercase();
    if PATH_KINDS.contains(&k.as_str()) {
        Ok(k)
    } else {
        Err(DbError::Invalid(format!("Path kind must be one of: {}.", PATH_KINDS.join(", "))))
    }
}

fn points_json(points: &[Point]) -> DbResult<String> {
    Ok(serde_json::to_string(points)?)
}

fn parse_points(s: &str) -> Vec<Point> {
    serde_json::from_str(s).unwrap_or_default()
}

fn map_world(conn: &Connection, id: &str) -> DbResult<String> {
    conn.query_row("SELECT world_id FROM maps WHERE id=?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("map {id}")))
}

/// An entry id must exist in the world; `place_only` additionally requires a place.
fn check_entry(conn: &Connection, world_id: &str, entry_id: &Option<String>, place_only: bool) -> DbResult<()> {
    let Some(id) = entry_id else { return Ok(()) };
    let (w, t): (String, String) = conn
        .query_row("SELECT world_id, type FROM entries WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("entry {id}")))?;
    if w != world_id {
        return Err(DbError::Invalid("That entry belongs to a different world.".into()));
    }
    if place_only && t != "place" {
        return Err(DbError::Invalid("A map can only be attached to a place entry.".into()));
    }
    Ok(())
}

fn check_asset(conn: &Connection, world_id: &str, asset_id: &Option<String>) -> DbResult<()> {
    let Some(id) = asset_id else { return Ok(()) };
    let (w, mime): (String, String) = conn
        .query_row("SELECT world_id, mime_type FROM assets WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("image {id}")))?;
    if w != world_id {
        return Err(DbError::Invalid("That image belongs to a different world.".into()));
    }
    if !mime.starts_with("image/") {
        return Err(DbError::Invalid("A map image must be an image file.".into()));
    }
    Ok(())
}

/// Rejects a parent from another world, the map itself, or any descendant of it (which would form a cycle).
fn check_parent(conn: &Connection, world_id: &str, map_id: Option<&str>, parent: &Option<String>) -> DbResult<()> {
    let Some(pid) = parent else { return Ok(()) };
    if map_world(conn, pid)? != world_id {
        return Err(DbError::Invalid("The parent map belongs to a different world.".into()));
    }
    let Some(me) = map_id else { return Ok(()) };
    let mut cur = Some(pid.clone());
    let mut hops = 0;
    while let Some(c) = cur {
        if c == me {
            return Err(DbError::Invalid("A map can't be placed inside itself or one of its own sub-maps.".into()));
        }
        hops += 1;
        if hops > 10_000 {
            return Err(DbError::Invalid("The map hierarchy is too deep.".into()));
        }
        cur = conn.query_row("SELECT parent_map_id FROM maps WHERE id=?1", [&c], |r| r.get::<_, Option<String>>(0)).optional()?.flatten();
    }
    Ok(())
}

// ---------------------------------------------------------------
// Maps
// ---------------------------------------------------------------

const MAP_COLS: &str = "id, world_id, name, parent_map_id, entry_id, image_asset_id, scale_note, created_at, updated_at";

fn row_map(r: &rusqlite::Row) -> rusqlite::Result<MapRecord> {
    Ok(MapRecord {
        id: r.get(0)?,
        world_id: r.get(1)?,
        name: r.get(2)?,
        parent_map_id: r.get(3)?,
        entry_id: r.get(4)?,
        image_asset_id: r.get(5)?,
        scale_note: r.get(6)?,
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
    })
}

fn get_map_record(conn: &Connection, id: &str) -> DbResult<MapRecord> {
    conn.query_row(&format!("SELECT {MAP_COLS} FROM maps WHERE id=?1"), [id], row_map)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("map {id}")))
}

pub fn create_map(conn: &Connection, world_id: &str, i: MapInput) -> DbResult<MapRecord> {
    let exists: i64 = conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    if exists == 0 {
        return Err(DbError::NotFound(format!("world {world_id}")));
    }
    let name = clean_required(&i.name, "Map name", MAX_LABEL)?;
    let scale = clean_optional(i.scale_note, "Scale note", MAX_NOTE)?;
    check_asset(conn, world_id, &i.image_asset_id)?;
    check_parent(conn, world_id, None, &i.parent_map_id)?;
    check_entry(conn, world_id, &i.entry_id, true)?;
    let (id, ts) = (new_id(), now());
    conn.execute(
        "INSERT INTO maps (id, world_id, name, parent_map_id, entry_id, image_asset_id, scale_note, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8)",
        params![id, world_id, name, i.parent_map_id, i.entry_id, i.image_asset_id, scale, ts],
    )?;
    get_map_record(conn, &id)
}

pub fn update_map(conn: &Connection, id: &str, u: MapUpdate) -> DbResult<MapRecord> {
    let cur = get_map_record(conn, id)?;
    let name = match u.name {
        Some(n) => clean_required(&n, "Map name", MAX_LABEL)?,
        None => cur.name,
    };
    let image = u.image_asset_id.unwrap_or(cur.image_asset_id);
    let parent = u.parent_map_id.unwrap_or(cur.parent_map_id);
    let entry = u.entry_id.unwrap_or(cur.entry_id);
    let scale = match u.scale_note {
        Some(v) => clean_optional(v, "Scale note", MAX_NOTE)?,
        None => cur.scale_note,
    };
    check_asset(conn, &cur.world_id, &image)?;
    check_parent(conn, &cur.world_id, Some(id), &parent)?;
    check_entry(conn, &cur.world_id, &entry, true)?;
    conn.execute(
        "UPDATE maps SET name=?1, parent_map_id=?2, entry_id=?3, image_asset_id=?4, scale_note=?5, updated_at=?6 WHERE id=?7",
        params![name, parent, entry, image, scale, now(), id],
    )?;
    get_map_record(conn, id)
}

/// Deletes the map with its pins, regions and paths. Sub-maps are kept and become top-level maps.
pub fn delete_map(conn: &Connection, id: &str) -> DbResult<()> {
    map_world(conn, id)?;
    conn.execute("DELETE FROM maps WHERE id=?1", [id])?;
    Ok(())
}

pub fn list_maps(conn: &Connection, world_id: &str) -> DbResult<Vec<MapSummary>> {
    let mut st = conn.prepare(
        "SELECT m.id, m.name, m.parent_map_id, m.entry_id, e.name, m.image_asset_id,
                (SELECT count(*) FROM map_pins WHERE map_id=m.id),
                (SELECT count(*) FROM map_regions WHERE map_id=m.id),
                (SELECT count(*) FROM map_paths WHERE map_id=m.id)
         FROM maps m LEFT JOIN entries e ON e.id = m.entry_id
         WHERE m.world_id=?1 ORDER BY m.name COLLATE NOCASE, m.id",
    )?;
    let rows = st.query_map([world_id], |r| {
        Ok(MapSummary {
            id: r.get(0)?,
            name: r.get(1)?,
            parent_map_id: r.get(2)?,
            entry_id: r.get(3)?,
            entry_name: r.get(4)?,
            image_asset_id: r.get(5)?,
            pin_count: r.get(6)?,
            region_count: r.get(7)?,
            path_count: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get_map(conn: &Connection, id: &str) -> DbResult<MapDetail> {
    let map = get_map_record(conn, id)?;
    let pins = conn
        .prepare("SELECT id, map_id, entry_id, label, x, y, icon FROM map_pins WHERE map_id=?1 ORDER BY rowid")?
        .query_map([id], row_pin)?
        .collect::<Result<_, _>>()?;
    let regions = conn
        .prepare("SELECT id, map_id, entry_id, label, points, fill FROM map_regions WHERE map_id=?1 ORDER BY rowid")?
        .query_map([id], row_region)?
        .collect::<Result<_, _>>()?;
    let paths = conn
        .prepare("SELECT id, map_id, entry_id, label, kind, points, style FROM map_paths WHERE map_id=?1 ORDER BY rowid")?
        .query_map([id], row_path)?
        .collect::<Result<_, _>>()?;
    Ok(MapDetail { map, pins, regions, paths })
}

// ---------------------------------------------------------------
// Pins
// ---------------------------------------------------------------

const PIN_SELECT: &str = "SELECT id, map_id, entry_id, label, x, y, icon FROM map_pins WHERE id=?1";

fn row_pin(r: &rusqlite::Row) -> rusqlite::Result<MapPin> {
    Ok(MapPin { id: r.get(0)?, map_id: r.get(1)?, entry_id: r.get(2)?, label: r.get(3)?, x: r.get(4)?, y: r.get(5)?, icon: r.get(6)? })
}

fn get_pin(conn: &Connection, id: &str) -> DbResult<MapPin> {
    conn.query_row(PIN_SELECT, [id], row_pin).optional()?.ok_or_else(|| DbError::NotFound(format!("pin {id}")))
}

pub fn create_pin(conn: &Connection, map_id: &str, i: PinInput) -> DbResult<MapPin> {
    let world = map_world(conn, map_id)?;
    let label = clean_required(&i.label, "Pin label", MAX_LABEL)?;
    check_unit(i.x, "x")?;
    check_unit(i.y, "y")?;
    let icon = clean_icon(i.icon)?;
    check_entry(conn, &world, &i.entry_id, false)?;
    let id = new_id();
    conn.execute(
        "INSERT INTO map_pins (id, map_id, entry_id, label, x, y, icon) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![id, map_id, i.entry_id, label, i.x, i.y, icon],
    )?;
    get_pin(conn, &id)
}

pub fn update_pin(conn: &Connection, id: &str, u: PinUpdate) -> DbResult<MapPin> {
    let cur = get_pin(conn, id)?;
    let world = map_world(conn, &cur.map_id)?;
    let label = match u.label {
        Some(l) => clean_required(&l, "Pin label", MAX_LABEL)?,
        None => cur.label,
    };
    let (x, y) = (u.x.unwrap_or(cur.x), u.y.unwrap_or(cur.y));
    check_unit(x, "x")?;
    check_unit(y, "y")?;
    let icon = match u.icon {
        Some(v) => clean_icon(v)?,
        None => cur.icon,
    };
    let entry = u.entry_id.unwrap_or(cur.entry_id);
    check_entry(conn, &world, &entry, false)?;
    conn.execute(
        "UPDATE map_pins SET entry_id=?1, label=?2, x=?3, y=?4, icon=?5 WHERE id=?6",
        params![entry, label, x, y, icon, id],
    )?;
    get_pin(conn, id)
}

pub fn delete_pin(conn: &Connection, id: &str) -> DbResult<()> {
    get_pin(conn, id)?;
    conn.execute("DELETE FROM map_pins WHERE id=?1", [id])?;
    Ok(())
}

// ---------------------------------------------------------------
// Regions
// ---------------------------------------------------------------

const REGION_SELECT: &str = "SELECT id, map_id, entry_id, label, points, fill FROM map_regions WHERE id=?1";

fn row_region(r: &rusqlite::Row) -> rusqlite::Result<MapRegion> {
    Ok(MapRegion {
        id: r.get(0)?,
        map_id: r.get(1)?,
        entry_id: r.get(2)?,
        label: r.get(3)?,
        points: parse_points(&r.get::<_, String>(4)?),
        fill: r.get(5)?,
    })
}

fn get_region(conn: &Connection, id: &str) -> DbResult<MapRegion> {
    conn.query_row(REGION_SELECT, [id], row_region).optional()?.ok_or_else(|| DbError::NotFound(format!("region {id}")))
}

pub fn create_region(conn: &Connection, map_id: &str, i: RegionInput) -> DbResult<MapRegion> {
    let world = map_world(conn, map_id)?;
    let label = clean_required(&i.label, "Region label", MAX_LABEL)?;
    check_points(&i.points, 3, "region")?;
    let fill = clean_color(i.fill, "Fill")?;
    check_entry(conn, &world, &i.entry_id, false)?;
    let id = new_id();
    conn.execute(
        "INSERT INTO map_regions (id, map_id, entry_id, label, points, fill) VALUES (?1,?2,?3,?4,?5,?6)",
        params![id, map_id, i.entry_id, label, points_json(&i.points)?, fill],
    )?;
    get_region(conn, &id)
}

pub fn update_region(conn: &Connection, id: &str, u: RegionUpdate) -> DbResult<MapRegion> {
    let cur = get_region(conn, id)?;
    let world = map_world(conn, &cur.map_id)?;
    let label = match u.label {
        Some(l) => clean_required(&l, "Region label", MAX_LABEL)?,
        None => cur.label,
    };
    let points = u.points.unwrap_or(cur.points);
    check_points(&points, 3, "region")?;
    let fill = match u.fill {
        Some(v) => clean_color(v, "Fill")?,
        None => cur.fill,
    };
    let entry = u.entry_id.unwrap_or(cur.entry_id);
    check_entry(conn, &world, &entry, false)?;
    conn.execute(
        "UPDATE map_regions SET entry_id=?1, label=?2, points=?3, fill=?4 WHERE id=?5",
        params![entry, label, points_json(&points)?, fill, id],
    )?;
    get_region(conn, id)
}

pub fn delete_region(conn: &Connection, id: &str) -> DbResult<()> {
    get_region(conn, id)?;
    conn.execute("DELETE FROM map_regions WHERE id=?1", [id])?;
    Ok(())
}

// ---------------------------------------------------------------
// Paths
// ---------------------------------------------------------------

const PATH_SELECT: &str = "SELECT id, map_id, entry_id, label, kind, points, style FROM map_paths WHERE id=?1";

fn row_path(r: &rusqlite::Row) -> rusqlite::Result<MapPath> {
    Ok(MapPath {
        id: r.get(0)?,
        map_id: r.get(1)?,
        entry_id: r.get(2)?,
        label: r.get(3)?,
        kind: r.get(4)?,
        points: parse_points(&r.get::<_, String>(5)?),
        style: r.get(6)?,
    })
}

fn get_path(conn: &Connection, id: &str) -> DbResult<MapPath> {
    conn.query_row(PATH_SELECT, [id], row_path).optional()?.ok_or_else(|| DbError::NotFound(format!("path {id}")))
}

pub fn create_path(conn: &Connection, map_id: &str, i: PathInput) -> DbResult<MapPath> {
    let world = map_world(conn, map_id)?;
    let label = clean_optional(i.label, "Path label", MAX_LABEL)?;
    let kind = check_kind(&i.kind)?;
    check_points(&i.points, 2, "path")?;
    let style = clean_color(i.style, "Style")?;
    check_entry(conn, &world, &i.entry_id, false)?;
    let id = new_id();
    conn.execute(
        "INSERT INTO map_paths (id, map_id, entry_id, label, kind, points, style) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![id, map_id, i.entry_id, label, kind, points_json(&i.points)?, style],
    )?;
    get_path(conn, &id)
}

pub fn update_path(conn: &Connection, id: &str, u: PathUpdate) -> DbResult<MapPath> {
    let cur = get_path(conn, id)?;
    let world = map_world(conn, &cur.map_id)?;
    let label = match u.label {
        Some(v) => clean_optional(v, "Path label", MAX_LABEL)?,
        None => cur.label,
    };
    let kind = match u.kind {
        Some(k) => check_kind(&k)?,
        None => cur.kind,
    };
    let points = u.points.unwrap_or(cur.points);
    check_points(&points, 2, "path")?;
    let style = match u.style {
        Some(v) => clean_color(v, "Style")?,
        None => cur.style,
    };
    let entry = u.entry_id.unwrap_or(cur.entry_id);
    check_entry(conn, &world, &entry, false)?;
    conn.execute(
        "UPDATE map_paths SET entry_id=?1, label=?2, kind=?3, points=?4, style=?5 WHERE id=?6",
        params![entry, label, kind, points_json(&points)?, style, id],
    )?;
    get_path(conn, id)
}

pub fn delete_path(conn: &Connection, id: &str) -> DbResult<()> {
    get_path(conn, id)?;
    conn.execute("DELETE FROM map_paths WHERE id=?1", [id])?;
    Ok(())
}

// ---------------------------------------------------------------
// Maps for an entry
// ---------------------------------------------------------------

fn mean(points: &[Point]) -> (f64, f64) {
    if points.is_empty() {
        return (0.5, 0.5);
    }
    let n = points.len() as f64;
    (points.iter().map(|p| p[0]).sum::<f64>() / n, points.iter().map(|p| p[1]).sum::<f64>() / n)
}

/// Maps attached to the entry plus every pin, region and path that links to it. Regions and paths
/// report the average of their points as the location.
pub fn maps_for_entry(conn: &Connection, entry_id: &str) -> DbResult<EntryMaps> {
    let exists: i64 = conn.query_row("SELECT count(*) FROM entries WHERE id=?1", [entry_id], |r| r.get(0))?;
    if exists == 0 {
        return Err(DbError::NotFound(format!("entry {entry_id}")));
    }
    let maps = conn
        .prepare("SELECT id, name FROM maps WHERE entry_id=?1 ORDER BY name COLLATE NOCASE, id")?
        .query_map([entry_id], |r| Ok(EntryMapRef { id: r.get(0)?, name: r.get(1)? }))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut items = Vec::new();
    let mut st = conn.prepare(
        "SELECT p.map_id, m.name, p.id, p.label, p.x, p.y FROM map_pins p JOIN maps m ON m.id=p.map_id
         WHERE p.entry_id=?1 ORDER BY m.name COLLATE NOCASE, p.rowid",
    )?;
    for row in st.query_map([entry_id], |r| {
        Ok(EntryMapItem {
            map_id: r.get(0)?, map_name: r.get(1)?, kind: "pin".into(), item_id: r.get(2)?, label: r.get(3)?, x: r.get(4)?, y: r.get(5)?,
        })
    })? {
        items.push(row?);
    }
    let mut st = conn.prepare(
        "SELECT g.map_id, m.name, g.id, g.label, g.points FROM map_regions g JOIN maps m ON m.id=g.map_id
         WHERE g.entry_id=?1 ORDER BY m.name COLLATE NOCASE, g.rowid",
    )?;
    for row in st.query_map([entry_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, String>(4)?))
    })? {
        let (map_id, map_name, item_id, label, pts) = row?;
        let (x, y) = mean(&parse_points(&pts));
        items.push(EntryMapItem { map_id, map_name, kind: "region".into(), item_id, label, x, y });
    }
    let mut st = conn.prepare(
        "SELECT g.map_id, m.name, g.id, g.label, g.points FROM map_paths g JOIN maps m ON m.id=g.map_id
         WHERE g.entry_id=?1 ORDER BY m.name COLLATE NOCASE, g.rowid",
    )?;
    for row in st.query_map([entry_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, String>(4)?))
    })? {
        let (map_id, map_name, item_id, label, pts) = row?;
        let (x, y) = mean(&parse_points(&pts));
        items.push(EntryMapItem { map_id, map_name, kind: "path".into(), item_id, label, x, y });
    }
    Ok(EntryMaps { maps, items })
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

    fn asset(c: &Connection, world: &str, mime: &str) -> String {
        let id = new_id();
        c.execute(
            "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, width, height, created_at)
             VALUES (?1,?2,?3,'m.png',?4,1,?1,100,50,'t')",
            params![id, world, format!("assets/{id}.png"), mime],
        )
        .unwrap();
        id
    }

    fn mk(c: &Connection, w: &str, name: &str) -> MapRecord {
        create_map(c, w, MapInput { name: name.into(), image_asset_id: None, parent_map_id: None, entry_id: None, scale_note: None }).unwrap()
    }

    fn pin(label: &str, x: f64, y: f64) -> PinInput {
        PinInput { label: label.into(), x, y, icon: None, entry_id: None }
    }

    fn tri() -> Vec<Point> {
        vec![[0.1, 0.1], [0.9, 0.1], [0.5, 0.9]]
    }

    fn invalid<T: std::fmt::Debug>(r: DbResult<T>) -> String {
        match r {
            Err(DbError::Invalid(m)) => m,
            other => panic!("expected Invalid, got {other:?}"),
        }
    }

    #[test]
    fn map_crud_with_validation() {
        let (c, w) = setup();
        let img = asset(&c, &w, "image/png");
        let place = create_entry(&c, &w, "place", "Saltmarsh").unwrap();
        let m = create_map(
            &c,
            &w,
            MapInput { name: "  World  ".into(), image_asset_id: Some(img.clone()), parent_map_id: None, entry_id: Some(place.summary.id.clone()), scale_note: Some(" 1 cm = 10 km ".into()) },
        )
        .unwrap();
        assert_eq!(m.name, "World");
        assert_eq!(m.scale_note.as_deref(), Some("1 cm = 10 km"));
        assert_eq!(m.image_asset_id.as_deref(), Some(img.as_str()));

        let u = update_map(&c, &m.id, MapUpdate { name: Some("Realm".into()), entry_id: Some(None), scale_note: Some(Some("  ".into())), ..Default::default() }).unwrap();
        assert_eq!((u.name.as_str(), u.entry_id.clone(), u.scale_note.clone()), ("Realm", None, None));
        assert_eq!(u.image_asset_id.as_deref(), Some(img.as_str()), "untouched fields are kept");
        let u = update_map(&c, &m.id, MapUpdate { image_asset_id: Some(None), ..Default::default() }).unwrap();
        assert_eq!(u.image_asset_id, None);

        assert!(invalid(create_map(&c, &w, MapInput { name: "  ".into(), image_asset_id: None, parent_map_id: None, entry_id: None, scale_note: None })).contains("empty"));
        assert!(invalid(update_map(&c, &m.id, MapUpdate { name: Some("x".repeat(201)), ..Default::default() })).contains("too long"));
        assert!(matches!(update_map(&c, "nope", MapUpdate::default()), Err(DbError::NotFound(_))));
        assert!(matches!(delete_map(&c, "nope"), Err(DbError::NotFound(_))));
    }

    #[test]
    fn map_links_must_be_in_the_same_world_and_places() {
        let (c, w) = setup();
        c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).ok();
        let other_world: Option<String> = c.query_row("SELECT id FROM worlds WHERE id='w2'", [], |r| r.get(0)).optional().unwrap();
        let w2 = other_world.expect("second world should insert");
        let foreign_img = asset(&c, &w2, "image/png");
        let foreign_place = create_entry(&c, &w2, "place", "Elsewhere").unwrap().summary.id;
        let foreign_map = mk(&c, &w2, "Far map").id;
        let ch = create_entry(&c, &w, "character", "Mara").unwrap().summary.id;
        let text = asset(&c, &w, "text/plain");

        let base = || MapInput { name: "M".into(), image_asset_id: None, parent_map_id: None, entry_id: None, scale_note: None };
        assert!(invalid(create_map(&c, &w, MapInput { image_asset_id: Some(foreign_img), ..base() })).contains("different world"));
        assert!(invalid(create_map(&c, &w, MapInput { image_asset_id: Some(text), ..base() })).contains("image"));
        assert!(invalid(create_map(&c, &w, MapInput { entry_id: Some(foreign_place), ..base() })).contains("different world"));
        assert!(invalid(create_map(&c, &w, MapInput { entry_id: Some(ch), ..base() })).contains("place"));
        assert!(invalid(create_map(&c, &w, MapInput { parent_map_id: Some(foreign_map), ..base() })).contains("different world"));
        assert!(matches!(create_map(&c, &w, MapInput { parent_map_id: Some("nope".into()), ..base() }), Err(DbError::NotFound(_))));
        assert!(matches!(create_map(&c, "nope", base()), Err(DbError::NotFound(_))));
    }

    #[test]
    fn parent_cycles_are_rejected() {
        let (c, w) = setup();
        let a = mk(&c, &w, "A");
        let b = create_map(&c, &w, MapInput { name: "B".into(), image_asset_id: None, parent_map_id: Some(a.id.clone()), entry_id: None, scale_note: None }).unwrap();
        let d = create_map(&c, &w, MapInput { name: "C".into(), image_asset_id: None, parent_map_id: Some(b.id.clone()), entry_id: None, scale_note: None }).unwrap();
        assert!(invalid(update_map(&c, &a.id, MapUpdate { parent_map_id: Some(Some(a.id.clone())), ..Default::default() })).contains("inside itself"));
        assert!(invalid(update_map(&c, &a.id, MapUpdate { parent_map_id: Some(Some(d.id.clone())), ..Default::default() })).contains("inside itself"));
        // re-parenting without a cycle works, and clearing works
        let ok = update_map(&c, &d.id, MapUpdate { parent_map_id: Some(Some(a.id.clone())), ..Default::default() }).unwrap();
        assert_eq!(ok.parent_map_id.as_deref(), Some(a.id.as_str()));
        assert_eq!(update_map(&c, &d.id, MapUpdate { parent_map_id: Some(None), ..Default::default() }).unwrap().parent_map_id, None);
    }

    #[test]
    fn pin_validation_and_update() {
        let (c, w) = setup();
        let m = mk(&c, &w, "M");
        let p = create_pin(&c, &m.id, PinInput { label: " Keep ".into(), x: 0.0, y: 1.0, icon: Some("Castle".into()), entry_id: None }).unwrap();
        assert_eq!((p.label.as_str(), p.x, p.y, p.icon.as_deref()), ("Keep", 0.0, 1.0, Some("castle")));
        for (x, y) in [(-0.01, 0.5), (0.5, 1.01), (f64::NAN, 0.5), (0.5, f64::INFINITY)] {
            assert!(invalid(create_pin(&c, &m.id, pin("bad", x, y))).contains("between 0 and 1"), "{x},{y}");
        }
        assert!(invalid(create_pin(&c, &m.id, pin(" ", 0.5, 0.5))).contains("empty"));
        assert!(invalid(create_pin(&c, &m.id, PinInput { icon: Some("<script>".into()), ..pin("x", 0.5, 0.5) })).contains("icon"));
        assert!(matches!(create_pin(&c, "nope", pin("x", 0.5, 0.5)), Err(DbError::NotFound(_))));

        let u = update_pin(&c, &p.id, PinUpdate { x: Some(0.25), icon: Some(None), ..Default::default() }).unwrap();
        assert_eq!((u.x, u.y, u.icon.clone(), u.label.as_str()), (0.25, 1.0, None, "Keep"));
        assert!(invalid(update_pin(&c, &p.id, PinUpdate { y: Some(2.0), ..Default::default() })).contains("between"));
        assert_eq!(get_pin(&c, &p.id).unwrap().y, 1.0, "a rejected update changes nothing");
        delete_pin(&c, &p.id).unwrap();
        assert!(matches!(delete_pin(&c, &p.id), Err(DbError::NotFound(_))));
    }

    #[test]
    fn region_and_path_validation() {
        let (c, w) = setup();
        let m = mk(&c, &w, "M");
        let r = create_region(&c, &m.id, RegionInput { label: "Marsh".into(), points: tri(), fill: Some("#AABBCC".into()), entry_id: None }).unwrap();
        assert_eq!((r.points.len(), r.fill.as_deref()), (3, Some("#aabbcc")));
        assert!(invalid(create_region(&c, &m.id, RegionInput { label: "x".into(), points: vec![[0.1, 0.1], [0.2, 0.2]], fill: None, entry_id: None })).contains("at least 3"));
        assert!(invalid(create_region(&c, &m.id, RegionInput { label: "x".into(), points: vec![[0.1, 0.1], [0.2, 0.2], [1.5, 0.3]], fill: None, entry_id: None })).contains("Point 3 x"));
        for bad in ["red;stroke:url(#x)", "\" onload=\"x", "#12", "#ggg", "javascript:1", "url(#a)", "#12345678"] {
            assert!(invalid(create_region(&c, &m.id, RegionInput { label: "x".into(), points: tri(), fill: Some(bad.into()), entry_id: None })).contains("colour"), "{bad}");
        }
        assert_eq!(update_region(&c, &r.id, RegionUpdate { fill: Some(Some("Teal".into())), ..Default::default() }).unwrap().fill.as_deref(), Some("teal"));
        assert_eq!(update_region(&c, &r.id, RegionUpdate { fill: Some(None), ..Default::default() }).unwrap().fill, None);
        let moved = update_region(&c, &r.id, RegionUpdate { points: Some(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]), ..Default::default() }).unwrap();
        assert_eq!(moved.points.len(), 4);
        assert!(invalid(update_region(&c, &r.id, RegionUpdate { points: Some(vec![[0.0, 0.0]]), ..Default::default() })).contains("at least 3"));

        let p = create_path(&c, &m.id, PathInput { label: None, kind: "River".into(), points: vec![[0.1, 0.2], [0.8, 0.9]], style: Some("blue".into()), entry_id: None }).unwrap();
        assert_eq!((p.kind.as_str(), p.label.clone(), p.style.as_deref()), ("river", None, Some("blue")));
        assert!(invalid(create_path(&c, &m.id, PathInput { label: None, kind: "highway".into(), points: vec![[0.1, 0.2], [0.8, 0.9]], style: None, entry_id: None })).contains("kind"));
        assert!(invalid(create_path(&c, &m.id, PathInput { label: None, kind: "road".into(), points: vec![[0.1, 0.2]], style: None, entry_id: None })).contains("at least 2"));
        assert!(invalid(create_path(&c, &m.id, PathInput { label: None, kind: "road".into(), points: vec![[0.1, 0.2], [-0.8, 0.9]], style: None, entry_id: None })).contains("between"));
        let u = update_path(&c, &p.id, PathUpdate { kind: Some("border".into()), label: Some(Some("North".into())), ..Default::default() }).unwrap();
        assert_eq!((u.kind.as_str(), u.label.as_deref()), ("border", Some("North")));
        delete_region(&c, &r.id).unwrap();
        delete_path(&c, &p.id).unwrap();
        assert!(matches!(delete_region(&c, &r.id), Err(DbError::NotFound(_))));
        assert!(matches!(delete_path(&c, &p.id), Err(DbError::NotFound(_))));
    }

    #[test]
    fn items_cannot_link_to_other_worlds() {
        let (c, w) = setup();
        c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
        let foreign = create_entry(&c, "w2", "character", "Zed").unwrap().summary.id;
        let m = mk(&c, &w, "M");
        assert!(invalid(create_pin(&c, &m.id, PinInput { entry_id: Some(foreign.clone()), ..pin("x", 0.5, 0.5) })).contains("different world"));
        assert!(invalid(create_region(&c, &m.id, RegionInput { label: "x".into(), points: tri(), fill: None, entry_id: Some(foreign.clone()) })).contains("different world"));
        assert!(invalid(create_path(&c, &m.id, PathInput { label: None, kind: "road".into(), points: vec![[0.1, 0.1], [0.2, 0.2]], style: None, entry_id: Some(foreign.clone()) })).contains("different world"));
        let p = create_pin(&c, &m.id, pin("ok", 0.5, 0.5)).unwrap();
        assert!(invalid(update_pin(&c, &p.id, PinUpdate { entry_id: Some(Some(foreign)), ..Default::default() })).contains("different world"));
        // any entry type may be pinned (e.g. a character's grave), unlike map attachment
        let ch = create_entry(&c, &w, "character", "Mara").unwrap().summary.id;
        assert_eq!(update_pin(&c, &p.id, PinUpdate { entry_id: Some(Some(ch.clone())), ..Default::default() }).unwrap().entry_id, Some(ch));
    }

    #[test]
    fn get_map_aggregates_and_list_counts() {
        let (c, w) = setup();
        let place = create_entry(&c, &w, "place", "Saltmarsh").unwrap().summary.id;
        let root = mk(&c, &w, "World");
        let town = create_map(&c, &w, MapInput { name: "Saltmarsh town".into(), image_asset_id: None, parent_map_id: Some(root.id.clone()), entry_id: Some(place.clone()), scale_note: None }).unwrap();
        create_pin(&c, &root.id, pin("A", 0.1, 0.1)).unwrap();
        create_pin(&c, &root.id, pin("B", 0.2, 0.2)).unwrap();
        create_region(&c, &root.id, RegionInput { label: "R".into(), points: tri(), fill: None, entry_id: None }).unwrap();
        create_path(&c, &root.id, PathInput { label: Some("Road".into()), kind: "road".into(), points: vec![[0.1, 0.1], [0.2, 0.2]], style: None, entry_id: None }).unwrap();
        create_pin(&c, &town.id, pin("Other map", 0.5, 0.5)).unwrap();

        let d = get_map(&c, &root.id).unwrap();
        assert_eq!((d.pins.len(), d.regions.len(), d.paths.len()), (2, 1, 1));
        assert_eq!(d.pins.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(), ["A", "B"]);
        assert_eq!(d.regions[0].points, tri());
        assert!(matches!(get_map(&c, "nope"), Err(DbError::NotFound(_))));

        let list = list_maps(&c, &w).unwrap();
        assert_eq!(list.len(), 2);
        let s = list.iter().find(|m| m.id == root.id).unwrap();
        assert_eq!((s.pin_count, s.region_count, s.path_count), (2, 1, 1));
        let t = list.iter().find(|m| m.id == town.id).unwrap();
        assert_eq!((t.parent_map_id.as_deref(), t.entry_name.as_deref(), t.pin_count), (Some(root.id.as_str()), Some("Saltmarsh"), 1));
    }

    #[test]
    fn deleting_a_map_cascades_items_and_reparents_children() {
        let (c, w) = setup();
        let root = mk(&c, &w, "World");
        let child = create_map(&c, &w, MapInput { name: "Child".into(), image_asset_id: None, parent_map_id: Some(root.id.clone()), entry_id: None, scale_note: None }).unwrap();
        create_pin(&c, &root.id, pin("A", 0.1, 0.1)).unwrap();
        create_region(&c, &root.id, RegionInput { label: "R".into(), points: tri(), fill: None, entry_id: None }).unwrap();
        create_path(&c, &root.id, PathInput { label: None, kind: "road".into(), points: vec![[0.1, 0.1], [0.2, 0.2]], style: None, entry_id: None }).unwrap();
        delete_map(&c, &root.id).unwrap();
        for t in ["map_pins", "map_regions", "map_paths"] {
            let n: i64 = c.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0)).unwrap();
            assert_eq!(n, 0, "{t}");
        }
        let kept = get_map(&c, &child.id).unwrap();
        assert_eq!(kept.map.parent_map_id, None);
        assert_eq!(list_maps(&c, &w).unwrap().len(), 1);
    }

    #[test]
    fn deleting_an_entry_keeps_pins_and_detaches_maps() {
        let (c, w) = setup();
        let place = create_entry(&c, &w, "place", "Saltmarsh").unwrap().summary.id;
        let m = create_map(&c, &w, MapInput { name: "M".into(), image_asset_id: None, parent_map_id: None, entry_id: Some(place.clone()), scale_note: None }).unwrap();
        let p = create_pin(&c, &m.id, PinInput { entry_id: Some(place.clone()), ..pin("Saltmarsh", 0.4, 0.4) }).unwrap();
        let r = create_region(&c, &m.id, RegionInput { label: "R".into(), points: tri(), fill: None, entry_id: Some(place.clone()) }).unwrap();
        delete_entry(&c, &place).unwrap();
        assert_eq!(get_pin(&c, &p.id).unwrap().entry_id, None);
        assert_eq!(get_region(&c, &r.id).unwrap().entry_id, None);
        assert_eq!(get_map(&c, &m.id).unwrap().map.entry_id, None);
    }

    #[test]
    fn maps_for_entry_lists_attached_maps_and_linked_items() {
        let (c, w) = setup();
        let place = create_entry(&c, &w, "place", "Saltmarsh").unwrap().summary.id;
        let other = create_entry(&c, &w, "place", "Elsewhere").unwrap().summary.id;
        let world_map = mk(&c, &w, "World");
        let town = create_map(&c, &w, MapInput { name: "Town".into(), image_asset_id: None, parent_map_id: Some(world_map.id.clone()), entry_id: Some(place.clone()), scale_note: None }).unwrap();
        create_pin(&c, &world_map.id, PinInput { entry_id: Some(place.clone()), ..pin("Saltmarsh", 0.2, 0.4) }).unwrap();
        create_pin(&c, &world_map.id, PinInput { entry_id: Some(other.clone()), ..pin("Elsewhere", 0.9, 0.9) }).unwrap();
        create_region(&c, &world_map.id, RegionInput { label: "Marsh".into(), points: vec![[0.0, 0.0], [0.6, 0.0], [0.0, 0.6]], fill: None, entry_id: Some(place.clone()) }).unwrap();
        create_path(&c, &town.id, PathInput { label: None, kind: "road".into(), points: vec![[0.2, 0.2], [0.4, 0.4]], style: None, entry_id: Some(place.clone()) }).unwrap();

        let got = maps_for_entry(&c, &place).unwrap();
        assert_eq!(got.maps, vec![EntryMapRef { id: town.id.clone(), name: "Town".into() }]);
        assert_eq!(got.items.len(), 3);
        let kinds: Vec<_> = got.items.iter().map(|i| i.kind.as_str()).collect();
        assert!(kinds.contains(&"pin") && kinds.contains(&"region") && kinds.contains(&"path"));
        let pin = got.items.iter().find(|i| i.kind == "pin").unwrap();
        assert_eq!((pin.map_name.as_str(), pin.x, pin.y), ("World", 0.2, 0.4));
        let region = got.items.iter().find(|i| i.kind == "region").unwrap();
        assert!((region.x - 0.2).abs() < 1e-9 && (region.y - 0.2).abs() < 1e-9);
        assert_eq!(maps_for_entry(&c, &other).unwrap().items.len(), 1);
        assert!(matches!(maps_for_entry(&c, "nope"), Err(DbError::NotFound(_))));
    }

    #[test]
    fn image_asset_usage_counts_maps_and_delete_is_protected() {
        use crate::commands::assets::{asset_usage, delete_asset};
        let (c, w) = setup();
        let img = asset(&c, &w, "image/png");
        let m = create_map(&c, &w, MapInput { name: "M".into(), image_asset_id: Some(img.clone()), parent_map_id: None, entry_id: None, scale_note: None }).unwrap();
        assert_eq!(asset_usage(&c, &img).unwrap().maps, 1);
        let dir = std::env::temp_dir().join(format!("wf-maps-{}", new_id()));
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        let rep = delete_asset(&c, &dir, &img, false).unwrap();
        assert!(!rep.deleted && rep.usage.maps == 1);
        // forcing the delete detaches the image; the map survives
        let rep = delete_asset(&c, &dir, &img, true).unwrap();
        assert!(rep.deleted);
        assert_eq!(get_map(&c, &m.id).unwrap().map.image_asset_id, None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
