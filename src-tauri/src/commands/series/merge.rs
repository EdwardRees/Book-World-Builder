//! Merging an incoming entry into a series entry while its book joins the series (the writer's "merge" choice).
//!
//! The series entry (the survivor) keeps its name, summary, fields, image and group. Nothing the writer typed into
//! the incoming entry is dropped: its body and notes are appended under a `From <book title>` divider, together with
//! any summary, subtype, field or life-date text that differs; its place (parent) is taken over when the survivor has
//! none; its name and aliases become aliases; its per-book states and
//! every other row that points at it are re-pointed to the survivor. Rows that become duplicates collapse into the
//! survivor's row, keeping any differing text; rows that would link the survivor to itself are removed.

use super::{ids, JoinChoice};
use crate::db::{now, DbError, DbResult};
use rusqlite::types::Value as Sql;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// One merge the writer chose. `original_slug` is the incoming entry's slug before the join (it may be suffixed on the
/// way in); it becomes a redirect to the survivor so old wiki URLs keep working.
pub(super) struct Merge {
    pub incoming: String,
    pub survivor: String,
    pub original_slug: String,
}

/// Tables in which a row the generic re-point leaves on the incoming id (because the survivor already has the same
/// row) is a pure duplicate holding no writer text, so it may go with the incoming entry. Anything left anywhere
/// else stops the join.
const PURE_DUPLICATES: [&str; 5] = ["entry_tags", "timeline_event_participants", "view_layouts", "mentions", "entry_links"];

fn invalid(m: impl Into<String>) -> DbError {
    DbError::Invalid(m.into())
}

/// Checks every choice before anything is written: each entry is chosen once and belongs to the joining book; a
/// merge goes into an entry of the target world of the same type, and never leaves two states for one book on the
/// survivor (they can't be combined without losing one). Several incoming entries may merge into one series entry.
pub(super) fn validate(tx: &Connection, old: &str, target: &str, choices: &[JoinChoice]) -> DbResult<Vec<Merge>> {
    let mut seen = HashSet::new();
    let mut merges = Vec::new();
    let mut state_books: HashMap<String, HashSet<String>> = HashMap::new();
    for c in choices {
        if !seen.insert(c.incoming_id.as_str()) {
            return Err(invalid("An entry was chosen twice. Choose once for each entry."));
        }
        let incoming: Option<(String, String, String)> = tx
            .query_row("SELECT type, name, slug FROM entries WHERE id=?1 AND world_id=?2", params![c.incoming_id, old], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?;
        let Some((ty, name, slug)) = incoming else {
            return Err(invalid("A chosen entry isn't in the book being joined."));
        };
        let Some(into) = &c.merge_into else { continue };
        let survivor: Option<(String, String)> = tx
            .query_row("SELECT type, name FROM entries WHERE id=?1 AND world_id=?2", params![into, target], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((into_ty, into_name)) = survivor else {
            return Err(invalid(format!("“{name}” can only merge into an entry of the series it joins.")));
        };
        if into_ty != ty {
            return Err(invalid(format!("“{name}” is a {ty} and “{into_name}” is a {into_ty}. Only entries of the same type can merge.")));
        }
        let books = match state_books.get_mut(into) {
            Some(b) => b,
            None => {
                let b = ids(tx, "SELECT book_id FROM entry_book_states WHERE entry_id=?1", [into])?.into_iter().collect();
                state_books.entry(into.clone()).or_insert(b)
            }
        };
        for book in ids(tx, "SELECT book_id FROM entry_book_states WHERE entry_id=?1", [&c.incoming_id])? {
            if !books.insert(book.clone()) {
                let title: String = tx.query_row("SELECT title FROM books WHERE id=?1", [&book], |r| r.get(0))?;
                return Err(invalid(format!(
                    "“{into_name}” and “{name}” both have notes for “{title}”. Keep them separate, or remove one set of notes first."
                )));
            }
        }
        merges.push(Merge { incoming: c.incoming_id.clone(), survivor: into.clone(), original_slug: slug });
    }
    Ok(merges)
}

/// Every (table, column) with a foreign key to `entries(id)`, read from the schema.
pub(super) fn entry_fk_columns(conn: &Connection) -> DbResult<Vec<(String, String)>> {
    Ok(conn
        .prepare(
            "SELECT m.name, p.\"from\" FROM sqlite_master m, pragma_foreign_key_list(m.name) p
             WHERE m.type='table' AND p.\"table\"='entries' ORDER BY 1, 2",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?)
}

/// Runs every merge (after the move, so both entries are in the target world), then fixes what refers to entry ids
/// outside foreign keys and reindexes the survivors. Returns the survivors, whose search rows the caller rebuilds.
pub(super) fn merge_all(tx: &Connection, target: &str, title: &str, merges: &[Merge]) -> DbResult<Vec<String>> {
    let cols = entry_fk_columns(tx)?;
    for m in merges {
        merge_one(tx, target, title, m, &cols)?;
    }
    let map: HashMap<String, String> = merges.iter().map(|m| (m.incoming.clone(), m.survivor.clone())).collect();
    rewrite_link_ids(tx, target, &map)?;
    let mut survivors: Vec<String> = merges.iter().map(|m| m.survivor.clone()).collect();
    survivors.sort();
    survivors.dedup();
    for s in &survivors {
        check_family_loop(tx, s)?;
        check_place_loop(tx, s)?;
        super::super::entries::reindex_entry(tx, s)?;
    }
    Ok(survivors)
}

struct Content {
    name: String,
    summary: Option<String>,
    subtype: Option<String>,
    parent_id: Option<String>,
    body: String,
    notes: String,
    fields: Value,
}

fn content(tx: &Connection, id: &str) -> DbResult<Content> {
    Ok(tx.query_row("SELECT name, summary, subtype, parent_id, body, notes, fields FROM entries WHERE id=?1", [id], |r| {
        Ok(Content {
            name: r.get(0)?,
            summary: r.get(1)?,
            subtype: r.get(2)?,
            parent_id: r.get(3)?,
            body: r.get(4)?,
            notes: r.get(5)?,
            fields: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or(Value::Null),
        })
    })?)
}

fn merge_one(tx: &Connection, target: &str, title: &str, m: &Merge, cols: &[(String, String)]) -> DbResult<()> {
    let (inc, survivor) = (m.incoming.as_str(), m.survivor.as_str());
    let from = content(tx, inc)?;
    let into = content(tx, survivor)?;

    // 1. Writer text: append what the survivor doesn't already say.
    let mut extra = doc_nodes(&from.body);
    let summary = from.summary.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if let Some(s) = summary.filter(|s| into.summary.as_deref().map(str::trim) != Some(*s)) {
        extra.push(paragraph(&format!("Summary: {s}")));
    }
    let subtype = from.subtype.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if let Some(s) = subtype.filter(|s| into.subtype.as_deref().map(str::trim) != Some(*s)) {
        extra.push(paragraph(&format!("Subtype: {s}")));
    }
    // Where the incoming entry sits (a place in a region): taken over when the survivor sits nowhere, noted otherwise.
    // (A parent merged earlier in this join already points at its own survivor.)
    if let Some(p) = from.parent_id.as_deref().filter(|p| *p != survivor && into.parent_id.as_deref() != Some(*p)) {
        if into.parent_id.is_none() {
            tx.execute("UPDATE entries SET parent_id=?1 WHERE id=?2", params![p, survivor])?;
        } else {
            let name: String = tx.query_row("SELECT name FROM entries WHERE id=?1", [p], |r| r.get(0))?;
            extra.push(paragraph(&format!("Inside: {name}")));
        }
    }
    extra.extend(field_lines(&from.fields, &into.fields).iter().map(|l| paragraph(l)));
    extra.extend(life_date_lines(tx, inc, &from.fields, &into.fields)?.iter().map(|l| paragraph(l)));
    let body = append_section(&into.body, title, extra);
    let notes = append_section(&into.notes, title, doc_nodes(&from.notes));
    tx.execute(
        "UPDATE entries SET body=?1, notes=?2, updated_at=?3 WHERE id=?4",
        params![body.unwrap_or(into.body), notes.unwrap_or(into.notes), now(), survivor],
    )?;

    // 2. Aliases: the incoming name and aliases join the survivor's, skipping any it already answers to.
    let mut known: HashSet<String> = ids(tx, "SELECT alias FROM aliases WHERE entry_id=?1", [survivor])?.iter().map(|a| a.to_lowercase()).collect();
    known.insert(into.name.to_lowercase());
    tx.execute("DELETE FROM aliases WHERE entry_id=?1 AND kind='primary'", [inc])?;
    let aliases: Vec<(String, String)> = tx
        .prepare("SELECT id, alias FROM aliases WHERE entry_id=?1 ORDER BY alias, id")?
        .query_map([inc], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (id, alias) in aliases {
        if known.insert(alias.to_lowercase()) {
            tx.execute("UPDATE aliases SET entry_id=?1 WHERE id=?2", params![survivor, id])?;
        } else {
            tx.execute("DELETE FROM aliases WHERE id=?1", [id])?;
        }
    }
    if known.insert(from.name.to_lowercase()) {
        tx.execute("INSERT INTO aliases (id, entry_id, alias, kind) VALUES (?1,?2,?3,'alias')", params![crate::db::new_id(), survivor, from.name])?;
    }

    // 3. Links between two entries: re-point both ends, drop self-links, collapse duplicates.
    for p in &PAIRS {
        repoint_pairs(tx, p, inc, survivor, title)?;
    }

    // 4. Every other reference, found from the schema. A row the survivor already has stays behind (IGNORE).
    for (t, col) in cols {
        tx.execute(&format!("UPDATE OR IGNORE {t} SET {col}=?1 WHERE {col}=?2"), params![survivor, inc])?;
    }
    for (t, col) in cols {
        let left: i64 = tx.query_row(&format!("SELECT count(*) FROM {t} WHERE {col}=?1"), [inc], |r| r.get(0))?;
        if left > 0 && !PURE_DUPLICATES.contains(&t.as_str()) {
            return Err(invalid(format!("Merging stopped: {left} row(s) of {t} could not be moved to “{}”.", into.name)));
        }
    }

    // 5. References outside foreign keys.
    // Audit dismissals: one about the incoming entry as a whole (unmentioned, isolated, its image, its life dates)
    // doesn't carry over; one about something that moved to the survivor (a link in the appended body, a per-book
    // state) follows it, and the target's own dismissal wins on a clash.
    tx.execute(
        "DELETE FROM audit_dismissals WHERE world_id=?1 AND subject_key IN (?2, 'profile:' || ?2, 'life:' || ?2)",
        params![target, inc],
    )?;
    let keyed: Vec<(String, String)> = tx
        .prepare("SELECT check_id, subject_key FROM audit_dismissals WHERE world_id=?1 AND instr(subject_key, ?2) > 0")?
        .query_map(params![target, inc], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (check, key) in keyed {
        tx.execute(
            "UPDATE OR IGNORE audit_dismissals SET subject_key=?1 WHERE world_id=?2 AND check_id=?3 AND subject_key=?4",
            params![key.replace(inc, survivor), target, check, key],
        )?;
        tx.execute("DELETE FROM audit_dismissals WHERE world_id=?1 AND check_id=?2 AND subject_key=?3", params![target, check, key])?;
    }
    // The chapter list's point-of-view filter stores an entry id.
    tx.execute("UPDATE settings SET value=?1 WHERE key='chapters_pov' AND value=?2", params![survivor, inc])?;

    // 6. The incoming entry goes; its old slug now leads to the survivor (unless a live slug has it).
    tx.execute("DELETE FROM entries WHERE id=?1", [inc])?;
    let live: i64 = tx.query_row("SELECT count(*) FROM entries WHERE world_id=?1 AND slug=?2", params![target, m.original_slug], |r| r.get(0))?;
    if live == 0 {
        tx.execute("INSERT OR IGNORE INTO slug_redirects (world_id, old_slug, entry_id) VALUES (?1,?2,?3)", params![target, m.original_slug, survivor])?;
    } else {
        // a redirect of the survivor's that a live slug shadows is dead weight
        tx.execute("DELETE FROM slug_redirects WHERE world_id=?1 AND old_slug=?2 AND entry_id=?3", params![target, m.original_slug, survivor])?;
    }
    Ok(())
}

// ---------------------------------------------------------------
// Appending text
// ---------------------------------------------------------------

fn paragraph(text: &str) -> Value {
    json!({"type": "paragraph", "content": [{"type": "text", "text": text}]})
}

/// The top-level nodes of a TipTap doc that hold something (empty paragraphs are skipped).
fn doc_nodes(doc: &str) -> Vec<Value> {
    let v: Value = serde_json::from_str(doc).unwrap_or(Value::Null);
    v.get("content")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|n| !(n.get("type").and_then(Value::as_str) == Some("paragraph") && n.get("content").and_then(Value::as_array).is_none_or(|c| c.is_empty())))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// `doc` with a divider, a `From <title>` line and `extra` appended; None when there is nothing to add.
fn append_section(doc: &str, title: &str, extra: Vec<Value>) -> Option<String> {
    if extra.is_empty() {
        return None;
    }
    let mut v: Value = serde_json::from_str(doc).unwrap_or(Value::Null);
    if v.get("type").and_then(Value::as_str) != Some("doc") {
        v = json!({"type": "doc", "content": []});
    }
    let obj = v.as_object_mut()?;
    let content = obj.entry("content").or_insert_with(|| json!([]));
    if !content.is_array() {
        *content = json!([]);
    }
    let list = content.as_array_mut()?;
    list.push(json!({"type": "horizontalRule"}));
    list.push(paragraph(&format!("From {title}")));
    list.extend(extra);
    Some(v.to_string())
}

fn blank(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}

/// One line per incoming field (in key order) whose value the survivor doesn't share: `key: value`, and one line per
/// item of a list field, `key: text (note)`. Reserved `_` keys are life dates, handled on their own.
fn field_lines(from: &Value, into: &Value) -> Vec<String> {
    let Some(from) = from.as_object() else { return vec![] };
    let mut keys: Vec<&String> = from.keys().filter(|k| !k.starts_with('_')).collect();
    keys.sort();
    let mut out = vec![];
    for k in keys {
        let v = &from[k];
        if blank(v) || into.get(k) == Some(v) {
            continue;
        }
        match v {
            Value::String(s) => out.push(format!("{k}: {}", s.trim())),
            Value::Array(items) => {
                for it in items {
                    let text = it.get("text").and_then(Value::as_str).map(str::trim);
                    let note = it.get("note").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty());
                    match (text, note, it) {
                        (Some(t), Some(n), _) => out.push(format!("{k}: {t} ({n})")),
                        (Some(t), None, _) => out.push(format!("{k}: {t}")),
                        (None, _, Value::String(s)) => out.push(format!("{k}: {s}")),
                        (None, _, other) => out.push(format!("{k}: {other}")),
                    }
                }
            }
            other => out.push(format!("{k}: {other}")),
        }
    }
    out
}

/// `Born: <date>` / `Died: <date>` for structured life dates of the incoming entry that the survivor doesn't share.
fn life_date_lines(tx: &Connection, inc: &str, from: &Value, into: &Value) -> DbResult<Vec<String>> {
    let differs = |key: &str| from.get(key).is_some_and(|v| !v.is_null() && into.get(key) != Some(v));
    if !differs(super::super::timeline::BORN_KEY) && !differs(super::super::timeline::DIED_KEY) {
        return Ok(vec![]);
    }
    let dates = super::super::timeline::get_life_dates(tx, inc)?;
    let mut out = vec![];
    if let (true, Some(d)) = (differs(super::super::timeline::BORN_KEY), dates.born) {
        out.push(format!("Born: {}", d.label));
    }
    if let (true, Some(d)) = (differs(super::super::timeline::DIED_KEY), dates.died) {
        out.push(format!("Died: {}", d.label));
    }
    Ok(out)
}

// ---------------------------------------------------------------
// Links between two entries
// ---------------------------------------------------------------

#[derive(PartialEq)]
enum Ends {
    /// `a` and `b` mean different things (from/to, parent/child, character/group).
    Directed,
    /// The pair is unordered.
    Either,
    /// Unordered when the row's `directional` is 0.
    EitherIfUndirected,
    /// Unordered and stored with `a < b` (a CHECK constraint).
    Sorted,
}

struct Pair {
    table: &'static str,
    a: &'static str,
    b: &'static str,
    ends: Ends,
    /// True when a UNIQUE constraint on the two ends forces a duplicate to collapse. Otherwise a re-pointed row only
    /// collapses into an existing one when every non-text column matches too, and is kept as its own row if not.
    unique: bool,
    /// The free-text column differing text is appended to.
    note: &'static str,
    /// Other short text columns: a differing value is appended to `note` as `From <title>, <column>: <value>`.
    texts: &'static [&'static str],
}

const PAIRS: [Pair; 5] = [
    Pair { table: "sibling_links", a: "entry_a_id", b: "entry_b_id", ends: Ends::Sorted, unique: true, note: "notes", texts: &[] },
    Pair { table: "family_links", a: "parent_id", b: "child_id", ends: Ends::Directed, unique: true, note: "notes", texts: &[] },
    Pair {
        table: "relationships",
        a: "from_entry_id",
        b: "to_entry_id",
        ends: Ends::EitherIfUndirected,
        unique: false,
        note: "description",
        texts: &["label"],
    },
    Pair { table: "memberships", a: "character_id", b: "group_id", ends: Ends::Directed, unique: false, note: "notes", texts: &["role", "rank"] },
    Pair { table: "partnerships", a: "entry_a_id", b: "entry_b_id", ends: Ends::Either, unique: false, note: "notes", texts: &[] },
];

/// The columns of a pair table that are neither its identity, its ends, nor text: kinds, chapter ranges, orders,
/// end reasons, visibility... Read from the schema, so a new column is covered without listing it here.
fn structured_columns(tx: &Connection, p: &Pair) -> DbResult<Vec<String>> {
    let mut cols = ids(tx, "SELECT name FROM pragma_table_info(?1) ORDER BY cid", [p.table])?;
    cols.retain(|c| ![p.a, p.b, "id", "world_id", "created_at", p.note].contains(&c.as_str()) && !p.texts.contains(&c.as_str()));
    Ok(cols)
}

fn repoint_pairs(tx: &Connection, p: &Pair, inc: &str, survivor: &str, title: &str) -> DbResult<()> {
    let (t, a, b) = (p.table, p.a, p.b);
    let directional = if p.ends == Ends::EitherIfUndirected { "directional" } else { "1" };
    let rows: Vec<(String, String, String, i64)> = tx
        .prepare(&format!("SELECT id, {a}, {b}, {directional} FROM {t} WHERE {a}=?1 OR {b}=?1 ORDER BY rowid"))?
        .query_map([inc], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;
    // Without a unique constraint, only a row identical in every structured column is the same link.
    let key: String = if p.unique {
        String::new()
    } else {
        structured_columns(tx, p)?.iter().map(|k| format!(" AND d.{k} IS r.{k}")).collect()
    };
    // Rows of this merge were distinct before it (two marriages, one after the other): they never collapse into
    // each other, only into a row the survivor already had.
    let moving: HashSet<String> = rows.iter().map(|r| r.0.clone()).collect();
    for (id, ea, eb, dir) in rows {
        let swap = |x: String| if x == inc { survivor.to_string() } else { x };
        let (mut na, mut nb) = (swap(ea), swap(eb));
        if na == nb {
            tx.execute(&format!("DELETE FROM {t} WHERE id=?1"), [&id])?;
            continue;
        }
        if p.ends == Ends::Sorted && na > nb {
            std::mem::swap(&mut na, &mut nb);
        }
        let either = matches!(p.ends, Ends::Either | Ends::Sorted) || (p.ends == Ends::EitherIfUndirected && dir == 0);
        let reversed = if either { format!(" OR (d.{a}=?3 AND d.{b}=?2)") } else { String::new() };
        let dup: Option<String> = ids(
            tx,
            &format!(
                "SELECT d.id FROM {t} d, {t} r WHERE r.id=?1 AND d.id<>?1 AND ((d.{a}=?2 AND d.{b}=?3){reversed}){key}
                 ORDER BY d.rowid"
            ),
            params![id, na, nb],
        )?
        .into_iter()
        .find(|d| !moving.contains(d));
        match dup {
            Some(keep) => {
                collapse(tx, p, &id, &keep, title)?;
                tx.execute(&format!("DELETE FROM {t} WHERE id=?1"), [&id])?;
            }
            None => {
                tx.execute(&format!("UPDATE {t} SET {a}=?1, {b}=?2 WHERE id=?3"), params![na, nb, id])?;
            }
        }
    }
    Ok(())
}

fn is_blank(v: &Sql) -> bool {
    match v {
        Sql::Null => true,
        Sql::Text(s) => s.trim().is_empty(),
        _ => false,
    }
}

fn text_of(v: &Sql) -> String {
    match v {
        Sql::Text(s) => s.trim().to_string(),
        Sql::Integer(i) => i.to_string(),
        Sql::Real(f) => f.to_string(),
        _ => String::new(),
    }
}

/// Folds the duplicate row `drop` into `keep`. Text columns: a blank one is filled from `drop`, a differing one is
/// appended to `keep`'s note column. Structured columns (which can only differ in a table whose unique constraint
/// forces the collapse) stay as `keep` has them, and a differing value is noted the same way, e.g.
/// `From <title>, kind: adoptive`, so nothing the joining book recorded vanishes.
fn collapse(tx: &Connection, p: &Pair, drop: &str, keep: &str, title: &str) -> DbResult<()> {
    let t = p.table;
    let append = |line: String| -> DbResult<()> {
        tx.execute(
            &format!(
                "UPDATE {t} SET {n} = CASE WHEN {n} IS NULL OR trim({n})='' THEN ?1 ELSE {n} || char(10) || char(10) || ?1 END WHERE id=?2",
                n = p.note
            ),
            params![line, keep],
        )?;
        Ok(())
    };
    let get = |col: &str, id: &str| -> DbResult<Sql> { Ok(tx.query_row(&format!("SELECT {col} FROM {t} WHERE id=?1"), [id], |r| r.get(0))?) };
    for col in structured_columns(tx, p)? {
        let (kept, dropped) = (get(&col, keep)?, get(&col, drop)?);
        if kept != dropped {
            append(format!("From {title}, {}: {}", label_of(&col), describe(tx, &col, &dropped)?))?;
        }
    }
    let mut texts: Vec<&str> = p.texts.to_vec();
    texts.push(p.note); // last, so the lines appended above are in place first
    for col in texts {
        let (kept, dropped) = (get(col, keep)?, get(col, drop)?);
        if is_blank(&dropped) || text_of(&kept) == text_of(&dropped) && !is_blank(&kept) {
            continue;
        }
        if is_blank(&kept) {
            tx.execute(&format!("UPDATE {t} SET {col}=?1 WHERE id=?2"), params![dropped, keep])?;
        } else if col == p.note {
            append(format!("From {title}: {}", text_of(&dropped)))?;
        } else {
            append(format!("From {title}, {col}: {}", text_of(&dropped)))?;
        }
    }
    Ok(())
}

/// A column name for a note: `end_chapter_id` reads `end chapter`, `child_order` reads `child order`.
fn label_of(col: &str) -> String {
    col.strip_suffix("_id").unwrap_or(col).replace('_', " ")
}

/// A stored value for a note: a chapter by its title (or number), an empty value as `none`.
fn describe(tx: &Connection, col: &str, v: &Sql) -> DbResult<String> {
    if is_blank(v) {
        return Ok("none".into());
    }
    if let (true, Sql::Text(id)) = (col.ends_with("chapter_id"), v) {
        let ch: Option<(String, Option<String>)> =
            tx.query_row("SELECT title, number_label FROM chapters WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        return Ok(match ch {
            Some((t, _)) if !t.trim().is_empty() => t.trim().to_string(),
            Some((_, Some(n))) => format!("Chapter {n}"),
            _ => "a chapter".into(),
        });
    }
    Ok(text_of(v))
}

/// A merge can join two family trees that disagree (A is B's parent in one book, B is A's in the other).
fn check_family_loop(tx: &Connection, survivor: &str) -> DbResult<()> {
    let mut seen = HashSet::new();
    let mut stack = ids(tx, "SELECT parent_id FROM family_links WHERE child_id=?1", [survivor])?;
    while let Some(id) = stack.pop() {
        if id == survivor {
            let name: String = tx.query_row("SELECT name FROM entries WHERE id=?1", [survivor], |r| r.get(0))?;
            return Err(invalid(format!(
                "Merging would make “{name}” their own ancestor: the two books' family trees disagree. Keep one of them separate, or fix the family links first."
            )));
        }
        if seen.insert(id.clone()) {
            stack.extend(ids(tx, "SELECT parent_id FROM family_links WHERE child_id=?1", [&id])?);
        }
    }
    Ok(())
}

/// Taking over the incoming entry's parent can close a loop when the two books nest places the other way round.
fn check_place_loop(tx: &Connection, survivor: &str) -> DbResult<()> {
    let mut seen = HashSet::new();
    let mut cur: Option<String> = tx.query_row("SELECT parent_id FROM entries WHERE id=?1", [survivor], |r| r.get(0))?;
    while let Some(id) = cur {
        if id == survivor {
            let name: String = tx.query_row("SELECT name FROM entries WHERE id=?1", [survivor], |r| r.get(0))?;
            return Err(invalid(format!(
                "Merging would put “{name}” inside itself: the two books nest their places differently. Keep one of them separate, or change where it sits first."
            )));
        }
        if !seen.insert(id.clone()) {
            break; // a loop that doesn't pass through the survivor was there before
        }
        cur = tx.query_row("SELECT parent_id FROM entries WHERE id=?1", [&id], |r| r.get(0))?;
    }
    Ok(())
}

// ---------------------------------------------------------------
// Entry ids inside documents
// ---------------------------------------------------------------

/// `wikiLink` nodes store the linked entry's id (`attrs.entryId`) as a hint that survives renames. Points the hints
/// at merged-away entries to their survivors, in every rich-text document of the target world.
fn rewrite_link_ids(tx: &Connection, target: &str, map: &HashMap<String, String>) -> DbResult<()> {
    if map.is_empty() {
        return Ok(());
    }
    let books = "SELECT id FROM books WHERE world_id=?1";
    let places = [
        ("entries", "body", "world_id=?1".to_string()),
        ("entries", "notes", "world_id=?1".to_string()),
        ("chapters", "content", format!("book_id IN ({books})")),
        ("chapters", "notes", format!("book_id IN ({books})")),
        ("chapter_revisions", "content", format!("chapter_id IN (SELECT id FROM chapters WHERE book_id IN ({books}))")),
    ];
    for (t, col, scope) in places {
        let rows: Vec<(String, String)> = tx
            .prepare(&format!("SELECT id, {col} FROM {t} WHERE {scope} AND instr({col}, '\"entryId\"') > 0"))?
            .query_map([target], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (id, text) in rows {
            let Ok(mut v) = serde_json::from_str::<Value>(&text) else { continue };
            if repoint_link_ids(&mut v, map) {
                tx.execute(&format!("UPDATE {t} SET {col}=?1 WHERE id=?2"), params![v.to_string(), id])?;
            }
        }
    }
    Ok(())
}

fn repoint_link_ids(v: &mut Value, map: &HashMap<String, String>) -> bool {
    let mut changed = false;
    match v {
        Value::Object(o) => {
            let is_link = o.get("type").and_then(Value::as_str) == Some("wikiLink");
            if let Some(attrs) = o.get_mut("attrs").and_then(Value::as_object_mut).filter(|_| is_link)
                && let Some(to) = attrs.get("entryId").and_then(Value::as_str).and_then(|id| map.get(id)).cloned()
            {
                attrs.insert("entryId".into(), Value::String(to));
                changed = true;
            }
            for child in o.values_mut() {
                changed |= repoint_link_ids(child, map);
            }
        }
        Value::Array(a) => {
            for child in a {
                changed |= repoint_link_ids(child, map);
            }
        }
        _ => {}
    }
    changed
}
