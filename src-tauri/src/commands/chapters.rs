use crate::db::{new_id, now, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Minimum gap between automatic revision snapshots of one chapter.
pub const AUTO_REVISION_INTERVAL_SECS: i64 = 300;
const VALID_KINDS: &[&str] = &[
    "front_matter", "part", "prologue", "introduction", "chapter", "epilogue", "back_matter",
];
const VALID_STATUS: &[&str] = &["draft", "revising", "final"];

#[derive(Debug, Serialize, Clone)]
pub struct BookInfo {
    pub world_id: String,
    pub book_id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub author: Option<String>,
    /// Page-size label like '5x8' (inches); drives page estimates.
    pub trim_size: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct ChapterSummary {
    pub id: String,
    pub position: i64,
    pub kind: String,
    pub number_label: Option<String>,
    pub title: String,
    pub word_count: i64,
    pub status: String,
}

/// A chapter row for the dashboard: its summary plus the breakdown fields it shows.
#[derive(Debug, Serialize, Clone)]
pub struct ChapterOverview {
    #[serde(flatten)]
    pub summary: ChapterSummary,
    pub summary_text: Option<String>,
    pub pov_entry_id: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct Chapter {
    #[serde(flatten)]
    pub summary: ChapterSummary,
    /// The book this chapter belongs to (the UI switches to it when a chapter from another book is opened).
    pub book_id: String,
    pub content: String,
    pub summary_text: Option<String>,
    pub pov_entry_id: Option<String>,
    pub location_entry_id: Option<String>,
    pub timeline_note: Option<String>,
    /// TipTap JSON, serialized.
    pub notes: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct SaveResult {
    pub word_count: i64,
    pub updated_at: String,
    pub revision_created: bool,
}

#[derive(Debug, Serialize, Clone)]
pub struct Revision {
    pub id: String,
    pub word_count: i64,
    pub reason: String,
    pub created_at: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct ChapterMeta {
    pub kind: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub number_label: Option<Option<String>>,
    pub title: Option<String>,
    pub status: Option<String>,
}

/// Chapter breakdown edits (IDEA.md 4.7). Omitted keys are unchanged; null clears.
#[derive(Debug, Deserialize, Default)]
pub struct BreakdownUpdate {
    #[serde(default, deserialize_with = "double_option")]
    pub summary: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub pov_entry_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub location_entry_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub timeline_note: Option<Option<String>>,
    pub notes: Option<String>,
}

/// Distinguishes a missing field (None) from an explicit null (Some(None)).
pub(crate) fn double_option<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

// ---------------------------------------------------------------
// Text extraction (derived data)
// ---------------------------------------------------------------

/// Flattens a TipTap/ProseMirror JSON document to plain text. Blocks are
/// separated by newlines.
pub fn extract_plain_text(doc: &Value) -> String {
    fn walk(node: &Value, out: &mut String) {
        match node.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(t) = node.get("text").and_then(Value::as_str) {
                    out.push_str(t);
                }
                return;
            }
            Some("hardBreak") => {
                out.push('\n');
                return;
            }
            // An inline wiki link reads as its link text (entry bodies only).
            Some("wikiLink") => {
                if let Some(t) = node.get("attrs").and_then(|a| a.get("target")).and_then(Value::as_str) {
                    out.push_str(t);
                }
                return;
            }
            Some("sceneBreak") | Some("image") => {
                ensure_break(out);
                return;
            }
            _ => {}
        }
        if let Some(children) = node.get("content").and_then(Value::as_array) {
            for c in children {
                walk(c, out);
            }
        }
        let t = node.get("type").and_then(Value::as_str).unwrap_or("");
        if !matches!(t, "doc" | "bulletList" | "orderedList") {
            ensure_break(out);
        }
    }
    fn ensure_break(out: &mut String) {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
    }
    let mut out = String::new();
    walk(doc, &mut out);
    out.trim_end().to_string()
}

pub fn count_words(plain: &str) -> i64 {
    plain.split_whitespace().count() as i64
}

// ---------------------------------------------------------------
// Queries
// ---------------------------------------------------------------

/// The first book in story order, creating the world and an "Untitled Book" when the database is empty.
/// (Which book is *active* is a separate setting: see `books::active_book`.)
pub fn ensure_default_book(conn: &Connection) -> DbResult<BookInfo> {
    let existing = conn
        .query_row(
            "SELECT b.world_id, b.id, b.title, b.subtitle, b.author, b.trim_size FROM books b JOIN worlds w ON w.id = b.world_id
             ORDER BY w.created_at, w.id, b.series_order, b.created_at, b.id LIMIT 1",
            [],
            book_info_row,
        )
        .optional()?;
    if let Some(b) = existing {
        return Ok(b);
    }
    let (wid, bid, ts) = (new_id(), new_id(), now());
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO worlds (id, name, created_at, updated_at) VALUES (?1, 'Untitled Book', ?2, ?2)",
        params![wid, ts],
    )?;
    tx.execute(
        "INSERT INTO books (id, world_id, title, created_at, updated_at) VALUES (?1, ?2, 'Untitled Book', ?3, ?3)",
        params![bid, wid, ts],
    )?;
    tx.execute(
        "INSERT INTO book_styles (book_id, config, updated_at) VALUES (?1, '{}', ?2)",
        params![bid, ts],
    )?;
    tx.commit()?;
    Ok(BookInfo { world_id: wid, book_id: bid, title: "Untitled Book".into(), subtitle: None, author: None, trim_size: "5x8".into() })
}

/// Row mapper for `SELECT world_id, id, title, subtitle, author, trim_size FROM books`.
pub(crate) fn book_info_row(r: &rusqlite::Row) -> rusqlite::Result<BookInfo> {
    Ok(BookInfo { world_id: r.get(0)?, book_id: r.get(1)?, title: r.get(2)?, subtitle: r.get(3)?, author: r.get(4)?, trim_size: r.get(5)? })
}

fn row_summary(r: &rusqlite::Row) -> rusqlite::Result<ChapterSummary> {
    Ok(ChapterSummary {
        id: r.get(0)?,
        position: r.get(1)?,
        kind: r.get(2)?,
        number_label: r.get(3)?,
        title: r.get(4)?,
        word_count: r.get(5)?,
        status: r.get(6)?,
    })
}

const SUMMARY_COLS: &str = "id, position, kind, number_label, title, word_count, status";

pub fn list_chapters(conn: &Connection, book_id: &str) -> DbResult<Vec<ChapterSummary>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SUMMARY_COLS} FROM chapters WHERE book_id = ?1 ORDER BY position"
    ))?;
    let rows = stmt.query_map([book_id], row_summary)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn list_chapter_overview(conn: &Connection, book_id: &str) -> DbResult<Vec<ChapterOverview>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SUMMARY_COLS}, summary, pov_entry_id FROM chapters WHERE book_id = ?1 ORDER BY position"
    ))?;
    let rows = stmt.query_map([book_id], |r| {
        Ok(ChapterOverview { summary: row_summary(r)?, summary_text: r.get(7)?, pov_entry_id: r.get(8)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get_chapter(conn: &Connection, id: &str) -> DbResult<Chapter> {
    conn.query_row(
        &format!("SELECT {SUMMARY_COLS}, content, summary, updated_at, pov_entry_id, location_entry_id, timeline_note, notes, book_id FROM chapters WHERE id = ?1"),
        [id],
        |r| {
            Ok(Chapter {
                summary: row_summary(r)?,
                content: r.get(7)?,
                summary_text: r.get(8)?,
                updated_at: r.get(9)?,
                pov_entry_id: r.get(10)?,
                location_entry_id: r.get(11)?,
                timeline_note: r.get(12)?,
                notes: r.get(13)?,
                book_id: r.get(14)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| DbError::NotFound(format!("chapter {id}")))
}

pub fn create_chapter(
    conn: &Connection,
    book_id: &str,
    kind: &str,
    number_label: Option<String>,
    title: &str,
    after_id: Option<&str>,
) -> DbResult<ChapterSummary> {
    check_kind(kind)?;
    let tx = conn.unchecked_transaction()?;
    let insert_pos: i64 = match after_id {
        Some(a) => {
            let p: i64 = tx
                .query_row("SELECT position FROM chapters WHERE id = ?1 AND book_id = ?2", params![a, book_id], |r| r.get(0))
                .optional()?
                .ok_or_else(|| DbError::NotFound(format!("chapter {a}")))?;
            p + 1
        }
        None => tx.query_row(
            "SELECT COALESCE(MAX(position), 0) + 1 FROM chapters WHERE book_id = ?1",
            [book_id],
            |r| r.get(0),
        )?,
    };
    tx.execute(
        "UPDATE chapters SET position = position + 1 WHERE book_id = ?1 AND position >= ?2",
        params![book_id, insert_pos],
    )?;
    let (id, ts) = (new_id(), now());
    tx.execute(
        "INSERT INTO chapters (id, book_id, position, kind, number_label, title, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![id, book_id, insert_pos, kind, number_label, title, ts],
    )?;
    tx.commit()?;
    Ok(get_chapter(conn, &id)?.summary)
}

fn check_kind(kind: &str) -> DbResult<()> {
    if VALID_KINDS.contains(&kind) { Ok(()) } else { Err(DbError::Invalid(format!("unknown chapter kind '{kind}'"))) }
}

pub fn update_chapter_meta(conn: &Connection, id: &str, meta: ChapterMeta) -> DbResult<ChapterSummary> {
    let cur = get_chapter(conn, id)?.summary;
    let kind = meta.kind.unwrap_or(cur.kind);
    check_kind(&kind)?;
    let status = meta.status.unwrap_or(cur.status);
    if !VALID_STATUS.contains(&status.as_str()) {
        return Err(DbError::Invalid(format!("unknown status '{status}'")));
    }
    let number_label = meta.number_label.unwrap_or(cur.number_label);
    let title = meta.title.unwrap_or(cur.title);
    conn.execute(
        "UPDATE chapters SET kind=?1, number_label=?2, title=?3, status=?4, updated_at=?5 WHERE id=?6",
        params![kind, number_label, title, status, now(), id],
    )?;
    Ok(get_chapter(conn, id)?.summary)
}

fn blank_to_none(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// An entry usable as POV/location: must exist, belong to the chapter's world and have the right type.
fn check_breakdown_entry(conn: &Connection, world_id: &str, entry_id: &str, want: &str, what: &str) -> DbResult<()> {
    let (w, t): (String, String) = conn
        .query_row("SELECT world_id, type FROM entries WHERE id=?1", [entry_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("entry {entry_id}")))?;
    if w != world_id {
        return Err(DbError::Invalid(format!("The {what} must be an entry in this book's world")));
    }
    if t != want {
        return Err(DbError::Invalid(format!("The {what} must be a {want}, not a {t}")));
    }
    Ok(())
}

pub fn update_chapter_breakdown(conn: &Connection, id: &str, u: BreakdownUpdate) -> DbResult<Chapter> {
    let cur = get_chapter(conn, id)?;
    let world_id = crate::mentions::world_of_chapter(conn, id)?;
    let summary = match u.summary { Some(v) => blank_to_none(v), None => cur.summary_text };
    let timeline = match u.timeline_note { Some(v) => blank_to_none(v), None => cur.timeline_note };
    let pov = match u.pov_entry_id {
        Some(v) => {
            if let Some(e) = &v {
                check_breakdown_entry(conn, &world_id, e, "character", "POV")?;
            }
            v
        }
        None => cur.pov_entry_id,
    };
    let loc = match u.location_entry_id {
        Some(v) => {
            if let Some(e) = &v {
                check_breakdown_entry(conn, &world_id, e, "place", "location")?;
            }
            v
        }
        None => cur.location_entry_id,
    };
    let notes = match u.notes {
        Some(n) => {
            let d: Value = serde_json::from_str(&n)?;
            if d.get("type").and_then(Value::as_str) != Some("doc") {
                return Err(DbError::Invalid("notes must be a TipTap 'doc' node".into()));
            }
            n
        }
        None => cur.notes,
    };
    conn.execute(
        "UPDATE chapters SET summary=?1, pov_entry_id=?2, location_entry_id=?3, timeline_note=?4, notes=?5, updated_at=?6 WHERE id=?7",
        params![summary, pov, loc, timeline, notes, now(), id],
    )?;
    get_chapter(conn, id)
}

/// Saves chapter content, recomputing derived fields. Creates an automatic
/// revision snapshot of the *previous* content when the last one is old enough.
pub fn save_chapter_content(
    conn: &Connection,
    id: &str,
    content_json: &str,
    revision_interval_secs: i64,
) -> DbResult<SaveResult> {
    let doc: Value = serde_json::from_str(content_json)?;
    if doc.get("type").and_then(Value::as_str) != Some("doc") {
        return Err(DbError::Invalid("content must be a TipTap 'doc' node".into()));
    }
    let plain = extract_plain_text(&doc);
    let words = count_words(&plain);
    let tx = conn.unchecked_transaction()?;
    let (prev_content, prev_words): (String, i64) = tx
        .query_row("SELECT content, word_count FROM chapters WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("chapter {id}")))?;

    let mut revision_created = false;
    if prev_content != content_json && prev_content != "{}" {
        let last: Option<String> = tx
            .query_row(
                "SELECT created_at FROM chapter_revisions WHERE chapter_id=?1 AND reason='auto' ORDER BY created_at DESC LIMIT 1",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        let due = match last {
            None => true,
            Some(ts) => chrono::DateTime::parse_from_rfc3339(&ts)
                .map(|t| (chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_seconds() >= revision_interval_secs)
                .unwrap_or(true),
        };
        if due {
            insert_revision(&tx, id, &prev_content, prev_words, "auto")?;
            revision_created = true;
        }
    }
    let ts = now();
    tx.execute(
        "UPDATE chapters SET content=?1, plain_text=?2, word_count=?3, updated_at=?4 WHERE id=?5",
        params![content_json, plain, words, ts, id],
    )?;
    crate::mentions::rescan_chapter(&tx, id)?;
    tx.commit()?;
    Ok(SaveResult { word_count: words, updated_at: ts, revision_created })
}

#[derive(Debug, Deserialize, Clone)]
pub struct ReplaceEdit {
    pub chapter_id: String,
    pub content: String,
    pub expected_updated_at: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct ReplaceResult {
    pub chapter_id: String,
    pub word_count: i64,
    pub updated_at: String,
}

/// Whole-book replace: applies every edit in one transaction or none. Each chapter must belong to `book_id` and
/// still have the `updated_at` the caller saw; the previous content is snapshotted as a 'manual' revision.
/// An edit whose content equals the stored content changes nothing.
pub fn replace_in_chapters(conn: &Connection, book_id: &str, edits: &[ReplaceEdit]) -> DbResult<Vec<ReplaceResult>> {
    let tx = conn.unchecked_transaction()?;
    let mut out = Vec::with_capacity(edits.len());
    for e in edits {
        let doc: Value = serde_json::from_str(&e.content)?;
        if doc.get("type").and_then(Value::as_str) != Some("doc") {
            return Err(DbError::Invalid("content must be a TipTap 'doc' node".into()));
        }
        let (ch_book, prev_content, prev_words, prev_updated): (String, String, i64, String) = tx
            .query_row(
                "SELECT book_id, content, word_count, updated_at FROM chapters WHERE id = ?1",
                [&e.chapter_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .ok_or_else(|| DbError::NotFound(format!("chapter {}", e.chapter_id)))?;
        if ch_book != book_id {
            return Err(DbError::Invalid(format!("chapter {} is not in this book", e.chapter_id)));
        }
        if prev_updated != e.expected_updated_at {
            return Err(DbError::Invalid(format!("chapter {} changed since it was searched; search again", e.chapter_id)));
        }
        if prev_content == e.content {
            out.push(ReplaceResult { chapter_id: e.chapter_id.clone(), word_count: prev_words, updated_at: prev_updated });
            continue;
        }
        let plain = extract_plain_text(&doc);
        let words = count_words(&plain);
        insert_revision(&tx, &e.chapter_id, &prev_content, prev_words, "manual")?;
        let ts = now();
        tx.execute(
            "UPDATE chapters SET content=?1, plain_text=?2, word_count=?3, updated_at=?4 WHERE id=?5",
            params![e.content, plain, words, ts, e.chapter_id],
        )?;
        crate::mentions::rescan_chapter(&tx, &e.chapter_id)?;
        out.push(ReplaceResult { chapter_id: e.chapter_id.clone(), word_count: words, updated_at: ts });
    }
    tx.commit()?;
    Ok(out)
}

fn insert_revision(conn: &Connection, chapter_id: &str, content: &str, words: i64, reason: &str) -> DbResult<()> {
    conn.execute(
        "INSERT INTO chapter_revisions (id, chapter_id, content, word_count, reason, created_at) VALUES (?1,?2,?3,?4,?5,?6)",
        params![new_id(), chapter_id, content, words, reason, now()],
    )?;
    Ok(())
}

pub fn create_manual_revision(conn: &Connection, id: &str) -> DbResult<()> {
    let ch = get_chapter(conn, id)?;
    insert_revision(conn, id, &ch.content, ch.summary.word_count, "manual")
}

pub fn list_revisions(conn: &Connection, chapter_id: &str) -> DbResult<Vec<Revision>> {
    let mut stmt = conn.prepare(
        "SELECT id, word_count, reason, created_at FROM chapter_revisions WHERE chapter_id=?1 ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([chapter_id], |r| {
        Ok(Revision { id: r.get(0)?, word_count: r.get(1)?, reason: r.get(2)?, created_at: r.get(3)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Restores a revision; the current content is snapshotted first.
pub fn restore_revision(conn: &Connection, revision_id: &str) -> DbResult<Chapter> {
    let (chapter_id, content): (String, String) = conn
        .query_row("SELECT chapter_id, content FROM chapter_revisions WHERE id=?1", [revision_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("revision {revision_id}")))?;
    let cur = get_chapter(conn, &chapter_id)?;
    insert_revision(conn, &chapter_id, &cur.content, cur.summary.word_count, "pre_restore")?;
    save_chapter_content(conn, &chapter_id, &content, i64::MAX)?;
    get_chapter(conn, &chapter_id)
}

/// Rewrites positions 1..n in the given order, in one transaction.
pub fn reorder_chapters(conn: &Connection, book_id: &str, ordered_ids: &[String]) -> DbResult<Vec<ChapterSummary>> {
    let existing = list_chapters(conn, book_id)?;
    let mut a: Vec<&str> = existing.iter().map(|c| c.id.as_str()).collect();
    let mut b: Vec<&str> = ordered_ids.iter().map(String::as_str).collect();
    a.sort_unstable();
    b.sort_unstable();
    if a != b {
        return Err(DbError::Invalid("reorder list must contain every chapter exactly once".into()));
    }
    let tx = conn.unchecked_transaction()?;
    for (i, id) in ordered_ids.iter().enumerate() {
        tx.execute("UPDATE chapters SET position=?1 WHERE id=?2", params![(i + 1) as i64, id])?;
    }
    tx.commit()?;
    list_chapters(conn, book_id)
}

pub fn delete_chapter(conn: &Connection, id: &str) -> DbResult<Vec<ChapterSummary>> {
    let book_id: String = conn
        .query_row("SELECT book_id FROM chapters WHERE id=?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("chapter {id}")))?;
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM chapters WHERE id=?1", [id])?;
    // close the gap
    let ids: Vec<String> = list_chapters(&tx, &book_id)?.into_iter().map(|c| c.id).collect();
    for (i, cid) in ids.iter().enumerate() {
        tx.execute("UPDATE chapters SET position=?1 WHERE id=?2", params![(i + 1) as i64, cid])?;
    }
    tx.commit()?;
    list_chapters(conn, &book_id)
}

// ---------------------------------------------------------------
// Tests
// ---------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use serde_json::json;

    fn doc(paras: &[&str]) -> String {
        let content: Vec<Value> = paras
            .iter()
            .map(|p| json!({"type":"paragraph","content":[{"type":"text","text":p}]}))
            .collect();
        json!({"type":"doc","content":content}).to_string()
    }

    fn setup() -> (Connection, BookInfo) {
        let conn = open_in_memory().unwrap();
        let book = ensure_default_book(&conn).unwrap();
        (conn, book)
    }

    // ---- replace_in_chapters ----

    fn edit(ch: &Chapter, content: String) -> ReplaceEdit {
        ReplaceEdit { chapter_id: ch.summary.id.clone(), content, expected_updated_at: ch.updated_at.clone() }
    }

    fn two_chapters(conn: &Connection, b: &BookInfo) -> (Chapter, Chapter) {
        let a = create_chapter(conn, &b.book_id, "chapter", None, "A", None).unwrap();
        let c = create_chapter(conn, &b.book_id, "chapter", None, "B", None).unwrap();
        save_chapter_content(conn, &a.id, &doc(&["alpha old"]), 300).unwrap();
        save_chapter_content(conn, &c.id, &doc(&["beta old"]), 300).unwrap();
        (get_chapter(conn, &a.id).unwrap(), get_chapter(conn, &c.id).unwrap())
    }

    #[test]
    fn replace_in_chapters_replaces_in_one_transaction_and_snapshots() {
        let (conn, b) = setup();
        let (a, c) = two_chapters(&conn, &b);
        let (na, nc) = (doc(&["alpha new"]), doc(&["beta new now"]));
        let out = replace_in_chapters(&conn, &b.book_id, &[edit(&a, na.clone()), edit(&c, nc.clone())]).unwrap();
        assert_eq!(out.len(), 2);
        for (ch, new, res) in [(&a, &na, &out[0]), (&c, &nc, &out[1])] {
            let id = &ch.summary.id;
            assert_eq!(&res.chapter_id, id);
            let (content, ts): (String, String) =
                conn.query_row("SELECT content, updated_at FROM chapters WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
            assert_eq!(&content, new);
            assert_eq!(ts, res.updated_at);
            let revs = list_revisions(&conn, id).unwrap();
            assert_eq!(revs.len(), 1);
            assert_eq!(revs[0].reason, "manual");
            let old: String = conn.query_row("SELECT content FROM chapter_revisions WHERE id=?1", [&revs[0].id], |r| r.get(0)).unwrap();
            assert_eq!(old, ch.content);
        }
    }

    #[test]
    fn replace_in_chapters_rejects_the_whole_batch_on_a_stale_updated_at() {
        let (conn, b) = setup();
        let (a, c) = two_chapters(&conn, &b);
        let mut bad = edit(&c, doc(&["x"]));
        bad.expected_updated_at = "1999-01-01T00:00:00Z".into();
        let r = replace_in_chapters(&conn, &b.book_id, &[edit(&a, doc(&["changed"])), bad]);
        assert!(matches!(r, Err(DbError::Invalid(_))), "{r:?}");
        let after = get_chapter(&conn, &a.summary.id).unwrap();
        assert_eq!(after.content, a.content);
        assert_eq!(after.updated_at, a.updated_at);
        assert!(list_revisions(&conn, &a.summary.id).unwrap().is_empty());
    }

    #[test]
    fn replace_in_chapters_rejects_a_chapter_of_another_book() {
        let (conn, b) = setup();
        let (a, _) = two_chapters(&conn, &b);
        let b2 = crate::commands::books::create_book(&conn, &b.world_id, "Other", None, None).unwrap();
        let foreign = create_chapter(&conn, &b2.book_id, "chapter", None, "F", None).unwrap();
        save_chapter_content(&conn, &foreign.id, &doc(&["foreign"]), 300).unwrap();
        let foreign = get_chapter(&conn, &foreign.id).unwrap();
        let r = replace_in_chapters(&conn, &b.book_id, &[edit(&a, doc(&["changed"])), edit(&foreign, doc(&["hijack"]))]);
        assert!(r.is_err());
        assert_eq!(get_chapter(&conn, &a.summary.id).unwrap().content, a.content);
        assert_eq!(get_chapter(&conn, &foreign.summary.id).unwrap().content, foreign.content);
        assert!(list_revisions(&conn, &a.summary.id).unwrap().is_empty());
    }

    #[test]
    fn replace_in_chapters_rejects_content_that_is_not_a_doc() {
        let (conn, b) = setup();
        let (a, _) = two_chapters(&conn, &b);
        assert!(replace_in_chapters(&conn, &b.book_id, &[edit(&a, "not json".into())]).is_err());
        assert!(replace_in_chapters(&conn, &b.book_id, &[edit(&a, "{\"type\":\"paragraph\"}".into())]).is_err());
        assert_eq!(get_chapter(&conn, &a.summary.id).unwrap().content, a.content);
    }

    #[test]
    fn replace_in_chapters_with_identical_content_creates_no_revision() {
        let (conn, b) = setup();
        let (a, _) = two_chapters(&conn, &b);
        let out = replace_in_chapters(&conn, &b.book_id, &[edit(&a, a.content.clone())]).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].updated_at, a.updated_at);
        assert!(list_revisions(&conn, &a.summary.id).unwrap().is_empty());
        assert_eq!(get_chapter(&conn, &a.summary.id).unwrap().updated_at, a.updated_at);
    }

    #[test]
    fn replace_in_chapters_recomputes_derived_fields_and_mentions() {
        let (conn, b) = setup();
        let (a, _) = two_chapters(&conn, &b);
        let mira = crate::commands::entries::create_entry(&conn, &b.world_id, "character", "Mira").unwrap().summary.id;
        let out = replace_in_chapters(&conn, &b.book_id, &[edit(&a, doc(&["Mira walked home alone"]))]).unwrap();
        assert_eq!(out[0].word_count, 4);
        let (plain, words): (String, i64) =
            conn.query_row("SELECT plain_text, word_count FROM chapters WHERE id=?1", [&a.summary.id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((plain.as_str(), words), ("Mira walked home alone", 4));
        let n: i64 = conn
            .query_row("SELECT mention_count FROM mentions WHERE chapter_id=?1 AND entry_id=?2", [&a.summary.id, &mira], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn default_book_created_once() {
        let (conn, b1) = setup();
        let b2 = ensure_default_book(&conn).unwrap();
        assert_eq!(b1.book_id, b2.book_id);
    }

    #[test]
    fn plain_text_and_words() {
        let d: Value = serde_json::from_str(&doc(&["Hello brave world", "Second para"])).unwrap();
        let p = extract_plain_text(&d);
        assert_eq!(p, "Hello brave world\nSecond para");
        assert_eq!(count_words(&p), 5);
    }

    #[test]
    fn plain_text_lists_and_breaks() {
        let d = json!({"type":"doc","content":[
            {"type":"bulletList","content":[
                {"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"one"}]}]},
                {"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"two"}]}]}]},
            {"type":"sceneBreak"},
            {"type":"paragraph","content":[{"type":"text","text":"a"},{"type":"hardBreak"},{"type":"text","text":"b"}]}]});
        assert_eq!(extract_plain_text(&d), "one\ntwo\na\nb");
    }

    #[test]
    fn plain_text_includes_letters_and_text_threads() {
        let t = |s: &str| json!({"type":"text","text":s});
        let d = json!({"type":"doc","content":[
            {"type":"paragraph","content":[t("Before")]},
            {"type":"letter","content":[
                {"type":"paragraph","content":[t("Dear Mara,")]},
                {"type":"paragraph","content":[t("Come home "),{"type":"text","text":"soon","marks":[{"type":"bold"}]}]}]},
            {"type":"textThread","content":[
                {"type":"textMessage","attrs":{"side":"left"},"content":[
                    {"type":"textSender","content":[t("Mara")]},{"type":"textBody","content":[t("On my way")]}]},
                {"type":"textMessage","attrs":{"side":"right"},"content":[
                    {"type":"textSender","content":[t("Jonas")]},{"type":"textBody"}]}]},
            {"type":"paragraph","content":[t("After")]}]});
        let p = extract_plain_text(&d);
        assert_eq!(p, "Before\nDear Mara,\nCome home soon\nMara\nOn my way\nJonas\nAfter");
        assert_eq!(count_words(&p), 12);
    }

    #[test]
    fn saving_custom_blocks_indexes_their_text() {
        let (conn, b) = setup();
        let ch = create_chapter(&conn, &b.book_id, "chapter", Some("1".into()), "A", None).unwrap();
        let t = |s: &str| json!({"type":"text","text":s});
        let d = json!({"type":"doc","content":[
            {"type":"letter","content":[{"type":"paragraph","content":[t("Dearest Zephyrine")]}]},
            {"type":"textThread","content":[{"type":"textMessage","attrs":{"side":"left"},"content":[
                {"type":"textSender","content":[t("Quillon")]},{"type":"textBody","content":[t("hello")]}]}]}]});
        save_chapter_content(&conn, &ch.id, &d.to_string(), 300).unwrap();
        let (plain, words): (String, i64) = conn.query_row("SELECT plain_text, word_count FROM chapters WHERE id=?1", [&ch.id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(plain, "Dearest Zephyrine\nQuillon\nhello");
        assert_eq!(words, 4);
        for w in ["Zephyrine", "Quillon"] {
            let n: i64 = conn.query_row("SELECT count(*) FROM chapters_fts WHERE chapters_fts MATCH ?1", [w], |r| r.get(0)).unwrap();
            assert_eq!(n, 1, "{w} is searchable");
        }
    }

    #[test]
    fn create_insert_reorder_delete() {
        let (conn, b) = setup();
        let a = create_chapter(&conn, &b.book_id, "chapter", Some("1".into()), "A", None).unwrap();
        let c = create_chapter(&conn, &b.book_id, "chapter", Some("3".into()), "C", None).unwrap();
        let mid = create_chapter(&conn, &b.book_id, "chapter", Some("2".into()), "B", Some(&a.id)).unwrap();
        let titles: Vec<_> = list_chapters(&conn, &b.book_id).unwrap().into_iter().map(|c| c.title).collect();
        assert_eq!(titles, ["A", "B", "C"]);

        let out = reorder_chapters(&conn, &b.book_id, &[c.id.clone(), a.id.clone(), mid.id.clone()]).unwrap();
        assert_eq!(out.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["C", "A", "B"]);
        assert!(reorder_chapters(&conn, &b.book_id, &[c.id.clone()]).is_err());

        let out = delete_chapter(&conn, &a.id).unwrap();
        assert_eq!(out.iter().map(|c| (c.title.as_str(), c.position)).collect::<Vec<_>>(), [("C", 1), ("B", 2)]);
    }

    #[test]
    fn save_updates_derived_and_snapshots() {
        let (conn, b) = setup();
        let ch = create_chapter(&conn, &b.book_id, "chapter", None, "One", None).unwrap();
        let r1 = save_chapter_content(&conn, &ch.id, &doc(&["one two three"]), 300).unwrap();
        assert_eq!(r1.word_count, 3);
        assert!(!r1.revision_created); // nothing worth snapshotting yet
        let r2 = save_chapter_content(&conn, &ch.id, &doc(&["one two three four"]), 300).unwrap();
        assert!(r2.revision_created);
        let r3 = save_chapter_content(&conn, &ch.id, &doc(&["one two three four five"]), 300).unwrap();
        assert!(!r3.revision_created); // inside the interval
        assert_eq!(get_chapter(&conn, &ch.id).unwrap().summary.word_count, 5);
        assert_eq!(list_revisions(&conn, &ch.id).unwrap().len(), 1);
    }

    #[test]
    fn restore_snapshots_current_first() {
        let (conn, b) = setup();
        let ch = create_chapter(&conn, &b.book_id, "chapter", None, "One", None).unwrap();
        save_chapter_content(&conn, &ch.id, &doc(&["old text"]), 0).unwrap();
        save_chapter_content(&conn, &ch.id, &doc(&["new text here"]), 0).unwrap();
        let revs = list_revisions(&conn, &ch.id).unwrap();
        let restored = restore_revision(&conn, &revs[0].id).unwrap();
        assert_eq!(restored.summary.word_count, 2);
        let reasons: Vec<_> = list_revisions(&conn, &ch.id).unwrap().into_iter().map(|r| r.reason).collect();
        assert!(reasons.contains(&"pre_restore".to_string()));
    }

    #[test]
    fn rejects_bad_input() {
        let (conn, b) = setup();
        assert!(create_chapter(&conn, &b.book_id, "bogus", None, "x", None).is_err());
        let ch = create_chapter(&conn, &b.book_id, "chapter", None, "x", None).unwrap();
        assert!(save_chapter_content(&conn, &ch.id, "not json", 300).is_err());
        assert!(save_chapter_content(&conn, &ch.id, "{\"type\":\"paragraph\"}", 300).is_err());
    }

    #[test]
    fn meta_update() {
        let (conn, b) = setup();
        let ch = create_chapter(&conn, &b.book_id, "chapter", Some("1".into()), "x", None).unwrap();
        let m = update_chapter_meta(&conn, &ch.id, ChapterMeta { title: Some("New".into()), number_label: Some(None), status: Some("final".into()), ..Default::default() }).unwrap();
        assert_eq!((m.title.as_str(), m.number_label, m.status.as_str()), ("New", None, "final"));
    }

    #[test]
    fn list_chapter_overview_returns_summary_and_pov_in_order() {
        let (conn, b) = setup();
        let c1 = create_chapter(&conn, &b.book_id, "chapter", Some("1".into()), "One", None).unwrap();
        let c2 = create_chapter(&conn, &b.book_id, "chapter", Some("2".into()), "Two", None).unwrap();
        let mira = crate::commands::entries::create_entry(&conn, &b.world_id, "character", "Mira").unwrap().summary.id;
        update_chapter_breakdown(&conn, &c2.id, BreakdownUpdate {
            summary: Some(Some("Mira arrives".into())), pov_entry_id: Some(Some(mira.clone())), ..Default::default()
        }).unwrap();
        let o = list_chapter_overview(&conn, &b.book_id).unwrap();
        assert_eq!(o.iter().map(|c| c.summary.id.as_str()).collect::<Vec<_>>(), [c1.id.as_str(), c2.id.as_str()]);
        assert_eq!((o[0].summary_text.as_deref(), o[0].pov_entry_id.as_deref()), (None, None));
        assert_eq!((o[1].summary_text.as_deref(), o[1].pov_entry_id.as_deref()), (Some("Mira arrives"), Some(mira.as_str())));
        let plain = list_chapters(&conn, &b.book_id).unwrap();
        assert_eq!(o.iter().map(|c| c.summary.clone()).collect::<Vec<_>>(), plain);
        let v = serde_json::to_value(&o[1]).unwrap();
        assert_eq!(v["summary_text"], "Mira arrives");
        assert_eq!(v["title"], "Two");
    }

    #[test]
    fn breakdown_roundtrip_and_clearing() {
        let (conn, b) = setup();
        let ch = create_chapter(&conn, &b.book_id, "chapter", None, "x", None).unwrap();
        let mira = crate::commands::entries::create_entry(&conn, &b.world_id, "character", "Mira").unwrap().summary.id;
        let inn = crate::commands::entries::create_entry(&conn, &b.world_id, "place", "Inn").unwrap().summary.id;
        let fresh = get_chapter(&conn, &ch.id).unwrap();
        assert_eq!((fresh.pov_entry_id, fresh.notes.as_str()), (None, "{}"));
        let notes = json!({"type":"doc","content":[{"type":"paragraph"}]}).to_string();
        let c = update_chapter_breakdown(&conn, &ch.id, BreakdownUpdate {
            summary: Some(Some("  Mira arrives  ".into())), pov_entry_id: Some(Some(mira.clone())),
            location_entry_id: Some(Some(inn.clone())), timeline_note: Some(Some("Day 3".into())), notes: Some(notes.clone()),
        }).unwrap();
        assert_eq!(c.summary_text.as_deref(), Some("Mira arrives"));
        assert_eq!((c.pov_entry_id.as_deref(), c.location_entry_id.as_deref()), (Some(mira.as_str()), Some(inn.as_str())));
        assert_eq!((c.timeline_note.as_deref(), c.notes.as_str()), (Some("Day 3"), notes.as_str()));
        // omitted keys are unchanged
        let c = update_chapter_breakdown(&conn, &ch.id, BreakdownUpdate { timeline_note: Some(None), ..Default::default() }).unwrap();
        assert_eq!((c.timeline_note, c.summary_text.as_deref(), c.pov_entry_id.as_deref()), (None, Some("Mira arrives"), Some(mira.as_str())));
        // null and blank clear
        let c = update_chapter_breakdown(&conn, &ch.id, BreakdownUpdate {
            summary: Some(Some("   ".into())), pov_entry_id: Some(None), location_entry_id: Some(None), ..Default::default()
        }).unwrap();
        assert_eq!((c.summary_text, c.pov_entry_id, c.location_entry_id), (None, None, None));
        // content and word count are untouched
        assert_eq!(c.content, "{}");
    }

    #[test]
    fn breakdown_validates_entries() {
        let (conn, b) = setup();
        let ch = create_chapter(&conn, &b.book_id, "chapter", None, "x", None).unwrap();
        let mira = crate::commands::entries::create_entry(&conn, &b.world_id, "character", "Mira").unwrap().summary.id;
        let inn = crate::commands::entries::create_entry(&conn, &b.world_id, "place", "Inn").unwrap().summary.id;
        let pov = |id: &str| BreakdownUpdate { pov_entry_id: Some(Some(id.into())), ..Default::default() };
        let loc = |id: &str| BreakdownUpdate { location_entry_id: Some(Some(id.into())), ..Default::default() };
        assert!(matches!(update_chapter_breakdown(&conn, &ch.id, pov(&inn)), Err(DbError::Invalid(m)) if m.contains("POV must be a character")));
        assert!(matches!(update_chapter_breakdown(&conn, &ch.id, loc(&mira)), Err(DbError::Invalid(m)) if m.contains("location must be a place")));
        assert!(matches!(update_chapter_breakdown(&conn, &ch.id, pov("nope")), Err(DbError::NotFound(_))));
        // entry from another world
        let other = "other-world";
        conn.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES (?1,'Other','t','t')", [other]).unwrap();
        let foreign = crate::commands::entries::create_entry(&conn, other, "character", "Zed").unwrap().summary.id;
        assert!(matches!(update_chapter_breakdown(&conn, &ch.id, pov(&foreign)), Err(DbError::Invalid(m)) if m.contains("world")));
        // bad notes, unknown chapter; nothing was written by failed calls
        let bad = BreakdownUpdate { notes: Some("{\"type\":\"paragraph\"}".into()), ..Default::default() };
        assert!(update_chapter_breakdown(&conn, &ch.id, bad).is_err());
        assert!(update_chapter_breakdown(&conn, &ch.id, BreakdownUpdate { notes: Some("nope".into()), ..Default::default() }).is_err());
        assert!(matches!(update_chapter_breakdown(&conn, "missing", BreakdownUpdate::default()), Err(DbError::NotFound(_))));
        assert_eq!(get_chapter(&conn, &ch.id).unwrap().pov_entry_id, None);
    }

    #[test]
    fn deleting_a_pov_entry_clears_it() {
        let (conn, b) = setup();
        let ch = create_chapter(&conn, &b.book_id, "chapter", None, "x", None).unwrap();
        let mira = crate::commands::entries::create_entry(&conn, &b.world_id, "character", "Mira").unwrap().summary.id;
        update_chapter_breakdown(&conn, &ch.id, BreakdownUpdate { pov_entry_id: Some(Some(mira.clone())), ..Default::default() }).unwrap();
        crate::commands::entries::delete_entry(&conn, &mira).unwrap();
        assert_eq!(get_chapter(&conn, &ch.id).unwrap().pov_entry_id, None);
    }
}
