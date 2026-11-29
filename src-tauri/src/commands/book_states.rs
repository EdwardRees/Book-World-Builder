//! Per-book entry state (IDEA.md section 5): how an entry looks or stands in one specific book (its role there,
//! a short author-written summary, and a status), plus the series bible that lays every entry out against every
//! book. One state per (entry, book); deleting the entry or the book removes it (migration 0005).
//!
//! State text is folded into `entries.body_text`, and so into full-text search, by [`states_search_text`] and
//! `entries::reindex_entry`. Entry and book must belong to the same world (checked here, not by the schema).
use super::books::STORY_ORDER;
use super::entries::reindex_entry;
use crate::db::{new_id, now, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;

pub const MAX_ROLE: usize = 60;
pub const MAX_STATUS: usize = 60;
pub const MAX_SUMMARY: usize = 5000;

/// A state with its book, for an entry's page (story order).
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BookState {
    pub id: String,
    pub entry_id: String,
    pub book_id: String,
    pub book_title: String,
    pub series_order: i64,
    pub role: Option<String>,
    pub summary: Option<String>,
    pub status: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// A state with its entry, for a book's page (entries by name).
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BookEntryState {
    pub id: String,
    pub entry_id: String,
    pub entry_name: String,
    pub entry_slug: String,
    pub entry_type: String,
    pub book_id: String,
    pub role: Option<String>,
    pub summary: Option<String>,
    pub status: Option<String>,
    pub updated_at: String,
}

const STATE_COLS: &str = "s.id, s.entry_id, s.book_id, b.title, b.series_order, s.role, s.summary, s.status, s.created_at, s.updated_at";

fn state_row(r: &rusqlite::Row) -> rusqlite::Result<BookState> {
    Ok(BookState {
        id: r.get(0)?,
        entry_id: r.get(1)?,
        book_id: r.get(2)?,
        book_title: r.get(3)?,
        series_order: r.get(4)?,
        role: r.get(5)?,
        summary: r.get(6)?,
        status: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}

fn entry_world(conn: &Connection, entry_id: &str) -> DbResult<String> {
    conn.query_row("SELECT world_id FROM entries WHERE id=?1", [entry_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("entry {entry_id}")))
}

fn book_world(conn: &Connection, book_id: &str) -> DbResult<String> {
    conn.query_row("SELECT world_id FROM books WHERE id=?1", [book_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("book {book_id}")))
}

/// Trims; blank becomes None. Rejects text over `max` characters and control characters (newlines and tabs are
/// allowed in multi-line text only).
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

fn same_world(conn: &Connection, entry_id: &str, book_id: &str) -> DbResult<()> {
    if entry_world(conn, entry_id)? != book_world(conn, book_id)? {
        return Err(DbError::Invalid("The entry and the book are in different worlds".into()));
    }
    Ok(())
}

/// The state's text for the search index: role, status and summary, one per line, per book.
pub fn states_search_text(conn: &Connection, entry_id: &str) -> DbResult<String> {
    let mut st = conn.prepare(
        "SELECT s.role, s.status, s.summary FROM entry_book_states s JOIN books b ON b.id = s.book_id
         WHERE s.entry_id=?1 ORDER BY b.series_order, b.created_at, b.id",
    )?;
    let rows = st.query_map([entry_id], |r| Ok([r.get::<_, Option<String>>(0)?, r.get(1)?, r.get(2)?]))?;
    let mut out = vec![];
    for row in rows {
        out.extend(row?.into_iter().flatten());
    }
    Ok(out.join("\n"))
}

/// States of one entry, in story order of their books.
pub fn list_entry_states(conn: &Connection, entry_id: &str) -> DbResult<Vec<BookState>> {
    entry_world(conn, entry_id)?;
    let mut st = conn.prepare(&format!(
        "SELECT {STATE_COLS} FROM entry_book_states s JOIN books b ON b.id = s.book_id WHERE s.entry_id=?1
         ORDER BY b.series_order, b.created_at, b.id"
    ))?;
    let rows = st.query_map([entry_id], state_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// States recorded for one book, entries by name.
pub fn list_book_states(conn: &Connection, book_id: &str) -> DbResult<Vec<BookEntryState>> {
    book_world(conn, book_id)?;
    let mut st = conn.prepare(
        "SELECT s.id, s.entry_id, e.name, e.slug, e.type, s.book_id, s.role, s.summary, s.status, s.updated_at
         FROM entry_book_states s JOIN entries e ON e.id = s.entry_id WHERE s.book_id=?1
         ORDER BY e.name COLLATE NOCASE, e.id",
    )?;
    let rows = st.query_map([book_id], |r| {
        Ok(BookEntryState {
            id: r.get(0)?,
            entry_id: r.get(1)?,
            entry_name: r.get(2)?,
            entry_slug: r.get(3)?,
            entry_type: r.get(4)?,
            book_id: r.get(5)?,
            role: r.get(6)?,
            summary: r.get(7)?,
            status: r.get(8)?,
            updated_at: r.get(9)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Creates or replaces the state of `entry_id` in `book_id` (all three texts are replaced; blank clears one).
/// At least one of role, summary and status must have text; use [`delete_book_state`] to remove a state.
pub fn upsert_book_state(
    conn: &Connection,
    entry_id: &str,
    book_id: &str,
    role: Option<String>,
    summary: Option<String>,
    status: Option<String>,
) -> DbResult<BookState> {
    same_world(conn, entry_id, book_id)?;
    let role = clean(role, "Role", MAX_ROLE, false)?;
    let status = clean(status, "Status", MAX_STATUS, false)?;
    let summary = clean(summary, "Summary", MAX_SUMMARY, true)?;
    if role.is_none() && status.is_none() && summary.is_none() {
        return Err(DbError::Invalid("Enter a role, a summary or a status (or clear this book's state instead)".into()));
    }
    let tx = conn.unchecked_transaction()?;
    let t = now();
    let existing: Option<String> =
        tx.query_row("SELECT id FROM entry_book_states WHERE entry_id=?1 AND book_id=?2", params![entry_id, book_id], |r| r.get(0)).optional()?;
    let id = match existing {
        Some(id) => {
            tx.execute("UPDATE entry_book_states SET role=?1, summary=?2, status=?3, updated_at=?4 WHERE id=?5", params![role, summary, status, t, id])?;
            id
        }
        None => {
            let id = new_id();
            tx.execute(
                "INSERT INTO entry_book_states (id, entry_id, book_id, role, summary, status, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?7)",
                params![id, entry_id, book_id, role, summary, status, t],
            )?;
            id
        }
    };
    reindex_entry(&tx, entry_id)?;
    let out = tx.query_row(
        &format!("SELECT {STATE_COLS} FROM entry_book_states s JOIN books b ON b.id = s.book_id WHERE s.id=?1"),
        [&id],
        state_row,
    )?;
    tx.commit()?;
    Ok(out)
}

/// Removes an entry's state for a book.
pub fn delete_book_state(conn: &Connection, entry_id: &str, book_id: &str) -> DbResult<()> {
    entry_world(conn, entry_id)?;
    let tx = conn.unchecked_transaction()?;
    let n = tx.execute("DELETE FROM entry_book_states WHERE entry_id=?1 AND book_id=?2", params![entry_id, book_id])?;
    if n == 0 {
        return Err(DbError::NotFound("state for that entry and book".into()));
    }
    reindex_entry(&tx, entry_id)?;
    tx.commit()?;
    Ok(())
}

// ---------------------------------------------------------------
// Series bible
// ---------------------------------------------------------------

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BibleBook {
    pub book_id: String,
    pub title: String,
    pub series_order: i64,
}

/// One entry in one book: only books with mentions or a state have a cell.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BibleCell {
    pub book_id: String,
    pub mention_count: i64,
    pub chapter_count: i64,
    pub role: Option<String>,
    pub status: Option<String>,
    pub has_summary: bool,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BibleFirst {
    pub book_id: String,
    pub book_title: String,
    pub chapter_id: String,
    pub kind: String,
    pub number_label: Option<String>,
    pub title: String,
    /// 0-based position of that chapter in the world's story order (what "first appearance" sorts by).
    pub rank: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BibleRow {
    pub entry_id: String,
    pub name: String,
    pub slug: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    /// Every other name, for alias-aware filtering.
    pub aliases: Vec<String>,
    pub first: Option<BibleFirst>,
    /// In story order of the books.
    pub cells: Vec<BibleCell>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct SeriesBible {
    pub books: Vec<BibleBook>,
    /// Entries by name.
    pub rows: Vec<BibleRow>,
}

/// The world-wide overview: every entry against every book (mention counts from the mention index, role and
/// status from per-book states) plus its first appearance in story order.
pub fn series_bible(conn: &Connection, world_id: &str) -> DbResult<SeriesBible> {
    if conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get::<_, i64>(0))? == 0 {
        return Err(DbError::NotFound(format!("world {world_id}")));
    }
    let books: Vec<BibleBook> = conn
        .prepare("SELECT id, title, series_order FROM books b WHERE world_id=?1 ORDER BY b.series_order, b.created_at, b.id")?
        .query_map([world_id], |r| Ok(BibleBook { book_id: r.get(0)?, title: r.get(1)?, series_order: r.get(2)? }))?
        .collect::<Result<_, _>>()?;
    let book_pos: HashMap<&str, usize> = books.iter().enumerate().map(|(i, b)| (b.book_id.as_str(), i)).collect();

    let mut rows: Vec<BibleRow> = conn
        .prepare("SELECT id, name, slug, type FROM entries WHERE world_id=?1 ORDER BY name COLLATE NOCASE, id")?
        .query_map([world_id], |r| {
            Ok(BibleRow { entry_id: r.get(0)?, name: r.get(1)?, slug: r.get(2)?, entry_type: r.get(3)?, aliases: vec![], first: None, cells: vec![] })
        })?
        .collect::<Result<_, _>>()?;
    let index: HashMap<String, usize> = rows.iter().enumerate().map(|(i, r)| (r.entry_id.clone(), i)).collect();

    // Aliases other than the name itself.
    let mut st = conn.prepare("SELECT a.entry_id, a.alias FROM aliases a JOIN entries e ON e.id = a.entry_id WHERE e.world_id=?1 ORDER BY a.alias COLLATE NOCASE")?;
    for r in st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (id, alias) = r?;
        if let Some(&i) = index.get(&id) {
            if alias != rows[i].name {
                rows[i].aliases.push(alias);
            }
        }
    }

    // Mentions in story order: counts per (entry, book) and the first chapter.
    let mut st = conn.prepare(&format!(
        "SELECT m.entry_id, b.id, b.title, c.id, c.kind, c.number_label, c.title, m.mention_count
         FROM mentions m JOIN chapters c ON c.id = m.chapter_id JOIN books b ON b.id = c.book_id
         WHERE b.world_id=?1 ORDER BY {STORY_ORDER}"
    ))?;
    let ranks: HashMap<String, i64> = conn
        .prepare(&format!("SELECT c.id FROM chapters c JOIN books b ON b.id = c.book_id WHERE b.world_id=?1 ORDER BY {STORY_ORDER}"))?
        .query_map([world_id], |r| r.get::<_, String>(0))?
        .enumerate()
        .map(|(i, id)| id.map(|id| (id, i as i64)))
        .collect::<Result<_, _>>()?;
    // (entry index, book position) -> cell
    let mut cells: HashMap<(usize, usize), BibleCell> = HashMap::new();
    for r in st.query_map([world_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, Option<String>>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, i64>(7)?,
        ))
    })? {
        let (entry_id, book_id, book_title, chapter_id, kind, number_label, title, count) = r?;
        let (Some(&ei), Some(&bi)) = (index.get(&entry_id), book_pos.get(book_id.as_str())) else { continue };
        if rows[ei].first.is_none() {
            let rank = ranks.get(&chapter_id).copied().unwrap_or(0);
            rows[ei].first = Some(BibleFirst { book_id: book_id.clone(), book_title, chapter_id, kind, number_label, title, rank });
        }
        let cell = cells.entry((ei, bi)).or_insert_with(|| BibleCell { book_id, mention_count: 0, chapter_count: 0, role: None, status: None, has_summary: false });
        cell.mention_count += count;
        cell.chapter_count += 1;
    }

    let mut st = conn.prepare(
        "SELECT s.entry_id, s.book_id, s.role, s.status, s.summary IS NOT NULL FROM entry_book_states s
         JOIN entries e ON e.id = s.entry_id WHERE e.world_id=?1",
    )?;
    for r in st.query_map([world_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, bool>(4)?))
    })? {
        let (entry_id, book_id, role, status, has_summary) = r?;
        let (Some(&ei), Some(&bi)) = (index.get(&entry_id), book_pos.get(book_id.as_str())) else { continue };
        let cell = cells.entry((ei, bi)).or_insert_with(|| BibleCell { book_id, mention_count: 0, chapter_count: 0, role: None, status: None, has_summary: false });
        cell.role = role;
        cell.status = status;
        cell.has_summary = has_summary;
    }

    let mut keyed: Vec<((usize, usize), BibleCell)> = cells.into_iter().collect();
    keyed.sort_by_key(|(k, _)| *k);
    for ((ei, _), cell) in keyed {
        rows[ei].cells.push(cell);
    }
    Ok(SeriesBible { books, rows })
}

/// Where an entry's reveal chapter sits (the chapter chosen as its "reveal point" for the published wiki).
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct RevealPoint {
    pub chapter_id: String,
    pub book_id: String,
    pub book_title: String,
    pub series_order: i64,
    pub kind: String,
    pub number_label: Option<String>,
    pub title: String,
}

/// The entry's reveal chapter with its book, or `None` when it has none (revealed from the start). Used by the
/// in-app wiki page to decide whether per-book notes risk a spoiler.
pub fn entry_reveal_point(conn: &Connection, entry_id: &str) -> DbResult<Option<RevealPoint>> {
    entry_world(conn, entry_id)?;
    Ok(conn
        .query_row(
            "SELECT c.id, b.id, b.title, b.series_order, c.kind, c.number_label, c.title
             FROM entries e JOIN chapters c ON c.id = e.reveal_chapter_id JOIN books b ON b.id = c.book_id
             WHERE e.id=?1",
            [entry_id],
            |r| {
                Ok(RevealPoint {
                    chapter_id: r.get(0)?,
                    book_id: r.get(1)?,
                    book_title: r.get(2)?,
                    series_order: r.get(3)?,
                    kind: r.get(4)?,
                    number_label: r.get(5)?,
                    title: r.get(6)?,
                })
            },
        )
        .optional()?)
}

/// Largest Bible CSV accepted.
const MAX_CSV_BYTES: usize = 16 * 1024 * 1024;

/// One CSV field (RFC 4180): quoted when it holds a comma, quote, CR or LF (or starts or ends with a space), with
/// quotes doubled. A cell a spreadsheet could read as a formula (first character `=`, `+`, `-`, `@`, tab or CR)
/// gets a leading single quote, so it is shown as text and never evaluated.
pub fn csv_field(value: &str) -> String {
    let mut v = value.to_string();
    if v.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        v.insert(0, '\'');
    }
    if v.contains([',', '"', '\r', '\n']) || v.starts_with(' ') || v.ends_with(' ') {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v
    }
}

/// The CSV text for a header and rows: CRLF after every line (the last one too). Every row must have as many
/// cells as the header.
pub fn csv_text(header: &[String], rows: &[Vec<String>]) -> DbResult<String> {
    let mut out = String::new();
    for (i, line) in std::iter::once(header).chain(rows.iter().map(Vec::as_slice)).enumerate() {
        if line.len() != header.len() {
            return Err(DbError::Invalid(format!("Row {i} has {} cells but the header has {}.", line.len(), header.len())));
        }
        out.push_str(&line.iter().map(|c| csv_field(c)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    Ok(out)
}

/// Writes the Bible table as a CSV file chosen with the save dialog. The page sends the header and the rows it is
/// showing (filtered and sorted); this escapes them (see [`csv_field`]) and writes atomically. The destination must
/// be an absolute path to a `.csv` file in an existing folder (no `..`, not a folder or link). A UTF-8 byte order
/// mark goes in front so spreadsheets read accents correctly. NUL bytes are refused. Returns the bytes written.
pub fn write_bible_csv(dest: &std::path::Path, header: &[String], rows: &[Vec<String>]) -> DbResult<u64> {
    let bytes = bible_csv_bytes(header, rows)?;
    crate::export::check_dest_ext(dest, "csv")?;
    crate::export::write_atomic(dest, &bytes)?;
    Ok(bytes.len() as u64)
}

/// The CSV file's bytes (byte order mark, escaped cells), validated; what `write_bible_csv` writes. The browser build
/// downloads these directly.
pub fn bible_csv_bytes(header: &[String], rows: &[Vec<String>]) -> DbResult<Vec<u8>> {
    if header.iter().chain(rows.iter().flatten()).any(|c| c.contains('\0')) {
        return Err(DbError::Invalid("That table is not valid CSV text.".into()));
    }
    let text = csv_text(header, rows)?;
    if text.len() > MAX_CSV_BYTES {
        return Err(DbError::Invalid("That table is too large to save.".into()));
    }
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(text.as_bytes());
    Ok(bytes)
}

#[cfg(test)]
mod tests;
