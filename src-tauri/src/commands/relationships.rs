//! Relationships, group memberships and the connection graph (IDEA.md 4.4, 4.5).
use super::books::STORY_ORDER;
use super::chapters::double_option;
use crate::db::{new_id, now, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Suggested relationship kinds. `kind` stays free text; this is only a menu.
/// The last three are reserved for places (IDEA.md 4.9.2).
pub const SUGGESTED_KINDS: &[(&str, &str, bool)] = &[
    // (kind, label, directional by default)
    ("sibling", "Sibling", false),
    ("parent", "Parent of", true),
    ("child", "Child of", true),
    ("spouse", "Spouse", false),
    ("mentor", "Mentor of", true),
    ("rival", "Rival", false),
    ("ally", "Ally", false),
    ("friend", "Friend", false),
    ("lover", "Lover", false),
    ("enemy", "Enemy", false),
    ("servant_of", "Servant of", true),
    ("employer", "Employer of", true),
    ("resident_of", "Resident of", true),
    ("ruler_of", "Ruler of", true),
    ("based_in", "Based in", true),
    ("other", "Other", false),
];

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct KindSuggestion {
    pub kind: String,
    pub label: String,
    pub directional: bool,
}

pub fn relationship_kinds() -> Vec<KindSuggestion> {
    SUGGESTED_KINDS
        .iter()
        .map(|(k, l, d)| KindSuggestion { kind: (*k).into(), label: (*l).into(), directional: *d })
        .collect()
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Relationship {
    pub id: String,
    pub world_id: String,
    pub from_entry_id: String,
    pub to_entry_id: String,
    pub kind: String,
    pub label: Option<String>,
    pub directional: bool,
    pub description: Option<String>,
    pub start_chapter_id: Option<String>,
    pub end_chapter_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RelationshipInput {
    pub from_entry_id: String,
    pub to_entry_id: String,
    pub kind: String,
    pub label: Option<String>,
    pub directional: bool,
    pub description: Option<String>,
    pub start_chapter_id: Option<String>,
    pub end_chapter_id: Option<String>,
}

/// Omitted keys are unchanged; null clears a nullable field.
#[derive(Debug, Deserialize, Default)]
pub struct RelationshipUpdate {
    pub kind: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub label: Option<Option<String>>,
    pub directional: Option<bool>,
    #[serde(default, deserialize_with = "double_option")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub start_chapter_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub end_chapter_id: Option<Option<String>>,
    /// Swaps from and to (for directional links entered the wrong way round).
    pub reverse: Option<bool>,
}

/// A relationship seen from one entry: the other end's name and type, and which way it points.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct EntryRelationship {
    #[serde(flatten)]
    pub relationship: Relationship,
    pub other_entry_id: String,
    pub other_name: String,
    pub other_type: String,
    /// True when this entry is the `from` end.
    pub outgoing: bool,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Membership {
    pub id: String,
    pub character_id: String,
    pub group_id: String,
    pub role: Option<String>,
    pub rank: Option<String>,
    pub start_chapter_id: Option<String>,
    pub end_chapter_id: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MembershipInput {
    pub character_id: String,
    pub group_id: String,
    pub role: Option<String>,
    pub rank: Option<String>,
    pub start_chapter_id: Option<String>,
    pub end_chapter_id: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct MembershipUpdate {
    #[serde(default, deserialize_with = "double_option")]
    pub role: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub rank: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub start_chapter_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub end_chapter_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub notes: Option<Option<String>>,
}

/// A membership listed from the character's side.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct CharacterMembership {
    #[serde(flatten)]
    pub membership: Membership,
    pub group_name: String,
    pub group_type: String,
}

/// A membership listed from the group's side.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct GroupMember {
    #[serde(flatten)]
    pub membership: Membership,
    pub member_name: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct WorldChapter {
    pub id: String,
    pub book_id: String,
    pub book_title: String,
    pub kind: String,
    pub number_label: Option<String>,
    pub title: String,
    pub position: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct GraphNode {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    pub degree: i64,
    pub profile_asset_id: Option<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct GraphEdge {
    pub id: String,
    /// "relationship" or "membership"
    pub source: String,
    pub from: String,
    pub to: String,
    pub kind: String,
    pub label: Option<String>,
    pub directional: bool,
    pub start_chapter_id: Option<String>,
    pub end_chapter_id: Option<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

// ---------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------

pub(crate) fn clean_opt(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn clean_kind(s: &str) -> DbResult<String> {
    let t = s.trim().to_lowercase().replace(' ', "_");
    if t.is_empty() {
        return Err(DbError::Invalid("relationship kind can't be empty".into()));
    }
    Ok(t)
}

/// (world_id, type) of an entry.
pub(crate) fn entry_info(conn: &Connection, id: &str) -> DbResult<(String, String)> {
    conn.query_row("SELECT world_id, type FROM entries WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("entry {id}")))
}

/// Story-order rank of every chapter in the world: books by series_order, then chapters by position.
/// Book creation time and id break ties between books sharing a series_order.
pub(crate) fn chapter_ranks(conn: &Connection, world_id: &str) -> DbResult<HashMap<String, i64>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT c.id FROM chapters c JOIN books b ON b.id = c.book_id WHERE b.world_id=?1 ORDER BY {STORY_ORDER}"
    ))?;
    let ids = stmt.query_map([world_id], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
    Ok(ids.into_iter().enumerate().map(|(i, id)| (id, i as i64)).collect())
}

fn rank_of(ranks: &HashMap<String, i64>, chapter: &Option<String>, what: &str) -> DbResult<Option<i64>> {
    match chapter {
        None => Ok(None),
        Some(id) => ranks
            .get(id)
            .copied()
            .map(Some)
            .ok_or_else(|| DbError::Invalid(format!("{what} chapter isn't in this world"))),
    }
}

/// Both chapters must belong to the world, and start must not come after end in story order.
pub(crate) fn check_range(conn: &Connection, world_id: &str, start: &Option<String>, end: &Option<String>) -> DbResult<()> {
    let ranks = chapter_ranks(conn, world_id)?;
    let s = rank_of(&ranks, start, "start")?;
    let e = rank_of(&ranks, end, "end")?;
    if let (Some(s), Some(e)) = (s, e) {
        if s > e {
            return Err(DbError::Invalid("The start chapter comes after the end chapter.".into()));
        }
    }
    Ok(())
}

/// Whether a span with the given bounds is active at `as_of`. NULL start = from the
/// beginning, NULL end = ongoing; both bounds are inclusive.
pub fn active_as_of(start: Option<i64>, end: Option<i64>, as_of: i64) -> bool {
    start.map_or(true, |s| s <= as_of) && end.map_or(true, |e| as_of <= e)
}

const REL_COLS: &str = "id, world_id, from_entry_id, to_entry_id, kind, label, directional, description, start_chapter_id, end_chapter_id";

fn row_rel(r: &rusqlite::Row) -> rusqlite::Result<Relationship> {
    Ok(Relationship {
        id: r.get(0)?,
        world_id: r.get(1)?,
        from_entry_id: r.get(2)?,
        to_entry_id: r.get(3)?,
        kind: r.get(4)?,
        label: r.get(5)?,
        directional: r.get::<_, i64>(6)? != 0,
        description: r.get(7)?,
        start_chapter_id: r.get(8)?,
        end_chapter_id: r.get(9)?,
    })
}

const MEM_COLS: &str = "id, character_id, group_id, role, rank, start_chapter_id, end_chapter_id, notes";

fn row_mem(r: &rusqlite::Row) -> rusqlite::Result<Membership> {
    Ok(Membership {
        id: r.get(0)?,
        character_id: r.get(1)?,
        group_id: r.get(2)?,
        role: r.get(3)?,
        rank: r.get(4)?,
        start_chapter_id: r.get(5)?,
        end_chapter_id: r.get(6)?,
        notes: r.get(7)?,
    })
}

// ---------------------------------------------------------------
// Relationships
// ---------------------------------------------------------------

pub fn get_relationship(conn: &Connection, id: &str) -> DbResult<Relationship> {
    conn.query_row(&format!("SELECT {REL_COLS} FROM relationships WHERE id=?1"), [id], row_rel)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("relationship {id}")))
}

pub fn create_relationship(conn: &Connection, i: RelationshipInput) -> DbResult<Relationship> {
    if i.from_entry_id == i.to_entry_id {
        return Err(DbError::Invalid("An entry can't be related to itself.".into()));
    }
    let kind = clean_kind(&i.kind)?;
    let (from_world, _) = entry_info(conn, &i.from_entry_id)?;
    let (to_world, _) = entry_info(conn, &i.to_entry_id)?;
    if from_world != to_world {
        return Err(DbError::Invalid("Both entries must belong to the same world.".into()));
    }
    check_range(conn, &from_world, &i.start_chapter_id, &i.end_chapter_id)?;
    let id = new_id();
    conn.execute(
        "INSERT INTO relationships (id, world_id, from_entry_id, to_entry_id, kind, label, directional, description,
                                    start_chapter_id, end_chapter_id, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        params![
            id, from_world, i.from_entry_id, i.to_entry_id, kind, clean_opt(i.label), i.directional as i64,
            clean_opt(i.description), i.start_chapter_id, i.end_chapter_id, now()
        ],
    )?;
    get_relationship(conn, &id)
}

pub fn update_relationship(conn: &Connection, id: &str, u: RelationshipUpdate) -> DbResult<Relationship> {
    let cur = get_relationship(conn, id)?;
    let kind = match u.kind {
        Some(k) => clean_kind(&k)?,
        None => cur.kind,
    };
    let label = match u.label {
        Some(v) => clean_opt(v),
        None => cur.label,
    };
    let description = match u.description {
        Some(v) => clean_opt(v),
        None => cur.description,
    };
    let start = u.start_chapter_id.unwrap_or(cur.start_chapter_id);
    let end = u.end_chapter_id.unwrap_or(cur.end_chapter_id);
    check_range(conn, &cur.world_id, &start, &end)?;
    let directional = u.directional.unwrap_or(cur.directional);
    let (from, to) = if u.reverse == Some(true) {
        (cur.to_entry_id, cur.from_entry_id)
    } else {
        (cur.from_entry_id, cur.to_entry_id)
    };
    conn.execute(
        "UPDATE relationships SET from_entry_id=?1, to_entry_id=?2, kind=?3, label=?4, directional=?5, description=?6,
                start_chapter_id=?7, end_chapter_id=?8 WHERE id=?9",
        params![from, to, kind, label, directional as i64, description, start, end, id],
    )?;
    get_relationship(conn, id)
}

pub fn delete_relationship(conn: &Connection, id: &str) -> DbResult<()> {
    let n = conn.execute("DELETE FROM relationships WHERE id=?1", [id])?;
    if n == 0 {
        return Err(DbError::NotFound(format!("relationship {id}")));
    }
    Ok(())
}

/// Relationships in either direction for one entry, with the other end's name and type.
pub fn list_entry_relationships(conn: &Connection, entry_id: &str) -> DbResult<Vec<EntryRelationship>> {
    entry_info(conn, entry_id)?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {REL_COLS} FROM relationships WHERE from_entry_id=?1 OR to_entry_id=?1 ORDER BY created_at, id"
    ))?;
    let rels = stmt.query_map([entry_id], row_rel)?.collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::new();
    for r in rels {
        let outgoing = r.from_entry_id == entry_id;
        let other = if outgoing { r.to_entry_id.clone() } else { r.from_entry_id.clone() };
        let (name, ty): (String, String) =
            conn.query_row("SELECT name, type FROM entries WHERE id=?1", [&other], |x| Ok((x.get(0)?, x.get(1)?)))?;
        out.push(EntryRelationship { relationship: r, other_entry_id: other, other_name: name, other_type: ty, outgoing });
    }
    Ok(out)
}

pub fn list_world_relationships(conn: &Connection, world_id: &str) -> DbResult<Vec<Relationship>> {
    let mut stmt =
        conn.prepare(&format!("SELECT {REL_COLS} FROM relationships WHERE world_id=?1 ORDER BY created_at, id"))?;
    let rows = stmt.query_map([world_id], row_rel)?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Every chapter in the world in story order (for chapter pickers and the graph slider).
pub fn list_world_chapters(conn: &Connection, world_id: &str) -> DbResult<Vec<WorldChapter>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT c.id, b.id, b.title, c.kind, c.number_label, c.title, c.position FROM chapters c
         JOIN books b ON b.id = c.book_id WHERE b.world_id=?1 ORDER BY {STORY_ORDER}"
    ))?;
    let rows = stmt
        .query_map([world_id], |r| {
            Ok(WorldChapter {
                id: r.get(0)?,
                book_id: r.get(1)?,
                book_title: r.get(2)?,
                kind: r.get(3)?,
                number_label: r.get(4)?,
                title: r.get(5)?,
                position: r.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

// ---------------------------------------------------------------
// Memberships
// ---------------------------------------------------------------

pub fn get_membership(conn: &Connection, id: &str) -> DbResult<Membership> {
    conn.query_row(&format!("SELECT {MEM_COLS} FROM memberships WHERE id=?1"), [id], row_mem)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("membership {id}")))
}

/// World of a membership (taken from its character).
fn membership_world(conn: &Connection, m: &Membership) -> DbResult<String> {
    Ok(entry_info(conn, &m.character_id)?.0)
}

pub fn create_membership(conn: &Connection, i: MembershipInput) -> DbResult<Membership> {
    let (cw, ct) = entry_info(conn, &i.character_id)?;
    let (gw, gt) = entry_info(conn, &i.group_id)?;
    if ct != "character" {
        return Err(DbError::Invalid("Only characters can be members of a group.".into()));
    }
    if gt != "faction" && gt != "family" {
        return Err(DbError::Invalid("A group must be a faction or a family.".into()));
    }
    if cw != gw {
        return Err(DbError::Invalid("The character and group must belong to the same world.".into()));
    }
    check_range(conn, &cw, &i.start_chapter_id, &i.end_chapter_id)?;
    let id = new_id();
    conn.execute(
        "INSERT INTO memberships (id, character_id, group_id, role, rank, start_chapter_id, end_chapter_id, notes)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            id, i.character_id, i.group_id, clean_opt(i.role), clean_opt(i.rank), i.start_chapter_id,
            i.end_chapter_id, clean_opt(i.notes)
        ],
    )?;
    get_membership(conn, &id)
}

pub fn update_membership(conn: &Connection, id: &str, u: MembershipUpdate) -> DbResult<Membership> {
    let cur = get_membership(conn, id)?;
    let world = membership_world(conn, &cur)?;
    let role = match u.role { Some(v) => clean_opt(v), None => cur.role };
    let rank = match u.rank { Some(v) => clean_opt(v), None => cur.rank };
    let notes = match u.notes { Some(v) => clean_opt(v), None => cur.notes };
    let start = u.start_chapter_id.unwrap_or(cur.start_chapter_id);
    let end = u.end_chapter_id.unwrap_or(cur.end_chapter_id);
    check_range(conn, &world, &start, &end)?;
    conn.execute(
        "UPDATE memberships SET role=?1, rank=?2, start_chapter_id=?3, end_chapter_id=?4, notes=?5 WHERE id=?6",
        params![role, rank, start, end, notes, id],
    )?;
    get_membership(conn, id)
}

pub fn delete_membership(conn: &Connection, id: &str) -> DbResult<()> {
    let n = conn.execute("DELETE FROM memberships WHERE id=?1", [id])?;
    if n == 0 {
        return Err(DbError::NotFound(format!("membership {id}")));
    }
    Ok(())
}

/// Resolves an optional as-of chapter to a rank in the world.
pub(crate) fn as_of_rank(conn: &Connection, world_id: &str, as_of: Option<&str>) -> DbResult<Option<i64>> {
    match as_of {
        None => Ok(None),
        Some(id) => {
            let ranks = chapter_ranks(conn, world_id)?;
            ranks.get(id).copied().map(Some).ok_or_else(|| DbError::NotFound(format!("chapter {id}")))
        }
    }
}

fn filter_active(conn: &Connection, world_id: &str, as_of: Option<&str>, ms: Vec<Membership>) -> DbResult<Vec<Membership>> {
    let Some(at) = as_of_rank(conn, world_id, as_of)? else { return Ok(ms) };
    let ranks = chapter_ranks(conn, world_id)?;
    let rk = |c: &Option<String>| c.as_ref().and_then(|c| ranks.get(c).copied());
    Ok(ms.into_iter().filter(|m| active_as_of(rk(&m.start_chapter_id), rk(&m.end_chapter_id), at)).collect())
}

pub fn list_character_memberships(conn: &Connection, character_id: &str) -> DbResult<Vec<CharacterMembership>> {
    entry_info(conn, character_id)?;
    let mut stmt = conn.prepare(&format!("SELECT {MEM_COLS} FROM memberships WHERE character_id=?1 ORDER BY id"))?;
    let ms = stmt.query_map([character_id], row_mem)?.collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::new();
    for m in ms {
        let (name, ty): (String, String) =
            conn.query_row("SELECT name, type FROM entries WHERE id=?1", [&m.group_id], |x| Ok((x.get(0)?, x.get(1)?)))?;
        out.push(CharacterMembership { membership: m, group_name: name, group_type: ty });
    }
    Ok(out)
}

/// Members of a faction or family; with `as_of_chapter_id`, only those active at that chapter.
pub fn list_group_members(conn: &Connection, group_id: &str, as_of_chapter_id: Option<&str>) -> DbResult<Vec<GroupMember>> {
    let (world, _) = entry_info(conn, group_id)?;
    let mut stmt = conn.prepare(&format!("SELECT {MEM_COLS} FROM memberships WHERE group_id=?1 ORDER BY id"))?;
    let ms = stmt.query_map([group_id], row_mem)?.collect::<Result<Vec<_>, _>>()?;
    let ms = filter_active(conn, &world, as_of_chapter_id, ms)?;
    let mut out = Vec::new();
    for m in ms {
        let name: String = conn.query_row("SELECT name FROM entries WHERE id=?1", [&m.character_id], |x| x.get(0))?;
        out.push(GroupMember { membership: m, member_name: name });
    }
    out.sort_by(|a, b| a.member_name.to_lowercase().cmp(&b.member_name.to_lowercase()));
    Ok(out)
}

// ---------------------------------------------------------------
// Graph
// ---------------------------------------------------------------

/// Nodes and edges (relationships and memberships) active at `as_of_chapter_id`, or all of them when None.
/// Only entries touched by a surviving edge appear as nodes.
pub fn get_graph(conn: &Connection, world_id: &str, as_of_chapter_id: Option<&str>) -> DbResult<Graph> {
    let ranks = chapter_ranks(conn, world_id)?;
    let at = as_of_rank(conn, world_id, as_of_chapter_id)?;
    let rk = |c: &Option<String>| c.as_ref().and_then(|c| ranks.get(c).copied());
    let on = |s: &Option<String>, e: &Option<String>| at.map_or(true, |a| active_as_of(rk(s), rk(e), a));

    let mut edges = Vec::new();
    for r in list_world_relationships(conn, world_id)? {
        if on(&r.start_chapter_id, &r.end_chapter_id) {
            edges.push(GraphEdge {
                id: r.id, source: "relationship".into(), from: r.from_entry_id, to: r.to_entry_id, kind: r.kind,
                label: r.label, directional: r.directional, start_chapter_id: r.start_chapter_id,
                end_chapter_id: r.end_chapter_id,
            });
        }
    }
    let mut stmt = conn.prepare(&format!(
        "SELECT {MEM_COLS} FROM memberships WHERE character_id IN (SELECT id FROM entries WHERE world_id=?1) ORDER BY id"
    ))?;
    let ms = stmt.query_map([world_id], row_mem)?.collect::<Result<Vec<_>, _>>()?;
    for m in ms {
        if on(&m.start_chapter_id, &m.end_chapter_id) {
            edges.push(GraphEdge {
                id: m.id, source: "membership".into(), from: m.character_id, to: m.group_id, kind: "member_of".into(),
                label: m.role, directional: true, start_chapter_id: m.start_chapter_id, end_chapter_id: m.end_chapter_id,
            });
        }
    }

    let mut degree: BTreeMap<String, i64> = BTreeMap::new();
    for e in &edges {
        *degree.entry(e.from.clone()).or_default() += 1;
        *degree.entry(e.to.clone()).or_default() += 1;
    }
    let mut nodes = Vec::new();
    for (id, d) in degree {
        let (name, ty, profile_asset_id): (String, String, Option<String>) = conn.query_row(
            "SELECT name, type, profile_asset_id FROM entries WHERE id=?1",
            [&id],
            |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?)),
        )?;
        nodes.push(GraphNode { id, name, entry_type: ty, degree: d, profile_asset_id });
    }
    nodes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    Ok(Graph { nodes, edges })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::*;
    use crate::commands::entries::*;
    use crate::db::open_in_memory;

    struct Fx {
        conn: Connection,
        world: String,
        ch: Vec<String>, // story order: b0 prologue, then book 1 ch A, B, C
    }

    fn fx() -> Fx {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        // The default book is series_order 1; add an earlier book (0) so story order != insertion order.
        conn.execute(
            "INSERT INTO books (id, world_id, title, series_order, created_at, updated_at) VALUES ('b0', ?1, 'Prequel', 0, 'x', 'x')",
            [&b.world_id],
        )
        .unwrap();
        let p = create_chapter(&conn, "b0", "prologue", None, "Pro", None).unwrap().id;
        let a = create_chapter(&conn, &b.book_id, "chapter", Some("1".into()), "A", None).unwrap().id;
        let bb = create_chapter(&conn, &b.book_id, "chapter", Some("2".into()), "B", Some(&a)).unwrap().id;
        let c = create_chapter(&conn, &b.book_id, "chapter", Some("3".into()), "C", Some(&bb)).unwrap().id;
        Fx { conn, world: b.world_id, ch: vec![p, a, bb, c] }
    }

    fn entry(f: &Fx, ty: &str, name: &str) -> String {
        create_entry(&f.conn, &f.world, ty, name).unwrap().summary.id
    }

    fn rel(f: &Fx, a: &str, b: &str, s: Option<usize>, e: Option<usize>) -> DbResult<Relationship> {
        create_relationship(
            &f.conn,
            RelationshipInput {
                from_entry_id: a.into(),
                to_entry_id: b.into(),
                kind: "ally".into(),
                label: None,
                directional: false,
                description: None,
                start_chapter_id: s.map(|i| f.ch[i].clone()),
                end_chapter_id: e.map(|i| f.ch[i].clone()),
            },
        )
    }

    fn mem(f: &Fx, c: &str, g: &str, s: Option<usize>, e: Option<usize>) -> DbResult<Membership> {
        create_membership(
            &f.conn,
            MembershipInput {
                character_id: c.into(),
                group_id: g.into(),
                role: Some(" Captain ".into()),
                rank: None,
                start_chapter_id: s.map(|i| f.ch[i].clone()),
                end_chapter_id: e.map(|i| f.ch[i].clone()),
                notes: None,
            },
        )
    }

    #[test]
    fn active_as_of_bounds_are_inclusive_and_null_is_open() {
        assert!(active_as_of(None, None, 5));
        assert!(active_as_of(Some(2), None, 2));
        assert!(!active_as_of(Some(2), None, 1));
        assert!(active_as_of(None, Some(3), 3));
        assert!(!active_as_of(None, Some(3), 4));
        assert!(active_as_of(Some(2), Some(4), 3));
        assert!(!active_as_of(Some(2), Some(4), 5));
    }

    #[test]
    fn relationship_validation() {
        let f = fx();
        let (mira, tam) = (entry(&f, "character", "Mira"), entry(&f, "character", "Tam"));
        assert!(rel(&f, &mira, &mira, None, None).is_err(), "self link");
        assert!(rel(&f, &mira, "missing", None, None).is_err(), "missing entry");
        // other world
        f.conn.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','W2','x','x')", []).unwrap();
        let other = create_entry(&f.conn, "w2", "character", "Elsewhere").unwrap().summary.id;
        let err = rel(&f, &mira, &other, None, None).unwrap_err().to_string();
        assert!(err.contains("same world"), "{err}");
        // chapter order: later start than end is rejected, equal is fine, open ends are fine
        assert!(rel(&f, &mira, &tam, Some(3), Some(1)).is_err());
        assert!(rel(&f, &mira, &tam, Some(2), Some(2)).is_ok());
        assert!(rel(&f, &mira, &tam, None, Some(0)).is_ok());
        assert!(rel(&f, &mira, &tam, Some(0), None).is_ok());
        // a chapter from another world is rejected
        f.conn.execute("INSERT INTO books (id, world_id, title, created_at, updated_at) VALUES ('b9','w2','X','x','x')", []).unwrap();
        let foreign = create_chapter(&f.conn, "b9", "chapter", None, "F", None).unwrap().id;
        let bad = create_relationship(&f.conn, RelationshipInput {
            from_entry_id: mira.clone(), to_entry_id: tam.clone(), kind: "ally".into(), label: None, directional: false,
            description: None, start_chapter_id: Some(foreign), end_chapter_id: None,
        });
        assert!(bad.is_err());
        // blank kind
        assert!(create_relationship(&f.conn, RelationshipInput {
            from_entry_id: mira, to_entry_id: tam, kind: "  ".into(), label: None, directional: true,
            description: None, start_chapter_id: None, end_chapter_id: None,
        }).is_err());
    }

    #[test]
    fn kinds_are_free_text_and_reserved_place_kinds_accepted() {
        let f = fx();
        let (mira, city, house) = (entry(&f, "character", "Mira"), entry(&f, "place", "Saltmarsh"), entry(&f, "faction", "Guild"));
        for (kind, from, to) in [("resident_of", &mira, &city), ("ruler_of", &house, &city), ("based_in", &house, &city), ("Blood Oath", &mira, &house)] {
            let r = create_relationship(&f.conn, RelationshipInput {
                from_entry_id: from.clone(), to_entry_id: to.clone(), kind: kind.into(), label: Some("  ".into()), directional: true,
                description: None, start_chapter_id: None, end_chapter_id: None,
            }).unwrap();
            assert_eq!(r.kind, kind.to_lowercase().replace(' ', "_"));
            assert_eq!(r.label, None);
        }
        let kinds = relationship_kinds();
        for k in ["sibling", "parent", "mentor", "rival", "ally", "friend", "lover", "enemy", "servant_of", "employer", "other", "resident_of", "ruler_of", "based_in"] {
            assert!(kinds.iter().any(|x| x.kind == k), "{k}");
        }
    }

    #[test]
    fn relationship_update_delete_and_listing() {
        let f = fx();
        let (mira, tam) = (entry(&f, "character", "Mira"), entry(&f, "faction", "Tam Guild"));
        let r = rel(&f, &mira, &tam, Some(1), None).unwrap();
        // end before the stored start is rejected on update
        let bad = RelationshipUpdate { end_chapter_id: Some(Some(f.ch[0].clone())), ..Default::default() };
        assert!(update_relationship(&f.conn, &r.id, bad).is_err());
        let u = RelationshipUpdate {
            kind: Some("Rival".into()), label: Some(Some("old rivals".into())), directional: Some(true),
            end_chapter_id: Some(Some(f.ch[3].clone())), start_chapter_id: Some(None), reverse: Some(true), ..Default::default()
        };
        let r2 = update_relationship(&f.conn, &r.id, u).unwrap();
        assert_eq!((r2.kind.as_str(), r2.label.as_deref(), r2.directional, &r2.start_chapter_id), ("rival", Some("old rivals"), true, &None));
        assert_eq!((r2.from_entry_id.as_str(), r2.to_entry_id.as_str()), (tam.as_str(), mira.as_str()));
        // listing from both sides reports the other end and direction
        let from_mira = list_entry_relationships(&f.conn, &mira).unwrap();
        assert_eq!(from_mira.len(), 1);
        assert_eq!((from_mira[0].other_name.as_str(), from_mira[0].other_type.as_str(), from_mira[0].outgoing), ("Tam Guild", "faction", false));
        let from_tam = list_entry_relationships(&f.conn, &tam).unwrap();
        assert!(from_tam[0].outgoing && from_tam[0].other_entry_id == mira);
        assert_eq!(list_world_relationships(&f.conn, &f.world).unwrap().len(), 1);
        delete_relationship(&f.conn, &r.id).unwrap();
        assert!(delete_relationship(&f.conn, &r.id).is_err());
        assert!(list_entry_relationships(&f.conn, &mira).unwrap().is_empty());
    }

    #[test]
    fn membership_type_consistency_and_order() {
        let f = fx();
        let (mira, tam) = (entry(&f, "character", "Mira"), entry(&f, "character", "Tam"));
        let (guild, house, city) = (entry(&f, "faction", "Guild"), entry(&f, "family", "House Vale"), entry(&f, "place", "Saltmarsh"));
        assert!(mem(&f, &mira, &guild, None, None).is_ok());
        assert!(mem(&f, &mira, &house, None, None).is_ok());
        assert!(mem(&f, &guild, &house, None, None).is_err(), "member must be a character");
        assert!(mem(&f, &mira, &tam, None, None).is_err(), "group must be faction/family");
        assert!(mem(&f, &mira, &city, None, None).is_err());
        assert!(mem(&f, &mira, &mira, None, None).is_err());
        assert!(mem(&f, &mira, "missing", None, None).is_err());
        assert!(mem(&f, &mira, &guild, Some(3), Some(2)).is_err(), "start after end");
        f.conn.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','W2','x','x')", []).unwrap();
        let other_group = create_entry(&f.conn, "w2", "faction", "Foreign").unwrap().summary.id;
        assert!(mem(&f, &mira, &other_group, None, None).unwrap_err().to_string().contains("same world"));
        // update validates order against stored values; role is trimmed
        let m = mem(&f, &tam, &guild, Some(2), None).unwrap();
        assert_eq!(m.role.as_deref(), Some("Captain"));
        let bad = MembershipUpdate { end_chapter_id: Some(Some(f.ch[1].clone())), ..Default::default() };
        assert!(update_membership(&f.conn, &m.id, bad).is_err());
        let ok = MembershipUpdate { role: Some(None), rank: Some(Some("Second".into())), end_chapter_id: Some(Some(f.ch[3].clone())), ..Default::default() };
        let m2 = update_membership(&f.conn, &m.id, ok).unwrap();
        assert_eq!((m2.role, m2.rank.as_deref()), (None, Some("Second")));
        delete_membership(&f.conn, &m.id).unwrap();
        assert!(delete_membership(&f.conn, &m.id).is_err());
    }

    #[test]
    fn membership_listings_and_group_as_of() {
        let f = fx();
        let (mira, tam, guild) = (entry(&f, "character", "Mira"), entry(&f, "character", "Tam"), entry(&f, "faction", "Guild"));
        mem(&f, &mira, &guild, None, Some(1)).unwrap(); // until chapter A
        mem(&f, &tam, &guild, Some(2), None).unwrap(); // from chapter B
        let cm = list_character_memberships(&f.conn, &mira).unwrap();
        assert_eq!((cm[0].group_name.as_str(), cm[0].group_type.as_str()), ("Guild", "faction"));
        let names = |at: Option<usize>| -> Vec<String> {
            list_group_members(&f.conn, &guild, at.map(|i| f.ch[i].as_str())).unwrap().into_iter().map(|m| m.member_name).collect()
        };
        assert_eq!(names(None), ["Mira", "Tam"]);
        assert_eq!(names(Some(0)), ["Mira"]);
        assert_eq!(names(Some(1)), ["Mira"]);
        assert_eq!(names(Some(2)), ["Tam"]);
        assert!(list_group_members(&f.conn, &guild, Some("nope")).is_err());
    }

    #[test]
    fn graph_nodes_carry_profile_asset_id() {
        let f = fx();
        let (mira, tam) = (entry(&f, "character", "Mira"), entry(&f, "character", "Tam"));
        rel(&f, &mira, &tam, None, None).unwrap();
        f.conn
            .execute(
                "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, width, height, alt_text, created_at)
                 VALUES ('pic1', ?1, 'assets/pic1.png', 'pic.png', 'image/png', 1, 'pic1', 10, 10, '', 't')",
                [&f.world],
            )
            .unwrap();
        f.conn.execute("UPDATE entries SET profile_asset_id='pic1' WHERE id=?1", [&mira]).unwrap();
        let g = get_graph(&f.conn, &f.world, None).unwrap();
        let by = |n: &str| g.nodes.iter().find(|x| x.name == n).unwrap().profile_asset_id.clone();
        assert_eq!(by("Mira"), Some("pic1".to_string()));
        assert_eq!(by("Tam"), None);
    }

    #[test]
    fn graph_as_of_across_books_and_null_bounds() {
        let f = fx();
        let (mira, tam, zed) = (entry(&f, "character", "Mira"), entry(&f, "character", "Tam"), entry(&f, "character", "Zed"));
        let guild = entry(&f, "faction", "Guild");
        // ch indexes: 0 = prequel prologue, 1..3 = book 1 A, B, C
        let always = rel(&f, &mira, &tam, None, None).unwrap();
        let prequel_only = rel(&f, &mira, &zed, None, Some(0)).unwrap(); // ends in the prequel
        let from_b = rel(&f, &tam, &zed, Some(2), None).unwrap(); // from book 1 chapter B on
        let span = rel(&f, &zed, &guild, Some(1), Some(2)).unwrap(); // A..B inclusive
        let m_always = mem(&f, &mira, &guild, None, None).unwrap();
        let m_late = mem(&f, &zed, &guild, Some(3), None).unwrap();

        let ids = |at: Option<usize>| -> Vec<String> {
            let g = get_graph(&f.conn, &f.world, at.map(|i| f.ch[i].as_str())).unwrap();
            let mut v: Vec<String> = g.edges.into_iter().map(|e| e.id).collect();
            v.sort();
            v
        };
        let sorted = |mut v: Vec<&str>| -> Vec<String> { v.sort(); v.into_iter().map(String::from).collect() };
        // None = whole story
        assert_eq!(ids(None), sorted(vec![&always.id, &prequel_only.id, &from_b.id, &span.id, &m_always.id, &m_late.id]));
        // prequel chapter sorts before book 1 despite being created later
        assert_eq!(ids(Some(0)), sorted(vec![&always.id, &prequel_only.id, &m_always.id]));
        assert_eq!(ids(Some(1)), sorted(vec![&always.id, &span.id, &m_always.id]));
        assert_eq!(ids(Some(2)), sorted(vec![&always.id, &from_b.id, &span.id, &m_always.id]));
        assert_eq!(ids(Some(3)), sorted(vec![&always.id, &from_b.id, &m_always.id, &m_late.id]));

        // nodes are only the entries touched by surviving edges, with degree and source tags
        let g = get_graph(&f.conn, &f.world, Some(&f.ch[0])).unwrap();
        let n: Vec<(&str, i64)> = g.nodes.iter().map(|n| (n.name.as_str(), n.degree)).collect();
        assert_eq!(n, [("Guild", 1), ("Mira", 3), ("Tam", 1), ("Zed", 1)]);
        let me = g.edges.iter().find(|e| e.id == m_always.id).unwrap();
        assert_eq!((me.source.as_str(), me.kind.as_str(), me.label.as_deref(), me.directional), ("membership", "member_of", Some("Captain"), true));
        assert!(g.edges.iter().any(|e| e.source == "relationship"));
        assert!(get_graph(&f.conn, &f.world, Some("nope")).is_err());
    }

    #[test]
    fn world_chapters_follow_story_order() {
        let f = fx();
        let titles: Vec<String> = list_world_chapters(&f.conn, &f.world).unwrap().into_iter().map(|c| c.title).collect();
        assert_eq!(titles, ["Pro", "A", "B", "C"]);
    }

    #[test]
    fn deleting_entries_cascades_connections() {
        let f = fx();
        let (mira, tam, guild) = (entry(&f, "character", "Mira"), entry(&f, "character", "Tam"), entry(&f, "faction", "Guild"));
        rel(&f, &mira, &tam, None, None).unwrap();
        mem(&f, &mira, &guild, None, None).unwrap();
        mem(&f, &tam, &guild, None, None).unwrap();
        delete_entry(&f.conn, &mira).unwrap();
        assert!(list_world_relationships(&f.conn, &f.world).unwrap().is_empty());
        assert_eq!(list_group_members(&f.conn, &guild, None).unwrap().len(), 1);
        delete_entry(&f.conn, &guild).unwrap();
        assert!(list_character_memberships(&f.conn, &tam).unwrap().is_empty());
        // deleting a chapter just opens the bound (SET NULL), never deleting the link
        let r = rel(&f, &tam, &tam_other(&f), Some(2), None).unwrap();
        delete_chapter(&f.conn, &f.ch[2]).unwrap();
        assert_eq!(get_relationship(&f.conn, &r.id).unwrap().start_chapter_id, None);
    }

    fn tam_other(f: &Fx) -> String {
        entry(f, "character", "Other")
    }
}
