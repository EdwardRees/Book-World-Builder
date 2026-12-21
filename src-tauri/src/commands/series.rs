//! Joining a standalone book into a series (a world that holds several books).

use crate::db::{DbError, DbResult};
use rusqlite::Connection;
use serde::Serialize;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::books::{create_book, create_standalone_book};
    use crate::commands::entries::create_entry;
    use crate::db::{new_id, open_in_memory};

    fn alias(c: &Connection, entry_id: &str, a: &str) {
        c.execute("INSERT INTO aliases (id, entry_id, alias) VALUES (?1, ?2, ?3)", rusqlite::params![new_id(), entry_id, a]).unwrap();
    }

    #[test]
    fn preview_finds_matches_by_name_and_alias_case_insensitively() {
        let c = open_in_memory().unwrap();
        let series = create_standalone_book(&c, "One", None, None).unwrap();
        create_book(&c, &series.world_id, "Two", None, None).unwrap();
        let book = create_standalone_book(&c, "Solo", None, None).unwrap();
        let old = create_entry(&c, &series.world_id, "character", "Anna Vale").unwrap();
        let by_alias = create_entry(&c, &series.world_id, "character", "The Captain").unwrap();
        alias(&c, &by_alias.summary.id, "Cap");
        let a = create_entry(&c, &book.world_id, "character", "anna vale").unwrap();
        let b = create_entry(&c, &book.world_id, "character", "CAP").unwrap();
        create_entry(&c, &book.world_id, "character", "Nobody").unwrap();
        let p = preview_join(&c, &book.book_id, &series.world_id).unwrap();
        assert_eq!(p.moving_entries, 3);
        assert!(!p.target_is_standalone);
        assert_eq!(p.matches.len(), 2);
        let m = |id: &str| p.matches.iter().find(|m| m.incoming_id == id).unwrap().series_id.clone();
        assert_eq!(m(&a.summary.id), old.summary.id);
        assert_eq!(m(&b.summary.id), by_alias.summary.id);
    }

    #[test]
    fn preview_prefers_name_match_then_oldest() {
        let c = open_in_memory().unwrap();
        let target = create_standalone_book(&c, "T", None, None).unwrap();
        let book = create_standalone_book(&c, "Solo", None, None).unwrap();
        let first = create_entry(&c, &target.world_id, "character", "Rex").unwrap();
        alias(&c, &first.summary.id, "Ranger");
        let named = create_entry(&c, &target.world_id, "character", "Ranger").unwrap();
        let inc = create_entry(&c, &book.world_id, "character", "Ranger").unwrap();
        let p = preview_join(&c, &book.book_id, &target.world_id).unwrap();
        assert!(p.target_is_standalone);
        assert_eq!(p.matches.len(), 1);
        assert_eq!((p.matches[0].incoming_id.as_str(), p.matches[0].series_id.as_str()), (inc.summary.id.as_str(), named.summary.id.as_str()));
    }

    #[test]
    fn preview_ignores_other_types() {
        let c = open_in_memory().unwrap();
        let target = create_standalone_book(&c, "T", None, None).unwrap();
        let book = create_standalone_book(&c, "Solo", None, None).unwrap();
        create_entry(&c, &target.world_id, "place", "Anna").unwrap();
        create_entry(&c, &book.world_id, "character", "Anna").unwrap();
        assert!(preview_join(&c, &book.book_id, &target.world_id).unwrap().matches.is_empty());
    }

    #[test]
    fn preview_refuses_a_book_that_is_in_a_series() {
        let c = open_in_memory().unwrap();
        let a = create_standalone_book(&c, "A", None, None).unwrap();
        let sibling = create_book(&c, &a.world_id, "B", None, None).unwrap();
        let other = create_standalone_book(&c, "C", None, None).unwrap();
        let err = preview_join(&c, &sibling.book_id, &other.world_id).unwrap_err();
        assert!(err.to_string().contains("Leave its series first"), "{err}");
    }

    #[test]
    fn preview_refuses_own_world_and_missing_target() {
        let c = open_in_memory().unwrap();
        let a = create_standalone_book(&c, "A", None, None).unwrap();
        assert!(matches!(preview_join(&c, &a.book_id, &a.world_id), Err(DbError::Invalid(_))));
        assert!(preview_join(&c, &a.book_id, "nope").is_err());
    }
}
