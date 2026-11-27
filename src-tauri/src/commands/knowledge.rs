//! Story lens ("who knows what", IDEA.md section 4): facts (secrets, lies, rumours) that belong to the world, and
//! knowledge records saying which character learned which fact at which chapter, with a stance. Migration 0007.
//!
//! Conventions shared with the rest of the app: story order is [`super::books::STORY_ORDER`] (via
//! `relationships::chapter_ranks`), bounds are inclusive and NULL is open. For a fact, `from_chapter_id` NULL means
//! "true from the start" and `reveal_chapter_id` NULL means "the reader knows from the start" (the same reading as
//! `entries.reveal_chapter_id`). For a record, `learned_chapter_id` NULL means "knew from the start".
//!
//! "As of chapter N" (inclusive; no chapter means the end of the story): a character's standing on a fact is the
//! latest record whose learned-at chapter is at or before N (ties broken by creation time), so a stance can progress
//! (suspects, then knows). The reader knows a fact at N when its reveal chapter is NULL or at or before N.
//!
//! Only characters can know facts. A fact is never part of the published wiki and is not in search text.
use super::relationships::chapter_ranks;
use crate::db::{new_id, now, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const MAX_FACT_TEXT: usize = 2000;
pub const MAX_HOW: usize = 300;
pub const MAX_NOTES: usize = 2000;
pub const STANCES: [&str; 3] = ["knows", "believes", "suspects"];

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Fact {
    pub id: String,
    pub world_id: String,
    pub about_entry_id: Option<String>,
    pub about_entry_name: Option<String>,
    pub text: String,
    /// False for a lie or rumour.
    pub is_true: bool,
    /// Where the fact comes to exist in the story (NULL = from the start).
    pub from_chapter_id: Option<String>,
    /// Where the reader learns it (NULL = from the start).
    pub reveal_chapter_id: Option<String>,
    /// Characters with at least one record.
    pub knower_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize, Clone, Default)]
pub struct FactEdit {
    pub text: String,
    pub about_entry_id: Option<String>,
    #[serde(default = "yes")]
    pub is_true: bool,
    pub from_chapter_id: Option<String>,
    pub reveal_chapter_id: Option<String>,
}
fn yes() -> bool {
    true
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Knowledge {
    pub id: String,
    pub fact_id: String,
    pub entry_id: String,
    pub entry_name: String,
    pub learned_chapter_id: Option<String>,
    /// The learned-at chapter was deleted (alone or with its book) and has not been set again.
    pub learned_cleared: bool,
    pub stance: String,
    pub how: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct KnowledgeEdit {
    pub learned_chapter_id: Option<String>,
    pub stance: String,
    pub how: Option<String>,
    pub notes: Option<String>,
}

/// One record with its fact (a character's side of the lens). `reader_knows` is as of the chapter asked about.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct CharacterKnowledge {
    pub record: Knowledge,
    pub fact: Fact,
    pub reader_knows: bool,
}

/// A fact with who knows it as of a chapter (latest record per character).
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct FactKnowers {
    pub fact: Fact,
    pub reader_knows: bool,
    /// By learned-at (story order), then name.
    pub knowers: Vec<Knowledge>,
}

/// A fact the reader knows that the character does not (or only believes or suspects) as of a chapter.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct IronyGap {
    pub fact: Fact,
    /// The character's standing, when they have one short of "knows"; None means no record at all.
    pub stance: Option<String>,
    pub learned_chapter_id: Option<String>,
}

// ---------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------

const FACT_SELECT: &str = "SELECT f.id, f.world_id, f.about_entry_id, a.name, f.text, f.is_true, f.from_chapter_id, f.reveal_chapter_id,
    (SELECT count(DISTINCT k.entry_id) FROM fact_knowledge k WHERE k.fact_id = f.id), f.created_at, f.updated_at
    FROM facts f LEFT JOIN entries a ON a.id = f.about_entry_id";

fn fact_row(r: &rusqlite::Row) -> rusqlite::Result<Fact> {
    Ok(Fact {
        id: r.get(0)?,
        world_id: r.get(1)?,
        about_entry_id: r.get(2)?,
        about_entry_name: r.get(3)?,
        text: r.get(4)?,
        is_true: r.get(5)?,
        from_chapter_id: r.get(6)?,
        reveal_chapter_id: r.get(7)?,
        knower_count: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

const KNOWLEDGE_SELECT: &str = "SELECT k.id, k.fact_id, k.entry_id, e.name, k.learned_chapter_id, k.learned_cleared, k.stance, k.how, k.notes,
    k.created_at, k.updated_at FROM fact_knowledge k JOIN entries e ON e.id = k.entry_id";

fn knowledge_row(r: &rusqlite::Row) -> rusqlite::Result<Knowledge> {
    Ok(Knowledge {
        id: r.get(0)?,
        fact_id: r.get(1)?,
        entry_id: r.get(2)?,
        entry_name: r.get(3)?,
        learned_chapter_id: r.get(4)?,
        learned_cleared: r.get(5)?,
        stance: r.get(6)?,
        how: r.get(7)?,
        notes: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

fn require_world(conn: &Connection, world_id: &str) -> DbResult<()> {
    let n: i64 = conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    if n == 0 { Err(DbError::NotFound(format!("world {world_id}"))) } else { Ok(()) }
}

fn entry_info(conn: &Connection, entry_id: &str) -> DbResult<(String, String)> {
    conn.query_row("SELECT world_id, type FROM entries WHERE id=?1", [entry_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("entry {entry_id}")))
}

fn require_character(conn: &Connection, entry_id: &str) -> DbResult<String> {
    let (world, ty) = entry_info(conn, entry_id)?;
    if ty != "character" {
        return Err(DbError::Invalid("Only a character can know a fact".into()));
    }
    Ok(world)
}

fn get_fact(conn: &Connection, id: &str) -> DbResult<Fact> {
    conn.query_row(&format!("{FACT_SELECT} WHERE f.id=?1"), [id], fact_row).optional()?.ok_or_else(|| DbError::NotFound(format!("fact {id}")))
}

/// Trims; blank becomes None. Rejects text over `max` characters and control characters (newlines and tabs only
/// in multi-line text).
fn clean(v: Option<String>, what: &str, max: usize, multiline: bool) -> DbResult<Option<String>> {
    let Some(v) = v.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) else { return Ok(None) };
    if v.chars().count() > max {
        return Err(DbError::Invalid(format!("{what} is too long (max {max} characters)")));
    }
    if v.chars().any(|c| c.is_control() && !(multiline && matches!(c, '\n' | '\t'))) {
        return Err(DbError::Invalid(format!("{what} contains characters that are not allowed")));
    }
    Ok(Some(v))
}

/// A chapter id (blank counts as none) that must exist in the world. Never silently means "everything".
fn check_chapter(ranks: &HashMap<String, i64>, id: &Option<String>, what: &str) -> DbResult<Option<String>> {
    match id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(c) if ranks.contains_key(c) => Ok(Some(c.to_string())),
        Some(_) => Err(DbError::Invalid(format!("The {what} chapter does not exist in this world"))),
    }
}

/// Story-order rank, with NULL (open start) before every chapter.
fn rank(ranks: &HashMap<String, i64>, id: &Option<String>) -> i64 {
    id.as_ref().and_then(|c| ranks.get(c)).copied().unwrap_or(-1)
}

/// The cut-off for "as of": the chapter's rank (it must be in this world), or the end of the story.
fn as_of_rank(ranks: &HashMap<String, i64>, as_of: Option<&str>) -> DbResult<i64> {
    match as_of.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(i64::MAX),
        Some(c) => ranks.get(c).copied().ok_or_else(|| DbError::Invalid("That chapter does not exist in this world".into())),
    }
}

fn reader_knows(f: &Fact, ranks: &HashMap<String, i64>, n: i64) -> bool {
    f.reveal_chapter_id.as_ref().is_none_or(|c| ranks.get(c).is_some_and(|r| *r <= n))
}

// ---------------------------------------------------------------
// Facts
// ---------------------------------------------------------------

fn clean_fact(conn: &Connection, world_id: &str, e: FactEdit) -> DbResult<(String, Option<String>, Option<String>, Option<String>)> {
    let text = clean(Some(e.text), "Text", MAX_FACT_TEXT, true)?.ok_or_else(|| DbError::Invalid("Write the fact".into()))?;
    let ranks = chapter_ranks(conn, world_id)?;
    let about = match e.about_entry_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(id) => {
            if entry_info(conn, id)?.0 != world_id {
                return Err(DbError::Invalid("The entry is in a different world".into()));
            }
            Some(id.to_string())
        }
    };
    let from = check_chapter(&ranks, &e.from_chapter_id, "starts-to-exist")?;
    let reveal = check_chapter(&ranks, &e.reveal_chapter_id, "reader-reveal")?;
    Ok((text, about, from, reveal))
}

pub fn create_fact(conn: &Connection, world_id: &str, e: FactEdit) -> DbResult<Fact> {
    require_world(conn, world_id)?;
    let is_true = e.is_true;
    let (text, about, from, reveal) = clean_fact(conn, world_id, e)?;
    let id = new_id();
    let t = now();
    conn.execute(
        "INSERT INTO facts (id, world_id, about_entry_id, text, is_true, from_chapter_id, reveal_chapter_id, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8)",
        params![id, world_id, about, text, is_true, from, reveal, t],
    )?;
    get_fact(conn, &id)
}

/// Replaces every field of the fact.
pub fn update_fact(conn: &Connection, id: &str, e: FactEdit) -> DbResult<Fact> {
    let world = get_fact(conn, id)?.world_id;
    let is_true = e.is_true;
    let (text, about, from, reveal) = clean_fact(conn, &world, e)?;
    conn.execute(
        "UPDATE facts SET about_entry_id=?1, text=?2, is_true=?3, from_chapter_id=?4, reveal_chapter_id=?5, updated_at=?6 WHERE id=?7",
        params![about, text, is_true, from, reveal, now(), id],
    )?;
    get_fact(conn, id)
}

/// Deletes the fact and every record of who knows it.
pub fn delete_fact(conn: &Connection, id: &str) -> DbResult<()> {
    if conn.execute("DELETE FROM facts WHERE id=?1", [id])? == 0 {
        return Err(DbError::NotFound(format!("fact {id}")));
    }
    Ok(())
}

/// Every fact of the world, by text.
pub fn list_facts(conn: &Connection, world_id: &str) -> DbResult<Vec<Fact>> {
    require_world(conn, world_id)?;
    let mut st = conn.prepare(&format!("{FACT_SELECT} WHERE f.world_id=?1 ORDER BY f.text COLLATE NOCASE, f.id"))?;
    let rows = st.query_map([world_id], fact_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// ---------------------------------------------------------------
// Knowledge records
// ---------------------------------------------------------------

fn clean_edit(ranks: &HashMap<String, i64>, e: KnowledgeEdit) -> DbResult<(Option<String>, String, Option<String>, Option<String>)> {
    let stance = e.stance.trim().to_string();
    if !STANCES.contains(&stance.as_str()) {
        return Err(DbError::Invalid("Stance must be knows, believes or suspects".into()));
    }
    let learned = check_chapter(ranks, &e.learned_chapter_id, "learned-at")?;
    let how = clean(e.how, "How", MAX_HOW, false)?;
    let notes = clean(e.notes, "Notes", MAX_NOTES, true)?;
    Ok((learned, stance, how, notes))
}

fn get_knowledge(conn: &Connection, id: &str) -> DbResult<Knowledge> {
    conn.query_row(&format!("{KNOWLEDGE_SELECT} WHERE k.id=?1"), [id], knowledge_row)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("knowledge record {id}")))
}

/// Records that `entry_id` (a character) learned `fact_id`. The character and the fact must share a world, and the
/// chapter must be in it. Several records per (character, fact) are allowed.
pub fn create_knowledge(conn: &Connection, fact_id: &str, entry_id: &str, e: KnowledgeEdit) -> DbResult<Knowledge> {
    let fact = get_fact(conn, fact_id)?;
    let world = require_character(conn, entry_id)?;
    if world != fact.world_id {
        return Err(DbError::Invalid("The character and the fact are in different worlds".into()));
    }
    let (learned, stance, how, notes) = clean_edit(&chapter_ranks(conn, &world)?, e)?;
    let id = new_id();
    let t = now();
    conn.execute(
        "INSERT INTO fact_knowledge (id, fact_id, entry_id, learned_chapter_id, learned_cleared, stance, how, notes, created_at, updated_at)
         VALUES (?1,?2,?3,?4,0,?5,?6,?7,?8,?8)",
        params![id, fact_id, entry_id, learned, stance, how, notes, t],
    )?;
    get_knowledge(conn, &id)
}

/// Replaces the chapter, stance, how and notes. Saving always clears the "chapter was deleted" marker (an empty
/// chapter is then the author's choice of "from the start").
pub fn update_knowledge(conn: &Connection, id: &str, e: KnowledgeEdit) -> DbResult<Knowledge> {
    let world: String = conn
        .query_row("SELECT f.world_id FROM fact_knowledge k JOIN facts f ON f.id = k.fact_id WHERE k.id=?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("knowledge record {id}")))?;
    let (learned, stance, how, notes) = clean_edit(&chapter_ranks(conn, &world)?, e)?;
    conn.execute(
        "UPDATE fact_knowledge SET learned_chapter_id=?1, learned_cleared=0, stance=?2, how=?3, notes=?4, updated_at=?5 WHERE id=?6",
        params![learned, stance, how, notes, now(), id],
    )?;
    get_knowledge(conn, id)
}

pub fn delete_knowledge(conn: &Connection, id: &str) -> DbResult<()> {
    if conn.execute("DELETE FROM fact_knowledge WHERE id=?1", [id])? == 0 {
        return Err(DbError::NotFound(format!("knowledge record {id}")));
    }
    Ok(())
}

/// Every record of one character with its fact, in story order of learning (the entry page's "Knows" history).
pub fn list_entry_knowledge(conn: &Connection, entry_id: &str) -> DbResult<Vec<CharacterKnowledge>> {
    let world = entry_info(conn, entry_id)?.0;
    let ranks = chapter_ranks(conn, &world)?;
    let mut out = records_with_facts(conn, &format!("{KNOWLEDGE_SELECT} WHERE k.entry_id=?1"), entry_id, &ranks)?;
    for c in &mut out {
        c.reader_knows = reader_knows(&c.fact, &ranks, i64::MAX);
    }
    Ok(out)
}

fn records_with_facts(conn: &Connection, sql: &str, arg: &str, ranks: &HashMap<String, i64>) -> DbResult<Vec<CharacterKnowledge>> {
    let records: Vec<Knowledge> = conn.prepare(sql)?.query_map([arg], knowledge_row)?.collect::<Result<_, _>>()?;
    let mut facts: HashMap<String, Fact> = HashMap::new();
    let mut out = vec![];
    for record in records {
        if !facts.contains_key(&record.fact_id) {
            facts.insert(record.fact_id.clone(), get_fact(conn, &record.fact_id)?);
        }
        out.push(CharacterKnowledge { fact: facts[&record.fact_id].clone(), record, reader_knows: false });
    }
    out.sort_by(|a, b| {
        rank(ranks, &a.record.learned_chapter_id)
            .cmp(&rank(ranks, &b.record.learned_chapter_id))
            .then_with(|| a.record.created_at.cmp(&b.record.created_at))
            .then_with(|| a.record.id.cmp(&b.record.id))
    });
    Ok(out)
}

// ---------------------------------------------------------------
// The lens
// ---------------------------------------------------------------

/// Keeps, per `key`, the last record in story order among those learned at or before `n`.
fn latest<K: std::hash::Hash + Eq>(items: Vec<CharacterKnowledge>, ranks: &HashMap<String, i64>, n: i64, key: impl Fn(&CharacterKnowledge) -> K) -> Vec<CharacterKnowledge> {
    // `items` is already in (rank, created_at, id) order, so the last one wins.
    let mut last: HashMap<K, usize> = HashMap::new();
    let eligible: Vec<CharacterKnowledge> = items.into_iter().filter(|c| rank(ranks, &c.record.learned_chapter_id) <= n).collect();
    for (i, c) in eligible.iter().enumerate() {
        last.insert(key(c), i);
    }
    let keep: std::collections::HashSet<usize> = last.into_values().collect();
    eligible.into_iter().enumerate().filter(|(i, _)| keep.contains(i)).map(|(_, c)| c).collect()
}

/// What the character knows (or believes, or suspects) as of the chapter: one row per fact, the latest standing.
pub fn character_knowledge(conn: &Connection, entry_id: &str, as_of: Option<&str>) -> DbResult<Vec<CharacterKnowledge>> {
    let world = require_character(conn, entry_id)?;
    let ranks = chapter_ranks(conn, &world)?;
    let n = as_of_rank(&ranks, as_of)?;
    let all = records_with_facts(conn, &format!("{KNOWLEDGE_SELECT} WHERE k.entry_id=?1"), entry_id, &ranks)?;
    let mut out = latest(all, &ranks, n, |c| c.record.fact_id.clone());
    for c in &mut out {
        c.reader_knows = reader_knows(&c.fact, &ranks, n);
    }
    Ok(out)
}

/// Who knows the fact as of the chapter: one row per character, the latest standing.
pub fn fact_knowers(conn: &Connection, fact_id: &str, as_of: Option<&str>) -> DbResult<FactKnowers> {
    let fact = get_fact(conn, fact_id)?;
    let ranks = chapter_ranks(conn, &fact.world_id)?;
    let n = as_of_rank(&ranks, as_of)?;
    let all = records_with_facts(conn, &format!("{KNOWLEDGE_SELECT} WHERE k.fact_id=?1"), fact_id, &ranks)?;
    let mut knowers: Vec<Knowledge> = latest(all, &ranks, n, |c| c.record.entry_id.clone()).into_iter().map(|c| c.record).collect();
    knowers.sort_by(|a, b| {
        rank(&ranks, &a.learned_chapter_id).cmp(&rank(&ranks, &b.learned_chapter_id)).then_with(|| a.entry_name.to_lowercase().cmp(&b.entry_name.to_lowercase())).then_with(|| a.id.cmp(&b.id))
    });
    let reader = reader_knows(&fact, &ranks, n);
    Ok(FactKnowers { fact, reader_knows: reader, knowers })
}

/// Dramatic-irony gaps: facts that exist by the chapter and that the reader knows by then, where the character has
/// no "knows" standing as of it (no record, or only believes or suspects). Lies and rumours are included: a
/// character who merely "believes" a revealed lie is a gap. Facts by text.
pub fn irony_gaps(conn: &Connection, entry_id: &str, as_of: Option<&str>) -> DbResult<Vec<IronyGap>> {
    let world = require_character(conn, entry_id)?;
    let ranks = chapter_ranks(conn, &world)?;
    let n = as_of_rank(&ranks, as_of)?;
    let standing: HashMap<String, CharacterKnowledge> = character_knowledge(conn, entry_id, as_of)?.into_iter().map(|c| (c.fact.id.clone(), c)).collect();
    let mut out = vec![];
    for fact in list_facts(conn, &world)? {
        if rank(&ranks, &fact.from_chapter_id) > n || !reader_knows(&fact, &ranks, n) {
            continue;
        }
        match standing.get(&fact.id) {
            Some(c) if c.record.stance == "knows" => {}
            Some(c) => out.push(IronyGap { stance: Some(c.record.stance.clone()), learned_chapter_id: c.record.learned_chapter_id.clone(), fact }),
            None => out.push(IronyGap { fact, stance: None, learned_chapter_id: None }),
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------
// Consistency problems (for the audit)
// ---------------------------------------------------------------

pub const PROBLEM_BEFORE_REVEAL: &str = "before_reveal";
pub const PROBLEM_BEFORE_FACT: &str = "before_fact";
pub const PROBLEM_CHAPTER_CLEARED: &str = "chapter_cleared";

#[derive(Debug, Clone, PartialEq)]
pub struct KnowledgeProblem {
    pub kind: &'static str,
    pub knowledge_id: String,
    pub fact_id: String,
    pub entry_id: String,
    pub entry_name: String,
    pub fact_text: String,
}

/// Records that look wrong, in character-name order:
/// - `before_reveal`: learned at a chapter before the fact's reader-reveal chapter (a plain secret is fine, so the
///   audit reports it as a note);
/// - `before_fact`: learned at a chapter before the fact comes to exist;
/// - `chapter_cleared`: the learned-at chapter was deleted (alone or with its book).
///
/// A record with no learned-at chapter that was never cleared means "from the start" and is not compared.
pub fn consistency_problems(conn: &Connection, world_id: &str) -> DbResult<Vec<KnowledgeProblem>> {
    require_world(conn, world_id)?;
    let ranks = chapter_ranks(conn, world_id)?;
    let mut st = conn.prepare(
        "SELECT k.id, k.fact_id, k.entry_id, e.name, f.text, k.learned_chapter_id, k.learned_cleared, f.from_chapter_id, f.reveal_chapter_id
         FROM fact_knowledge k JOIN facts f ON f.id = k.fact_id JOIN entries e ON e.id = k.entry_id
         WHERE f.world_id=?1 ORDER BY e.name COLLATE NOCASE, e.id, f.text COLLATE NOCASE, k.id",
    )?;
    let rows = st
        .query_map([world_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?, r.get::<_, bool>(6)?, r.get::<_, Option<String>>(7)?, r.get::<_, Option<String>>(8)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut out = vec![];
    for (knowledge_id, fact_id, entry_id, entry_name, fact_text, learned, cleared, from, reveal) in rows {
        let mut push = |kind: &'static str| {
            out.push(KnowledgeProblem { kind, knowledge_id: knowledge_id.clone(), fact_id: fact_id.clone(), entry_id: entry_id.clone(), entry_name: entry_name.clone(), fact_text: fact_text.clone() })
        };
        match learned.as_ref().and_then(|c| ranks.get(c)) {
            None => {
                if cleared && learned.is_none() {
                    push(PROBLEM_CHAPTER_CLEARED);
                }
            }
            Some(&l) => {
                if from.as_ref().and_then(|c| ranks.get(c)).is_some_and(|f| l < *f) {
                    push(PROBLEM_BEFORE_FACT);
                }
                if reveal.as_ref().and_then(|c| ranks.get(c)).is_some_and(|v| l < *v) {
                    push(PROBLEM_BEFORE_REVEAL);
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
