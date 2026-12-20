//! Family lines (IDEA.md 4.9.1): parent -> child links, partnerships, sibling links, computed relatives and
//! the focus-mode family graph.
//!
//! Parent links, partnerships and sibling links are stored. Siblings, half-siblings and step-siblings are
//! recorded by the user (`sibling_links`); the parent-based rule below is only a suggestion
//! (`FamilyData::suggested_siblings`). Grandparents, aunts and uncles, cousins and in-laws are computed from
//! those rows by the pure functions on `FamilyData`.
//!
//! Conventions
//! - A "core" parent link is `biological` or `adoptive`. Derived blood-or-legal relatives (grandparents,
//!   aunts/uncles, cousins) and the sibling suggestion follow core links only. `step`, `foster` and `guardian` links are
//!   shown as parents/children but don't make anyone a sibling, grandparent or cousin.
//! - Suggested full siblings have identical core parent sets (so two children of the same single recorded parent
//!   count as full siblings: there is no evidence otherwise); half-siblings share at least one parent but
//!   not all of them. Sibling links have no chapter range: they are always active, even with "as of chapter".
//! - Suggested step-siblings are the core children of a person's step-parents: parents linked with kind `step`, plus
//!   anyone who has a partnership with one of the person's core parents without being a core parent
//!   themselves. People who are already full or half siblings are never listed as step-siblings.
//! - Time ("as of chapter") uses the graph module's rule: a span is active when start <= chapter <= end in
//!   story order, NULL start = from the beginning, NULL end = ongoing.
use super::chapters::double_option;
use super::relationships::{active_as_of, as_of_rank, chapter_ranks, check_range, clean_opt, entry_info};
use crate::db::{new_id, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};

pub const LINK_KINDS: &[&str] = &["biological", "adoptive", "step", "foster", "guardian"];
pub const SIBLING_KINDS: &[&str] = &["full", "half", "step"];
pub const PARTNER_KINDS: &[&str] = &["marriage", "partnership", "betrothal", "other"];
pub const END_REASONS: &[&str] = &["divorce", "death", "separation", "annulment", "other"];
/// The most generations a focus graph will walk in either direction.
pub const MAX_GENERATIONS: u8 = 12;

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct FamilyLink {
    pub id: String,
    pub parent_id: String,
    pub child_id: String,
    pub kind: String,
    pub child_order: Option<i64>,
    pub start_chapter_id: Option<String>,
    pub end_chapter_id: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FamilyLinkInput {
    pub parent_id: String,
    pub child_id: String,
    /// Defaults to `biological`.
    pub kind: Option<String>,
    pub child_order: Option<i64>,
    pub start_chapter_id: Option<String>,
    pub end_chapter_id: Option<String>,
    pub notes: Option<String>,
}

/// Omitted keys are unchanged; null clears a nullable field. The two ends of a link are fixed: delete and
/// re-create to change who is linked.
#[derive(Debug, Deserialize, Default)]
pub struct FamilyLinkUpdate {
    pub kind: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub child_order: Option<Option<i64>>,
    #[serde(default, deserialize_with = "double_option")]
    pub start_chapter_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub end_chapter_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub notes: Option<Option<String>>,
}

/// A parent link seen from one character, with the other end's name.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct EntryFamilyLink {
    #[serde(flatten)]
    pub link: FamilyLink,
    pub other_entry_id: String,
    pub other_name: String,
    /// True when this entry is the parent (the other end is the child).
    pub entry_is_parent: bool,
}

/// A recorded sibling pair, stored in a fixed order (`entry_a_id` < `entry_b_id`).
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct SiblingLink {
    pub id: String,
    pub entry_a_id: String,
    pub entry_b_id: String,
    pub kind: String,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SiblingLinkInput {
    pub entry_a_id: String,
    pub entry_b_id: String,
    /// Defaults to `full`.
    pub kind: Option<String>,
    pub notes: Option<String>,
}

/// Omitted keys are unchanged; null clears the notes. The two ends are fixed.
#[derive(Debug, Deserialize, Default)]
pub struct SiblingLinkUpdate {
    pub kind: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub notes: Option<Option<String>>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct EntrySiblingLink {
    #[serde(flatten)]
    pub link: SiblingLink,
    pub other_entry_id: String,
    pub other_name: String,
}

/// A partnership. The pair is stored in a fixed order (`entry_a_id` < `entry_b_id`), so the same two people
/// are always found the same way round.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Partnership {
    pub id: String,
    pub entry_a_id: String,
    pub entry_b_id: String,
    pub kind: String,
    pub start_chapter_id: Option<String>,
    pub end_chapter_id: Option<String>,
    pub end_reason: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PartnershipInput {
    pub entry_a_id: String,
    pub entry_b_id: String,
    /// Defaults to `marriage`.
    pub kind: Option<String>,
    pub start_chapter_id: Option<String>,
    pub end_chapter_id: Option<String>,
    pub end_reason: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct PartnershipUpdate {
    pub kind: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub start_chapter_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub end_chapter_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub end_reason: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub notes: Option<Option<String>>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct EntryPartnership {
    #[serde(flatten)]
    pub partnership: Partnership,
    pub other_entry_id: String,
    pub other_name: String,
}

impl Partnership {
    /// Ended by a chapter or a recorded reason (a death may have no known chapter).
    pub fn ended(&self) -> bool {
        self.end_chapter_id.is_some() || self.end_reason.is_some()
    }
    fn other(&self, id: &str) -> &str {
        if self.entry_a_id == id { &self.entry_b_id } else { &self.entry_a_id }
    }
}

// ---------------------------------------------------------------
// Validation helpers
// ---------------------------------------------------------------

fn check_link_kind(k: &str) -> DbResult<String> {
    let t = k.trim().to_lowercase();
    if LINK_KINDS.contains(&t.as_str()) { Ok(t) } else { Err(DbError::Invalid(format!("A family link kind must be one of: {}.", LINK_KINDS.join(", ")))) }
}

fn check_partner_kind(k: &str) -> DbResult<String> {
    let t = k.trim().to_lowercase();
    if PARTNER_KINDS.contains(&t.as_str()) { Ok(t) } else { Err(DbError::Invalid(format!("A partnership kind must be one of: {}.", PARTNER_KINDS.join(", ")))) }
}

fn check_sibling_kind(k: &str) -> DbResult<String> {
    let t = k.trim().to_lowercase();
    if SIBLING_KINDS.contains(&t.as_str()) { Ok(t) } else { Err(DbError::Invalid(format!("A sibling kind must be one of: {}.", SIBLING_KINDS.join(", ")))) }
}

fn check_end_reason(r: Option<String>) -> DbResult<Option<String>> {
    match clean_opt(r) {
        None => Ok(None),
        Some(r) => {
            let t = r.to_lowercase();
            if END_REASONS.contains(&t.as_str()) { Ok(Some(t)) } else { Err(DbError::Invalid(format!("An end reason must be one of: {}.", END_REASONS.join(", ")))) }
        }
    }
}

/// The world of a character entry; rejects other entry types.
fn character_world(conn: &Connection, id: &str) -> DbResult<String> {
    let (world, ty) = entry_info(conn, id)?;
    if ty != "character" {
        return Err(DbError::Invalid("Only characters can have family links and partnerships.".into()));
    }
    Ok(world)
}

fn entry_name(conn: &Connection, id: &str) -> DbResult<String> {
    Ok(conn.query_row("SELECT name FROM entries WHERE id=?1", [id], |r| r.get(0))?)
}

/// Whether `target` is `start` itself or one of `start`'s descendants (following parent -> child links).
/// A recursive CTE; `UNION` (not `UNION ALL`) stops it on any cycle, so it always terminates.
fn is_descendant_or_self(conn: &Connection, start: &str, target: &str) -> DbResult<bool> {
    if start == target {
        return Ok(true);
    }
    let found: i64 = conn.query_row(
        "WITH RECURSIVE d(id) AS (
             SELECT child_id FROM family_links WHERE parent_id = ?1
             UNION
             SELECT l.child_id FROM family_links l JOIN d ON l.parent_id = d.id
         ) SELECT count(*) FROM d WHERE id = ?2",
        params![start, target],
        |r| r.get(0),
    )?;
    Ok(found > 0)
}

// ---------------------------------------------------------------
// Family links
// ---------------------------------------------------------------

const LINK_COLS: &str = "id, parent_id, child_id, kind, child_order, start_chapter_id, end_chapter_id, notes";

fn row_link(r: &rusqlite::Row) -> rusqlite::Result<FamilyLink> {
    Ok(FamilyLink {
        id: r.get(0)?,
        parent_id: r.get(1)?,
        child_id: r.get(2)?,
        kind: r.get(3)?,
        child_order: r.get(4)?,
        start_chapter_id: r.get(5)?,
        end_chapter_id: r.get(6)?,
        notes: r.get(7)?,
    })
}

pub fn get_family_link(conn: &Connection, id: &str) -> DbResult<FamilyLink> {
    conn.query_row(&format!("SELECT {LINK_COLS} FROM family_links WHERE id=?1"), [id], row_link)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("family link {id}")))
}

pub fn create_family_link(conn: &Connection, i: FamilyLinkInput) -> DbResult<FamilyLink> {
    if i.parent_id == i.child_id {
        return Err(DbError::Invalid("A character can't be their own parent.".into()));
    }
    let kind = check_link_kind(i.kind.as_deref().unwrap_or("biological"))?;
    let pw = character_world(conn, &i.parent_id)?;
    let cw = character_world(conn, &i.child_id)?;
    if pw != cw {
        return Err(DbError::Invalid("The parent and child must belong to the same world.".into()));
    }
    check_range(conn, &pw, &i.start_chapter_id, &i.end_chapter_id)?;
    let (pname, cname) = (entry_name(conn, &i.parent_id)?, entry_name(conn, &i.child_id)?);
    let dup: i64 = conn.query_row(
        "SELECT count(*) FROM family_links WHERE parent_id=?1 AND child_id=?2",
        params![i.parent_id, i.child_id],
        |r| r.get(0),
    )?;
    if dup > 0 {
        return Err(DbError::Invalid(format!("{pname} is already recorded as a parent of {cname}. Edit that link instead.")));
    }
    // The new link parent -> child closes a loop exactly when the parent is already below the child.
    if is_descendant_or_self(conn, &i.child_id, &i.parent_id)? {
        return Err(DbError::Invalid(format!(
            "That would make {pname} their own ancestor: {cname} is already an ancestor of {pname}."
        )));
    }
    let id = new_id();
    conn.execute(
        "INSERT INTO family_links (id, parent_id, child_id, kind, child_order, start_chapter_id, end_chapter_id, notes)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![id, i.parent_id, i.child_id, kind, i.child_order, i.start_chapter_id, i.end_chapter_id, clean_opt(i.notes)],
    )?;
    get_family_link(conn, &id)
}

pub fn update_family_link(conn: &Connection, id: &str, u: FamilyLinkUpdate) -> DbResult<FamilyLink> {
    let cur = get_family_link(conn, id)?;
    let world = character_world(conn, &cur.parent_id)?;
    let kind = match u.kind {
        Some(k) => check_link_kind(&k)?,
        None => cur.kind,
    };
    let order = u.child_order.unwrap_or(cur.child_order);
    let start = u.start_chapter_id.unwrap_or(cur.start_chapter_id);
    let end = u.end_chapter_id.unwrap_or(cur.end_chapter_id);
    let notes = match u.notes {
        Some(v) => clean_opt(v),
        None => cur.notes,
    };
    check_range(conn, &world, &start, &end)?;
    conn.execute(
        "UPDATE family_links SET kind=?1, child_order=?2, start_chapter_id=?3, end_chapter_id=?4, notes=?5 WHERE id=?6",
        params![kind, order, start, end, notes, id],
    )?;
    get_family_link(conn, id)
}

pub fn delete_family_link(conn: &Connection, id: &str) -> DbResult<()> {
    let n = conn.execute("DELETE FROM family_links WHERE id=?1", [id])?;
    if n == 0 {
        return Err(DbError::NotFound(format!("family link {id}")));
    }
    Ok(())
}

/// Every parent link the character is part of (as parent or as child), parents first, children by order.
pub fn list_entry_family_links(conn: &Connection, entry_id: &str) -> DbResult<Vec<EntryFamilyLink>> {
    entry_info(conn, entry_id)?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {LINK_COLS} FROM family_links WHERE parent_id=?1 OR child_id=?1 ORDER BY child_order IS NULL, child_order, rowid"
    ))?;
    let links = stmt.query_map([entry_id], row_link)?.collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::new();
    for l in links {
        let is_parent = l.parent_id == entry_id;
        let other = if is_parent { l.child_id.clone() } else { l.parent_id.clone() };
        let other_name = entry_name(conn, &other)?;
        out.push(EntryFamilyLink { link: l, other_entry_id: other, other_name, entry_is_parent: is_parent });
    }
    // parents (entry is the child) before children
    out.sort_by_key(|l| l.entry_is_parent);
    Ok(out)
}

// ---------------------------------------------------------------
// Sibling links
// ---------------------------------------------------------------

const SIBLING_COLS: &str = "id, entry_a_id, entry_b_id, kind, notes";

fn row_sibling(r: &rusqlite::Row) -> rusqlite::Result<SiblingLink> {
    Ok(SiblingLink { id: r.get(0)?, entry_a_id: r.get(1)?, entry_b_id: r.get(2)?, kind: r.get(3)?, notes: r.get(4)? })
}

pub fn get_sibling_link(conn: &Connection, id: &str) -> DbResult<SiblingLink> {
    conn.query_row(&format!("SELECT {SIBLING_COLS} FROM sibling_links WHERE id=?1"), [id], row_sibling)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("sibling link {id}")))
}

pub fn create_sibling_link(conn: &Connection, i: SiblingLinkInput) -> DbResult<SiblingLink> {
    if i.entry_a_id == i.entry_b_id {
        return Err(DbError::Invalid("A character can't be their own sibling.".into()));
    }
    let kind = check_sibling_kind(i.kind.as_deref().unwrap_or("full"))?;
    let aw = character_world(conn, &i.entry_a_id)?;
    let bw = character_world(conn, &i.entry_b_id)?;
    if aw != bw {
        return Err(DbError::Invalid("Both siblings must belong to the same world.".into()));
    }
    let (a, b) = if i.entry_a_id <= i.entry_b_id { (i.entry_a_id, i.entry_b_id) } else { (i.entry_b_id, i.entry_a_id) };
    let dup: i64 = conn.query_row("SELECT count(*) FROM sibling_links WHERE entry_a_id=?1 AND entry_b_id=?2", params![a, b], |r| r.get(0))?;
    if dup > 0 {
        return Err(DbError::Invalid("They are already recorded as siblings.".into()));
    }
    let id = new_id();
    conn.execute(
        "INSERT INTO sibling_links (id, entry_a_id, entry_b_id, kind, notes) VALUES (?1,?2,?3,?4,?5)",
        params![id, a, b, kind, clean_opt(i.notes)],
    )?;
    get_sibling_link(conn, &id)
}

pub fn update_sibling_link(conn: &Connection, id: &str, u: SiblingLinkUpdate) -> DbResult<SiblingLink> {
    let cur = get_sibling_link(conn, id)?;
    let kind = match u.kind {
        Some(k) => check_sibling_kind(&k)?,
        None => cur.kind,
    };
    let notes = match u.notes {
        Some(v) => clean_opt(v),
        None => cur.notes,
    };
    conn.execute("UPDATE sibling_links SET kind=?1, notes=?2 WHERE id=?3", params![kind, notes, id])?;
    get_sibling_link(conn, id)
}

pub fn delete_sibling_link(conn: &Connection, id: &str) -> DbResult<()> {
    let n = conn.execute("DELETE FROM sibling_links WHERE id=?1", [id])?;
    if n == 0 {
        return Err(DbError::NotFound(format!("sibling link {id}")));
    }
    Ok(())
}

/// Every sibling link the character is part of, ordered by the other person's name.
pub fn list_entry_sibling_links(conn: &Connection, entry_id: &str) -> DbResult<Vec<EntrySiblingLink>> {
    entry_info(conn, entry_id)?;
    let mut stmt = conn.prepare(&format!("SELECT {SIBLING_COLS} FROM sibling_links WHERE entry_a_id=?1 OR entry_b_id=?1"))?;
    let links = stmt.query_map([entry_id], row_sibling)?.collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::new();
    for l in links {
        let other = if l.entry_a_id == entry_id { l.entry_b_id.clone() } else { l.entry_a_id.clone() };
        let other_name = entry_name(conn, &other)?;
        out.push(EntrySiblingLink { link: l, other_entry_id: other, other_name });
    }
    out.sort_by(|x, y| (x.other_name.to_lowercase(), &x.link.id).cmp(&(y.other_name.to_lowercase(), &y.link.id)));
    Ok(out)
}

// ---------------------------------------------------------------
// Partnerships
// ---------------------------------------------------------------

const PARTNER_COLS: &str = "id, entry_a_id, entry_b_id, kind, start_chapter_id, end_chapter_id, end_reason, notes";

fn row_partner(r: &rusqlite::Row) -> rusqlite::Result<Partnership> {
    Ok(Partnership {
        id: r.get(0)?,
        entry_a_id: r.get(1)?,
        entry_b_id: r.get(2)?,
        kind: r.get(3)?,
        start_chapter_id: r.get(4)?,
        end_chapter_id: r.get(5)?,
        end_reason: r.get(6)?,
        notes: r.get(7)?,
    })
}

pub fn get_partnership(conn: &Connection, id: &str) -> DbResult<Partnership> {
    conn.query_row(&format!("SELECT {PARTNER_COLS} FROM partnerships WHERE id=?1"), [id], row_partner)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("partnership {id}")))
}

/// Rejects a partnership of the same kind between the same two people whose chapters overlap an existing
/// one. Remarriage (the same pair again after an ended one) and different kinds (a betrothal then a
/// marriage) are fine.
fn check_no_overlap(
    conn: &Connection, world: &str, a: &str, b: &str, kind: &str, start: &Option<String>, end: &Option<String>, except: Option<&str>,
) -> DbResult<()> {
    let ranks = chapter_ranks(conn, world)?;
    let rk = |c: &Option<String>| c.as_ref().and_then(|c| ranks.get(c).copied());
    let (s1, e1) = (rk(start).unwrap_or(i64::MIN), rk(end).unwrap_or(i64::MAX));
    let mut stmt = conn.prepare(&format!(
        "SELECT {PARTNER_COLS} FROM partnerships WHERE entry_a_id=?1 AND entry_b_id=?2 AND kind=?3"
    ))?;
    let existing = stmt.query_map(params![a, b, kind], row_partner)?.collect::<Result<Vec<_>, _>>()?;
    for p in existing {
        if Some(p.id.as_str()) == except {
            continue;
        }
        let (s2, e2) = (rk(&p.start_chapter_id).unwrap_or(i64::MIN), rk(&p.end_chapter_id).unwrap_or(i64::MAX));
        if s1 <= e2 && s2 <= e1 {
            let (an, bn) = (entry_name(conn, a)?, entry_name(conn, b)?);
            return Err(DbError::Invalid(format!(
                "{an} and {bn} already have a {kind} that overlaps those chapters. Edit it, or give the new one a later start."
            )));
        }
    }
    Ok(())
}

pub fn create_partnership(conn: &Connection, i: PartnershipInput) -> DbResult<Partnership> {
    if i.entry_a_id == i.entry_b_id {
        return Err(DbError::Invalid("A character can't be their own partner.".into()));
    }
    let kind = check_partner_kind(i.kind.as_deref().unwrap_or("marriage"))?;
    let end_reason = check_end_reason(i.end_reason)?;
    let aw = character_world(conn, &i.entry_a_id)?;
    let bw = character_world(conn, &i.entry_b_id)?;
    if aw != bw {
        return Err(DbError::Invalid("Both partners must belong to the same world.".into()));
    }
    check_range(conn, &aw, &i.start_chapter_id, &i.end_chapter_id)?;
    let (a, b) = if i.entry_a_id <= i.entry_b_id { (i.entry_a_id, i.entry_b_id) } else { (i.entry_b_id, i.entry_a_id) };
    check_no_overlap(conn, &aw, &a, &b, &kind, &i.start_chapter_id, &i.end_chapter_id, None)?;
    let id = new_id();
    conn.execute(
        "INSERT INTO partnerships (id, entry_a_id, entry_b_id, kind, start_chapter_id, end_chapter_id, end_reason, notes)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![id, a, b, kind, i.start_chapter_id, i.end_chapter_id, end_reason, clean_opt(i.notes)],
    )?;
    get_partnership(conn, &id)
}

pub fn update_partnership(conn: &Connection, id: &str, u: PartnershipUpdate) -> DbResult<Partnership> {
    let cur = get_partnership(conn, id)?;
    let world = character_world(conn, &cur.entry_a_id)?;
    let kind = match u.kind {
        Some(k) => check_partner_kind(&k)?,
        None => cur.kind,
    };
    let start = u.start_chapter_id.unwrap_or(cur.start_chapter_id);
    let end = u.end_chapter_id.unwrap_or(cur.end_chapter_id);
    let end_reason = match u.end_reason {
        Some(v) => check_end_reason(v)?,
        None => cur.end_reason,
    };
    let notes = match u.notes {
        Some(v) => clean_opt(v),
        None => cur.notes,
    };
    check_range(conn, &world, &start, &end)?;
    check_no_overlap(conn, &world, &cur.entry_a_id, &cur.entry_b_id, &kind, &start, &end, Some(id))?;
    conn.execute(
        "UPDATE partnerships SET kind=?1, start_chapter_id=?2, end_chapter_id=?3, end_reason=?4, notes=?5 WHERE id=?6",
        params![kind, start, end, end_reason, notes, id],
    )?;
    get_partnership(conn, id)
}

pub fn delete_partnership(conn: &Connection, id: &str) -> DbResult<()> {
    let n = conn.execute("DELETE FROM partnerships WHERE id=?1", [id])?;
    if n == 0 {
        return Err(DbError::NotFound(format!("partnership {id}")));
    }
    Ok(())
}

/// A character's partnerships, current ones first, then by start in story order.
pub fn list_entry_partnerships(conn: &Connection, entry_id: &str) -> DbResult<Vec<EntryPartnership>> {
    let (world, _) = entry_info(conn, entry_id)?;
    let ranks = chapter_ranks(conn, &world)?;
    let mut stmt = conn.prepare(&format!("SELECT {PARTNER_COLS} FROM partnerships WHERE entry_a_id=?1 OR entry_b_id=?1 ORDER BY rowid"))?;
    let mut ps = stmt.query_map([entry_id], row_partner)?.collect::<Result<Vec<_>, _>>()?;
    let start_rank = |p: &Partnership| p.start_chapter_id.as_ref().and_then(|c| ranks.get(c).copied()).unwrap_or(i64::MIN);
    ps.sort_by_key(|p| (p.ended(), start_rank(p)));
    let mut out = Vec::new();
    for p in ps {
        let other = p.other(entry_id).to_string();
        let other_name = entry_name(conn, &other)?;
        out.push(EntryPartnership { partnership: p, other_entry_id: other, other_name });
    }
    Ok(out)
}

// ---------------------------------------------------------------
// Pure family computations
// ---------------------------------------------------------------

/// The family rows of one world (optionally already filtered to a chapter), with the relative queries.
#[derive(Debug, Default, Clone)]
pub struct FamilyData {
    pub links: Vec<FamilyLink>,
    pub partnerships: Vec<Partnership>,
    /// Stored sibling pairs; never filtered by chapter.
    pub sibling_links: Vec<SiblingLink>,
}

type Ids = BTreeSet<String>;

fn is_core(kind: &str) -> bool {
    kind == "biological" || kind == "adoptive"
}

impl FamilyData {
    /// Every parent of `id`, whatever the link kind.
    pub fn parent_ids(&self, id: &str) -> Ids {
        self.links.iter().filter(|l| l.child_id == id).map(|l| l.parent_id.clone()).collect()
    }
    pub fn child_ids(&self, id: &str) -> Ids {
        self.links.iter().filter(|l| l.parent_id == id).map(|l| l.child_id.clone()).collect()
    }
    /// Biological and adoptive parents only.
    pub fn core_parent_ids(&self, id: &str) -> Ids {
        self.links.iter().filter(|l| l.child_id == id && is_core(&l.kind)).map(|l| l.parent_id.clone()).collect()
    }
    pub fn core_child_ids(&self, id: &str) -> Ids {
        self.links.iter().filter(|l| l.parent_id == id && is_core(&l.kind)).map(|l| l.child_id.clone()).collect()
    }
    /// Everyone `id` has (or had) a partnership with.
    pub fn partner_ids(&self, id: &str) -> Ids {
        self.partnerships
            .iter()
            .filter(|p| p.entry_a_id == id || p.entry_b_id == id)
            .map(|p| p.other(id).to_string())
            .collect()
    }

    /// Stored siblings of `id` with the given link kind.
    fn linked(&self, id: &str, kind: &str) -> Ids {
        self.sibling_links
            .iter()
            .filter(|l| l.kind == kind && (l.entry_a_id == id || l.entry_b_id == id))
            .map(|l| if l.entry_a_id == id { l.entry_b_id.clone() } else { l.entry_a_id.clone() })
            .collect()
    }

    /// (full siblings, half-siblings) recorded for `id`.
    pub fn siblings(&self, id: &str) -> (Ids, Ids) {
        (self.linked(id, "full"), self.linked(id, "half"))
    }

    /// Step-siblings recorded for `id`.
    pub fn step_siblings(&self, id: &str) -> Ids {
        self.linked(id, "step")
    }

    /// Suggestion only (nothing reads it back): (full, half, step) by the parent-based rule. People sharing a
    /// core parent are full when the core parent sets are identical, else half; step come through step-parents.
    pub fn suggested_siblings(&self, id: &str) -> (Ids, Ids, Ids) {
        let mine = self.core_parent_ids(id);
        let (mut full, mut half) = (Ids::new(), Ids::new());
        for p in &mine {
            for c in self.core_child_ids(p) {
                if c == id {
                    continue;
                }
                if self.core_parent_ids(&c) == mine { full.insert(c); } else { half.insert(c); }
            }
        }
        // a person reached through two shared parents is full, never also half
        half.retain(|h| !full.contains(h));
        let step = self.suggested_step(id, &full, &half);
        (full, half, step)
    }

    /// Core children of the person's step-parents; see the module notes.
    fn suggested_step(&self, id: &str, full: &Ids, half: &Ids) -> Ids {
        let core = self.core_parent_ids(id);
        let mut step_parents: Ids = self.links.iter().filter(|l| l.child_id == id && l.kind == "step").map(|l| l.parent_id.clone()).collect();
        for p in &core {
            for q in self.partner_ids(p) {
                if !core.contains(&q) && q != id {
                    step_parents.insert(q);
                }
            }
        }
        let mut out = Ids::new();
        for sp in step_parents {
            for c in self.core_child_ids(&sp) {
                if c != id && !full.contains(&c) && !half.contains(&c) {
                    out.insert(c);
                }
            }
        }
        out
    }

    pub fn grandparents(&self, id: &str) -> Ids {
        self.core_parent_ids(id).iter().flat_map(|p| self.core_parent_ids(p)).filter(|g| g != id).collect()
    }

    /// Full and half siblings of each of the person's core parents.
    pub fn aunts_uncles(&self, id: &str) -> Ids {
        let parents = self.core_parent_ids(id);
        let mut out = Ids::new();
        for p in &parents {
            let (f, h) = self.siblings(p);
            out.extend(f);
            out.extend(h);
        }
        out.retain(|a| a != id && !parents.contains(a));
        out
    }

    /// Core children of the person's aunts and uncles (never the person or their siblings).
    pub fn cousins(&self, id: &str) -> Ids {
        let (full, half) = self.siblings(id);
        let mut out = Ids::new();
        for au in self.aunts_uncles(id) {
            out.extend(self.core_child_ids(&au));
        }
        out.retain(|c| c != id && !full.contains(c) && !half.contains(c));
        out
    }

    /// Partners' parents and siblings, and siblings' partners.
    pub fn in_laws(&self, id: &str) -> Ids {
        let mut out = Ids::new();
        for q in self.partner_ids(id) {
            out.extend(self.core_parent_ids(&q));
            let (f, h) = self.siblings(&q);
            out.extend(f);
            out.extend(h);
        }
        let (f, h) = self.siblings(id);
        for s in f.iter().chain(h.iter()) {
            out.extend(self.partner_ids(s));
        }
        out.remove(id);
        out
    }

    /// Parents, grandparents... up to `generations` levels (any link kind), nearest first, each with its depth.
    pub fn ancestors(&self, id: &str, generations: u8) -> Vec<(String, u8)> {
        self.walk(id, generations, |x| self.parent_ids(x))
    }
    /// Children, grandchildren... up to `generations` levels (any link kind).
    pub fn descendants(&self, id: &str, generations: u8) -> Vec<(String, u8)> {
        self.walk(id, generations, |x| self.child_ids(x))
    }

    /// Like `descendants`, but allowing up to twice `MAX_GENERATIONS` (an ancestor's whole line); still cycle-safe.
    fn descendants_deep(&self, id: &str, generations: u8) -> Vec<(String, u8)> {
        self.walk_to(id, generations, 2 * MAX_GENERATIONS, |x| self.child_ids(x))
    }

    fn walk(&self, start: &str, generations: u8, next: impl Fn(&str) -> Ids) -> Vec<(String, u8)> {
        self.walk_to(start, generations, MAX_GENERATIONS, next)
    }

    fn walk_to(&self, start: &str, generations: u8, cap: u8, next: impl Fn(&str) -> Ids) -> Vec<(String, u8)> {
        let mut seen: Ids = [start.to_string()].into();
        let mut level: Vec<String> = vec![start.to_string()];
        let mut out = Vec::new();
        for depth in 1..=generations.min(cap) {
            let mut upcoming = Vec::new();
            for x in &level {
                for n in next(x) {
                    if seen.insert(n.clone()) {
                        out.push((n.clone(), depth));
                        upcoming.push(n);
                    }
                }
            }
            if upcoming.is_empty() {
                break;
            }
            level = upcoming;
        }
        out
    }
}

/// Loads every family row of a world; with `as_of`, only those active at that chapter.
fn load_family(conn: &Connection, world_id: &str, as_of: Option<&str>) -> DbResult<FamilyData> {
    let at = as_of_rank(conn, world_id, as_of)?;
    let ranks = chapter_ranks(conn, world_id)?;
    let rk = |c: &Option<String>| c.as_ref().and_then(|c| ranks.get(c).copied());
    let on = |s: &Option<String>, e: &Option<String>| at.map_or(true, |a| active_as_of(rk(s), rk(e), a));

    let mut stmt = conn.prepare(
        "SELECT l.id, l.parent_id, l.child_id, l.kind, l.child_order, l.start_chapter_id, l.end_chapter_id, l.notes
         FROM family_links l JOIN entries e ON e.id = l.parent_id WHERE e.world_id = ?1
         ORDER BY l.child_order IS NULL, l.child_order, l.rowid",
    )?;
    let links = stmt
        .query_map([world_id], row_link)?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|l| on(&l.start_chapter_id, &l.end_chapter_id))
        .collect();
    let mut stmt = conn.prepare(
        "SELECT p.id, p.entry_a_id, p.entry_b_id, p.kind, p.start_chapter_id, p.end_chapter_id, p.end_reason, p.notes
         FROM partnerships p JOIN entries e ON e.id = p.entry_a_id WHERE e.world_id = ?1 ORDER BY p.rowid",
    )?;
    let partnerships = stmt
        .query_map([world_id], row_partner)?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|p| on(&p.start_chapter_id, &p.end_chapter_id))
        .collect();
    // sibling links have no chapter range: always loaded, whatever `as_of` says
    let mut stmt = conn.prepare(
        "SELECT s.id, s.entry_a_id, s.entry_b_id, s.kind, s.notes
         FROM sibling_links s JOIN entries e ON e.id = s.entry_a_id WHERE e.world_id = ?1 ORDER BY s.rowid",
    )?;
    let sibling_links = stmt.query_map([world_id], row_sibling)?.collect::<Result<Vec<_>, _>>()?;
    Ok(FamilyData { links, partnerships, sibling_links })
}

// ---------------------------------------------------------------
// Sibling seed and suggestions
// ---------------------------------------------------------------

/// One-off, run by the migration that adds `sibling_links`: stores a row for every pair the old parent-based rule
/// (`suggested_siblings`) finds, in every world, so existing trees keep showing the same siblings. Chapter ranges
/// are ignored; a pair found as more than one kind is stored once, full over half over step. Existing rows are
/// kept (`INSERT OR IGNORE`), so running it again adds nothing. Returns the number of rows added.
pub fn seed_sibling_links(conn: &Connection) -> DbResult<usize> {
    let worlds: Vec<String> = conn.prepare("SELECT id FROM worlds ORDER BY rowid")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let rank = |k: &str| SIBLING_KINDS.iter().position(|x| *x == k).unwrap_or(usize::MAX);
    let mut added = 0;
    for w in worlds {
        // only parent links and partnerships drive the rule; stored sibling rows must not
        let data = FamilyData { sibling_links: Vec::new(), ..load_family(conn, &w, None)? };
        let children: Ids = data.links.iter().map(|l| l.child_id.clone()).collect();
        let mut pairs: std::collections::BTreeMap<(String, String), &str> = std::collections::BTreeMap::new();
        for p in &children {
            let (full, half, step) = data.suggested_siblings(p);
            for (kind, set) in [("full", full), ("half", half), ("step", step)] {
                for q in set {
                    let key = if *p < q { (p.clone(), q) } else { (q, p.clone()) };
                    let cur = pairs.entry(key).or_insert(kind);
                    if rank(kind) < rank(cur) {
                        *cur = kind;
                    }
                }
            }
        }
        for ((a, b), kind) in pairs {
            added += conn.execute(
                "INSERT OR IGNORE INTO sibling_links (id, entry_a_id, entry_b_id, kind) VALUES (?1,?2,?3,?4)",
                params![new_id(), a, b, kind],
            )?;
        }
    }
    Ok(added)
}

/// Someone the parent-based rule says is a sibling of the entry, not yet recorded.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct SiblingSuggestion {
    pub entry_id: String,
    pub name: String,
    pub slug: String,
    pub kind: String,
}

/// `suggested_siblings` for the entry (ignoring chapter ranges), minus anyone already linked to it as a sibling of
/// any kind, sorted by name (case-insensitive) then id. Nothing is stored.
pub fn suggest_entry_siblings(conn: &Connection, entry_id: &str) -> DbResult<Vec<SiblingSuggestion>> {
    let (world, _) = entry_info(conn, entry_id)?;
    let data = load_family(conn, &world, None)?;
    let (f, h) = data.siblings(entry_id);
    let linked: Ids = f.into_iter().chain(h).chain(data.step_siblings(entry_id)).collect();
    let (full, half, step) = data.suggested_siblings(entry_id);
    let mut out = Vec::new();
    for (kind, set) in [("full", full), ("half", half), ("step", step)] {
        for id in set {
            if linked.contains(&id) {
                continue;
            }
            let (name, slug): (String, String) =
                conn.query_row("SELECT name, slug FROM entries WHERE id=?1", [&id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            out.push(SiblingSuggestion { entry_id: id, name, slug, kind: kind.into() });
        }
    }
    out.sort_by(|x, y| (x.name.to_lowercase(), &x.entry_id).cmp(&(y.name.to_lowercase(), &y.entry_id)));
    Ok(out)
}

// ---------------------------------------------------------------
// Focus graph
// ---------------------------------------------------------------

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct FamilyNode {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub profile_asset_id: Option<String>,
    /// From the entry's `born` / `died` infobox fields, when filled in.
    pub born: Option<String>,
    pub died: Option<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct FamilyGraph {
    pub focus_id: String,
    pub nodes: Vec<FamilyNode>,
    /// Parent -> child edges between the nodes.
    pub links: Vec<FamilyLink>,
    pub partnerships: Vec<Partnership>,
    /// Stored sibling links between the nodes.
    pub sibling_links: Vec<SiblingLink>,
    /// With `whole_family`, the number of people the tree would have had before it was cut to `MAX_TREE_PEOPLE`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated_from: Option<usize>,
}

fn field_text(fields: &Value, key: &str) -> Option<String> {
    match fields.get(key)? {
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn load_node(conn: &Connection, id: &str) -> DbResult<FamilyNode> {
    let (name, slug, profile, fields): (String, String, Option<String>, String) = conn.query_row(
        "SELECT name, slug, profile_asset_id, fields FROM entries WHERE id=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let fields: Value = serde_json::from_str(&fields).unwrap_or(Value::Null);
    Ok(FamilyNode { id: id.into(), name, slug, profile_asset_id: profile, born: field_text(&fields, "born"), died: field_text(&fields, "died") })
}

/// The most people a whole-family tree shows; a bigger family is cut to the nearest.
pub const MAX_TREE_PEOPLE: usize = 150;

/// Keeps the focus, then the people nearest to them (by total steps up and down, ties favouring descendants over
/// ancestors' lines, then lowercase name, then id), each with their partners and any co-parents who are not
/// blood relatives of their own. People with no rank (a spouse's own family) come only through those, so no card
/// floats unconnected. Couples may take it a little over the cap.
fn nearest_people(conn: &Connection, data: &FamilyData, shown: &Ids, rank: &HashMap<String, (u8, u8)>, focus: &str) -> DbResult<Ids> {
    let far = (u8::MAX, u8::MAX);
    let mut order: Vec<((u8, u8), String, &String)> = Vec::with_capacity(shown.len());
    for id in shown {
        let name: String = conn.query_row("SELECT name FROM entries WHERE id=?1", [id], |r| r.get(0))?;
        order.push((rank.get(id).copied().unwrap_or(far), name.to_lowercase(), id));
    }
    order.sort();
    let mut kept: Ids = Ids::new();
    let mut keep = |kept: &mut Ids, id: &str| {
        if kept.insert(id.to_string()) {
            for q in data.partner_ids(id) {
                if shown.contains(&q) {
                    kept.insert(q);
                }
            }
            for p in data.parent_ids(id) {
                if shown.contains(&p) && !rank.contains_key(&p) {
                    kept.insert(p);
                }
            }
        }
    };
    keep(&mut kept, focus);
    for (_, _, id) in order {
        if kept.len() >= MAX_TREE_PEOPLE {
            break;
        }
        if !rank.contains_key(id) {
            continue;
        }
        keep(&mut kept, id);
    }
    Ok(kept)
}

/// The people within `ancestors` generations above and `descendants` below the focus character, with the
/// links and partnerships among them, as of a chapter (None = the whole story).
///
/// Who is included: the focus; their ancestors and descendants (any link kind); the co-parents of the
/// descendants (a child's other parent, married or not); and the partners of everyone shown (so couples are
/// complete). With `include_spouse_families`, each partner's own ancestors and descendants (same limits) are
/// shown too. Siblings, uncles and cousins are not drawn unless they fall in those sets: they are listed
/// by `character_relatives`. With `whole_family`, the stored siblings of the focus and of each ancestor shown
/// (one step, any kind) join as extra roots at the same generation, with their descendants, when they have no
/// recorded parent of their own. Generations are capped at `MAX_GENERATIONS`.
pub fn get_family_graph(
    conn: &Connection, entry_id: &str, ancestors: u8, descendants: u8, include_spouse_families: bool, whole_family: bool,
    as_of_chapter_id: Option<&str>,
) -> DbResult<FamilyGraph> {
    let world = character_world(conn, entry_id)?;
    let data = load_family(conn, &world, as_of_chapter_id)?;
    let (up, down) = (ancestors.min(MAX_GENERATIONS), descendants.min(MAX_GENERATIONS));

    let mut shown: Ids = [entry_id.to_string()].into();
    // Distance from the focus as (steps up + steps down, steps up); only used to cut a whole family.
    let mut rank: HashMap<String, (u8, u8)> = HashMap::from([(entry_id.to_string(), (0, 0))]);
    let mut descendant_set = Ids::new();
    if whole_family {
        // everyone descended from the focus or from any of their ancestors, k steps up reaching k + `down` steps down
        // each root is (person, k steps up, rank); a root reaches k + `down` steps down
        let mut roots = vec![(entry_id.to_string(), 0u8, (0u8, 0u8))];
        roots.extend(data.ancestors(entry_id, up).into_iter().map(|(a, k)| (a, k, (k, k))));
        // A root's stored sibling (any kind) is a root too, one step only, at the same generation, but only when it
        // has no recorded parent: one with parents is already reached through them (or deliberately not, when they
        // are past the generation limit). Its rank is its real distance, a child of the shared ancestor k + 1 up.
        let mut siblings = Vec::new();
        for (root, k, _) in &roots {
            let (full, half) = data.siblings(root);
            for s in full.into_iter().chain(half).chain(data.step_siblings(root)) {
                if data.parent_ids(&s).is_empty() {
                    siblings.push((s, *k, (k.saturating_add(2), k.saturating_add(1))));
                }
            }
        }
        roots.extend(siblings);
        for (root, k, root_rank) in roots {
            let r = rank.entry(root.clone()).or_insert(root_rank);
            *r = (*r).min(root_rank);
            shown.insert(root.clone());
            for (d, j) in data.descendants_deep(&root, k.saturating_add(down)) {
                let key = (root_rank.0.saturating_add(j), root_rank.1);
                let r = rank.entry(d.clone()).or_insert(key);
                *r = (*r).min(key);
                descendant_set.insert(d.clone());
                shown.insert(d);
            }
        }
    } else {
        shown.extend(data.ancestors(entry_id, up).into_iter().map(|(i, _)| i));
        for (d, _) in data.descendants(entry_id, down) {
            descendant_set.insert(d.clone());
            shown.insert(d);
        }
    }
    // co-parents of the descendants (a child's other parent)
    for d in &descendant_set {
        shown.extend(data.parent_ids(d));
    }
    // partners of everyone so far
    let partners_of = |set: &Ids| -> Ids { set.iter().flat_map(|p| data.partner_ids(p)).collect() };
    let spouses = partners_of(&shown);
    shown.extend(spouses.iter().cloned());
    if include_spouse_families {
        for s in &spouses {
            shown.extend(data.ancestors(s, up).into_iter().map(|(i, _)| i));
            for (d, _) in data.descendants(s, down) {
                shown.extend(data.parent_ids(&d));
                shown.insert(d);
            }
        }
        let more = partners_of(&shown);
        shown.extend(more);
    }

    let mut truncated_from = None;
    if whole_family && shown.len() > MAX_TREE_PEOPLE {
        truncated_from = Some(shown.len());
        shown = nearest_people(conn, &data, &shown, &rank, entry_id)?;
    }

    let mut nodes = shown.iter().map(|id| load_node(conn, id)).collect::<DbResult<Vec<_>>>()?;
    nodes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    let links = data.links.into_iter().filter(|l| shown.contains(&l.parent_id) && shown.contains(&l.child_id)).collect();
    let partnerships =
        data.partnerships.into_iter().filter(|p| shown.contains(&p.entry_a_id) && shown.contains(&p.entry_b_id)).collect();
    let sibling_links =
        data.sibling_links.into_iter().filter(|l| shown.contains(&l.entry_a_id) && shown.contains(&l.entry_b_id)).collect();
    Ok(FamilyGraph { focus_id: entry_id.into(), nodes, links, partnerships, sibling_links, truncated_from })
}

// ---------------------------------------------------------------
// Relatives for the infobox
// ---------------------------------------------------------------

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Relative {
    pub id: String,
    pub name: String,
    pub slug: String,
}

/// A parent or child, with the kind of the link between them.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct LinkedRelative {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub kind: String,
    pub link_id: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct PartnerRelative {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub kind: String,
    pub ended: bool,
    pub end_reason: Option<String>,
    pub partnership_id: String,
}

/// Everything about a character's family the infobox shows. Parents, partners, children and siblings are stored rows; grandparents, aunts/uncles, cousins and in-laws are computed from them.
#[derive(Debug, Serialize, Clone, PartialEq, Default)]
pub struct CharacterRelatives {
    pub parents: Vec<LinkedRelative>,
    pub partners: Vec<PartnerRelative>,
    pub children: Vec<LinkedRelative>,
    pub siblings: Vec<Relative>,
    pub half_siblings: Vec<Relative>,
    pub step_siblings: Vec<Relative>,
    pub grandparents: Vec<Relative>,
    pub aunts_uncles: Vec<Relative>,
    pub cousins: Vec<Relative>,
    pub in_laws: Vec<Relative>,
}

pub fn character_relatives(conn: &Connection, entry_id: &str) -> DbResult<CharacterRelatives> {
    let world = character_world(conn, entry_id)?;
    let data = load_family(conn, &world, None)?;
    let mut names: HashMap<String, (String, String)> = HashMap::new();
    let mut who = |id: &String| -> DbResult<(String, String)> {
        if let Some(v) = names.get(id) {
            return Ok(v.clone());
        }
        let v: (String, String) = conn.query_row("SELECT name, slug FROM entries WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        names.insert(id.clone(), v.clone());
        Ok(v)
    };
    let mut rel = |ids: Ids| -> DbResult<Vec<Relative>> {
        let mut v = Vec::new();
        for id in ids {
            let (name, slug) = who(&id)?;
            v.push(Relative { id, name, slug });
        }
        v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
        Ok(v)
    };

    let (full, half) = data.siblings(entry_id);
    let mut out = CharacterRelatives {
        siblings: rel(full)?,
        half_siblings: rel(half)?,
        step_siblings: rel(data.step_siblings(entry_id))?,
        grandparents: rel(data.grandparents(entry_id))?,
        aunts_uncles: rel(data.aunts_uncles(entry_id))?,
        cousins: rel(data.cousins(entry_id))?,
        in_laws: rel(data.in_laws(entry_id))?,
        ..Default::default()
    };
    // parents in link order; children by child_order then link order (the rows are already so ordered)
    for l in data.links.iter().filter(|l| l.child_id == entry_id) {
        let (name, slug) = who(&l.parent_id)?;
        out.parents.push(LinkedRelative { id: l.parent_id.clone(), name, slug, kind: l.kind.clone(), link_id: l.id.clone() });
    }
    for l in data.links.iter().filter(|l| l.parent_id == entry_id) {
        let (name, slug) = who(&l.child_id)?;
        out.children.push(LinkedRelative { id: l.child_id.clone(), name, slug, kind: l.kind.clone(), link_id: l.id.clone() });
    }
    let mut ps: Vec<&Partnership> = data.partnerships.iter().filter(|p| p.entry_a_id == entry_id || p.entry_b_id == entry_id).collect();
    ps.sort_by_key(|p| p.ended());
    for p in ps {
        let other = p.other(entry_id).to_string();
        let (name, slug) = who(&other)?;
        out.partners.push(PartnerRelative {
            id: other, name, slug, kind: p.kind.clone(), ended: p.ended(), end_reason: p.end_reason.clone(), partnership_id: p.id.clone(),
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------
// Image export
// ---------------------------------------------------------------

/// Largest tree image accepted (decoded).
const MAX_IMAGE_BYTES: usize = 64 * 1024 * 1024;

/// Writes an exported family-tree image. `format` is `svg` (`data` is the SVG text) or `png` (`data` is the
/// base64 of the PNG bytes). The destination must be an absolute path ending in the matching extension.
/// Returns the number of bytes written. The write is atomic, like the DOCX export's.
pub fn write_family_image(dest: &std::path::Path, format: &str, data: &str) -> DbResult<u64> {
    let bytes = family_image_bytes(format, data)?;
    crate::export::check_dest_ext(dest, format)?;
    crate::export::write_atomic(dest, &bytes)?;
    Ok(bytes.len() as u64)
}

/// The image file's bytes, validated (`format` as for `write_family_image`). The browser build downloads these directly.
pub fn family_image_bytes(format: &str, data: &str) -> DbResult<Vec<u8>> {
    use base64::Engine;
    let bytes: Vec<u8> = match format {
        "svg" => {
            let head = data.trim_start();
            if !(head.starts_with("<svg") || head.starts_with("<?xml")) || !data.contains("<svg") {
                return Err(DbError::Invalid("That isn't an SVG image.".into()));
            }
            data.as_bytes().to_vec()
        }
        "png" => {
            let b = base64::engine::general_purpose::STANDARD
                .decode(data.trim())
                .map_err(|_| DbError::Invalid("The PNG data could not be decoded.".into()))?;
            if !b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
                return Err(DbError::Invalid("That isn't a PNG image.".into()));
            }
            b
        }
        _ => return Err(DbError::Invalid("A family tree can be exported as svg or png.".into())),
    };
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(DbError::Invalid("That image is too large to save.".into()));
    }
    Ok(bytes)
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
        ch: Vec<String>, // story order: prequel prologue, then book 1 chapters A, B, C
    }

    fn fx() -> Fx {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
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

    impl Fx {
        fn person(&self, name: &str) -> String {
            create_entry(&self.conn, &self.world, "character", name).unwrap().summary.id
        }
        fn link(&self, parent: &str, child: &str, kind: &str) -> DbResult<FamilyLink> {
            self.link_span(parent, child, kind, None, None)
        }
        fn link_span(&self, parent: &str, child: &str, kind: &str, s: Option<usize>, e: Option<usize>) -> DbResult<FamilyLink> {
            create_family_link(
                &self.conn,
                FamilyLinkInput {
                    parent_id: parent.into(),
                    child_id: child.into(),
                    kind: Some(kind.into()),
                    child_order: None,
                    start_chapter_id: s.map(|i| self.ch[i].clone()),
                    end_chapter_id: e.map(|i| self.ch[i].clone()),
                    notes: None,
                },
            )
        }
        fn bio(&self, parent: &str, child: &str) {
            self.link(parent, child, "biological").unwrap();
        }
        fn partner(&self, a: &str, b: &str, kind: &str, s: Option<usize>, e: Option<usize>) -> DbResult<Partnership> {
            create_partnership(
                &self.conn,
                PartnershipInput {
                    entry_a_id: a.into(),
                    entry_b_id: b.into(),
                    kind: Some(kind.into()),
                    start_chapter_id: s.map(|i| self.ch[i].clone()),
                    end_chapter_id: e.map(|i| self.ch[i].clone()),
                    end_reason: None,
                    notes: None,
                },
            )
        }
        fn data(&self) -> FamilyData {
            load_family(&self.conn, &self.world, None).unwrap()
        }
        fn names(&self, ids: &Ids) -> Vec<String> {
            let mut v: Vec<String> = ids.iter().map(|i| entry_name(&self.conn, i).unwrap()).collect();
            v.sort();
            v
        }
    }

    fn ids(v: &[&str]) -> Ids {
        v.iter().map(|s| s.to_string()).collect()
    }

    // ---------- links: validation ----------

    #[test]
    fn link_validation() {
        let f = fx();
        let (a, b) = (f.person("Ada"), f.person("Bo"));
        let place = create_entry(&f.conn, &f.world, "place", "Marsh").unwrap().summary.id;
        assert!(f.link(&a, &a, "biological").is_err());
        assert!(f.link(&a, &place, "biological").unwrap_err().to_string().contains("characters"));
        assert!(f.link(&place, &a, "biological").is_err());
        assert!(f.link(&a, &b, "cousin").unwrap_err().to_string().contains("kind"));
        assert!(matches!(f.link(&a, "nope", "biological"), Err(DbError::NotFound(_))));
        // default kind
        let l = create_family_link(
            &f.conn,
            FamilyLinkInput { parent_id: a.clone(), child_id: b.clone(), kind: None, child_order: Some(2), start_chapter_id: None, end_chapter_id: None, notes: Some("  x ".into()) },
        )
        .unwrap();
        assert_eq!((l.kind.as_str(), l.child_order, l.notes.as_deref()), ("biological", Some(2), Some("x")));
        // all kinds accepted
        for (i, k) in LINK_KINDS.iter().enumerate() {
            let c = f.person(&format!("Kid{i}"));
            assert_eq!(f.link(&a, &c, k).unwrap().kind, *k);
        }
    }

    #[test]
    fn duplicate_link_has_a_clear_error() {
        let f = fx();
        let (a, b) = (f.person("Ada"), f.person("Bo"));
        f.bio(&a, &b);
        let e = f.link(&a, &b, "adoptive").unwrap_err().to_string();
        assert!(e.contains("Ada") && e.contains("already recorded as a parent of Bo"), "{e}");
    }

    #[test]
    fn links_must_share_a_world() {
        let f = fx();
        let a = f.person("Ada");
        conn_world2(&f);
        let other: String = f.conn.query_row("SELECT id FROM entries WHERE name='Alien'", [], |r| r.get(0)).unwrap();
        assert!(f.link(&a, &other, "biological").unwrap_err().to_string().contains("same world"));
        assert!(f.partner(&a, &other, "marriage", None, None).unwrap_err().to_string().contains("same world"));
    }

    fn conn_world2(f: &Fx) {
        f.conn.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2', 'Other', 'x', 'x')", []).unwrap();
        create_entry(&f.conn, "w2", "character", "Alien").unwrap();
    }

    #[test]
    fn link_chapter_range_uses_story_order() {
        let f = fx();
        let (a, b, c) = (f.person("Ada"), f.person("Bo"), f.person("Cy"));
        // prologue of the earlier book (index 0) precedes chapter C (index 3) even though it was created later
        f.link_span(&a, &b, "adoptive", Some(0), Some(3)).unwrap();
        let e = f.link_span(&a, &c, "adoptive", Some(3), Some(0)).unwrap_err().to_string();
        assert!(e.contains("start chapter comes after"), "{e}");
        let bad = create_family_link(
            &f.conn,
            FamilyLinkInput { parent_id: a.clone(), child_id: c.clone(), kind: None, child_order: None, start_chapter_id: Some("nope".into()), end_chapter_id: None, notes: None },
        );
        assert!(bad.is_err());
    }

    #[test]
    fn link_update_and_delete() {
        let f = fx();
        let (a, b) = (f.person("Ada"), f.person("Bo"));
        let l = f.link(&a, &b, "foster").unwrap();
        let u = update_family_link(
            &f.conn,
            &l.id,
            FamilyLinkUpdate {
                kind: Some("adoptive".into()),
                child_order: Some(Some(1)),
                start_chapter_id: Some(Some(f.ch[1].clone())),
                notes: Some(Some(" taken in ".into())),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!((u.kind.as_str(), u.child_order, u.notes.as_deref()), ("adoptive", Some(1), Some("taken in")));
        assert_eq!(u.start_chapter_id.as_deref(), Some(f.ch[1].as_str()));
        let u = update_family_link(&f.conn, &l.id, FamilyLinkUpdate { child_order: Some(None), start_chapter_id: Some(None), ..Default::default() }).unwrap();
        assert_eq!((u.child_order, u.start_chapter_id), (None, None));
        assert!(update_family_link(&f.conn, &l.id, FamilyLinkUpdate { kind: Some("x".into()), ..Default::default() }).is_err());
        assert!(update_family_link(
            &f.conn, &l.id,
            FamilyLinkUpdate { start_chapter_id: Some(Some(f.ch[3].clone())), end_chapter_id: Some(Some(f.ch[1].clone())), ..Default::default() }
        ).is_err());
        delete_family_link(&f.conn, &l.id).unwrap();
        assert!(matches!(delete_family_link(&f.conn, &l.id), Err(DbError::NotFound(_))));
        assert!(matches!(get_family_link(&f.conn, &l.id), Err(DbError::NotFound(_))));
    }

    #[test]
    fn deleting_a_character_removes_their_links_and_partnerships() {
        let f = fx();
        let (a, b, c) = (f.person("Ada"), f.person("Bo"), f.person("Cy"));
        f.bio(&a, &b);
        f.partner(&a, &c, "marriage", None, None).unwrap();
        delete_entry(&f.conn, &a).unwrap();
        let n: i64 = f.conn.query_row("SELECT (SELECT count(*) FROM family_links) + (SELECT count(*) FROM partnerships)", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    // ---------- cycles ----------

    #[test]
    fn cycles_are_rejected_direct_and_deep() {
        let f = fx();
        let (a, b) = (f.person("Ada"), f.person("Bo"));
        f.bio(&a, &b);
        // B as A's parent: direct two-cycle
        let e = f.link(&b, &a, "biological").unwrap_err().to_string();
        assert!(e.contains("their own ancestor"), "{e}");

        // a 40-generation chain: nobody can be made the parent of their own ancestor
        let chain: Vec<String> = (0..40).map(|i| f.person(&format!("G{i}"))).collect();
        for w in chain.windows(2) {
            f.bio(&w[0], &w[1]);
        }
        let e = f.link(&chain[39], &chain[0], "biological").unwrap_err().to_string();
        assert!(e.contains("their own ancestor"), "{e}");
        assert!(f.link(&chain[25], &chain[3], "step").is_err());
        assert!(f.link(&chain[39], &chain[10], "foster").is_err());
        // ...but skipping generations downward is fine (a grandparent can also be recorded as a guardian)
        f.link(&chain[0], &chain[5], "guardian").unwrap();
        // a diamond: two paths down is not a cycle
        let (p, q, r, s) = (f.person("P"), f.person("Q"), f.person("R"), f.person("S"));
        f.bio(&p, &q); f.bio(&p, &r); f.bio(&q, &s); f.bio(&r, &s);
        assert!(f.link(&s, &p, "biological").is_err());
        assert!(f.link(&s, &q, "biological").is_err());
        // a link that is rejected leaves nothing behind
        let n: i64 = f.conn.query_row("SELECT count(*) FROM family_links WHERE parent_id=?1", [&s], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn cycle_check_terminates_even_if_the_stored_data_already_loops() {
        // Corrupt data (inserted around the API) must not hang the check.
        let f = fx();
        let (a, b, c) = (f.person("Ada"), f.person("Bo"), f.person("Cy"));
        f.bio(&a, &b);
        f.bio(&b, &c);
        f.conn.execute("PRAGMA ignore_check_constraints = ON", []).ok();
        f.conn.execute("INSERT INTO family_links (id, parent_id, child_id, kind) VALUES ('loop', ?1, ?2, 'biological')", params![c, a]).unwrap();
        let d = f.person("Di");
        assert!(f.link(&d, &a, "biological").is_ok());
        assert!(f.link(&a, &d, "biological").is_err());
        // and the walkers terminate too
        assert!(f.data().ancestors(&a, 12).len() <= 4);
    }

    // ---------- partnerships ----------

    #[test]
    fn partnership_validation_and_normalised_order() {
        let f = fx();
        let (a, b) = (f.person("Ada"), f.person("Bo"));
        let place = create_entry(&f.conn, &f.world, "place", "Marsh").unwrap().summary.id;
        assert!(f.partner(&a, &a, "marriage", None, None).is_err());
        assert!(f.partner(&a, &place, "marriage", None, None).is_err());
        assert!(f.partner(&a, &b, "fling", None, None).is_err());
        let p = f.partner(&b, &a, "marriage", None, None).unwrap();
        // stored with a fixed pair order whichever way round it was entered
        assert!(p.entry_a_id < p.entry_b_id);
        assert!(p.entry_a_id == a || p.entry_a_id == b);
        let bad_reason = create_partnership(
            &f.conn,
            PartnershipInput { entry_a_id: a.clone(), entry_b_id: b.clone(), kind: Some("betrothal".into()), start_chapter_id: None, end_chapter_id: None, end_reason: Some("boredom".into()), notes: None },
        );
        assert!(bad_reason.unwrap_err().to_string().contains("end reason"));
    }

    #[test]
    fn remarriage_is_allowed_but_overlap_is_not() {
        let f = fx();
        let (a, b) = (f.person("Ada"), f.person("Bo"));
        f.partner(&a, &b, "marriage", Some(0), Some(1)).unwrap();
        // the same pair again, later: remarriage
        f.partner(&b, &a, "marriage", Some(2), None).unwrap();
        // overlapping the open-ended second one
        let e = f.partner(&a, &b, "marriage", Some(3), None).unwrap_err().to_string();
        assert!(e.contains("already have a marriage that overlaps"), "{e}");
        // inclusive bounds: starting on the chapter an earlier one ends is an overlap
        assert!(f.partner(&a, &b, "marriage", Some(1), Some(1)).is_err());
        // a different kind may overlap (a betrothal leading into the marriage)
        f.partner(&a, &b, "betrothal", Some(1), Some(2)).unwrap();
        // a whole-story one overlaps everything of its kind
        assert!(f.partner(&a, &b, "marriage", None, None).is_err());
    }

    #[test]
    fn partnership_update_rechecks_overlap_and_range() {
        let f = fx();
        let (a, b) = (f.person("Ada"), f.person("Bo"));
        let first = f.partner(&a, &b, "marriage", Some(0), Some(1)).unwrap();
        let second = f.partner(&a, &b, "marriage", Some(2), None).unwrap();
        // widening the first into the second is an overlap; editing it in place is not
        assert!(update_partnership(&f.conn, &first.id, PartnershipUpdate { end_chapter_id: Some(Some(f.ch[3].clone())), ..Default::default() }).is_err());
        let u = update_partnership(
            &f.conn,
            &first.id,
            PartnershipUpdate { end_reason: Some(Some("Divorce".into())), notes: Some(Some(" bitter ".into())), ..Default::default() },
        )
        .unwrap();
        assert_eq!((u.end_reason.as_deref(), u.notes.as_deref()), (Some("divorce"), Some("bitter")));
        assert!(u.ended());
        assert!(update_partnership(&f.conn, &second.id, PartnershipUpdate { start_chapter_id: Some(Some(f.ch[3].clone())), end_chapter_id: Some(Some(f.ch[2].clone())), ..Default::default() }).is_err());
        let cleared = update_partnership(&f.conn, &first.id, PartnershipUpdate { end_reason: Some(None), end_chapter_id: Some(None), ..Default::default() });
        assert!(cleared.is_err(), "clearing the end makes it overlap the second marriage");
        delete_partnership(&f.conn, &second.id).unwrap();
        assert!(matches!(delete_partnership(&f.conn, &second.id), Err(DbError::NotFound(_))));
    }

    #[test]
    fn listing_entry_links_and_partnerships() {
        let f = fx();
        let (m, d, k, x) = (f.person("Mother"), f.person("Dad"), f.person("Kid"), f.person("Ex"));
        f.bio(&m, &k);
        f.bio(&d, &k);
        let kid2 = f.person("Kid2");
        f.bio(&k, &kid2);
        f.partner(&m, &x, "marriage", Some(0), Some(1)).unwrap();
        f.partner(&m, &d, "marriage", Some(2), None).unwrap();
        let ls = list_entry_family_links(&f.conn, &k).unwrap();
        assert_eq!(ls.len(), 3);
        assert!(!ls[0].entry_is_parent && !ls[1].entry_is_parent && ls[2].entry_is_parent);
        assert_eq!(ls[2].other_name, "Kid2");
        let ps = list_entry_partnerships(&f.conn, &m).unwrap();
        // the current marriage first, the earlier (ended) one after; the other end is named from Mother's side
        assert_eq!(ps.iter().map(|p| p.other_name.as_str()).collect::<Vec<_>>(), vec!["Dad", "Ex"]);
        assert!(!ps[0].partnership.ended() && ps[1].partnership.ended());
    }

    // ---------- computed relatives ----------

    /// Gran+Grandpa -> Mum; Mum+Dad -> Alex, Bea; Mum+Stepdad(x) ->  Cal (half of Alex and Bea);
    /// Dad+Wife2 -> Dee (half); Uncle(Mum's full brother) -> Cuz; Aunt(Dad's sister) -> Cuz2.
    struct Tree {
        f: Fx,
        gran: String, grandpa: String, mum: String, dad: String, alex: String, bea: String, cal: String, ex: String,
        dee: String, wife2: String, uncle: String, cuz: String, aunt: String, cuz2: String,
    }

    fn tree() -> Tree {
        let f = fx();
        let n = |s: &str| f.person(s);
        let (gran, grandpa, mum, dad, alex, bea, cal, ex, dee, wife2, uncle, cuz, aunt, cuz2) = (
            n("Gran"), n("Grandpa"), n("Mum"), n("Dad"), n("Alex"), n("Bea"), n("Cal"), n("Ex"), n("Dee"), n("Wife2"), n("Uncle"), n("Cuz"), n("Aunt"), n("Cuz2"),
        );
        for p in [&gran, &grandpa] { f.bio(p, &mum); f.bio(p, &uncle); }
        f.bio(&mum, &alex); f.bio(&dad, &alex);
        f.bio(&mum, &bea); f.bio(&dad, &bea);
        f.bio(&mum, &cal); f.bio(&ex, &cal);
        f.bio(&dad, &dee); f.bio(&wife2, &dee);
        f.bio(&uncle, &cuz);
        let dad_parent = n("DadMum");
        f.bio(&dad_parent, &dad); f.bio(&dad_parent, &aunt);
        f.bio(&aunt, &cuz2);
        f.partner(&gran, &grandpa, "marriage", None, None).unwrap();
        f.partner(&mum, &dad, "marriage", None, None).unwrap();
        f.partner(&dad, &wife2, "marriage", Some(2), None).unwrap();
        f.partner(&mum, &ex, "partnership", Some(0), Some(1)).unwrap();
        seed_sibling_links(&f.conn).unwrap();
        Tree { f, gran, grandpa, mum, dad, alex, bea, cal, ex, dee, wife2, uncle, cuz, aunt, cuz2 }
    }

    #[test]
    fn suggested_siblings_follow_the_old_rules() {
        let t = tree();
        let d = t.f.data();
        let (full, half, _) = d.suggested_siblings(&t.alex);
        assert_eq!(t.f.names(&full), vec!["Bea"]);
        assert_eq!(t.f.names(&half), vec!["Cal", "Dee"]);
        let (full, half, _) = d.suggested_siblings(&t.cal);
        assert!(full.is_empty());
        assert_eq!(t.f.names(&half), vec!["Alex", "Bea"]);
        // Mum's own full sibling
        assert_eq!(t.f.names(&d.suggested_siblings(&t.mum).0), vec!["Uncle"]);
        // no parents, no siblings
        assert_eq!(d.suggested_siblings(&t.gran), (Ids::new(), Ids::new(), Ids::new()));
    }

    #[test]
    fn unknown_second_parent_still_gives_siblings() {
        let f = fx();
        let (m, a, b, c) = (f.person("Mum"), f.person("A"), f.person("B"), f.person("C"));
        f.bio(&m, &a);
        f.bio(&m, &b);
        let d = f.data();
        // both have the same single recorded parent: nothing says they differ, so they are full siblings
        assert_eq!(f.names(&d.suggested_siblings(&a).0), vec!["B"]);
        // once one of them gets a second parent, they become half-siblings
        let dad = f.person("Dad");
        f.bio(&dad, &b);
        let d = f.data();
        let (full, half, _) = d.suggested_siblings(&a);
        assert!(full.is_empty());
        assert_eq!(f.names(&half), vec!["B"]);
        let _ = c;
    }

    #[test]
    fn adoptive_counts_but_step_foster_guardian_do_not_make_siblings() {
        let f = fx();
        let (p, bio, adopted, fostered, ward, stepchild) =
            (f.person("P"), f.person("Bio"), f.person("Adopted"), f.person("Fostered"), f.person("Ward"), f.person("Stepchild"));
        f.link(&p, &bio, "biological").unwrap();
        f.link(&p, &adopted, "adoptive").unwrap();
        f.link(&p, &fostered, "foster").unwrap();
        f.link(&p, &ward, "guardian").unwrap();
        f.link(&p, &stepchild, "step").unwrap();
        let d = f.data();
        assert_eq!(f.names(&d.suggested_siblings(&bio).0), vec!["Adopted"]);
        assert!(d.suggested_siblings(&fostered).0.is_empty() && d.suggested_siblings(&ward).0.is_empty() && d.suggested_siblings(&stepchild).0.is_empty());
        // all five are P's children; only the core two are core children
        assert_eq!(d.child_ids(&p).len(), 5);
        assert_eq!(f.names(&d.core_child_ids(&p)), vec!["Adopted", "Bio"]);
        // an adopted child's adoptive grandparent counts as a grandparent
        let gp = f.person("GP");
        f.link(&gp, &p, "biological").unwrap();
        assert_eq!(f.names(&f.data().grandparents(&adopted)), vec!["GP"]);
        // a foster child's foster-parent's parent does not
        assert!(f.data().grandparents(&fostered).is_empty());
    }

    #[test]
    fn step_siblings_come_through_step_parents_and_parents_partners() {
        let f = fx();
        let (mum, kid, stepdad, stepkid, bio_sib) = (f.person("Mum"), f.person("Kid"), f.person("Stepdad"), f.person("Stepkid"), f.person("BioSib"));
        f.bio(&mum, &kid);
        f.bio(&mum, &bio_sib);
        f.bio(&stepdad, &stepkid);
        // Mum's partner is Kid's step-parent even with no explicit link
        f.partner(&mum, &stepdad, "marriage", None, None).unwrap();
        let d = f.data();
        assert_eq!(f.names(&d.suggested_siblings(&kid).2), vec!["Stepkid"]);
        assert_eq!(f.names(&d.suggested_siblings(&stepkid).2), vec!["BioSib", "Kid"]);
        assert!(d.suggested_siblings(&kid).1.is_empty(), "step-siblings aren't half-siblings");
        // an explicit step link counts too (no partnership recorded)
        let (lone, step_parent, sk2) = (f.person("Lone"), f.person("Sp"), f.person("Sk2"));
        f.link(&step_parent, &lone, "step").unwrap();
        f.bio(&step_parent, &sk2);
        assert_eq!(f.names(&f.data().suggested_siblings(&lone).2), vec!["Sk2"]);
    }

    #[test]
    fn grandparents_aunts_uncles_cousins() {
        let t = tree();
        let d = t.f.data();
        assert_eq!(t.f.names(&d.grandparents(&t.alex)), vec!["DadMum", "Gran", "Grandpa"]);
        assert_eq!(t.f.names(&d.aunts_uncles(&t.alex)), vec!["Aunt", "Uncle"]);
        assert_eq!(t.f.names(&d.cousins(&t.alex)), vec!["Cuz", "Cuz2"]);
        // Cal: Mum's side only; Ex's side is empty
        assert_eq!(t.f.names(&d.aunts_uncles(&t.cal)), vec!["Uncle"]);
        assert_eq!(t.f.names(&d.cousins(&t.cal)), vec!["Cuz"]);
        // siblings and the person are never their own cousins
        assert!(!d.cousins(&t.alex).contains(&t.bea) && !d.cousins(&t.alex).contains(&t.alex));
        // cousins are symmetric
        assert!(d.cousins(&t.cuz).contains(&t.alex));
        let _ = (&t.gran, &t.grandpa, &t.mum, &t.dad, &t.ex, &t.dee, &t.wife2);
    }

    #[test]
    fn in_laws_and_multiple_partners() {
        let t = tree();
        let d = t.f.data();
        // Dad's partners: Mum (current) and Wife2
        assert_eq!(t.f.names(&d.partner_ids(&t.dad)), vec!["Mum", "Wife2"]);
        // Mum's partners include the ended Ex
        assert_eq!(t.f.names(&d.partner_ids(&t.mum)), vec!["Dad", "Ex"]);
        // Dad's in-laws: Mum's parents and sibling, Wife2's (no recorded) parents; plus his siblings' partners (none)
        assert_eq!(t.f.names(&d.in_laws(&t.dad)), vec!["Gran", "Grandpa", "Uncle"]);
        // siblings' partners: Uncle's in-laws through his sibling Mum include Dad and Ex
        assert_eq!(t.f.names(&d.in_laws(&t.uncle)), vec!["Dad", "Ex"]);
        // Alex has no partners of their own, so their only in-laws would be siblings' partners: none
        assert!(d.in_laws(&t.alex).is_empty());
        let _ = (&t.bea, &t.cal, &t.dee, &t.cuz, &t.aunt, &t.cuz2, &t.gran);
    }

    #[test]
    fn remarriage_after_death_keeps_both_partners() {
        let f = fx();
        let (a, first, second, child1, child2) = (f.person("Ada"), f.person("First"), f.person("Second"), f.person("C1"), f.person("C2"));
        let p1 = f.partner(&a, &first, "marriage", None, Some(1)).unwrap();
        update_partnership(&f.conn, &p1.id, PartnershipUpdate { end_reason: Some(Some("death".into())), ..Default::default() }).unwrap();
        f.partner(&a, &second, "marriage", Some(2), None).unwrap();
        f.bio(&a, &child1);
        f.bio(&first, &child1);
        f.bio(&a, &child2);
        f.bio(&second, &child2);
        seed_sibling_links(&f.conn).unwrap();
        let r = character_relatives(&f.conn, &a).unwrap();
        assert_eq!(r.partners.iter().map(|p| (p.name.as_str(), p.ended, p.end_reason.as_deref())).collect::<Vec<_>>(),
                   vec![("Second", false, None), ("First", true, Some("death"))]);
        assert_eq!(r.children.len(), 2);
        let c = character_relatives(&f.conn, &child1).unwrap();
        assert_eq!(c.half_siblings.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["C2"]);
        assert!(c.siblings.is_empty());
        // the half-sibling's other parent is not an in-law (no partnership with the child's own)
        assert!(c.in_laws.is_empty());
    }

    #[test]
    fn character_relatives_shape() {
        let t = tree();
        let r = character_relatives(&t.f.conn, &t.alex).unwrap();
        assert_eq!(r.parents.iter().map(|p| (p.name.as_str(), p.kind.as_str())).collect::<Vec<_>>(), vec![("Mum", "biological"), ("Dad", "biological")]);
        assert_eq!(r.siblings.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["Bea"]);
        assert_eq!(r.half_siblings.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["Cal", "Dee"]);
        assert_eq!(r.grandparents.len(), 3);
        assert!(r.parents[0].slug == "mum");
        assert!(r.partners.is_empty() && r.children.is_empty());
        let m = character_relatives(&t.f.conn, &t.mum).unwrap();
        assert_eq!(m.children.len(), 3);
        assert_eq!(m.partners.len(), 2);
        assert!(m.partners.iter().any(|p| p.name == "Ex" && p.ended));
        let place = create_entry(&t.f.conn, &t.f.world, "place", "Marsh").unwrap().summary.id;
        assert!(character_relatives(&t.f.conn, &place).is_err());
    }

    #[test]
    fn ancestors_and_descendants_respect_generation_limits() {
        let f = fx();
        let chain: Vec<String> = (0..6).map(|i| f.person(&format!("G{i}"))).collect();
        for w in chain.windows(2) { f.bio(&w[0], &w[1]); }
        let d = f.data();
        let up = d.ancestors(&chain[5], 2);
        assert_eq!(up, vec![(chain[4].clone(), 1), (chain[3].clone(), 2)]);
        assert_eq!(d.ancestors(&chain[5], 0), vec![]);
        assert_eq!(d.ancestors(&chain[5], 99).len(), 5);
        let down = d.descendants(&chain[0], 3);
        assert_eq!(down.iter().map(|(_, n)| *n).collect::<Vec<_>>(), vec![1, 2, 3]);
        // a diamond reports the shared descendant once, at its nearest depth
        let (p, q, r, s) = (f.person("P"), f.person("Q"), f.person("R"), f.person("S"));
        f.bio(&p, &q); f.bio(&p, &r); f.bio(&q, &s); f.bio(&r, &s);
        let dd = f.data().descendants(&p, 5);
        assert_eq!(dd.iter().filter(|(i, _)| *i == s).count(), 1);
        let _ = ids(&[]);
    }

    // ---------- family graph ----------

    fn node_names(g: &FamilyGraph) -> Vec<String> {
        let mut v: Vec<String> = g.nodes.iter().map(|n| n.name.clone()).collect();
        v.sort();
        v
    }

    #[test]
    fn graph_generation_limits() {
        let t = tree();
        let focus = &t.alex;
        let g = get_family_graph(&t.f.conn, focus, 0, 0, false, false, None).unwrap();
        // only the focus (Alex has no partners); links between shown people only
        assert_eq!(node_names(&g), vec!["Alex"]);
        assert!(g.links.is_empty() && g.partnerships.is_empty());
        // one generation up: parents, plus their partners (Mum's ex and Dad's second wife are partners of shown people)
        let g = get_family_graph(&t.f.conn, focus, 1, 0, false, false, None).unwrap();
        assert_eq!(node_names(&g), vec!["Alex", "Dad", "Ex", "Mum", "Wife2"]);
        assert_eq!(g.links.len(), 2);
        assert_eq!(g.partnerships.len(), 3);
        // two up adds grandparents and their partners
        let g = get_family_graph(&t.f.conn, focus, 2, 0, false, false, None).unwrap();
        assert!(node_names(&g).contains(&"Gran".to_string()) && node_names(&g).contains(&"DadMum".to_string()));
        // siblings and cousins are not in an ancestors-only tree
        assert!(!node_names(&g).contains(&"Bea".to_string()) && !node_names(&g).contains(&"Cuz".to_string()));
        // descendants from Mum: children, co-parents (Dad, Ex), and partners of those
        let g = get_family_graph(&t.f.conn, &t.mum, 0, 1, false, false, None).unwrap();
        assert_eq!(node_names(&g), vec!["Alex", "Bea", "Cal", "Dad", "Ex", "Mum", "Wife2"]);
        assert_eq!(g.focus_id, t.mum);
        let one = get_family_graph(&t.f.conn, &t.gran, 0, 1, false, false, None).unwrap();
        // (Mum's partners, Dad and Ex, are shown beside her)
        assert_eq!(node_names(&one), vec!["Dad", "Ex", "Gran", "Grandpa", "Mum", "Uncle"]);
        let two = get_family_graph(&t.f.conn, &t.gran, 0, 2, false, false, None).unwrap();
        assert!(node_names(&two).contains(&"Alex".to_string()) && node_names(&two).contains(&"Cuz".to_string()));
        // generations are capped, not an error
        assert!(get_family_graph(&t.f.conn, focus, 200, 200, true, false, None).is_ok());
        // a non-character focus is refused
        let place = create_entry(&t.f.conn, &t.f.world, "place", "Marsh").unwrap().summary.id;
        assert!(get_family_graph(&t.f.conn, &place, 1, 1, false, false, None).is_err());
    }

    #[test]
    fn graph_spouse_families_toggle() {
        let f = fx();
        let (hero, wife, wife_mum, wife_dad, wife_sis_child) = (f.person("Hero"), f.person("Wife"), f.person("WifeMum"), f.person("WifeDad"), f.person("Kid"));
        f.partner(&hero, &wife, "marriage", None, None).unwrap();
        f.bio(&wife_mum, &wife);
        f.bio(&wife_dad, &wife);
        f.bio(&hero, &wife_sis_child);
        f.bio(&wife, &wife_sis_child);
        let without = get_family_graph(&f.conn, &hero, 1, 1, false, false, None).unwrap();
        assert_eq!(node_names(&without), vec!["Hero", "Kid", "Wife"]);
        let with = get_family_graph(&f.conn, &hero, 1, 1, true, false, None).unwrap();
        assert_eq!(node_names(&with), vec!["Hero", "Kid", "Wife", "WifeDad", "WifeMum"]);
        assert_eq!(with.links.len(), 4);
        // with spouse families, the spouse's children from another partner appear too
        let other = f.person("OtherKid");
        f.bio(&wife, &other);
        assert!(!node_names(&get_family_graph(&f.conn, &hero, 1, 1, false, false, None).unwrap()).contains(&"OtherKid".to_string()));
        assert!(node_names(&get_family_graph(&f.conn, &hero, 1, 1, true, false, None).unwrap()).contains(&"OtherKid".to_string()));
    }

    #[test]
    fn graph_nodes_carry_born_and_died_fields() {
        let f = fx();
        let (a, b) = (f.person("Ada"), f.person("Bo"));
        update_entry(&f.conn, &a, EntryUpdate { fields: Some(serde_json::json!({"born": " 412 AR ", "died": 460})), ..Default::default() }).unwrap();
        update_entry(&f.conn, &b, EntryUpdate { fields: Some(serde_json::json!({"born": "", "died": ["x"]})), ..Default::default() }).unwrap();
        f.bio(&a, &b);
        let g = get_family_graph(&f.conn, &a, 0, 1, false, false, None).unwrap();
        let ada = g.nodes.iter().find(|n| n.name == "Ada").unwrap();
        assert_eq!((ada.born.as_deref(), ada.died.as_deref()), (Some("412 AR"), Some("460")));
        let bo = g.nodes.iter().find(|n| n.name == "Bo").unwrap();
        assert_eq!((bo.born.clone(), bo.died.clone()), (None, None));
        assert_eq!(bo.slug, "bo");
        assert_eq!(bo.profile_asset_id, None);
    }

    #[test]
    fn graph_as_of_filters_across_multiple_books() {
        let f = fx(); // ch: [prologue(prequel), A, B, C]
        let (mum, dad, kid, adoptee, ex) = (f.person("Mum"), f.person("Dad"), f.person("Kid"), f.person("Adoptee"), f.person("Ex"));
        f.link_span(&mum, &kid, "biological", None, None).unwrap();
        f.link_span(&dad, &kid, "biological", None, None).unwrap();
        f.link_span(&mum, &adoptee, "adoptive", Some(2), None).unwrap(); // adopted in chapter B
        f.partner(&mum, &ex, "marriage", Some(0), Some(1)).unwrap(); // prequel prologue .. chapter A
        f.partner(&mum, &dad, "marriage", Some(2), None).unwrap(); // from B
        let at = |i: usize| get_family_graph(&f.conn, &mum, 0, 1, false, false, Some(&f.ch[i])).unwrap();

        let g0 = at(0); // the prologue of the earlier book: the first marriage has begun, nothing later
        assert_eq!(g0.partnerships.len(), 1);
        assert_eq!(g0.links.len(), 2);
        assert!(!node_names(&g0).contains(&"Adoptee".to_string()));
        assert!(node_names(&g0).contains(&"Ex".to_string()));

        let g1 = at(1); // chapter A: first marriage's end chapter is inclusive, so it still shows
        assert_eq!(g1.partnerships.len(), 1);
        assert_eq!(g1.partnerships[0].kind, "marriage");
        let ex_p = &g1.partnerships[0];
        assert!(ex_p.entry_a_id == ex || ex_p.entry_b_id == ex);

        let g2 = at(2); // chapter B: the first marriage is over (hidden), the second began, the adoption happened
        assert_eq!(g2.partnerships.len(), 1);
        let p = &g2.partnerships[0];
        assert!(p.entry_a_id == dad || p.entry_b_id == dad);
        assert_eq!(g2.links.iter().filter(|l| l.kind == "adoptive").count(), 1);
        assert!(node_names(&g2).contains(&"Adoptee".to_string()));
        assert!(!node_names(&g2).contains(&"Ex".to_string()), "an ended partner with nothing else shown drops out");

        let whole = get_family_graph(&f.conn, &mum, 0, 1, false, false, None).unwrap();
        assert_eq!(whole.partnerships.len(), 2);
        assert_eq!(whole.links.len(), 3);
        // an unknown chapter is an error
        assert!(get_family_graph(&f.conn, &mum, 0, 1, false, false, Some("nope")).is_err());
        let _ = &kid;
    }

    #[test]
    fn graph_hides_links_not_yet_started_so_descendants_vanish() {
        let f = fx();
        let (gran, mum, kid) = (f.person("Gran"), f.person("Mum"), f.person("Kid"));
        f.bio(&gran, &mum);
        f.link_span(&mum, &kid, "biological", Some(3), None).unwrap(); // the child is born in chapter C
        let early = get_family_graph(&f.conn, &gran, 0, 2, false, false, Some(&f.ch[1])).unwrap();
        assert_eq!(node_names(&early), vec!["Gran", "Mum"]);
        let late = get_family_graph(&f.conn, &gran, 0, 2, false, false, Some(&f.ch[3])).unwrap();
        assert_eq!(node_names(&late), vec!["Gran", "Kid", "Mum"]);
        // relatives (infobox) ignore time
        assert_eq!(character_relatives(&f.conn, &mum).unwrap().children.len(), 1);
    }

    // ---------- whole family ----------

    fn whole(t: &Tree, focus: &str, up: u8, down: u8, spouse_families: bool) -> FamilyGraph {
        get_family_graph(&t.f.conn, focus, up, down, spouse_families, true, None).unwrap()
    }

    #[test]
    fn whole_family_off_is_unchanged() {
        let t = tree();
        let g = get_family_graph(&t.f.conn, &t.alex, 2, 0, false, false, None).unwrap();
        assert_eq!(node_names(&g), vec!["Alex", "Dad", "DadMum", "Ex", "Gran", "Grandpa", "Mum", "Wife2"]);
        assert_eq!(g.truncated_from, None);
    }

    #[test]
    fn whole_family_adds_siblings_aunts_uncles_and_cousins() {
        let t = tree();
        let g = whole(&t, &t.alex, 2, 0, false);
        let names = node_names(&g);
        for n in ["Bea", "Cal", "Dee", "Uncle", "Cuz", "Aunt", "Cuz2"] {
            assert!(names.contains(&n.to_string()), "{n} missing from {names:?}");
        }
        // co-parents and partners of those shown come along (Wife2 of Dad, Ex of Mum)
        assert!(names.contains(&"Wife2".to_string()) && names.contains(&"Ex".to_string()));
        assert_eq!(g.truncated_from, None);
        let mut ids: Vec<&String> = g.nodes.iter().map(|n| &n.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), g.nodes.len(), "no duplicate cards");
        // one generation up reaches siblings but not cousins
        let one = node_names(&whole(&t, &t.alex, 1, 0, false));
        assert!(one.contains(&"Bea".to_string()) && !one.contains(&"Cuz".to_string()) && !one.contains(&"Uncle".to_string()));
    }

    #[test]
    fn whole_family_descendants_add_nieces_and_nephews() {
        let t = tree();
        let niece = t.f.person("Niece");
        t.f.bio(&t.bea, &niece);
        assert!(!node_names(&whole(&t, &t.alex, 1, 0, false)).contains(&"Niece".to_string()));
        assert!(node_names(&whole(&t, &t.alex, 1, 1, false)).contains(&"Niece".to_string()));
        // without whole family the niece never shows
        assert!(!node_names(&get_family_graph(&t.f.conn, &t.alex, 1, 1, false, false, None).unwrap()).contains(&"Niece".to_string()));
    }

    #[test]
    fn whole_family_includes_partners_of_aunts_and_step_and_adoptive_children() {
        let t = tree();
        let (husband, step, adopted) = (t.f.person("AuntHusband"), t.f.person("Stepkid"), t.f.person("Adopted"));
        t.f.partner(&t.aunt, &husband, "marriage", None, None).unwrap();
        t.f.link(&t.uncle, &step, "step").unwrap();
        t.f.link(&t.aunt, &adopted, "adoptive").unwrap();
        let g = whole(&t, &t.alex, 2, 0, false);
        let names = node_names(&g);
        for n in ["AuntHusband", "Stepkid", "Adopted"] {
            assert!(names.contains(&n.to_string()), "{n} missing from {names:?}");
        }
        assert!(g.links.iter().any(|l| l.kind == "step") && g.links.iter().any(|l| l.kind == "adoptive"));
        assert!(!node_names(&get_family_graph(&t.f.conn, &t.alex, 2, 0, false, false, None).unwrap()).contains(&"Adopted".to_string()));
    }

    #[test]
    fn whole_family_with_no_ancestors_is_just_the_descendants() {
        let t = tree();
        let kid = t.f.person("Kid");
        t.f.bio(&t.alex, &kid);
        let on = node_names(&whole(&t, &t.alex, 0, 2, false));
        let off = node_names(&get_family_graph(&t.f.conn, &t.alex, 0, 2, false, false, None).unwrap());
        assert_eq!(on, off);
        assert!(on.contains(&"Kid".to_string()) && !on.contains(&"Bea".to_string()));
    }

    #[test]
    fn whole_family_survives_a_character_who_is_their_own_ancestor() {
        let f = fx();
        let (a, b) = (f.person("A"), f.person("B"));
        f.bio(&a, &b);
        // the app refuses this cycle, so write it the way damaged data would be
        f.conn.execute("INSERT INTO family_links (id, parent_id, child_id, kind) VALUES ('bad', ?1, ?2, 'biological')", [&b, &a]).unwrap();
        let g = get_family_graph(&f.conn, &a, 12, 12, true, true, None).unwrap();
        assert_eq!(node_names(&g), vec!["A", "B"]);
    }

    #[test]
    fn whole_family_is_cut_to_the_nearest_150_people() {
        let f = fx();
        let gp = f.person("Gp");
        let mut kids = Vec::new();
        for i in 0..10 {
            let k = f.person(&format!("Kid{i:02}"));
            f.bio(&gp, &k);
            for j in 0..20 {
                let g = f.person(&format!("K{i:02}x{j:02}"));
                f.bio(&k, &g);
                if i == 3 && j == 0 { kids.push(g); }
            }
        }
        let focus = kids.pop().unwrap();
        let full = 1 + 10 + 200;
        let g = get_family_graph(&f.conn, &focus, 2, 0, false, true, None).unwrap();
        assert_eq!(g.truncated_from, Some(full));
        assert_eq!(g.nodes.len(), 150);
        assert_eq!(g.focus_id, focus);
        let names = node_names(&g);
        // the focus, its parent, its 19 siblings, the grandparent and all 9 uncles/aunts come before any cousin
        assert!(names.contains(&"Gp".to_string()) && names.contains(&"Kid03".to_string()));
        assert_eq!((0..20).filter(|j| names.contains(&format!("K03x{j:02}"))).count(), 20);
        assert_eq!((0..10).filter(|i| names.contains(&format!("Kid{i:02}"))).count(), 10);
        let mut ids: Vec<&String> = g.nodes.iter().map(|n| &n.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 150);
        let shown: std::collections::HashSet<&String> = g.nodes.iter().map(|n| &n.id).collect();
        assert!(g.links.iter().all(|l| shown.contains(&l.parent_id) && shown.contains(&l.child_id)));
        // off: everything uncapped by the family rules, no note
        let off = get_family_graph(&f.conn, &focus, 2, 0, false, false, None).unwrap();
        assert_eq!(off.truncated_from, None);
        // a family at or under the cap is not marked
        let small = get_family_graph(&f.conn, &focus, 1, 0, false, true, None).unwrap();
        assert_eq!(small.truncated_from, None);
    }

    #[test]
    fn whole_family_cap_keeps_close_relatives_before_a_crowd_of_grandchildren() {
        let f = fx();
        let (gp, parent, focus, sibling, child) = (f.person("Gp"), f.person("Parent"), f.person("Focus"), f.person("Sibling"), f.person("Child"));
        f.bio(&gp, &parent);
        f.bio(&parent, &focus);
        f.bio(&parent, &sibling);
        f.bio(&focus, &child);
        for i in 0..160 {
            let g = f.person(&format!("Grand{i:03}"));
            f.bio(&child, &g);
        }
        let g = get_family_graph(&f.conn, &focus, 2, 2, false, true, None).unwrap();
        assert!(g.truncated_from.is_some());
        let names = node_names(&g);
        assert!(names.contains(&"Parent".to_string()) && names.contains(&"Child".to_string()), "distance 1 always kept");
        // at distance 2 descendants win ties over the sibling and grandparent (expected)
        assert!(!names.contains(&"Sibling".to_string()) && !names.contains(&"Gp".to_string()));
    }

    #[test]
    fn whole_family_cap_never_leaves_a_floating_card() {
        let f = fx();
        let (parent, focus, zelda, zack, abby) = (f.person("Parent"), f.person("Focus"), f.person("Zelda"), f.person("Zack"), f.person("Abby"));
        f.bio(&parent, &focus);
        f.partner(&focus, &zelda, "marriage", None, None).unwrap();
        f.bio(&zack, &zelda);
        f.bio(&abby, &zelda);
        // the spouse's children by someone else: far more than the cap, none of them blood relatives
        for i in 0..160 {
            let k = f.person(&format!("Aa{i:03}"));
            f.bio(&zelda, &k);
        }
        let g = get_family_graph(&f.conn, &focus, 1, 1, true, true, None).unwrap();
        assert!(g.truncated_from.is_some());
        let mut reached: std::collections::HashSet<String> = [focus.clone()].into();
        loop {
            let before = reached.len();
            for l in &g.links {
                if reached.contains(&l.parent_id) || reached.contains(&l.child_id) { reached.insert(l.parent_id.clone()); reached.insert(l.child_id.clone()); }
            }
            for p in &g.partnerships {
                if reached.contains(&p.entry_a_id) || reached.contains(&p.entry_b_id) { reached.insert(p.entry_a_id.clone()); reached.insert(p.entry_b_id.clone()); }
            }
            if reached.len() == before { break; }
        }
        for n in &g.nodes {
            assert!(reached.contains(&n.id), "{} is not connected to the focus", n.name);
        }
        assert!(g.nodes.len() < 10, "only the focus's own people remain, not an alphabetical fill: {}", g.nodes.len());
    }

    #[test]
    fn whole_family_descent_reaches_past_twelve_generations() {
        let f = fx();
        // an ancestor 8 up has a side line 16 generations deep; with down=8 it is within k + down
        let chain: Vec<String> = (0..9).map(|i| f.person(&format!("A{i}"))).collect();
        for w in chain.windows(2) { f.bio(&w[0], &w[1]); }
        let side: Vec<String> = (1..=17).map(|i| f.person(&format!("S{i:02}"))).collect();
        f.bio(&chain[0], &side[0]);
        for w in side.windows(2) { f.bio(&w[0], &w[1]); }
        let g = get_family_graph(&f.conn, &chain[8], 8, 8, false, true, None).unwrap();
        let names = node_names(&g);
        assert!(names.contains(&"S16".to_string()) && !names.contains(&"S17".to_string()), "{names:?}");
    }

    #[test]
    fn whole_family_command_defaults_to_off_and_reads_camel_case() {
        use crate::commands::{dispatch, AppDir, Ctx, Db};
        let c = Ctx {
            db: Db(std::sync::Mutex::new(open_in_memory().unwrap())),
            dir: AppDir(std::path::PathBuf::from("/nonexistent-inkally-web")),
            speller: std::sync::Arc::new(crate::spell::Speller::new()),
        };
        let (world, gp, mum, alex, bea) = c.db.with(|conn| {
            let w = ensure_default_book(conn)?.world_id;
            let mk = |n: &str| create_entry(conn, &w, "character", n).map(|e| e.summary.id);
            let (gp, mum, alex, bea) = (mk("Gp")?, mk("Mum")?, mk("Alex")?, mk("Bea")?);
            for (p, ch) in [(&gp, &mum), (&mum, &alex), (&mum, &bea)] {
                create_family_link(conn, FamilyLinkInput { parent_id: p.clone(), child_id: ch.clone(), kind: Some("biological".into()), child_order: None, start_chapter_id: None, end_chapter_id: None, notes: None })?;
            }
            Ok((w, gp, mum, alex, bea))
        }).unwrap();
        let _ = (world, gp, mum, bea);
        let count = |extra: serde_json::Value| {
            let mut a = serde_json::json!({"entryId": alex, "ancestors": 1, "descendants": 0, "includeSpouseFamilies": false});
            a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            dispatch(&c, "get_family_graph_cmd", &a).unwrap()["nodes"].as_array().unwrap().len()
        };
        assert_eq!(count(serde_json::json!({})), 2);
        assert_eq!(count(serde_json::json!({"wholeFamily": false})), 2);
        assert_eq!(count(serde_json::json!({"wholeFamily": null})), 2);
        assert_eq!(count(serde_json::json!({"wholeFamily": true})), 3);
    }

    // ---------- image export ----------

    #[test]
    fn writes_svg_and_png_exports_atomically_with_checks() {
        use base64::Engine;
        let dir = std::env::temp_dir().join(format!("wf-fam-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\"></svg>";
        let ok = dir.join("tree.svg");
        assert_eq!(write_family_image(&ok, "svg", svg).unwrap(), svg.len() as u64);
        assert_eq!(std::fs::read_to_string(&ok).unwrap(), svg);
        // overwrite
        write_family_image(&ok, "svg", &format!("<?xml version=\"1.0\"?>{svg}")).unwrap();
        // wrong extension, relative path, missing folder, not-an-image, unknown format
        assert!(write_family_image(&dir.join("tree.png"), "svg", svg).is_err());
        assert!(write_family_image(&dir.join("tree.txt"), "svg", svg).is_err());
        assert!(write_family_image(std::path::Path::new("tree.svg"), "svg", svg).is_err());
        assert!(write_family_image(&dir.join("no/such/tree.svg"), "svg", svg).is_err());
        assert!(write_family_image(&dir.join("x.svg"), "svg", "<html></html>").is_err());
        assert!(write_family_image(&dir.join("x.svg"), "svg", "just text <svg").is_err());
        assert!(write_family_image(&dir.join("x.gif"), "gif", svg).is_err());
        // png: must be base64 of real PNG bytes
        let png = [0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];
        let b64 = base64::engine::general_purpose::STANDARD.encode(png);
        let p = dir.join("tree.PNG");
        assert_eq!(write_family_image(&p, "png", &b64).unwrap(), png.len() as u64);
        assert_eq!(std::fs::read(&p).unwrap(), png);
        assert!(write_family_image(&dir.join("bad.png"), "png", "!!!not base64!!!").is_err());
        assert!(write_family_image(&dir.join("bad.png"), "png", &base64::engine::general_purpose::STANDARD.encode(b"GIF89a")).is_err());
        // no stray temporary files, and nothing written for the rejected ones
        let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, vec!["tree.PNG", "tree.svg"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- sibling links ----------

    fn sib(f: &Fx, a: &str, b: &str, kind: Option<&str>) -> DbResult<SiblingLink> {
        create_sibling_link(
            &f.conn,
            SiblingLinkInput { entry_a_id: a.into(), entry_b_id: b.into(), kind: kind.map(String::from), notes: None },
        )
    }

    #[test]
    fn sibling_link_create_list_update_delete() {
        let f = fx();
        let (a, b) = (f.person("Ada"), f.person("Bo"));
        let l = sib(&f, &a, &b, Some("full")).unwrap();
        assert_eq!(l.kind, "full");
        let la = list_entry_sibling_links(&f.conn, &a).unwrap();
        let lb = list_entry_sibling_links(&f.conn, &b).unwrap();
        assert_eq!((la.len(), lb.len()), (1, 1));
        assert_eq!(la[0].other_name, "Bo");
        assert_eq!(lb[0].other_name, "Ada");
        let u = update_sibling_link(&f.conn, &l.id, SiblingLinkUpdate { kind: Some("half".into()), notes: Some(Some("x".into())) }).unwrap();
        assert_eq!((u.kind.as_str(), u.notes.as_deref()), ("half", Some("x")));
        delete_sibling_link(&f.conn, &l.id).unwrap();
        assert!(matches!(delete_sibling_link(&f.conn, &l.id), Err(DbError::NotFound(_))));
        assert!(list_entry_sibling_links(&f.conn, &a).unwrap().is_empty());
    }

    #[test]
    fn sibling_link_order_is_normalised_and_duplicates_refused() {
        let f = fx();
        let (a, b) = (f.person("Ada"), f.person("Bo"));
        let first = sib(&f, &b, &a, None).unwrap();
        assert!(first.entry_a_id < first.entry_b_id);
        assert_eq!(first.kind, "full");
        assert!(matches!(sib(&f, &a, &b, None), Err(DbError::Invalid(_))));
        assert!(matches!(sib(&f, &b, &a, None), Err(DbError::Invalid(_))));
    }

    #[test]
    fn sibling_link_validation() {
        let f = fx();
        let (a, b) = (f.person("Ada"), f.person("Bo"));
        assert!(matches!(sib(&f, &a, &a, None), Err(DbError::Invalid(_))));
        conn_world2(&f);
        let alien: String = f.conn.query_row("SELECT id FROM entries WHERE world_id='w2'", [], |r| r.get(0)).unwrap();
        assert!(matches!(sib(&f, &a, &alien, None), Err(DbError::Invalid(_))));
        let place = create_entry(&f.conn, &f.world, "place", "Marsh").unwrap().summary.id;
        assert!(matches!(sib(&f, &a, &place, None), Err(DbError::Invalid(_))));
        assert!(matches!(sib(&f, &a, &b, Some("cousin")), Err(DbError::Invalid(_))));
        let l = sib(&f, &a, &b, None).unwrap();
        let bad = update_sibling_link(&f.conn, &l.id, SiblingLinkUpdate { kind: Some("cousin".into()), notes: None });
        assert!(matches!(bad, Err(DbError::Invalid(_))));
    }

    #[test]
    fn sibling_link_cascades_when_a_person_is_deleted() {
        let f = fx();
        let (a, b) = (f.person("Ada"), f.person("Bo"));
        sib(&f, &a, &b, None).unwrap();
        f.conn.execute("DELETE FROM entries WHERE id=?1", [&a]).unwrap();
        let n: i64 = f.conn.query_row("SELECT count(*) FROM sibling_links", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn graph_lists_sibling_links_between_shown_people() {
        let f = fx();
        let (p, k, s) = (f.person("P"), f.person("K"), f.person("S"));
        f.bio(&p, &k);
        sib(&f, &k, &s, Some("full")).unwrap();
        let g = get_family_graph(&f.conn, &k, 1, 0, false, false, None).unwrap();
        assert_eq!(node_names(&g), vec!["K", "P"]);
        assert!(g.sibling_links.is_empty());
        // once S is shown (as the child of the focus's partner... here, of the parent) the link appears
        f.bio(&p, &s);
        let g = get_family_graph(&f.conn, &p, 0, 1, false, false, None).unwrap();
        assert_eq!(node_names(&g), vec!["K", "P", "S"]);
        assert_eq!(g.sibling_links.len(), 1);
        assert_eq!(g.sibling_links[0].kind, "full");
    }

    #[test]
    fn whole_family_follows_a_parents_stored_sibling() {
        let f = fx();
        let (p, k, u, c) = (f.person("P"), f.person("K"), f.person("U"), f.person("UKid"));
        f.bio(&p, &k);
        f.bio(&u, &c);
        sib(&f, &p, &u, Some("full")).unwrap();
        let grand = f.person("UGrand");
        f.bio(&c, &grand);
        // U sits at the parents' generation, so its children are one step down (like cousins)
        let g = get_family_graph(&f.conn, &k, 1, 0, false, true, None).unwrap();
        assert_eq!(node_names(&g), vec!["K", "P", "U", "UKid"]);
        let g = get_family_graph(&f.conn, &k, 1, 1, false, true, None).unwrap();
        assert_eq!(node_names(&g), vec!["K", "P", "U", "UGrand", "UKid"]);
        assert_eq!(g.sibling_links.len(), 1);
        let l = &g.sibling_links[0];
        assert!([&l.entry_a_id, &l.entry_b_id].contains(&&p) && [&l.entry_a_id, &l.entry_b_id].contains(&&u));
        // not followed without whole_family
        let g = get_family_graph(&f.conn, &k, 1, 1, false, false, None).unwrap();
        assert_eq!(node_names(&g), vec!["K", "P"]);
    }

    #[test]
    fn whole_family_does_not_add_seeded_siblings_who_have_parents() {
        let t = tree();
        assert!(!t.f.data().sibling_links.is_empty());
        let views = |t: &Tree| -> Vec<Vec<String>> {
            [(0, 0), (0, 2), (1, 0), (1, 1), (2, 0), (2, 2)]
                .iter()
                .flat_map(|&(up, down)| [t.alex.clone(), t.cal.clone(), t.dee.clone()].map(|p| node_names(&whole(t, &p, up, down, false))))
                .collect()
        };
        let with_links = views(&t);
        t.f.conn.execute("DELETE FROM sibling_links", []).unwrap();
        assert_eq!(with_links, views(&t));
    }

    #[test]
    fn whole_family_ranks_a_sibling_root_as_a_child_of_the_shared_parent() {
        // a parentless stored sibling is two steps away (up to the shared parent, down to them), one step up:
        // grandchildren (two steps, none up) come first when the tree is cut
        let f = fx();
        let (focus, s, child) = (f.person("Focus"), f.person("Sibling"), f.person("Child"));
        sib(&f, &focus, &s, Some("full")).unwrap();
        f.bio(&focus, &child);
        for i in 0..160 {
            let g = f.person(&format!("Grand{i:03}"));
            f.bio(&child, &g);
        }
        let g = get_family_graph(&f.conn, &focus, 0, 2, false, true, None).unwrap();
        assert!(g.truncated_from.is_some());
        let names = node_names(&g);
        assert!(names.contains(&"Child".to_string()) && !names.contains(&"Sibling".to_string()), "{names:?}");
        // with room to spare the sibling is there
        let small = fx();
        let (a, b) = (small.person("A"), small.person("B"));
        sib(&small, &a, &b, None).unwrap();
        assert_eq!(node_names(&get_family_graph(&small.conn, &a, 0, 0, false, true, None).unwrap()), vec!["A", "B"]);
    }

    #[test]
    fn sibling_triangle_terminates() {
        let f = fx();
        let (a, b, c) = (f.person("A"), f.person("B"), f.person("C"));
        sib(&f, &a, &b, Some("full")).unwrap();
        sib(&f, &b, &c, Some("half")).unwrap();
        sib(&f, &a, &c, Some("step")).unwrap();
        let g = get_family_graph(&f.conn, &a, 0, 0, false, true, None).unwrap();
        assert_eq!(node_names(&g), vec!["A", "B", "C"]);
        assert_eq!(g.sibling_links.len(), 3);
    }

    #[test]
    fn deleted_person_leaves_no_sibling_edge() {
        let f = fx();
        let (a, b, c) = (f.person("A"), f.person("B"), f.person("C"));
        sib(&f, &a, &b, None).unwrap();
        sib(&f, &a, &c, None).unwrap();
        f.conn.execute("DELETE FROM entries WHERE id=?1", [&b]).unwrap();
        let g = get_family_graph(&f.conn, &a, 0, 0, false, true, None).unwrap();
        assert_eq!(node_names(&g), vec!["A", "C"]);
        assert_eq!(g.sibling_links.len(), 1);
    }

    #[test]
    fn aunt_uncle_without_a_grandparent() {
        let f = fx();
        let (p, k, u, c) = (f.person("P"), f.person("K"), f.person("U"), f.person("UKid"));
        f.bio(&p, &k);
        f.bio(&u, &c);
        sib(&f, &p, &u, Some("full")).unwrap();
        let d = f.data();
        assert!(d.grandparents(&k).is_empty());
        assert_eq!(f.names(&d.aunts_uncles(&k)), vec!["U"]);
        assert_eq!(f.names(&d.cousins(&k)), vec!["UKid"]);
    }

    #[test]
    fn stored_links_not_parents_decide_siblings() {
        let f = fx();
        let (m, a, b) = (f.person("Mum"), f.person("A"), f.person("B"));
        f.bio(&m, &a);
        f.bio(&m, &b);
        let d = f.data();
        assert_eq!(d.siblings(&a), (Ids::new(), Ids::new()));
        assert!(d.step_siblings(&a).is_empty());
        sib(&f, &a, &b, Some("half")).unwrap();
        let d = f.data();
        assert_eq!(f.names(&d.siblings(&a).1), vec!["B"]);
        assert_eq!(f.names(&d.siblings(&b).1), vec!["A"]);
        assert!(d.siblings(&a).0.is_empty());
    }

    #[test]
    fn step_links_do_not_appear_as_full_or_half() {
        let f = fx();
        let (a, b) = (f.person("A"), f.person("B"));
        sib(&f, &a, &b, Some("step")).unwrap();
        let d = f.data();
        assert_eq!(d.siblings(&a), (Ids::new(), Ids::new()));
        assert_eq!(f.names(&d.step_siblings(&a)), vec!["B"]);
        assert_eq!(f.names(&d.step_siblings(&b)), vec!["A"]);
    }

    #[test]
    fn sibling_links_ignore_as_of_chapter() {
        let f = fx();
        let (a, b) = (f.person("A"), f.person("B"));
        sib(&f, &a, &b, Some("full")).unwrap();
        let d = load_family(&f.conn, &f.world, Some(&f.ch[0])).unwrap();
        assert_eq!(f.names(&d.siblings(&a).0), vec!["B"]);
    }

    fn stored(f: &Fx) -> Vec<(String, String, String)> {
        let mut st = f.conn.prepare("SELECT entry_a_id, entry_b_id, kind FROM sibling_links ORDER BY entry_a_id, entry_b_id").unwrap();
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
        rows.into_iter().map(|(a, b, k): (String, String, String)| (entry_name(&f.conn, &a).unwrap(), entry_name(&f.conn, &b).unwrap(), k)).collect()
    }

    #[test]
    fn seed_prefers_full_over_half_over_step() {
        let f = fx();
        let (mum, dad, a, b) = (f.person("Mum"), f.person("Dad"), f.person("A"), f.person("B"));
        // A and B share Mum (half); Dad is also B's step-parent, which would make A a step-sibling of B
        f.bio(&mum, &a);
        f.bio(&dad, &a);
        f.bio(&mum, &b);
        f.link(&dad, &b, "step").unwrap();
        assert_eq!(seed_sibling_links(&f.conn).unwrap(), 1);
        let rows = stored(&f);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].2, "half");
        // the seed ignores chapter ranges on parent links and partnerships
        let (p, x, y) = (f.person("P"), f.person("X"), f.person("Y"));
        f.link_span(&p, &x, "biological", Some(0), Some(1)).unwrap();
        f.link_span(&p, &y, "biological", Some(3), None).unwrap();
        assert_eq!(seed_sibling_links(&f.conn).unwrap(), 1);
        assert_eq!(seed_sibling_links(&f.conn).unwrap(), 0, "idempotent");
        assert!(stored(&f).contains(&("X".into(), "Y".into(), "full".into())));
    }

    #[test]
    fn seed_includes_step_siblings_through_a_parents_partner() {
        let f = fx();
        let (mum, step_dad, a, s) = (f.person("Mum"), f.person("StepDad"), f.person("A"), f.person("S"));
        f.bio(&mum, &a);
        f.bio(&step_dad, &s);
        f.partner(&mum, &step_dad, "marriage", Some(2), None).unwrap();
        assert_eq!(seed_sibling_links(&f.conn).unwrap(), 1);
        assert_eq!(stored(&f)[0].2, "step");
    }

    #[test]
    fn suggestions_exclude_existing_links_and_self() {
        let f = fx();
        let (mum, dad, a, b, c) = (f.person("Mum"), f.person("Dad"), f.person("A"), f.person("bea"), f.person("Cal"));
        for k in [&a, &b, &c] { f.bio(&mum, k); }
        f.bio(&dad, &a);
        f.bio(&dad, &b);
        let s = suggest_entry_siblings(&f.conn, &a).unwrap();
        // sorted by lowercase name: "bea" before "Cal"
        assert_eq!(s.iter().map(|x| (x.name.as_str(), x.kind.as_str())).collect::<Vec<_>>(), vec![("bea", "full"), ("Cal", "half")]);
        assert_eq!(s[0].entry_id, b);
        assert_eq!(s[0].slug, entry_slug(&f, &b));
        sib(&f, &a, &b, Some("step")).unwrap();
        let s = suggest_entry_siblings(&f.conn, &a).unwrap();
        assert_eq!(s.iter().map(|x| x.entry_id.as_str()).collect::<Vec<_>>(), vec![c.as_str()]);
        assert!(s.iter().all(|x| x.entry_id != a));
        assert!(matches!(suggest_entry_siblings(&f.conn, "nope"), Err(DbError::NotFound(_))));
    }

    fn entry_slug(f: &Fx, id: &str) -> String {
        f.conn.query_row("SELECT slug FROM entries WHERE id=?1", [id], |r| r.get(0)).unwrap()
    }
}
