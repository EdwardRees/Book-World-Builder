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

#[derive(Debug, Serialize, Clone)]
pub struct Chapter {
    #[serde(flatten)]
    pub summary: ChapterSummary,
    pub content: String,
    pub summary_text: Option<String>,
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

/// Distinguishes a missing field (None) from an explicit null (Some(None)).
fn double_option<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(d).map(Some)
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

/// V1 auto-creates one world with one book.
pub fn ensure_default_book(conn: &Connection) -> DbResult<BookInfo> {
    let existing = conn
        .query_row(
            "SELECT b.world_id, b.id, b.title FROM books b ORDER BY b.series_order, b.created_at LIMIT 1",
            [],
            |r| {
                Ok(BookInfo { world_id: r.get(0)?, book_id: r.get(1)?, title: r.get(2)? })
            },
        )
        .optional()?;
    if let Some(b) = existing {
        return Ok(b);
    }
    let (wid, bid, ts) = (new_id(), new_id(), now());
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO worlds (id, name, created_at, updated_at) VALUES (?1, 'My World', ?2, ?2)",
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
    Ok(BookInfo { world_id: wid, book_id: bid, title: "Untitled Book".into() })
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

pub fn get_chapter(conn: &Connection, id: &str) -> DbResult<Chapter> {
    conn.query_row(
        &format!("SELECT {SUMMARY_COLS}, content, summary, updated_at FROM chapters WHERE id = ?1"),
        [id],
        |r| {
            Ok(Chapter {
                summary: row_summary(r)?,
                content: r.get(7)?,
                summary_text: r.get(8)?,
                updated_at: r.get(9)?,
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
    tx.commit()?;
    Ok(SaveResult { word_count: words, updated_at: ts, revision_created })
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

pub fn get_revision_content(conn: &Connection, revision_id: &str) -> DbResult<String> {
    conn.query_row("SELECT content FROM chapter_revisions WHERE id=?1", [revision_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("revision {revision_id}")))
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
}
