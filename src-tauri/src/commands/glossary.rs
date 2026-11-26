use super::chapters::double_option;
use crate::db::{new_id, now, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct GlossaryTerm {
    pub id: String,
    pub world_id: String,
    pub term: String,
    pub definition: Option<String>,
    pub ignore_spellcheck: bool,
    pub protect_from_autocorrect: bool,
    pub created_at: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct GlossaryInput {
    pub term: String,
    pub definition: Option<String>,
    /// Defaults to true (a glossary term is normally not a typo).
    pub ignore_spellcheck: Option<bool>,
    /// Defaults to true.
    pub protect_from_autocorrect: Option<bool>,
}

/// Omitted keys are unchanged; null clears the definition.
#[derive(Debug, Deserialize, Default)]
pub struct GlossaryUpdate {
    pub term: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub definition: Option<Option<String>>,
    pub ignore_spellcheck: Option<bool>,
    pub protect_from_autocorrect: Option<bool>,
}

const COLS: &str = "id, world_id, term, definition, ignore_spellcheck, protect_from_autocorrect, created_at";

fn row(r: &rusqlite::Row) -> rusqlite::Result<GlossaryTerm> {
    Ok(GlossaryTerm {
        id: r.get(0)?,
        world_id: r.get(1)?,
        term: r.get(2)?,
        definition: r.get(3)?,
        ignore_spellcheck: r.get::<_, i64>(4)? != 0,
        protect_from_autocorrect: r.get::<_, i64>(5)? != 0,
        created_at: r.get(6)?,
    })
}

fn clean_term(term: &str) -> DbResult<String> {
    let t = term.trim();
    if t.is_empty() {
        return Err(DbError::Invalid("Term cannot be empty.".into()));
    }
    if t.chars().count() > 200 {
        return Err(DbError::Invalid("Term is too long (200 characters at most).".into()));
    }
    Ok(t.to_string())
}

fn clean_definition(d: Option<String>) -> Option<String> {
    d.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Case-insensitive duplicate check within the world (SQLite's UNIQUE is case-sensitive).
fn ensure_unique(conn: &Connection, world_id: &str, term: &str, except_id: Option<&str>) -> DbResult<()> {
    let lower = term.to_lowercase();
    let mut st = conn.prepare("SELECT id, term FROM glossary_terms WHERE world_id=?1")?;
    let rows = st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for r in rows {
        let (id, existing) = r?;
        if Some(id.as_str()) != except_id && existing.to_lowercase() == lower {
            return Err(DbError::Invalid(format!(
                "The glossary already has \"{existing}\". Terms are compared ignoring capitalization."
            )));
        }
    }
    Ok(())
}

pub fn create_glossary_term(conn: &Connection, world_id: &str, input: GlossaryInput) -> DbResult<GlossaryTerm> {
    let term = clean_term(&input.term)?;
    let exists: i64 = conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    if exists == 0 {
        return Err(DbError::NotFound(format!("world {world_id}")));
    }
    ensure_unique(conn, world_id, &term, None)?;
    let id = new_id();
    conn.execute(
        "INSERT INTO glossary_terms (id, world_id, term, definition, ignore_spellcheck, protect_from_autocorrect, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![
            id,
            world_id,
            term,
            clean_definition(input.definition),
            input.ignore_spellcheck.unwrap_or(true) as i64,
            input.protect_from_autocorrect.unwrap_or(true) as i64,
            now()
        ],
    )?;
    get_glossary_term(conn, &id)
}

pub fn get_glossary_term(conn: &Connection, id: &str) -> DbResult<GlossaryTerm> {
    conn.query_row(&format!("SELECT {COLS} FROM glossary_terms WHERE id=?1"), [id], row)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("glossary term {id}")))
}

/// Sorted by term, ignoring case.
pub fn list_glossary(conn: &Connection, world_id: &str) -> DbResult<Vec<GlossaryTerm>> {
    let mut st = conn.prepare(&format!(
        "SELECT {COLS} FROM glossary_terms WHERE world_id=?1 ORDER BY term COLLATE NOCASE, term"
    ))?;
    let rows = st.query_map([world_id], row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn update_glossary_term(conn: &Connection, id: &str, u: GlossaryUpdate) -> DbResult<GlossaryTerm> {
    let cur = get_glossary_term(conn, id)?;
    let term = match u.term {
        Some(t) => clean_term(&t)?,
        None => cur.term.clone(),
    };
    if term != cur.term {
        ensure_unique(conn, &cur.world_id, &term, Some(id))?;
    }
    let definition = match u.definition {
        Some(d) => clean_definition(d),
        None => cur.definition.clone(),
    };
    conn.execute(
        "UPDATE glossary_terms SET term=?1, definition=?2, ignore_spellcheck=?3, protect_from_autocorrect=?4 WHERE id=?5",
        params![
            term,
            definition,
            u.ignore_spellcheck.unwrap_or(cur.ignore_spellcheck) as i64,
            u.protect_from_autocorrect.unwrap_or(cur.protect_from_autocorrect) as i64,
            id
        ],
    )?;
    get_glossary_term(conn, id)
}

pub fn delete_glossary_term(conn: &Connection, id: &str) -> DbResult<()> {
    let n = conn.execute("DELETE FROM glossary_terms WHERE id=?1", [id])?;
    if n == 0 {
        return Err(DbError::NotFound(format!("glossary term {id}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::ensure_default_book;
    use crate::db::open_in_memory;

    fn setup() -> (Connection, String) {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        (conn, b.world_id)
    }
    fn input(term: &str) -> GlossaryInput {
        GlossaryInput { term: term.into(), ..Default::default() }
    }

    #[test]
    fn crud_round_trip_with_defaults() {
        let (c, w) = setup();
        let t = create_glossary_term(&c, &w, GlossaryInput { definition: Some("  a ferry  ".into()), ..input("  Zhar'ok ") }).unwrap();
        assert_eq!((t.term.as_str(), t.definition.as_deref()), ("Zhar'ok", Some("a ferry")));
        assert!(t.ignore_spellcheck && t.protect_from_autocorrect);
        let u = update_glossary_term(
            &c,
            &t.id,
            GlossaryUpdate { definition: Some(None), ignore_spellcheck: Some(false), term: Some("Zharok".into()), ..Default::default() },
        )
        .unwrap();
        assert_eq!((u.term.as_str(), u.definition, u.ignore_spellcheck, u.protect_from_autocorrect), ("Zharok", None, false, true));
        create_glossary_term(&c, &w, input("alpha")).unwrap();
        let names: Vec<_> = list_glossary(&c, &w).unwrap().into_iter().map(|t| t.term).collect();
        assert_eq!(names, ["alpha", "Zharok"]);
        delete_glossary_term(&c, &t.id).unwrap();
        assert_eq!(list_glossary(&c, &w).unwrap().len(), 1);
        assert!(matches!(delete_glossary_term(&c, &t.id), Err(DbError::NotFound(_))));
    }

    #[test]
    fn duplicates_are_rejected_ignoring_case() {
        let (c, w) = setup();
        let a = create_glossary_term(&c, &w, input("Al-Mira")).unwrap();
        let err = create_glossary_term(&c, &w, input("al-mira")).unwrap_err().to_string();
        assert!(err.contains("already has \"Al-Mira\""), "{err}");
        let b = create_glossary_term(&c, &w, input("Other")).unwrap();
        assert!(update_glossary_term(&c, &b.id, GlossaryUpdate { term: Some("AL-MIRA".into()), ..Default::default() }).is_err());
        // changing only the capitalization of a term's own spelling is fine
        update_glossary_term(&c, &a.id, GlossaryUpdate { term: Some("AL-MIRA".into()), ..Default::default() }).unwrap();
    }

    #[test]
    fn validates_input_and_world() {
        let (c, w) = setup();
        assert!(create_glossary_term(&c, &w, input("   ")).is_err());
        assert!(matches!(create_glossary_term(&c, "nope", input("x")), Err(DbError::NotFound(_))));
        // the same term may exist in another world
        c.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
        create_glossary_term(&c, &w, input("Mira")).unwrap();
        create_glossary_term(&c, "w2", input("Mira")).unwrap();
    }
}
