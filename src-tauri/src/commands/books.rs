//! Book details and book style config (IDEA.md 4.13, 4.15). Book styles describe how the finished
//! book looks and are kept apart from app themes (files in the themes folder).

use super::chapters::{book_info_row, double_option, ensure_default_book, BookInfo};
use super::settings::{get_setting, set_setting};
use crate::db::{new_id, now, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const SCENE_BREAK_STYLES: &[&str] = &["***", "fleuron", "asset"];
const MAX_CONFIG_BYTES: usize = 8 * 1024;

#[derive(Debug, Deserialize, Default)]
pub struct BookUpdate {
    pub title: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub subtitle: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub author: Option<Option<String>>,
    pub trim_size: Option<String>,
}

/// One book as listed on the world home screen.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BookSummary {
    pub book_id: String,
    pub world_id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub author: Option<String>,
    /// 1-based position in the world's story order (contiguous).
    pub series_order: i64,
    pub trim_size: String,
    pub chapter_count: i64,
    pub word_count: i64,
    /// Latest chapter edit (or the book's own update time when it has no chapters).
    pub last_edited: String,
    /// The cover image (an asset id), if one is set (migration 0010).
    pub cover_asset_id: Option<String>,
}

/// What deleting a book would remove or detach (shown in the confirmation).
#[derive(Debug, Serialize, Clone, PartialEq, Default)]
pub struct DeleteImpact {
    pub chapter_count: i64,
    pub word_count: i64,
    /// Relationship, membership, family, partnership, reveal and timeline rows tied to this book's chapters.
    /// They are kept, but their chapter reference is cleared (see [`delete_book`]).
    pub cleared_references: i64,
    /// True when this is the world's only book, so deleting it deletes the whole world.
    pub world_deleted: bool,
    /// Entries in the book's world (all deleted when `world_deleted`; shared with the other books otherwise).
    pub entry_count: i64,
}

#[derive(Debug, Serialize, Clone)]
pub struct DeleteBookReport {
    pub impact: DeleteImpact,
    pub books: Vec<BookSummary>,
    /// The active book after the deletion (a neighbour when the deleted book was active).
    pub active: BookInfo,
}

pub const ACTIVE_BOOK_KEY: &str = "active_book_id";
const MAX_TEXT: usize = 300;

/// The one story order for chapters across a world: books by series order (creation time and id break
/// ties), then chapters by position. Queries alias `books` as `b` and `chapters` as `c`.
pub const STORY_ORDER: &str = "b.series_order, b.created_at, b.id, c.position";

const BOOK_COLS: &str = "b.world_id, b.id, b.title, b.subtitle, b.author, b.trim_size";

fn clean_title(t: &str) -> DbResult<String> {
    let t = t.trim().to_string();
    if t.is_empty() || t.chars().count() > MAX_TEXT {
        return Err(DbError::Invalid("Title must be 1 to 300 characters".into()));
    }
    Ok(t)
}

fn clean_optional(v: Option<String>, what: &str) -> DbResult<Option<String>> {
    let v = v.map(|a| a.trim().to_string()).filter(|a| !a.is_empty());
    if v.as_ref().is_some_and(|a| a.chars().count() > MAX_TEXT) {
        return Err(DbError::Invalid(format!("{what} is too long")));
    }
    Ok(v)
}

pub fn get_book_info(conn: &Connection, book_id: &str) -> DbResult<Option<BookInfo>> {
    Ok(conn.query_row(&format!("SELECT {BOOK_COLS} FROM books b WHERE b.id=?1"), [book_id], book_info_row).optional()?)
}

pub(crate) fn require_book(conn: &Connection, book_id: &str) -> DbResult<BookInfo> {
    get_book_info(conn, book_id)?.ok_or_else(|| DbError::NotFound(format!("book {book_id}")))
}

pub fn update_book(conn: &Connection, book_id: &str, u: BookUpdate) -> DbResult<BookInfo> {
    let cur = require_book(conn, book_id)?;
    let title = match u.title {
        Some(t) => clean_title(&t)?,
        None => cur.title,
    };
    let subtitle = match u.subtitle {
        Some(s) => clean_optional(s, "Subtitle")?,
        None => cur.subtitle,
    };
    let author = match u.author {
        Some(a) => clean_optional(a, "Author")?,
        None => cur.author,
    };
    let trim = match u.trim_size {
        Some(t) => normalize_trim_size(&t)?,
        None => cur.trim_size,
    };
    conn.execute(
        "UPDATE books SET title=?1, subtitle=?2, author=?3, trim_size=?4, updated_at=?5 WHERE id=?6",
        params![title, subtitle, author, trim, now(), book_id],
    )?;
    Ok(BookInfo { world_id: cur.world_id, book_id: book_id.into(), title, subtitle, author, trim_size: trim })
}

// ---------------------------------------------------------------
// Multi-book worlds
// ---------------------------------------------------------------

/// The books of a world in story order, with chapter and word totals.
pub fn list_books(conn: &Connection, world_id: &str) -> DbResult<Vec<BookSummary>> {
    let mut st = conn.prepare(
        "SELECT b.id, b.world_id, b.title, b.subtitle, b.author, b.series_order, b.trim_size,
                (SELECT count(*) FROM chapters c WHERE c.book_id = b.id),
                (SELECT coalesce(sum(c.word_count), 0) FROM chapters c WHERE c.book_id = b.id),
                max(coalesce((SELECT max(c.updated_at) FROM chapters c WHERE c.book_id = b.id), ''), b.updated_at),
                b.cover_asset_id
         FROM books b WHERE b.world_id = ?1 ORDER BY b.series_order, b.created_at, b.id",
    )?;
    let rows = st.query_map([world_id], |r| {
        Ok(BookSummary {
            book_id: r.get(0)?,
            world_id: r.get(1)?,
            title: r.get(2)?,
            subtitle: r.get(3)?,
            author: r.get(4)?,
            series_order: r.get(5)?,
            trim_size: r.get(6)?,
            chapter_count: r.get(7)?,
            word_count: r.get(8)?,
            last_edited: r.get(9)?,
            cover_asset_id: r.get(10)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Sets (or, with `None`, removes) the book's cover image. The asset must be an image of the book's own world and
/// must have alt text: `alt` (if not blank) is saved on the asset first, otherwise the asset's own alt text is used,
/// and with neither the call is refused (the cover page of an EPUB is an image and needs a description). Returns
/// the asset's alt text. Deleting the asset later clears the cover through the schema (`ON DELETE SET NULL`).
pub fn set_book_cover(conn: &Connection, book_id: &str, asset_id: Option<&str>, alt: Option<&str>) -> DbResult<Option<String>> {
    let world: String = conn
        .query_row("SELECT world_id FROM books WHERE id=?1", [book_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("book {book_id}")))?;
    let Some(asset_id) = asset_id else {
        conn.execute("UPDATE books SET cover_asset_id=NULL, updated_at=?1 WHERE id=?2", params![now(), book_id])?;
        return Ok(None);
    };
    let (asset_world, mime, own_alt): (String, String, String) = conn
        .query_row("SELECT world_id, mime_type, alt_text FROM assets WHERE id=?1", [asset_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("asset {asset_id}")))?;
    if asset_world != world {
        return Err(DbError::Invalid("That image belongs to a different world.".into()));
    }
    if !mime.starts_with("image/") {
        return Err(DbError::Invalid("The cover must be an image.".into()));
    }
    let alt = alt.map(str::trim).filter(|a| !a.is_empty()).map(str::to_string).unwrap_or_else(|| own_alt.trim().to_string());
    if alt.is_empty() {
        return Err(DbError::Invalid("Describe the cover image (alt text) before using it as the cover.".into()));
    }
    let tx = conn.unchecked_transaction()?;
    super::assets::update_asset_alt(&tx, asset_id, &alt)?;
    tx.execute("UPDATE books SET cover_asset_id=?1, updated_at=?2 WHERE id=?3", params![asset_id, now(), book_id])?;
    tx.commit()?;
    Ok(Some(alt))
}

/// Adds a book at the end of the world's story order. Trim size and language start as the previous
/// book's (a series usually shares them); the new book has no chapters.
pub fn create_book(conn: &Connection, world_id: &str, title: &str, subtitle: Option<String>, author: Option<String>) -> DbResult<BookInfo> {
    let title = clean_title(title)?;
    let subtitle = clean_optional(subtitle, "Subtitle")?;
    let author = clean_optional(author, "Author")?;
    let tx = conn.unchecked_transaction()?;
    let exists: i64 = tx.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    if exists == 0 {
        return Err(DbError::NotFound(format!("world {world_id}")));
    }
    let (next, trim, lang): (i64, String, String) = tx.query_row(
        "SELECT coalesce(max(series_order), 0) + 1,
                coalesce((SELECT trim_size FROM books WHERE world_id=?1 ORDER BY series_order DESC, created_at DESC, id DESC LIMIT 1), '5x8'),
                coalesce((SELECT language FROM books WHERE world_id=?1 ORDER BY series_order DESC, created_at DESC, id DESC LIMIT 1), 'en')
         FROM books WHERE world_id=?1",
        [world_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let (id, ts) = (new_id(), now());
    tx.execute(
        "INSERT INTO books (id, world_id, title, subtitle, author, series_order, language, trim_size, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
        params![id, world_id, title, subtitle, author, next, lang, trim, ts],
    )?;
    tx.execute("INSERT INTO book_styles (book_id, config, updated_at) VALUES (?1, '{}', ?2)", params![id, ts])?;
    tx.commit()?;
    Ok(BookInfo { world_id: world_id.into(), book_id: id, title, subtitle, author, trim_size: trim })
}

/// One world on the shelf: a standalone book or a series, with its books in story order.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct ShelfWorld {
    pub world_id: String,
    pub name: String,
    /// True when the world was named as a series or holds two or more books.
    pub is_series: bool,
    pub books: Vec<BookSummary>,
}

pub(crate) fn shelf_world(conn: &Connection, world_id: &str, name: String, flag: bool) -> DbResult<ShelfWorld> {
    let books = list_books(conn, world_id)?;
    Ok(ShelfWorld { world_id: world_id.into(), name, is_series: flag || books.len() >= 2, books })
}

/// Every world with its books, oldest world first.
pub fn list_shelf(conn: &Connection) -> DbResult<Vec<ShelfWorld>> {
    let worlds: Vec<(String, String, bool)> = conn
        .prepare("SELECT id, name, is_series FROM worlds ORDER BY created_at, id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? == 1)))?
        .collect::<Result<_, _>>()?;
    worlds.into_iter().map(|(id, name, flag)| shelf_world(conn, &id, name, flag)).collect()
}

/// Creates a book in a brand-new world named after the title. Language and trim size are copied from the
/// active book when there is one (nothing is created to find out); otherwise 'en' and '5x8'.
pub fn create_standalone_book(conn: &Connection, title: &str, subtitle: Option<String>, author: Option<String>) -> DbResult<BookInfo> {
    let title = clean_title(title)?;
    let subtitle = clean_optional(subtitle, "Subtitle")?;
    let author = clean_optional(author, "Author")?;
    let tx = conn.unchecked_transaction()?;
    let (trim, lang) = match get_setting(&tx, ACTIVE_BOOK_KEY)? {
        Some(id) => tx
            .query_row("SELECT trim_size, language FROM books WHERE id=?1", [&id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .optional()?,
        None => None,
    }
    .unwrap_or_else(|| ("5x8".into(), "en".into()));
    let (wid, bid, ts) = (new_id(), new_id(), now());
    tx.execute("INSERT INTO worlds (id, name, is_series, created_at, updated_at) VALUES (?1, ?2, 0, ?3, ?3)", params![wid, title, ts])?;
    tx.execute(
        "INSERT INTO books (id, world_id, title, subtitle, author, series_order, language, trim_size, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7, ?8, ?8)",
        params![bid, wid, title, subtitle, author, lang, trim, ts],
    )?;
    tx.execute("INSERT INTO book_styles (book_id, config, updated_at) VALUES (?1, '{}', ?2)", params![bid, ts])?;
    tx.commit()?;
    Ok(BookInfo { world_id: wid, book_id: bid, title, subtitle, author, trim_size: trim })
}

/// Names a series (the world's name) and marks the world as a series, even with one book.
pub fn name_series(conn: &Connection, world_id: &str, name: &str) -> DbResult<ShelfWorld> {
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(DbError::Invalid("Series name must be 1 to 80 characters".into()));
    }
    let tx = conn.unchecked_transaction()?;
    let n = tx.execute("UPDATE worlds SET name=?1, is_series=1, updated_at=?2 WHERE id=?3", params![name, now(), world_id])?;
    if n == 0 {
        return Err(DbError::NotFound(format!("world {world_id}")));
    }
    tx.commit()?;
    shelf_world(conn, world_id, name, true)
}

/// Rewrites series orders to 1..n in the given order. The list must hold every book of the world once;
/// nothing changes otherwise. Story order (and so every "as of chapter" range) follows the new order.
pub fn reorder_books(conn: &Connection, world_id: &str, ordered_ids: &[String]) -> DbResult<Vec<BookSummary>> {
    let existing = list_books(conn, world_id)?;
    let mut a: Vec<&str> = existing.iter().map(|b| b.book_id.as_str()).collect();
    let mut b: Vec<&str> = ordered_ids.iter().map(String::as_str).collect();
    a.sort_unstable();
    b.sort_unstable();
    if a != b {
        return Err(DbError::Invalid("reorder list must contain every book exactly once".into()));
    }
    let tx = conn.unchecked_transaction()?;
    for (i, id) in ordered_ids.iter().enumerate() {
        tx.execute("UPDATE books SET series_order=?1 WHERE id=?2", params![(i + 1) as i64, id])?;
    }
    tx.commit()?;
    list_books(conn, world_id)
}

/// Counts what deleting the book would remove, without changing anything.
pub fn delete_impact(conn: &Connection, book_id: &str) -> DbResult<DeleteImpact> {
    require_book(conn, book_id)?;
    let (chapter_count, word_count): (i64, i64) = conn.query_row(
        "SELECT count(*), coalesce(sum(word_count), 0) FROM chapters WHERE book_id=?1",
        [book_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut refs = 0;
    for (table, cols) in [
        ("relationships", &["start_chapter_id", "end_chapter_id", "reveal_chapter_id"][..]),
        ("memberships", &["start_chapter_id", "end_chapter_id"][..]),
        ("family_links", &["start_chapter_id", "end_chapter_id"][..]),
        ("partnerships", &["start_chapter_id", "end_chapter_id"][..]),
        ("entries", &["reveal_chapter_id"][..]),
        ("timeline_events", &["chapter_id"][..]),
    ] {
        let cond = cols
            .iter()
            .map(|c| format!("{c} IN (SELECT id FROM chapters WHERE book_id=?1)"))
            .collect::<Vec<_>>()
            .join(" OR ");
        let n: i64 = conn.query_row(&format!("SELECT count(*) FROM {table} WHERE {cond}"), [book_id], |r| r.get(0))?;
        refs += n;
    }
    let (book_count, entry_count): (i64, i64) = conn.query_row(
        "SELECT (SELECT count(*) FROM books WHERE world_id=b.world_id), (SELECT count(*) FROM entries WHERE world_id=b.world_id)
         FROM books b WHERE b.id=?1",
        [book_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(DeleteImpact { chapter_count, word_count, cleared_references: refs, world_deleted: book_count <= 1, entry_count })
}

/// Deletes a book and everything inside it. Needs `confirm`.
///
/// Cascades (foreign keys, with the FTS triggers firing for each chapter): chapters, their revisions
/// and mentions, imports and the book style. References to the book's chapters elsewhere are set to NULL
/// and the rows are kept: relationship, membership, family-link and partnership bounds (NULL start means
/// "from the start", NULL end means "ongoing"), entry reveal chapters, and timeline events' chapter links.
/// Remaining books are renumbered 1..n. When the deleted book was the active one, its neighbour becomes active.
///
/// The only book of a world takes the world with it: everything in the world (entries, maps, assets, timeline,
/// boards, facts, ...) cascades from the world row, and the search index rows go with them (triggers). If that
/// book was active, the first book in shelf order becomes active; with no book left, [`active_book`] creates a
/// fresh blank one.
pub fn delete_book(conn: &Connection, book_id: &str, confirm: bool) -> DbResult<DeleteBookReport> {
    if !confirm {
        return Err(DbError::Invalid("Deleting a book needs confirmation".into()));
    }
    let book = require_book(conn, book_id)?;
    let fk: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
    if fk != 1 {
        return Err(DbError::Invalid("foreign keys are off; refusing to delete".into()));
    }
    let impact = delete_impact(conn, book_id)?;
    let was_active = get_setting(conn, ACTIVE_BOOK_KEY)?.as_deref() == Some(book_id);
    if impact.world_deleted {
        let tx = conn.unchecked_transaction()?;
        tx.execute("DELETE FROM worlds WHERE id=?1", [&book.world_id])?;
        if was_active {
            let first = list_shelf(&tx)?.into_iter().find_map(|w| w.books.into_iter().next());
            match first {
                Some(b) => set_setting(&tx, ACTIVE_BOOK_KEY, &b.book_id)?,
                None => {
                    tx.execute("DELETE FROM settings WHERE key=?1", [ACTIVE_BOOK_KEY])?;
                }
            }
        }
        tx.commit()?;
        return Ok(DeleteBookReport { impact, books: Vec::new(), active: active_book(conn)? });
    }
    let before = list_books(conn, &book.world_id)?;
    let idx = before.iter().position(|b| b.book_id == book_id).unwrap_or(0);
    let neighbour = before.get(idx + 1).or_else(|| idx.checked_sub(1).and_then(|i| before.get(i))).map(|b| b.book_id.clone());
    let tx = conn.unchecked_transaction()?;
    // The book's entry states cascade away, so the search text derived from them must be rebuilt.
    let stated: Vec<String> = tx
        .prepare("SELECT DISTINCT entry_id FROM entry_book_states WHERE book_id=?1")?
        .query_map([book_id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    tx.execute("DELETE FROM books WHERE id=?1", [book_id])?;
    for entry_id in &stated {
        super::entries::reindex_entry(&tx, entry_id)?;
    }
    let rest: Vec<String> = list_books(&tx, &book.world_id)?.into_iter().map(|b| b.book_id).collect();
    for (i, id) in rest.iter().enumerate() {
        tx.execute("UPDATE books SET series_order=?1 WHERE id=?2", params![(i + 1) as i64, id])?;
    }
    if was_active {
        if let Some(n) = neighbour {
            set_setting(&tx, ACTIVE_BOOK_KEY, &n)?;
        }
    }
    tx.commit()?;
    Ok(DeleteBookReport { impact, books: list_books(conn, &book.world_id)?, active: active_book(conn)? })
}

/// The active book: the persisted choice when that book still exists, otherwise the first book in story
/// order (so a database that never chose one behaves as before). Creates the default book if none exists.
pub fn active_book(conn: &Connection) -> DbResult<BookInfo> {
    if let Some(id) = get_setting(conn, ACTIVE_BOOK_KEY)? {
        if let Some(b) = get_book_info(conn, &id)? {
            return Ok(b);
        }
    }
    ensure_default_book(conn)
}

/// Makes a book the active one and remembers it across launches.
pub fn set_active_book(conn: &Connection, book_id: &str) -> DbResult<BookInfo> {
    let b = require_book(conn, book_id)?;
    set_setting(conn, ACTIVE_BOOK_KEY, book_id)?;
    Ok(b)
}

/// Accepts 'WxH' in inches, e.g. '5x8' or '5.5x8.5' (each side 2 to 20 inches); returns it normalised.
pub fn normalize_trim_size(s: &str) -> DbResult<String> {
    let bad = || DbError::Invalid("Trim size must look like 5x8 or 5.5x8.5 (inches, 2 to 20)".into());
    let (w, h) = s.trim().to_lowercase().split_once('x').map(|(a, b)| (a.to_string(), b.to_string())).ok_or_else(bad)?;
    let side = |t: &str| -> DbResult<f64> {
        let plain = !t.is_empty() && t.len() <= 5 && t.chars().all(|c| c.is_ascii_digit() || c == '.') && t.matches('.').count() <= 1;
        let v: f64 = if plain { t.parse().map_err(|_| bad())? } else { return Err(bad()) };
        if (2.0..=20.0).contains(&v) { Ok(v) } else { Err(bad()) }
    };
    side(&w)?;
    side(&h)?;
    Ok(format!("{w}x{h}"))
}

fn read_style(conn: &Connection, book_id: &str) -> DbResult<Map<String, Value>> {
    let cfg: Option<String> = conn.query_row("SELECT config FROM book_styles WHERE book_id=?1", [book_id], |r| r.get(0)).optional()?;
    match cfg {
        Some(c) => Ok(serde_json::from_str::<Value>(&c).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default()),
        None => {
            let n: i64 = conn.query_row("SELECT count(*) FROM books WHERE id=?1", [book_id], |r| r.get(0))?;
            if n == 0 {
                return Err(DbError::NotFound(format!("book {book_id}")));
            }
            Ok(Map::new())
        }
    }
}

/// The book's style config (a JSON object; `{}` when nothing is set).
pub fn get_book_style(conn: &Connection, book_id: &str) -> DbResult<Value> {
    Ok(Value::Object(read_style(conn, book_id)?))
}

fn validate_known(key: &str, v: &Value) -> DbResult<()> {
    let bad = |m: &str| Err(DbError::Invalid(m.into()));
    match key {
        "scene_break" => {
            let Some(o) = v.as_object() else { return bad("scene_break must be an object") };
            match o.get("style").and_then(Value::as_str) {
                Some(s) if SCENE_BREAK_STYLES.contains(&s) => {}
                _ => return bad("scene_break.style must be '***', 'fleuron' or 'asset'"),
            }
            match o.get("asset_id") {
                None | Some(Value::Null) => {}
                Some(Value::String(s)) if !s.is_empty() && s.len() <= 100 => {}
                _ => return bad("scene_break.asset_id must be a string or null"),
            }
            match o.get("size") {
                None | Some(Value::Null) => {}
                Some(n) if n.as_u64().is_some_and(|n| (10..=100).contains(&n)) => {}
                _ => return bad("scene_break.size must be a whole number from 10 to 100"),
            }
            Ok(())
        }
        "words_per_page" => match v.as_f64() {
            Some(n) if (50.0..=2000.0).contains(&n) && n.fract() == 0.0 => Ok(()),
            _ => bad("words_per_page must be a whole number from 50 to 2000"),
        },
        _ => Ok(()),
    }
}

/// Merges `patch` (a JSON object) into the config: keys are replaced as a whole, `null` removes a key,
/// and keys not mentioned (including ones from future versions) are kept.
pub fn update_book_style(conn: &Connection, book_id: &str, patch: &Value) -> DbResult<Value> {
    let Some(patch) = patch.as_object() else { return Err(DbError::Invalid("Book style patch must be an object".into())) };
    let mut cur = read_style(conn, book_id)?;
    for (k, v) in patch {
        if v.is_null() {
            cur.remove(k);
        } else {
            validate_known(k, v)?;
            cur.insert(k.clone(), v.clone());
        }
    }
    let out = Value::Object(cur);
    let text = out.to_string();
    if text.len() > MAX_CONFIG_BYTES {
        return Err(DbError::Invalid("Book style is too large".into()));
    }
    conn.execute(
        "INSERT INTO book_styles (book_id, config, updated_at) VALUES (?1,?2,?3)
         ON CONFLICT(book_id) DO UPDATE SET config=excluded.config, updated_at=excluded.updated_at",
        params![book_id, text, now()],
    )?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::ensure_default_book;
    use crate::db::open_in_memory;
    use serde_json::json;

    #[test]
    fn shelf_lists_every_world_in_creation_order() {
        let c = open_in_memory().unwrap();
        let a = ensure_default_book(&c).unwrap();
        let b = create_standalone_book(&c, "Second", None, None).unwrap();
        let shelf = list_shelf(&c).unwrap();
        assert_eq!(shelf.iter().map(|w| w.world_id.as_str()).collect::<Vec<_>>(), vec![a.world_id.as_str(), b.world_id.as_str()]);
        assert_eq!(shelf[1].name, "Second");
        assert!(shelf.iter().all(|w| !w.is_series && w.books.len() == 1));
        create_book(&c, &a.world_id, "Sequel", None, None).unwrap();
        let shelf = list_shelf(&c).unwrap();
        assert!(shelf[0].is_series && shelf[0].books.len() == 2 && !shelf[1].is_series);
    }

    #[test]
    fn standalone_book_gets_its_own_world() {
        let c = open_in_memory().unwrap();
        let a = create_standalone_book(&c, "  One ", Some("Sub".into()), None).unwrap();
        let b = create_standalone_book(&c, "Two", None, None).unwrap();
        assert_ne!(a.world_id, b.world_id);
        assert_eq!(a.title, "One");
        assert_eq!(list_books(&c, &a.world_id).unwrap().len(), 1);
        assert_eq!(list_books(&c, &b.world_id).unwrap()[0].series_order, 1);
        assert!(create_standalone_book(&c, "  ", None, None).is_err());
        // Nothing is created to find defaults, and the active book's trim size is copied.
        update_book(&c, &a.book_id, BookUpdate { trim_size: Some("6x9".into()), ..Default::default() }).unwrap();
        set_active_book(&c, &a.book_id).unwrap();
        assert_eq!(create_standalone_book(&c, "Three", None, None).unwrap().trim_size, "6x9");
        let styles: i64 = c.query_row("SELECT count(*) FROM book_styles", [], |r| r.get(0)).unwrap();
        assert_eq!(styles, 3);
    }

    #[test]
    fn name_series_validates_and_flags() {
        let c = open_in_memory().unwrap();
        let a = create_standalone_book(&c, "One", None, None).unwrap();
        for bad in ["", "   ", &"x".repeat(81)] {
            assert!(matches!(name_series(&c, &a.world_id, bad), Err(DbError::Invalid(_))), "{bad}");
        }
        assert!(matches!(name_series(&c, "nope", "S"), Err(DbError::NotFound(_))));
        let w = name_series(&c, &a.world_id, "  The Saga ").unwrap();
        assert_eq!((w.name.as_str(), w.is_series, w.books.len()), ("The Saga", true, 1));
        assert!(list_shelf(&c).unwrap()[0].is_series);
    }

    #[test]
    fn existing_create_book_still_adds_to_the_same_world() {
        let c = open_in_memory().unwrap();
        let a = ensure_default_book(&c).unwrap();
        let b = create_book(&c, &a.world_id, "Next", None, None).unwrap();
        assert_eq!(b.world_id, a.world_id);
        assert_eq!(list_books(&c, &a.world_id).unwrap().iter().map(|x| x.series_order).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(list_shelf(&c).unwrap().len(), 1);
    }

    #[test]
    fn trim_sizes_validate() {
        for ok in ["5x8", "5.5x8.5", "6X9", " 4.25x6.87 "] {
            assert!(normalize_trim_size(ok).is_ok(), "{ok}");
        }
        assert_eq!(normalize_trim_size("6X9").unwrap(), "6x9");
        for bad in ["", "5", "x8", "5x", "1x8", "5x80", "axb", "5x8x9", "5,5x8", "-5x8", "5.5.5x8", "5 x 8"] {
            assert!(normalize_trim_size(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn update_book_changes_only_what_is_given() {
        let c = open_in_memory().unwrap();
        let b = ensure_default_book(&c).unwrap();
        assert_eq!((b.trim_size.as_str(), b.author.clone()), ("5x8", None));
        let u = update_book(&c, &b.book_id, BookUpdate { trim_size: Some("6x9".into()), ..Default::default() }).unwrap();
        assert_eq!((u.title.as_str(), u.trim_size.as_str()), ("Untitled Book", "6x9"));
        let u = update_book(&c, &b.book_id, BookUpdate { title: Some(" The Tide ".into()), author: Some(Some("A. Writer".into())), ..Default::default() }).unwrap();
        assert_eq!((u.title.as_str(), u.author.as_deref(), u.trim_size.as_str()), ("The Tide", Some("A. Writer"), "6x9"));
        let u = update_book(&c, &b.book_id, BookUpdate { author: Some(None), ..Default::default() }).unwrap();
        assert_eq!(u.author, None);
        assert!(update_book(&c, &b.book_id, BookUpdate { title: Some("  ".into()), ..Default::default() }).is_err());
        assert!(update_book(&c, &b.book_id, BookUpdate { trim_size: Some("huge".into()), ..Default::default() }).is_err());
        assert!(matches!(update_book(&c, "nope", BookUpdate::default()), Err(DbError::NotFound(_))));
        assert_eq!(ensure_default_book(&c).unwrap().trim_size, "6x9");
    }

    #[test]
    fn scene_break_size_is_validated() {
        let c = open_in_memory().unwrap();
        let b = ensure_default_book(&c).unwrap();
        let sb = |size: Value| json!({"scene_break": {"style": "asset", "asset_id": "a", "size": size}});
        for ok in [json!(10), json!(100), json!(55), Value::Null] {
            assert!(update_book_style(&c, &b.book_id, &sb(ok.clone())).is_ok(), "{ok}");
        }
        assert!(update_book_style(&c, &b.book_id, &json!({"scene_break": {"style": "asset", "asset_id": "a"}})).is_ok());
        for bad in [json!(9), json!(101), json!(12.5), json!("40"), json!(true), json!(-5)] {
            let e = update_book_style(&c, &b.book_id, &sb(bad.clone())).unwrap_err();
            assert!(e.to_string().contains("scene_break.size must be a whole number from 10 to 100"), "{bad}: {e}");
        }
    }

    #[test]
    fn style_config_merges_and_validates() {
        let c = open_in_memory().unwrap();
        let b = ensure_default_book(&c).unwrap();
        assert_eq!(get_book_style(&c, &b.book_id).unwrap(), json!({}));
        update_book_style(&c, &b.book_id, &json!({"scene_break": {"style": "fleuron"}, "future_key": [1, 2]})).unwrap();
        let s = update_book_style(&c, &b.book_id, &json!({"words_per_page": 300})).unwrap();
        assert_eq!(s, json!({"scene_break": {"style": "fleuron"}, "future_key": [1, 2], "words_per_page": 300}));
        assert_eq!(get_book_style(&c, &b.book_id).unwrap(), s);
        let s = update_book_style(&c, &b.book_id, &json!({"words_per_page": null})).unwrap();
        assert!(s.get("words_per_page").is_none());
        assert!(update_book_style(&c, &b.book_id, &json!({"scene_break": {"style": "weird"}})).is_err());
        assert!(update_book_style(&c, &b.book_id, &json!({"scene_break": {"style": "asset", "asset_id": 5}})).is_err());
        assert!(update_book_style(&c, &b.book_id, &json!({"words_per_page": 10})).is_err());
        assert!(update_book_style(&c, &b.book_id, &json!({"words_per_page": 250.5})).is_err());
        assert!(update_book_style(&c, &b.book_id, &json!([1])).is_err());
        assert!(update_book_style(&c, &b.book_id, &json!({"big": "x".repeat(9000)})).is_err());
        assert!(matches!(get_book_style(&c, "nope"), Err(DbError::NotFound(_))));
        // rejected patches left the stored value alone
        assert_eq!(get_book_style(&c, &b.book_id).unwrap()["scene_break"]["style"], "fleuron");
        // a book without a style row (e.g. created before one existed) still works
        c.execute("DELETE FROM book_styles WHERE book_id=?1", [&b.book_id]).unwrap();
        assert_eq!(get_book_style(&c, &b.book_id).unwrap(), json!({}));
        update_book_style(&c, &b.book_id, &json!({"words_per_page": 280})).unwrap();
        assert_eq!(get_book_style(&c, &b.book_id).unwrap()["words_per_page"], 280);
    }

    // ---- multi-book worlds ----

    use crate::commands::chapters::{create_chapter, get_chapter, list_chapters, save_chapter_content};
    use crate::commands::entries::{create_entry, entry_appearances};
    use crate::commands::family::{create_family_link, create_partnership, FamilyLinkInput, PartnershipInput};
    use crate::commands::links::first_appearance;
    use crate::commands::relationships::*;
    use crate::commands::timeline::{create_timeline_event, list_timeline, TimelineEventInput};

    fn text(t: &str) -> String {
        json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":t}]}]}).to_string()
    }
    fn write(c: &Connection, book: &str, title: &str, body: &str) -> String {
        let ch = create_chapter(c, book, "chapter", None, title, None).unwrap();
        save_chapter_content(c, &ch.id, &text(body), 300).unwrap();
        ch.id
    }
    fn titles(c: &Connection, world: &str) -> Vec<String> {
        list_books(c, world).unwrap().into_iter().map(|b| b.title).collect()
    }
    fn orders(c: &Connection, world: &str) -> Vec<i64> {
        list_books(c, world).unwrap().into_iter().map(|b| b.series_order).collect()
    }
    fn count(c: &Connection, sql: &str) -> i64 {
        c.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    struct World {
        c: Connection,
        w: String,
        b1: String,
        b2: String,
        b3: String,
    }
    fn world3() -> World {
        let c = open_in_memory().unwrap();
        let b1 = ensure_default_book(&c).unwrap();
        update_book(&c, &b1.book_id, BookUpdate { title: Some("One".into()), ..Default::default() }).unwrap();
        let b2 = create_book(&c, &b1.world_id, "Two", None, None).unwrap();
        let b3 = create_book(&c, &b1.world_id, "Three", None, None).unwrap();
        World { c, w: b1.world_id, b1: b1.book_id, b2: b2.book_id, b3: b3.book_id }
    }

    #[test]
    fn create_book_appends_validates_and_inherits() {
        let c = open_in_memory().unwrap();
        let b1 = ensure_default_book(&c).unwrap();
        update_book(&c, &b1.book_id, BookUpdate { trim_size: Some("6x9".into()), ..Default::default() }).unwrap();
        let b2 = create_book(&c, &b1.world_id, "  Sequel ", Some(" Part two ".into()), Some("  ".into())).unwrap();
        assert_eq!((b2.title.as_str(), b2.subtitle.as_deref(), b2.author.clone()), ("Sequel", Some("Part two"), None));
        assert_eq!(b2.trim_size, "6x9", "trim size carries over from the previous book");
        assert_eq!(orders(&c, &b1.world_id), [1, 2]);
        assert_eq!(count(&c, "SELECT count(*) FROM book_styles"), 2);
        assert_eq!(get_book_style(&c, &b2.book_id).unwrap(), json!({}));
        assert!(create_book(&c, &b1.world_id, "   ", None, None).is_err());
        assert!(create_book(&c, &b1.world_id, &"x".repeat(301), None, None).is_err());
        assert!(create_book(&c, &b1.world_id, "T", Some("x".repeat(301)), None).is_err());
        assert!(create_book(&c, &b1.world_id, "T", None, Some("x".repeat(301))).is_err());
        assert!(matches!(create_book(&c, "nope", "T", None, None), Err(DbError::NotFound(_))));
        assert_eq!(list_books(&c, &b1.world_id).unwrap().len(), 2, "rejected creates leave nothing behind");
        // a gap in the numbering (older data) still appends after the highest
        c.execute("UPDATE books SET series_order=7 WHERE id=?1", [&b2.book_id]).unwrap();
        create_book(&c, &b1.world_id, "Third", None, None).unwrap();
        assert_eq!(orders(&c, &b1.world_id), [1, 7, 8]);
    }

    #[test]
    fn update_book_handles_subtitle() {
        let c = open_in_memory().unwrap();
        let b = ensure_default_book(&c).unwrap();
        let u = update_book(&c, &b.book_id, BookUpdate { subtitle: Some(Some(" A tale ".into())), ..Default::default() }).unwrap();
        assert_eq!(u.subtitle.as_deref(), Some("A tale"));
        let u = update_book(&c, &b.book_id, BookUpdate { title: Some("T".into()), ..Default::default() }).unwrap();
        assert_eq!(u.subtitle.as_deref(), Some("A tale"), "omitted keys are unchanged");
        let u = update_book(&c, &b.book_id, BookUpdate { subtitle: Some(None), ..Default::default() }).unwrap();
        assert_eq!(u.subtitle, None);
        assert!(update_book(&c, &b.book_id, BookUpdate { subtitle: Some(Some("x".repeat(301))), ..Default::default() }).is_err());
    }

    #[test]
    fn list_books_reports_counts_and_last_edit() {
        let f = world3();
        write(&f.c, &f.b1, "A", "one two three");
        write(&f.c, &f.b1, "B", "four five");
        let l = list_books(&f.c, &f.w).unwrap();
        assert_eq!(l.iter().map(|b| (b.title.as_str(), b.chapter_count, b.word_count)).collect::<Vec<_>>(), [("One", 2, 5), ("Two", 0, 0), ("Three", 0, 0)]);
        assert_eq!(l[1].last_edited, get_book_row_updated(&f.c, &f.b2), "an empty book reports its own update time");
        assert!(l[0].last_edited >= l[0].world_id.chars().take(0).collect::<String>());
        f.c.execute("UPDATE chapters SET updated_at='2999-01-01T00:00:00.000Z' WHERE title='B'", []).unwrap();
        assert_eq!(list_books(&f.c, &f.w).unwrap()[0].last_edited, "2999-01-01T00:00:00.000Z");
        assert!(list_books(&f.c, "nope").unwrap().is_empty());
    }
    fn get_book_row_updated(c: &Connection, id: &str) -> String {
        c.query_row("SELECT updated_at FROM books WHERE id=?1", [id], |r| r.get(0)).unwrap()
    }

    #[test]
    fn reorder_books_is_all_or_nothing_and_contiguous() {
        let f = world3();
        let ids = |v: &[&String]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let out = reorder_books(&f.c, &f.w, &ids(&[&f.b3, &f.b1, &f.b2])).unwrap();
        assert_eq!(out.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), ["Three", "One", "Two"]);
        assert_eq!(orders(&f.c, &f.w), [1, 2, 3]);
        for bad in [ids(&[&f.b1, &f.b2]), ids(&[&f.b1, &f.b1, &f.b2]), ids(&[&f.b1, &f.b2, &f.b3, &f.b3]), vec![], ids(&[&f.b1, &f.b2, &"nope".to_string()])] {
            assert!(reorder_books(&f.c, &f.w, &bad).is_err());
        }
        assert_eq!(titles(&f.c, &f.w), ["Three", "One", "Two"], "failed reorders change nothing");
        // duplicate or gappy numbering from older data is normalised by the next reorder
        f.c.execute("UPDATE books SET series_order=5", []).unwrap();
        reorder_books(&f.c, &f.w, &ids(&[&f.b1, &f.b2, &f.b3])).unwrap();
        assert_eq!((titles(&f.c, &f.w), orders(&f.c, &f.w)), (vec!["One".to_string(), "Two".into(), "Three".into()], vec![1, 2, 3]));
    }

    #[test]
    fn active_book_persists_and_falls_back() {
        let f = world3();
        assert_eq!(active_book(&f.c).unwrap().book_id, f.b1, "no choice yet: the first book, as in V1");
        assert_eq!(set_active_book(&f.c, &f.b2).unwrap().title, "Two");
        assert_eq!(active_book(&f.c).unwrap().book_id, f.b2);
        assert_eq!(get_setting(&f.c, ACTIVE_BOOK_KEY).unwrap().as_deref(), Some(f.b2.as_str()));
        assert!(matches!(set_active_book(&f.c, "nope"), Err(DbError::NotFound(_))));
        assert_eq!(active_book(&f.c).unwrap().book_id, f.b2, "a rejected switch keeps the old choice");
        set_setting(&f.c, ACTIVE_BOOK_KEY, "stale-id").unwrap();
        assert_eq!(active_book(&f.c).unwrap().book_id, f.b1, "a dangling choice falls back to the first book");
        // reordering changes the fallback, not an explicit choice
        set_active_book(&f.c, &f.b3).unwrap();
        reorder_books(&f.c, &f.w, &[f.b3.clone(), f.b2.clone(), f.b1.clone()]).unwrap();
        assert_eq!(active_book(&f.c).unwrap().book_id, f.b3);
    }

    #[test]
    fn single_book_database_behaves_as_before() {
        let c = open_in_memory().unwrap();
        let b = ensure_default_book(&c).unwrap();
        assert_eq!(active_book(&c).unwrap().book_id, b.book_id);
        assert_eq!(get_setting(&c, ACTIVE_BOOK_KEY).unwrap(), None, "reading the active book writes nothing");
    }

    #[test]
    fn confirm_false_still_rejected() {
        let f = world3();
        write(&f.c, &f.b2, "X", "text");
        assert!(delete_book(&f.c, &f.b2, false).is_err());
        assert_eq!(count(&f.c, "SELECT count(*) FROM books"), 3);
        assert!(matches!(delete_book(&f.c, "nope", true), Err(DbError::NotFound(_))));
        // a standalone book is refused without confirmation too, and its world stays
        let s = create_standalone_book(&f.c, "Alone", None, None).unwrap();
        assert!(delete_book(&f.c, &s.book_id, false).is_err());
        assert_eq!(count(&f.c, "SELECT count(*) FROM worlds"), 2);
        assert_eq!(titles(&f.c, &s.world_id), ["Alone"]);
    }

    #[test]
    fn deleting_a_book_cleans_up_everything_derived() {
        let f = world3();
        let c = &f.c;
        let mira = create_entry(c, &f.w, "character", "Mira").unwrap().summary.id;
        let tam = create_entry(c, &f.w, "character", "Tam").unwrap().summary.id;
        let guild = create_entry(c, &f.w, "faction", "The Guild").unwrap().summary.id;
        let a = write(c, &f.b1, "A", "Mira waits.");
        let b2c1 = write(c, &f.b2, "Gone one", "Mira and Tam sail.");
        let b2c2 = write(c, &f.b2, "Gone two", "Tam sails alone.");
        let z = write(c, &f.b3, "Z", "Mira returns.");
        c.execute("INSERT INTO chapter_revisions (id, chapter_id, content, word_count, reason, created_at) VALUES ('r1', ?1, '{}', 0, 'manual', 't')", [&b2c1]).unwrap();
        c.execute("INSERT INTO imports (id, book_id, source_name, format, chapter_count, tracked_changes_found, imported_at) VALUES ('i1', ?1, 'm.docx', 'docx', 1, 0, 't')", [&f.b2]).unwrap();
        // every kind of reference to the doomed book's chapters
        let rel_in = create_relationship(c, RelationshipInput { from_entry_id: mira.clone(), to_entry_id: tam.clone(), kind: "ally".into(), label: None, directional: false, description: None, start_chapter_id: Some(b2c1.clone()), end_chapter_id: Some(z.clone()) }).unwrap();
        let rel_keep = create_relationship(c, RelationshipInput { from_entry_id: tam.clone(), to_entry_id: guild.clone(), kind: "ally".into(), label: None, directional: false, description: None, start_chapter_id: Some(a.clone()), end_chapter_id: Some(z.clone()) }).unwrap();
        let mem = create_membership(c, MembershipInput { character_id: mira.clone(), group_id: guild.clone(), role: None, rank: None, start_chapter_id: Some(a.clone()), end_chapter_id: Some(b2c2.clone()), notes: None }).unwrap();
        let fam = create_family_link(c, FamilyLinkInput { parent_id: mira.clone(), child_id: tam.clone(), kind: None, child_order: None, start_chapter_id: Some(b2c1.clone()), end_chapter_id: None, notes: None }).unwrap();
        let par = create_partnership(c, PartnershipInput { entry_a_id: mira.clone(), entry_b_id: tam.clone(), kind: None, start_chapter_id: None, end_chapter_id: Some(b2c2.clone()), end_reason: None, notes: None }).unwrap();
        c.execute("UPDATE entries SET reveal_chapter_id=?1 WHERE id=?2", params![b2c1, mira]).unwrap();
        let ev = create_timeline_event(c, &f.w, TimelineEventInput { title: "Voyage".into(), start: crate::calendar::Date { year: 1, ..Default::default() }, chapter_id: Some(b2c1.clone()), ..Default::default() }).unwrap();
        let ev_keep = create_timeline_event(c, &f.w, TimelineEventInput { title: "Return".into(), start: crate::calendar::Date { year: 2, ..Default::default() }, chapter_id: Some(z.clone()), ..Default::default() }).unwrap();
        assert_eq!(entry_appearances(c, &tam).unwrap().len(), 2);
        assert_eq!(first_appearance(c, &tam).unwrap().unwrap().chapter_id, b2c1);
        assert_eq!(count(c, "SELECT count(*) FROM chapters_fts WHERE chapter_id IN ('x')"), 0);
        let fts = |id: &str| -> i64 { c.query_row("SELECT count(*) FROM chapters_fts WHERE chapter_id=?1", [id], |r| r.get(0)).unwrap() };
        assert_eq!((fts(&b2c1), fts(&b2c2), fts(&a)), (1, 1, 1));
        let words = list_books(c, &f.w).unwrap()[1].word_count;

        let impact = delete_impact(c, &f.b2).unwrap();
        assert_eq!(impact, DeleteImpact { chapter_count: 2, word_count: words, cleared_references: 6, world_deleted: false, entry_count: 3 });
        set_active_book(c, &f.b2).unwrap();
        let rep = delete_book(c, &f.b2, true).unwrap();
        assert_eq!(rep.impact, impact);
        assert_eq!(rep.active.book_id, f.b3, "the next book becomes active");
        assert_eq!(rep.books.iter().map(|b| (b.title.as_str(), b.series_order)).collect::<Vec<_>>(), [("One", 1), ("Three", 2)]);
        assert_eq!(active_book(c).unwrap().book_id, f.b3);

        // cascades
        for (sql, what) in [
            ("SELECT count(*) FROM chapters WHERE book_id IN (SELECT id FROM chapters WHERE title LIKE 'Gone%')", "gone chapters"),
            ("SELECT count(*) FROM chapters WHERE title LIKE 'Gone%'", "chapters"),
            ("SELECT count(*) FROM chapter_revisions WHERE chapter_id NOT IN (SELECT id FROM chapters)", "revisions"),
            ("SELECT count(*) FROM mentions WHERE chapter_id NOT IN (SELECT id FROM chapters)", "mentions"),
            ("SELECT count(*) FROM imports WHERE book_id NOT IN (SELECT id FROM books)", "imports"),
            ("SELECT count(*) FROM book_styles WHERE book_id NOT IN (SELECT id FROM books)", "book styles"),
            ("SELECT count(*) FROM chapters_fts WHERE chapter_id NOT IN (SELECT id FROM chapters)", "search index"),
        ] {
            assert_eq!(count(c, sql), 0, "{what}");
        }
        assert_eq!(count(c, "SELECT count(*) FROM chapter_revisions WHERE id='r1'"), 0);
        assert_eq!((fts(&b2c1), fts(&b2c2), fts(&a), fts(&z)), (0, 0, 1, 1));
        assert!(get_chapter(c, &b2c1).is_err());
        // references are cleared, not dangling, and the rows survive
        assert_eq!(count(c, "SELECT count(*) FROM relationships WHERE start_chapter_id IS NOT NULL AND start_chapter_id NOT IN (SELECT id FROM chapters)"), 0);
        let got = get_relationship(c, &rel_in.id).unwrap();
        assert_eq!((got.start_chapter_id, got.end_chapter_id), (None, Some(z.clone())));
        let kept = get_relationship(c, &rel_keep.id).unwrap();
        assert_eq!((kept.start_chapter_id, kept.end_chapter_id), (Some(a.clone()), Some(z.clone())));
        let m = get_membership(c, &mem.id).unwrap();
        assert_eq!((m.start_chapter_id, m.end_chapter_id), (Some(a.clone()), None));
        let q = |sql: &str, id: &str| -> (Option<String>, Option<String>) { c.query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap() };
        assert_eq!(q("SELECT start_chapter_id, end_chapter_id FROM family_links WHERE id=?1", &fam.id), (None, None));
        assert_eq!(q("SELECT start_chapter_id, end_chapter_id FROM partnerships WHERE id=?1", &par.id), (None, None));
        let reveal: Option<String> = c.query_row("SELECT reveal_chapter_id FROM entries WHERE id=?1", [&mira], |r| r.get(0)).unwrap();
        assert_eq!(reveal, None);
        let events = list_timeline(c, &f.w, None, None).unwrap();
        assert_eq!(events.iter().find(|e| e.id == ev.id).unwrap().chapter_id, None);
        assert_eq!(events.iter().find(|e| e.id == ev_keep.id).unwrap().chapter_id.as_deref(), Some(z.as_str()));
        // derived views no longer see the book
        let order: Vec<String> = list_world_chapters(c, &f.w).unwrap().into_iter().map(|w| w.id).collect();
        assert_eq!(order, [a.clone(), z.clone()]);
        assert_eq!(entry_appearances(c, &tam).unwrap().len(), 0);
        assert_eq!(first_appearance(c, &mira).unwrap().unwrap().chapter_id, a);
        assert!(crate::audit::run_audit(c, &f.w, false).is_ok());
        let mut fk = c.prepare("PRAGMA foreign_key_check").unwrap();
        assert_eq!(fk.query_map([], |_| Ok(())).unwrap().count(), 0, "no dangling references anywhere");
    }

    #[test]
    fn deleting_an_inactive_book_keeps_the_active_choice() {
        let f = world3();
        set_active_book(&f.c, &f.b1).unwrap();
        let rep = delete_book(&f.c, &f.b3, true).unwrap();
        assert_eq!(rep.active.book_id, f.b1);
        set_active_book(&f.c, &f.b2).unwrap();
        // deleting the last-positioned active book moves to the previous neighbour
        let rep = delete_book(&f.c, &f.b2, true).unwrap();
        assert_eq!(rep.active.book_id, f.b1);
        assert_eq!(orders(&f.c, &f.w), [1]);
    }

    #[test]
    fn story_order_spans_books_and_follows_reordering() {
        let f = world3();
        let c = &f.c;
        let mira = create_entry(c, &f.w, "character", "Mira").unwrap().summary.id;
        let tam = create_entry(c, &f.w, "character", "Tam").unwrap().summary.id;
        let guild = create_entry(c, &f.w, "faction", "The Guild").unwrap().summary.id;
        let a1 = write(c, &f.b1, "A1", "Mira starts.");
        let a2 = write(c, &f.b1, "A2", "Tam appears.");
        let b1 = write(c, &f.b2, "B1", "Mira and Tam.");
        let c1 = write(c, &f.b3, "C1", "Mira ends.");
        let story = |c: &Connection| list_world_chapters(c, &f.w).unwrap().into_iter().map(|w| w.title).collect::<Vec<_>>();
        assert_eq!(story(c), ["A1", "A2", "B1", "C1"]);
        // appears-in spans books, in story order, with the book on each row
        let ap = entry_appearances(c, &mira).unwrap();
        assert_eq!(ap.iter().map(|a| (a.book_title.as_str(), a.title.as_str())).collect::<Vec<_>>(), [("One", "A1"), ("Two", "B1"), ("Three", "C1")]);
        assert_eq!(first_appearance(c, &tam).unwrap().unwrap().chapter_id, a2);
        // as-of: a membership from A2 (book 1) to B1 (book 2)
        let m = create_membership(c, MembershipInput { character_id: mira.clone(), group_id: guild.clone(), role: None, rank: None, start_chapter_id: Some(a2.clone()), end_chapter_id: Some(b1.clone()), notes: None }).unwrap();
        let members = |as_of: &str| list_group_members(c, &guild, Some(as_of)).unwrap().len();
        assert_eq!((members(&a1), members(&a2), members(&b1), members(&c1)), (0, 1, 1, 0));
        // a range from book 3 back to book 1 is invalid; forward across books is fine
        let bad = create_relationship(c, RelationshipInput { from_entry_id: mira.clone(), to_entry_id: tam.clone(), kind: "ally".into(), label: None, directional: false, description: None, start_chapter_id: Some(c1.clone()), end_chapter_id: Some(a1.clone()) });
        assert!(bad.is_err());
        let rel = |s: &str, e: &str| create_relationship(c, RelationshipInput { from_entry_id: mira.clone(), to_entry_id: tam.clone(), kind: "ally".into(), label: None, directional: false, description: None, start_chapter_id: Some(s.into()), end_chapter_id: Some(e.into()) });
        let r = rel(&a1, &c1).unwrap();
        let rel_edges = |c: &Connection, as_of: &str| get_graph(c, &f.w, Some(as_of)).unwrap().edges.iter().filter(|e| e.source == "relationship").count();
        assert_eq!((rel_edges(c, &a1), rel_edges(c, &b1), rel_edges(c, &c1)), (1, 1, 1));

        // put book 3 first: the same range is now backwards, order and as-of follow
        reorder_books(c, &f.w, &[f.b3.clone(), f.b1.clone(), f.b2.clone()]).unwrap();
        assert_eq!(story(c), ["C1", "A1", "A2", "B1"]);
        assert_eq!(first_appearance(c, &mira).unwrap().unwrap().chapter_id, c1);
        assert!(rel(&a1, &c1).is_err(), "A1 -> C1 is now backwards");
        assert!(rel(&c1, &a1).is_ok());
        assert_eq!((members(&c1), members(&a1), members(&a2), members(&b1)), (0, 0, 1, 1));
        let _ = (m, r);
        assert!(crate::audit::run_audit(c, &f.w, false).is_ok());
        // ties in series_order (older data) still give one consistent order everywhere
        c.execute("UPDATE books SET series_order=1", []).unwrap();
        let by_story = story(c);
        let by_appearance: Vec<String> = entry_appearances(c, &mira).unwrap().into_iter().map(|a| a.title).collect();
        let expect: Vec<&str> = by_story.iter().map(String::as_str).filter(|t| by_appearance.iter().any(|a| a == t)).collect();
        assert_eq!(by_appearance, expect);
    }

    #[test]
    fn chapters_know_their_book_and_stay_in_it() {
        let f = world3();
        let a = create_chapter(&f.c, &f.b1, "chapter", None, "A", None).unwrap();
        let b = create_chapter(&f.c, &f.b2, "chapter", None, "B", None).unwrap();
        assert_eq!(get_chapter(&f.c, &b.id).unwrap().book_id, f.b2);
        assert_eq!(list_chapters(&f.c, &f.b1).unwrap().len(), 1);
        assert_eq!((a.position, b.position), (1, 1), "positions are per book");
        // inserting "after" a chapter of another book is refused
        assert!(create_chapter(&f.c, &f.b2, "chapter", None, "X", Some(&a.id)).is_err());
        assert!(crate::commands::chapters::reorder_chapters(&f.c, &f.b2, &[a.id.clone()]).is_err());
    }

    fn asset(c: &Connection, id: &str, world: &str, mime: &str, alt: &str) {
        c.execute(
            "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, alt_text, created_at)
             VALUES (?1,?2,?3,'f.png',?4,1,?1,?5,'t')",
            params![id, world, format!("assets/{id}.png"), mime, alt],
        )
        .unwrap();
    }
    fn cover_of(c: &Connection, book: &str) -> Option<String> {
        list_books(c, &c.query_row("SELECT world_id FROM books WHERE id=?1", [book], |r| r.get::<_, String>(0)).unwrap())
            .unwrap()
            .into_iter()
            .find(|b| b.book_id == book)
            .unwrap()
            .cover_asset_id
    }

    #[test]
    fn a_cover_needs_an_image_of_the_same_world_and_alt_text() {
        let f = world3();
        assert_eq!(cover_of(&f.c, &f.b1), None, "no cover by default");
        asset(&f.c, "a1", &f.w, "image/png", "");
        // no alt text anywhere: refused, nothing changes
        let e = set_book_cover(&f.c, &f.b1, Some("a1"), None).unwrap_err().to_string();
        assert!(e.contains("alt text"), "{e}");
        assert!(set_book_cover(&f.c, &f.b1, Some("a1"), Some("   ")).is_err());
        assert_eq!(cover_of(&f.c, &f.b1), None);
        // alt given with the call is saved on the asset
        assert_eq!(set_book_cover(&f.c, &f.b1, Some("a1"), Some("  A lighthouse at dusk ")).unwrap().as_deref(), Some("A lighthouse at dusk"));
        assert_eq!(cover_of(&f.c, &f.b1).as_deref(), Some("a1"));
        assert_eq!(crate::commands::assets::get_asset(&f.c, "a1").unwrap().alt_text, "A lighthouse at dusk");
        // the asset's own alt text is enough for another book
        assert_eq!(set_book_cover(&f.c, &f.b2, Some("a1"), None).unwrap().as_deref(), Some("A lighthouse at dusk"));
        // unknown book / asset, a different world, a non-image
        assert!(set_book_cover(&f.c, "nope", Some("a1"), None).is_err());
        assert!(set_book_cover(&f.c, &f.b3, Some("nope"), Some("x")).is_err());
        f.c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
        asset(&f.c, "foreign", "w2", "image/png", "alt");
        assert!(set_book_cover(&f.c, &f.b3, Some("foreign"), None).unwrap_err().to_string().contains("different world"));
        asset(&f.c, "doc", &f.w, "application/pdf", "alt");
        assert!(set_book_cover(&f.c, &f.b3, Some("doc"), None).is_err());
        assert_eq!(cover_of(&f.c, &f.b3), None);
        // removing
        assert_eq!(set_book_cover(&f.c, &f.b1, None, None).unwrap(), None);
        assert_eq!(cover_of(&f.c, &f.b1), None);
        assert_eq!(cover_of(&f.c, &f.b2).as_deref(), Some("a1"), "other books keep theirs");
    }

    #[test]
    fn a_cover_counts_as_asset_use_and_a_forced_delete_clears_it() {
        let f = world3();
        asset(&f.c, "a1", &f.w, "image/png", "A cover");
        set_book_cover(&f.c, &f.b1, Some("a1"), None).unwrap();
        set_book_cover(&f.c, &f.b2, Some("a1"), None).unwrap();
        let usage = crate::commands::assets::asset_usage(&f.c, "a1").unwrap();
        assert_eq!(usage.covers.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
        assert!(usage.in_use());
        let dir = std::env::temp_dir().join(format!("wf-cover-{}", new_id()));
        let refused = crate::commands::assets::delete_asset(&f.c, &dir, "a1", false).unwrap();
        assert!(!refused.deleted);
        assert_eq!(cover_of(&f.c, &f.b1).as_deref(), Some("a1"));
        let done = crate::commands::assets::delete_asset(&f.c, &dir, "a1", true).unwrap();
        assert!(done.deleted);
        assert_eq!((cover_of(&f.c, &f.b1), cover_of(&f.c, &f.b2)), (None, None));
        assert_eq!(list_books(&f.c, &f.w).unwrap().len(), 3, "the books stay");
        assert_eq!(f.c.prepare("PRAGMA foreign_key_check").unwrap().query_map([], |_| Ok(())).unwrap().count(), 0);
    }

    #[test]
    fn deleting_a_book_with_a_cover_keeps_the_asset_and_leaves_no_dangling_reference() {
        let f = world3();
        asset(&f.c, "a1", &f.w, "image/png", "A cover");
        set_book_cover(&f.c, &f.b2, Some("a1"), None).unwrap();
        delete_book(&f.c, &f.b2, true).unwrap();
        assert!(crate::commands::assets::get_asset(&f.c, "a1").is_ok(), "the image stays in the asset store");
        assert!(!crate::commands::assets::asset_usage(&f.c, "a1").unwrap().in_use());
        assert_eq!(f.c.prepare("PRAGMA foreign_key_check").unwrap().query_map([], |_| Ok(())).unwrap().count(), 0);
    }

    // ---- deleting a standalone book deletes its world ----

    use crate::commands::boards::{create_board, create_item, BoardItemInput};
    use crate::commands::entries::add_alias;
    use crate::commands::entry_groups::create_entry_group;
    use crate::commands::glossary::{create_glossary_term, GlossaryInput};
    use crate::commands::knowledge::{create_fact, create_knowledge, FactEdit, KnowledgeEdit};
    use crate::commands::maps::{create_map, create_pin, MapInput, PinInput};
    use crate::commands::tags::add_entry_tag;

    fn pin_world_time(c: &Connection, world: &str, ts: &str) {
        c.execute("UPDATE worlds SET created_at=?1 WHERE id=?2", params![ts, world]).unwrap();
    }

    /// Fills a world with one of nearly everything a world can hold. `tok` prefixes every searchable word.
    fn populate(c: &Connection, w: &str, b: &str, tok: &str) {
        let e = create_entry(c, w, "character", &format!("{tok}hero")).unwrap().summary.id;
        add_alias(c, &e, &format!("{tok}alias"), "alias", false, false).unwrap();
        add_entry_tag(c, &e, &format!("{tok}tag")).unwrap();
        let ch = write(c, b, "Chapter", &format!("{tok}word and {tok}hero"));
        let a = format!("{tok}asset");
        asset(c, &a, w, "image/png", "alt");
        c.execute("INSERT INTO asset_blobs (asset_id, bytes) VALUES (?1, x'00')", [&a]).unwrap();
        let map = create_map(c, w, MapInput { name: "Map".into(), image_asset_id: Some(a.clone()), parent_map_id: None, entry_id: None, scale_note: None }).unwrap();
        create_pin(c, &map.id, PinInput { label: "Pin".into(), x: 0.5, y: 0.5, icon: None, entry_id: Some(e.clone()) }).unwrap();
        create_glossary_term(c, w, GlossaryInput { term: format!("{tok}term"), ..Default::default() }).unwrap();
        create_timeline_event(c, w, TimelineEventInput { title: "Event".into(), start: crate::calendar::Date { year: 1, ..Default::default() }, chapter_id: Some(ch.clone()), ..Default::default() }).unwrap();
        let board = create_board(c, w, "Board").unwrap();
        create_item(c, &board.id, BoardItemInput { kind: "entry".into(), x: 0.0, y: 0.0, width: None, height: None, text: None, color: None, entry_id: Some(e.clone()), asset_id: None }).unwrap();
        let fact = create_fact(c, w, FactEdit { text: format!("{tok}secret"), about_entry_id: Some(e.clone()), is_true: true, ..Default::default() }).unwrap();
        create_knowledge(c, &fact.id, &e, KnowledgeEdit { learned_chapter_id: Some(ch), stance: "knows".into(), how: None, notes: None }).unwrap();
        create_entry_group(c, w, "character", "Group").unwrap();
    }

    /// Row counts for one world in every table (FTS tables included) that has a `world_id` column.
    fn world_rows(c: &Connection, world: &str) -> Vec<(String, i64)> {
        let tables: Vec<String> = c
            .prepare("SELECT m.name FROM sqlite_master m WHERE m.type='table' AND EXISTS (SELECT 1 FROM pragma_table_info(m.name) p WHERE p.name='world_id') ORDER BY m.name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        tables
            .into_iter()
            .map(|t| {
                let n: i64 = c.query_row(&format!("SELECT count(*) FROM {t} WHERE world_id=?1"), [world], |r| r.get(0)).unwrap();
                (t, n)
            })
            .collect()
    }

    fn fts_hits(c: &Connection, table: &str, word: &str) -> i64 {
        c.query_row(&format!("SELECT count(*) FROM {table} WHERE {table} MATCH ?1"), [word], |r| r.get(0)).unwrap()
    }

    #[test]
    fn default_book_is_oldest_world_then_series_order() {
        let fresh = open_in_memory().unwrap();
        let d = ensure_default_book(&fresh).unwrap();
        assert_eq!(list_shelf(&fresh).unwrap()[0].name, "Untitled Book", "the default world is named after its book");
        assert_eq!(d.title, "Untitled Book");

        let c = open_in_memory().unwrap();
        let newer = create_standalone_book(&c, "Newer", None, None).unwrap();
        let older = create_standalone_book(&c, "Older", None, None).unwrap();
        let older2 = create_book(&c, &older.world_id, "Older two", None, None).unwrap();
        pin_world_time(&c, &newer.world_id, "2002-01-01T00:00:00.000Z");
        pin_world_time(&c, &older.world_id, "2001-01-01T00:00:00.000Z");
        // the newer world's book is the oldest book and shares series_order 1, but world age decides
        c.execute("UPDATE books SET created_at='1999-01-01T00:00:00.000Z' WHERE id=?1", [&newer.book_id]).unwrap();
        assert_eq!(ensure_default_book(&c).unwrap().book_id, older.book_id);
        reorder_books(&c, &older.world_id, &[older2.book_id.clone(), older.book_id.clone()]).unwrap();
        assert_eq!(ensure_default_book(&c).unwrap().book_id, older2.book_id, "then series order within the world");
        assert_eq!(ensure_default_book(&c).unwrap().book_id, list_shelf(&c).unwrap()[0].books[0].book_id);
    }

    #[test]
    fn deleting_a_standalone_book_deletes_its_world() {
        let c = open_in_memory().unwrap();
        let keep = create_standalone_book(&c, "Keep", None, None).unwrap();
        let gone = create_standalone_book(&c, "Gone", None, None).unwrap();
        populate(&c, &keep.world_id, &keep.book_id, "keepq");
        populate(&c, &gone.world_id, &gone.book_id, "goneq");
        let kept_before = world_rows(&c, &keep.world_id);
        assert_eq!(kept_before, world_rows(&c, &gone.world_id), "both worlds are seeded alike");
        for t in ["entries", "maps", "assets", "glossary_terms", "tags", "timeline_events", "boards", "facts", "entry_groups", "entries_fts", "chapters_fts", "facts_fts"] {
            assert!(kept_before.iter().any(|(n, k)| n == t && *k >= 1), "{t} is seeded");
        }
        let children = ["aliases", "entry_tags", "map_pins", "board_items", "fact_knowledge", "asset_blobs", "chapters", "mentions", "book_styles"];
        let child_before: Vec<i64> = children.iter().map(|t| count(&c, &format!("SELECT count(*) FROM {t}"))).collect();
        for w in ["goneqhero", "goneqalias", "goneqword"] {
            assert!(fts_hits(&c, "entries_fts", w) + fts_hits(&c, "chapters_fts", w) >= 1, "{w} is searchable before");
        }

        let impact = delete_impact(&c, &gone.book_id).unwrap();
        assert!(impact.world_deleted);
        assert_eq!((impact.entry_count, impact.chapter_count), (1, 1));
        let rep = delete_book(&c, &gone.book_id, true).unwrap();
        assert_eq!(rep.impact, impact);
        assert!(rep.books.is_empty(), "the world is gone, so no books remain in it");

        assert_eq!(count(&c, &format!("SELECT count(*) FROM worlds WHERE id='{}'", gone.world_id)), 0);
        assert_eq!(count(&c, &format!("SELECT count(*) FROM books WHERE id='{}'", gone.book_id)), 0);
        for (t, n) in world_rows(&c, &gone.world_id) {
            assert_eq!(n, 0, "{t} still holds rows of the deleted world");
        }
        assert_eq!(world_rows(&c, &keep.world_id), kept_before, "the other world is untouched");
        for (t, before) in children.iter().zip(child_before) {
            assert_eq!(count(&c, &format!("SELECT count(*) FROM {t}")) * 2, before, "{t}: only the kept world's rows remain");
        }
        for w in ["goneqhero", "goneqalias", "goneqword", "goneqsecret"] {
            assert_eq!(fts_hits(&c, "entries_fts", w) + fts_hits(&c, "chapters_fts", w) + fts_hits(&c, "facts_fts", w), 0, "{w} no longer found");
        }
        assert_eq!((fts_hits(&c, "entries_fts", "keepqalias"), fts_hits(&c, "chapters_fts", "keepqword"), fts_hits(&c, "facts_fts", "keepqsecret")), (1, 1, 1));
        let found = crate::commands::search::search(&c, &keep.world_id, "keepqhero", crate::commands::search::SearchScope::All, 10).unwrap();
        assert_eq!(found.entries.len(), 1);
        assert_eq!(c.prepare("PRAGMA foreign_key_check").unwrap().query_map([], |_| Ok(())).unwrap().count(), 0);
    }

    #[test]
    fn deleting_active_standalone_book_falls_back_to_another_world() {
        let c = open_in_memory().unwrap();
        let first = ensure_default_book(&c).unwrap();
        let solo = create_standalone_book(&c, "Solo", None, None).unwrap();
        let third = create_standalone_book(&c, "Third", None, None).unwrap();
        pin_world_time(&c, &solo.world_id, "2001-01-01T00:00:00.000Z");
        pin_world_time(&c, &third.world_id, "2002-01-01T00:00:00.000Z");
        pin_world_time(&c, &first.world_id, "2003-01-01T00:00:00.000Z");
        set_active_book(&c, &solo.book_id).unwrap();
        let rep = delete_book(&c, &solo.book_id, true).unwrap();
        assert!(rep.impact.world_deleted && rep.books.is_empty());
        assert_eq!(rep.active.book_id, third.book_id, "the first book in shelf order becomes active");
        assert_eq!(get_setting(&c, ACTIVE_BOOK_KEY).unwrap().as_deref(), Some(third.book_id.as_str()));
        assert_eq!(count(&c, "SELECT count(*) FROM worlds"), 2);
        // deleting an inactive standalone book keeps the active choice
        let rep = delete_book(&c, &first.book_id, true).unwrap();
        assert_eq!(rep.active.book_id, third.book_id);
    }

    #[test]
    fn deleting_the_only_book_in_the_database_leaves_a_blank_default() {
        let c = open_in_memory().unwrap();
        let b = ensure_default_book(&c).unwrap();
        write(&c, &b.book_id, "A", "Some words here.");
        create_entry(&c, &b.world_id, "character", "Mira").unwrap();
        set_active_book(&c, &b.book_id).unwrap();
        let rep = delete_book(&c, &b.book_id, true).unwrap();
        assert!(rep.impact.world_deleted);
        assert_eq!(rep.impact.entry_count, 1);
        assert!(rep.books.is_empty());
        assert_ne!(rep.active.book_id, b.book_id);
        assert_ne!(rep.active.world_id, b.world_id);
        assert_eq!(rep.active.title, "Untitled Book");
        assert_eq!((count(&c, "SELECT count(*) FROM worlds"), count(&c, "SELECT count(*) FROM books")), (1, 1));
        assert_eq!((count(&c, "SELECT count(*) FROM chapters"), count(&c, "SELECT count(*) FROM entries")), (0, 0));
        assert_eq!(active_book(&c).unwrap().book_id, rep.active.book_id);
        // and again, with no active choice saved
        c.execute("DELETE FROM settings WHERE key=?1", [ACTIVE_BOOK_KEY]).unwrap();
        let again = delete_book(&c, &rep.active.book_id, true).unwrap();
        assert_ne!(again.active.book_id, rep.active.book_id);
        assert_eq!(count(&c, "SELECT count(*) FROM books"), 1);
    }

    #[test]
    fn deleting_one_book_of_a_series_keeps_the_world_and_renumbers() {
        let f = world3();
        create_entry(&f.c, &f.w, "character", "Mira").unwrap();
        set_active_book(&f.c, &f.b2).unwrap();
        let impact = delete_impact(&f.c, &f.b2).unwrap();
        assert!(!impact.world_deleted);
        assert_eq!(impact.entry_count, 1);
        let rep = delete_book(&f.c, &f.b2, true).unwrap();
        assert_eq!(rep.impact, impact);
        assert_eq!(rep.books.iter().map(|b| (b.title.as_str(), b.series_order)).collect::<Vec<_>>(), [("One", 1), ("Three", 2)]);
        assert_eq!(rep.active.book_id, f.b3);
        assert_eq!((count(&f.c, "SELECT count(*) FROM worlds"), count(&f.c, "SELECT count(*) FROM entries")), (1, 1));
    }
}
