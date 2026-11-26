//! Book details and book style config (IDEA.md 4.13, 4.15). Book styles describe how the finished
//! book looks and are kept apart from app themes (files in the themes folder).

use super::chapters::{double_option, BookInfo};
use crate::db::{now, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{Map, Value};

pub const SCENE_BREAK_STYLES: &[&str] = &["***", "fleuron", "asset"];
const MAX_CONFIG_BYTES: usize = 8 * 1024;

#[derive(Debug, Deserialize, Default)]
pub struct BookUpdate {
    pub title: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub author: Option<Option<String>>,
    pub trim_size: Option<String>,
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

pub fn update_book(conn: &Connection, book_id: &str, u: BookUpdate) -> DbResult<BookInfo> {
    let (world_id, title, author, trim): (String, String, Option<String>, String) = conn
        .query_row("SELECT world_id, title, author, trim_size FROM books WHERE id=?1", [book_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("book {book_id}")))?;
    let title = match u.title {
        Some(t) => {
            let t = t.trim().to_string();
            if t.is_empty() || t.chars().count() > 300 {
                return Err(DbError::Invalid("Title must be 1 to 300 characters".into()));
            }
            t
        }
        None => title,
    };
    let author = match u.author {
        Some(a) => a.map(|a| a.trim().to_string()).filter(|a| !a.is_empty()),
        None => author,
    };
    if author.as_ref().is_some_and(|a| a.chars().count() > 300) {
        return Err(DbError::Invalid("Author is too long".into()));
    }
    let trim = match u.trim_size {
        Some(t) => normalize_trim_size(&t)?,
        None => trim,
    };
    conn.execute(
        "UPDATE books SET title=?1, author=?2, trim_size=?3, updated_at=?4 WHERE id=?5",
        params![title, author, trim, now(), book_id],
    )?;
    Ok(BookInfo { world_id, book_id: book_id.into(), title, author, trim_size: trim })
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
}
