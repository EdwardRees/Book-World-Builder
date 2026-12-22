//! Joining a standalone book into a series (a world that holds several books).

use crate::db::{DbError, DbResult};
use serde_json::Value;
use std::collections::HashMap;
use rusqlite::Connection;
use super::books::{shelf_world, ShelfWorld};
use crate::db::now;
use crate::mentions;
use rusqlite::params;
use std::collections::HashSet;
use serde::{Deserialize, Serialize};

/// An entry in the book that looks like one already in the series.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct MatchCandidate {
    pub incoming_id: String,
    pub incoming_name: String,
    pub entry_type: String,
    pub series_id: String,
    pub series_name: String,
}

/// What joining would do, worked out without changing anything.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct JoinPreview {
    pub book_id: String,
    pub target_world_id: String,
    /// True when the target is a single book that is not yet a series.
    pub target_is_standalone: bool,
    pub matches: Vec<MatchCandidate>,
    pub moving_entries: i64,
}

fn count(conn: &Connection, sql: &str, id: &str) -> DbResult<i64> {
    Ok(conn.query_row(sql, [id], |r| r.get(0))?)
}

/// Check a join is possible and return the book's own world id.
pub(crate) fn validate_join(conn: &Connection, book_id: &str, target_world_id: &str) -> DbResult<String> {
    let own: String = conn
        .query_row("SELECT world_id FROM books WHERE id=?1", [book_id], |r| r.get(0))
        .map_err(|_| DbError::NotFound(format!("book {book_id}")))?;
    if count(conn, "SELECT count(*) FROM books WHERE world_id=?1", &own)? != 1 {
        return Err(DbError::Invalid("This book is already in a series. Leave its series first.".into()));
    }
    if count(conn, "SELECT count(*) FROM worlds WHERE id=?1", target_world_id)? == 0 {
        return Err(DbError::NotFound(format!("world {target_world_id}")));
    }
    if own == target_world_id {
        return Err(DbError::Invalid("A book can't join its own world. Choose a different series or book.".into()));
    }
    Ok(own)
}

/// Preview joining a standalone book to a target world: which entries match, and how many move.
pub fn preview_join(conn: &Connection, book_id: &str, target_world_id: &str) -> DbResult<JoinPreview> {
    let own = validate_join(conn, book_id, target_world_id)?;
    let target_is_standalone = count(conn, "SELECT count(*) FROM books WHERE world_id=?1", target_world_id)? == 1
        && count(conn, "SELECT is_series FROM worlds WHERE id=?1", target_world_id)? == 0;
    let moving_entries = count(conn, "SELECT count(*) FROM entries WHERE world_id=?1", &own)?;

    let mut incoming = conn.prepare("SELECT id, name, type FROM entries WHERE world_id=?1 ORDER BY created_at, id")?;
    let incoming: Vec<(String, String, String)> =
        incoming.query_map([&own], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    // Best match: a name match before an alias-only match, then the oldest series entry.
    let mut best = conn.prepare(
        "SELECT s.id, s.name FROM entries s
         WHERE s.world_id=?1 AND s.type=?2
           AND (lower(s.name)=lower(?3)
                OR lower(s.name) IN (SELECT lower(alias) FROM aliases WHERE entry_id=?4)
                OR EXISTS (SELECT 1 FROM aliases a WHERE a.entry_id=s.id
                           AND (lower(a.alias)=lower(?3)
                                OR lower(a.alias) IN (SELECT lower(alias) FROM aliases WHERE entry_id=?4))))
         ORDER BY CASE WHEN lower(s.name)=lower(?3) THEN 0 ELSE 1 END, s.created_at, s.id
         LIMIT 1",
    )?;
    let mut matches = Vec::new();
    for (id, name, ty) in incoming {
        let hit = best
            .query_map(rusqlite::params![target_world_id, ty, name, id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .next()
            .transpose()?;
        if let Some((series_id, series_name)) = hit {
            matches.push(MatchCandidate { incoming_id: id, incoming_name: name, entry_type: ty, series_id, series_name });
        }
    }
    Ok(JoinPreview { book_id: book_id.into(), target_world_id: target_world_id.into(), target_is_standalone, matches, moving_entries })
}

/// The writer's decision for one matched entry. `merge_into: None` keeps the incoming entry separate.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct JoinChoice {
    pub incoming_id: String,
    pub merge_into: Option<String>,
}

/// Every table with a `world_id` column, read from the schema: `books` (moved on its own) and the search tables
/// (virtual tables and their shadow tables, rebuilt separately) are left out.
fn world_scoped_tables(conn: &Connection) -> DbResult<Vec<String>> {
    let rows: Vec<(String, String)> = conn
        .prepare("SELECT name, COALESCE(sql, '') FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let virtual_tables: Vec<&str> =
        rows.iter().filter(|(_, sql)| sql.to_uppercase().starts_with("CREATE VIRTUAL TABLE")).map(|(n, _)| n.as_str()).collect();
    let mut out = Vec::new();
    for (name, _) in &rows {
        if name == "books" || virtual_tables.iter().any(|v| name == v || name.starts_with(&format!("{v}_"))) {
            continue;
        }
        let has: i64 = conn.query_row("SELECT count(*) FROM pragma_table_info(?1) WHERE name='world_id'", [name], |r| r.get(0))?;
        if has > 0 {
            out.push(name.clone());
        }
    }
    Ok(out)
}

/// Replaces every string in `v` that is a key of `map` by its value (ids are UUIDs, so no prose matches one).
fn remap_ids(v: &mut Value, map: &HashMap<String, String>) -> bool {
    match v {
        Value::String(s) => match map.get(s.as_str()) {
            Some(new) => {
                *s = new.clone();
                true
            }
            None => false,
        },
        Value::Array(a) => a.iter_mut().fold(false, |c, x| remap_ids(x, map) | c),
        Value::Object(o) => o.values_mut().fold(false, |c, x| remap_ids(x, map) | c),
        _ => false,
    }
}

fn ids(conn: &Connection, sql: &str, p: impl rusqlite::Params) -> DbResult<Vec<String>> {
    Ok(conn.prepare(sql)?.query_map(p, |r| r.get(0))?.collect::<Result<_, _>>()?)
}

/// A slug is free when no entry or redirect of either world uses it (the joining entries are still in `old`).
fn slug_free(conn: &Connection, target: &str, old: &str, slug: &str) -> DbResult<bool> {
    let n: i64 = conn.query_row(
        "SELECT (SELECT count(*) FROM entries WHERE world_id IN (?1, ?2) AND slug=?3)
              + (SELECT count(*) FROM slug_redirects WHERE world_id IN (?1, ?2) AND old_slug=?3)",
        params![target, old, slug],
        |r| r.get(0),
    )?;
    Ok(n == 0)
}

/// Gives every joining entry whose slug the target already uses (live or as a redirect) the first free
/// `slug-2`, `slug-3`, ... Returns (old slug, entry id) for the redirects to add after the move.
fn suffix_clashing_slugs(tx: &Connection, target: &str, old: &str) -> DbResult<Vec<(String, String)>> {
    let incoming: Vec<(String, String)> = tx
        .prepare("SELECT id, slug FROM entries WHERE world_id=?1 ORDER BY created_at, id")?
        .query_map([old], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut renamed = Vec::new();
    for (id, slug) in incoming {
        let clash: i64 = tx.query_row(
            "SELECT (SELECT count(*) FROM entries WHERE world_id=?1 AND slug=?2)
                  + (SELECT count(*) FROM slug_redirects WHERE world_id=?1 AND old_slug=?2)",
            params![target, slug],
            |r| r.get(0),
        )?;
        if clash == 0 {
            continue;
        }
        let mut k = 2;
        let fresh = loop {
            let candidate = format!("{slug}-{k}");
            if slug_free(tx, target, old, &candidate)? {
                break candidate;
            }
            k += 1;
        };
        tx.execute("UPDATE entries SET slug=?1 WHERE id=?2", params![fresh, id])?;
        renamed.push((slug, id));
    }
    Ok(renamed)
}

/// Renames joining glossary terms that clash (ignoring capitalisation, as the glossary does) with a target term:
/// `term (<book title>)`, then `term (<book title> 2)`, ...
fn rename_clashing_terms(tx: &Connection, target: &str, old: &str, title: &str) -> DbResult<()> {
    let mut taken: HashSet<String> =
        ids(tx, "SELECT term FROM glossary_terms WHERE world_id IN (?1, ?2)", params![target, old])?.into_iter().map(|t| t.to_lowercase()).collect();
    let target_terms: HashSet<String> =
        ids(tx, "SELECT term FROM glossary_terms WHERE world_id=?1", [target])?.into_iter().map(|t| t.to_lowercase()).collect();
    let incoming: Vec<(String, String)> = tx
        .prepare("SELECT id, term FROM glossary_terms WHERE world_id=?1 ORDER BY term, id")?
        .query_map([old], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (id, term) in incoming {
        if !target_terms.contains(&term.to_lowercase()) {
            continue;
        }
        let mut k = 1;
        let fresh = loop {
            let candidate = if k == 1 { format!("{term} ({title})") } else { format!("{term} ({title} {k})") };
            if !taken.contains(&candidate.to_lowercase()) {
                break candidate;
            }
            k += 1;
        };
        taken.insert(fresh.to_lowercase());
        tx.execute("UPDATE glossary_terms SET term=?1 WHERE id=?2", params![fresh, id])?;
    }
    Ok(())
}

/// Places the joining entries after the target's entries of the same type, and the joining groups after the
/// target's groups. A type neither side has ordered stays unordered (alphabetical); when only the joining book has
/// an order, the target's entries are placed first in their alphabetical order so nothing visible moves.
fn append_sort_orders(tx: &Connection, target: &str, old: &str) -> DbResult<()> {
    for ty in ids(tx, "SELECT DISTINCT type FROM entries WHERE world_id=?1", [old])? {
        let mut last: Option<i64> =
            tx.query_row("SELECT max(sort_order) FROM entries WHERE world_id=?1 AND type=?2", params![target, ty], |r| r.get(0))?;
        let placed: i64 =
            tx.query_row("SELECT count(*) FROM entries WHERE world_id=?1 AND type=?2 AND sort_order IS NOT NULL", params![old, ty], |r| r.get(0))?;
        if last.is_none() && placed == 0 {
            continue;
        }
        if last.is_none() {
            let existing = ids(tx, "SELECT id FROM entries WHERE world_id=?1 AND type=?2 ORDER BY name COLLATE NOCASE, id", params![target, ty])?;
            for (i, id) in existing.iter().enumerate() {
                tx.execute("UPDATE entries SET sort_order=?1 WHERE id=?2", params![(i + 1) as i64, id])?;
            }
            last = Some(existing.len() as i64);
        }
        let base = last.unwrap_or(0);
        let moving = ids(
            tx,
            "SELECT id FROM entries WHERE world_id=?1 AND type=?2 ORDER BY (sort_order IS NULL), sort_order, name COLLATE NOCASE, id",
            params![old, ty],
        )?;
        for (i, id) in moving.iter().enumerate() {
            tx.execute("UPDATE entries SET sort_order=?1 WHERE id=?2", params![base + 1 + i as i64, id])?;
        }
    }
    for ty in ids(tx, "SELECT DISTINCT entry_type FROM entry_groups WHERE world_id=?1", [old])? {
        let base: i64 = tx.query_row(
            "SELECT COALESCE(max(sort_order), 0) FROM entry_groups WHERE world_id=?1 AND entry_type=?2",
            params![target, ty],
            |r| r.get(0),
        )?;
        let moving = ids(tx, "SELECT id FROM entry_groups WHERE world_id=?1 AND entry_type=?2 ORDER BY sort_order, id", params![old, ty])?;
        for (i, id) in moving.iter().enumerate() {
            tx.execute("UPDATE entry_groups SET sort_order=?1 WHERE id=?2", params![base + 1 + i as i64, id])?;
        }
    }
    Ok(())
}

fn clean_series_name(name: Option<String>) -> DbResult<String> {
    let name = name.unwrap_or_default().trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(DbError::Invalid("Series name must be 1 to 80 characters".into()));
    }
    Ok(name)
}

/// The whole join, inside the caller's transaction. Clashes are resolved while the joining rows are still in the
/// old world, then every world-scoped row moves in one sweep, then the writer's merges run (see `merge`), then
/// derived data (sort order, search, mentions, links) is brought up to date and the emptied world is deleted.
/// `failpoint` is a test hook: `after_merge` fails right after the merges and `before_commit` after all the work,
/// so a test can check that nothing is kept.
fn join_series_in_tx(
    tx: &Connection,
    book_id: &str,
    target: &str,
    choices: &[JoinChoice],
    new_series_name: Option<String>,
    failpoint: Option<&str>,
) -> DbResult<()> {
    let old = validate_join(tx, book_id, target)?;
    let merges = merge::validate(tx, &old, target, choices)?;
    let standalone = count(tx, "SELECT count(*) FROM books WHERE world_id=?1", target)? == 1
        && count(tx, "SELECT is_series FROM worlds WHERE id=?1", target)? == 0;
    let series_name = if standalone { Some(clean_series_name(new_series_name)?) } else { None };
    let title: String = tx.query_row("SELECT title FROM books WHERE id=?1", [book_id], |r| r.get(0))?;
    let ts = now();

    // 1. Resolve every clash while the joining rows are still in the old world.
    let redirects = suffix_clashing_slugs(tx, target, &old)?;
    if count(tx, "SELECT count(*) FROM calendars WHERE world_id=?1 AND is_default=1", target)? > 0 {
        tx.execute("UPDATE calendars SET is_default=0 WHERE world_id=?1", [&old])?;
    }
    rename_clashing_terms(tx, target, &old, &title)?;
    let folds: Vec<(String, String)> = tx
        .prepare("SELECT i.id, t.id FROM tags i JOIN tags t ON t.world_id=?1 AND t.name=i.name WHERE i.world_id=?2")?
        .query_map(params![target, old], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (incoming, into) in folds {
        tx.execute("INSERT OR IGNORE INTO entry_tags (entry_id, tag_id) SELECT entry_id, ?1 FROM entry_tags WHERE tag_id=?2", params![into, incoming])?;
        tx.execute("DELETE FROM tags WHERE id=?1", [&incoming])?;
    }
    // composite keys: the target's row wins
    tx.execute(
        "DELETE FROM audit_dismissals WHERE world_id=?2 AND EXISTS (SELECT 1 FROM audit_dismissals t
         WHERE t.world_id=?1 AND t.check_id=audit_dismissals.check_id AND t.subject_key=audit_dismissals.subject_key)",
        params![target, old],
    )?;
    tx.execute(
        "DELETE FROM view_layouts WHERE world_id=?2 AND EXISTS (SELECT 1 FROM view_layouts t
         WHERE t.world_id=?1 AND t.view=view_layouts.view AND t.node_key=view_layouts.node_key)",
        params![target, old],
    )?;
    tx.execute(
        "DELETE FROM slug_redirects WHERE world_id=?2 AND EXISTS (SELECT 1 FROM slug_redirects t
         WHERE t.world_id=?1 AND t.old_slug=slug_redirects.old_slug)",
        params![target, old],
    )?;
    append_sort_orders(tx, target, &old)?;
    let moved_entries = ids(tx, "SELECT id FROM entries WHERE world_id=?1", [&old])?;

    // 2. Move the book, then every world-scoped row.
    if standalone {
        tx.execute("UPDATE books SET series_order=2 WHERE world_id=?1", [target])?;
        tx.execute("UPDATE books SET world_id=?1, series_order=1, updated_at=?2 WHERE id=?3", params![target, ts, book_id])?;
    } else {
        tx.execute(
            "UPDATE books SET world_id=?1, updated_at=?2,
               series_order=(SELECT COALESCE(max(series_order), 0) + 1 FROM books WHERE world_id=?1) WHERE id=?3",
            params![target, ts, book_id],
        )?;
    }
    let tables = world_scoped_tables(tx)?;
    for t in &tables {
        tx.execute(&format!("UPDATE {t} SET world_id=?1 WHERE world_id=?2"), params![target, old])?;
    }
    // Nothing may be left for the world's cascade delete to take with it.
    for t in &tables {
        let left: i64 = tx.query_row(&format!("SELECT count(*) FROM {t} WHERE world_id=?1"), [&old], |r| r.get(0))?;
        if left > 0 {
            return Err(DbError::Invalid(format!("Joining stopped: {left} row(s) of {t} could not be moved.")));
        }
    }
    for (slug, id) in &redirects {
        tx.execute("INSERT OR IGNORE INTO slug_redirects (world_id, old_slug, entry_id) VALUES (?1,?2,?3)", params![target, slug, id])?;
    }

    // 3. The writer's merges, now that both entries of each are in the target world.
    let survivors = merge::merge_all(tx, target, &title, &merges)?;
    if failpoint == Some("after_merge") {
        return Err(DbError::Invalid("join failed at failpoint after_merge".into()));
    }

    // 4. Derived data. The search triggers don't fire on a world change, so rebuild those rows (merged-away entries
    // are gone, so they get none; survivors are rebuilt with their new aliases and text).
    tx.execute("DELETE FROM entries_fts WHERE world_id=?1", [&old])?;
    for id in moved_entries.iter().chain(&survivors) {
        tx.execute("DELETE FROM entries_fts WHERE entry_id=?1", [id])?;
        tx.execute(
            "INSERT INTO entries_fts (entry_id, world_id, name, aliases, summary, body)
             SELECT e.id, e.world_id, e.name,
                    COALESCE((SELECT group_concat(a.alias, char(10)) FROM aliases a WHERE a.entry_id = e.id), ''),
                    COALESCE(e.summary, ''), e.body_text
             FROM entries e WHERE e.id = ?1",
            [id],
        )?;
    }
    tx.execute("DELETE FROM chapters_fts WHERE world_id=?1 OR chapter_id IN (SELECT id FROM chapters WHERE book_id=?2)", params![old, book_id])?;
    tx.execute(
        "INSERT INTO chapters_fts (chapter_id, world_id, title, body)
         SELECT c.id, b.world_id, c.title, c.plain_text FROM chapters c JOIN books b ON b.id = c.book_id WHERE c.book_id=?1",
        [book_id],
    )?;
    tx.execute("DELETE FROM facts_fts WHERE world_id=?1", [&old])?;
    // The target's set of entries changed: mentions and wiki links are rebuilt as for any entry change.
    mentions::rescan_world(tx, target)?;
    super::links::rebuild_world_links(tx, target)?;

    // 5. Name the series (Combine), and delete the emptied world.
    match series_name {
        Some(name) => tx.execute("UPDATE worlds SET name=?1, is_series=1, updated_at=?2 WHERE id=?3", params![name, ts, target])?,
        None => tx.execute("UPDATE worlds SET updated_at=?1 WHERE id=?2", params![ts, target])?,
    };
    tx.execute("DELETE FROM worlds WHERE id=?1", [&old])?;
    if failpoint == Some("before_commit") {
        return Err(DbError::Invalid("join failed at failpoint before_commit".into()));
    }
    Ok(())
}

fn join_series_with(
    conn: &Connection,
    book_id: &str,
    target_world_id: &str,
    choices: &[JoinChoice],
    new_series_name: Option<String>,
    failpoint: Option<&str>,
) -> DbResult<ShelfWorld> {
    let tx = conn.unchecked_transaction()?;
    join_series_in_tx(&tx, book_id, target_world_id, choices, new_series_name, failpoint)?;
    // Read before the commit, so a committed join never reports failure.
    let (name, flag): (String, i64) =
        tx.query_row("SELECT name, is_series FROM worlds WHERE id=?1", [target_world_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let world = shelf_world(&tx, target_world_id, name, flag == 1)?;
    tx.commit()?;
    Ok(world)
}

/// A dry run of `join_series`: the whole join, in a transaction that is always rolled back. Gives the join's own
/// refusal (or Ok) without changing anything, so the page can check before it takes the safety backup.
pub fn check_join(
    conn: &Connection,
    book_id: &str,
    target_world_id: &str,
    choices: &[JoinChoice],
    new_series_name: Option<String>,
) -> DbResult<()> {
    let tx = conn.unchecked_transaction()?;
    let result = join_series_in_tx(&tx, book_id, target_world_id, choices, new_series_name, None);
    tx.rollback()?;
    result
}

/// Moves a standalone book and everything in its world into the target world, in one transaction.
pub fn join_series(
    conn: &Connection,
    book_id: &str,
    target_world_id: &str,
    choices: &[JoinChoice],
    new_series_name: Option<String>,
) -> DbResult<ShelfWorld> {
    join_series_with(conn, book_id, target_world_id, choices, new_series_name, None)
}

// Only the tests reach leave_series until its command lands (plan C, Task 3), which re-exports it.
#[cfg_attr(not(test), allow(dead_code))]
mod leave;
mod merge;

#[cfg(test)]
mod tests;
