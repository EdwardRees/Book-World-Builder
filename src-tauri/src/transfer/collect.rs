//! Reading the rows of one world (or one book of it) out of the live database, generically: every column of every
//! owned table, as JSON. The result is what goes into an export file and what a content fingerprint is taken over.

use super::scope::{BOOK_OWNED, OWNED};
use crate::db::{DbError, DbResult};
use rusqlite::{types::ValueRef, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub type Row = Map<String, Value>;

/// What an export covers. A series is a world with `is_series` set, so it is a `World` scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Scope {
    World { world_id: String },
    Book { world_id: String, book_id: String },
}

/// Rows by table name. Tables with no rows are left out; binary data (`asset_blobs`) is never in here, images travel
/// as separate files.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Collected {
    pub tables: BTreeMap<String, Vec<Row>>,
}

/// Tables a book file pulls in when something it already holds refers to them.
const PULLED: &[&str] = &["entries", "entry_groups", "entry_templates", "assets"];
/// Tables whose rows hang off entries: a book file takes the ones whose entries it holds.
const ENTRY_CHILDREN: &[&str] =
    &["aliases", "entry_tags", "entry_links", "slug_redirects", "family_links", "memberships", "partnerships", "sibling_links", "relationships", "facts", "fact_knowledge"];

fn invalid(m: impl Into<String>) -> DbError {
    DbError::Invalid(m.into())
}

fn json_value(v: ValueRef) -> DbResult<Value> {
    Ok(match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => Value::from(i),
        ValueRef::Real(f) => serde_json::Number::from_f64(f).map(Value::Number).ok_or_else(|| invalid("A number in the data cannot be written to a file."))?,
        ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(_) => return Err(invalid("The data holds a binary column that cannot be written to a file.")),
    })
}

fn read_rows(conn: &Connection, table: &str, where_sql: &str, args: &[&str]) -> DbResult<Vec<Row>> {
    let mut st = conn.prepare(&format!("SELECT * FROM {table} WHERE {where_sql}"))?;
    let names: Vec<String> = st.column_names().into_iter().map(|s| s.to_string()).collect();
    let mut rows = st.query(rusqlite::params_from_iter(args.iter()))?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let mut m = Map::new();
        for (i, n) in names.iter().enumerate() {
            m.insert(n.clone(), json_value(r.get_ref(i)?)?);
        }
        out.push(m);
    }
    Ok(out)
}

pub(crate) struct Fk {
    pub(crate) col: String,
    pub(crate) parent: String,
    pub(crate) to: String,
    pub(crate) set_null: bool,
}

pub(crate) fn foreign_keys(conn: &Connection, table: &str) -> DbResult<Vec<Fk>> {
    let rows = conn
        .prepare("SELECT \"from\", \"table\", COALESCE(\"to\", 'id'), \"on_delete\" FROM pragma_foreign_key_list(?1)")?
        .query_map([table], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows.into_iter().map(|(col, parent, to, on)| Fk { col, parent, to, set_null: on.eq_ignore_ascii_case("SET NULL") }).collect())
}

fn keys_of(c: &Collected, table: &str, col: &str) -> BTreeSet<String> {
    c.tables.get(table).map(|rows| rows.iter().filter_map(|r| r.get(col).and_then(|v| v.as_str()).map(String::from)).collect()).unwrap_or_default()
}

pub fn collect(conn: &Connection, scope: &Scope) -> DbResult<Collected> {
    let mut c = match scope {
        Scope::World { world_id } => collect_world(conn, world_id)?,
        Scope::Book { world_id, book_id } => collect_book(conn, world_id, book_id)?,
    };
    c.tables.retain(|_, rows| !rows.is_empty());
    for rows in c.tables.values_mut() {
        rows.sort_by_cached_key(canonical);
    }
    Ok(c)
}

fn world_exists(conn: &Connection, world_id: &str) -> DbResult<()> {
    let n: i64 = conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    if n == 0 {
        return Err(DbError::NotFound(format!("world {world_id}")));
    }
    Ok(())
}

fn collect_world(conn: &Connection, world_id: &str) -> DbResult<Collected> {
    world_exists(conn, world_id)?;
    let mut c = Collected::default();
    for o in OWNED.iter().filter(|o| o.table != "asset_blobs") {
        c.tables.insert(o.table.to_string(), read_rows(conn, o.table, o.world_where, &[world_id])?);
    }
    Ok(c)
}

fn collect_book(conn: &Connection, world_id: &str, book_id: &str) -> DbResult<Collected> {
    world_exists(conn, world_id)?;
    let in_world: Option<i64> = conn.query_row("SELECT 1 FROM books WHERE id=?1 AND world_id=?2", [book_id, world_id], |r| r.get(0)).optional()?;
    if in_world.is_none() {
        return Err(DbError::NotFound(format!("book {book_id} in this world")));
    }
    let mut c = Collected::default();
    c.tables.insert("worlds".into(), read_rows(conn, "worlds", "id = ?1", &[world_id])?);
    for (table, wh) in BOOK_OWNED {
        c.tables.insert(table.to_string(), read_rows(conn, table, wh, &[book_id])?);
    }
    pull_referenced(conn, &mut c, world_id, PULLED)?;
    // Rows that hang off the entries now held (all of the world's, then cut back to the ones whose entries are here).
    for t in ENTRY_CHILDREN {
        let o = OWNED.iter().find(|o| o.table == *t).expect("an entry child is an owned table");
        c.tables.insert(t.to_string(), read_rows(conn, o.table, o.world_where, &[world_id])?);
    }
    // A fact is about one entry: no entry here, no fact (it must not be kept with its link merely cleared).
    let held = keys_of(&c, "entries", "id");
    if let Some(facts) = c.tables.get_mut("facts") {
        facts.retain(|f| f.get("about_entry_id").and_then(|v| v.as_str()).is_some_and(|e| held.contains(e)));
    }
    prune(conn, &mut c, Some(&["entries", "facts"]))?;
    pull_referenced(conn, &mut c, world_id, &["tags"])?;
    prune(conn, &mut c, None)?;
    Ok(c)
}

/// Adds the rows of `tables` that rows already collected refer to (and, for entries, the rows those refer to in turn).
fn pull_referenced(conn: &Connection, c: &mut Collected, world_id: &str, tables: &[&str]) -> DbResult<()> {
    loop {
        let mut wanted: Vec<(String, String, String)> = Vec::new(); // (parent table, key column, value)
        for (table, rows) in &c.tables {
            for fk in foreign_keys(conn, table)? {
                if !tables.contains(&fk.parent.as_str()) {
                    continue;
                }
                let have = keys_of(c, &fk.parent, &fk.to);
                for r in rows {
                    if let Some(v) = r.get(&fk.col).and_then(|v| v.as_str()) {
                        if !have.contains(v) {
                            wanted.push((fk.parent.clone(), fk.to.clone(), v.to_string()));
                        }
                    }
                }
            }
        }
        wanted.sort();
        wanted.dedup();
        let mut added = false;
        for (parent, key, value) in wanted {
            let rows = read_rows(conn, &parent, &format!("{key} = ?1 AND world_id = ?2"), &[&value, world_id])?;
            added |= !rows.is_empty();
            c.tables.entry(parent).or_default().extend(rows);
        }
        if !added {
            return Ok(());
        }
    }
}

/// Makes the collected rows stand on their own: a reference to a row that is not here is cleared when the schema says
/// SET NULL, and the referring row is dropped otherwise (CASCADE). Repeats until nothing changes. With `only_parents`
/// just references into those tables are looked at.
fn prune(conn: &Connection, c: &mut Collected, only_parents: Option<&[&str]>) -> DbResult<()> {
    let names: Vec<String> = c.tables.keys().cloned().collect();
    loop {
        let mut changed = false;
        for table in &names {
            for fk in foreign_keys(conn, table)? {
                if only_parents.is_some_and(|p| !p.contains(&fk.parent.as_str())) {
                    continue;
                }
                let have = keys_of(c, &fk.parent, &fk.to);
                let Some(rows) = c.tables.get_mut(table) else { continue };
                let dangling = |r: &Row| r.get(&fk.col).and_then(|v| v.as_str()).is_some_and(|v| !have.contains(v));
                if fk.set_null {
                    for r in rows.iter_mut().filter(|r| dangling(r)) {
                        r.insert(fk.col.clone(), Value::Null);
                        changed = true;
                    }
                } else {
                    let before = rows.len();
                    rows.retain(|r| !dangling(r));
                    changed |= rows.len() != before;
                }
            }
        }
        if !changed {
            return Ok(());
        }
    }
}

fn canonical(r: &Row) -> String {
    let sorted: BTreeMap<&String, &Value> = r.iter().collect();
    serde_json::to_string(&sorted).unwrap_or_default()
}

/// A hash of the collected content (not of how it is ordered), the same on any computer for the same data.
pub fn fingerprint(c: &Collected) -> String {
    let mut h = Sha256::new();
    for (table, rows) in &c.tables {
        h.update(format!("\u{0}table {table}\n").as_bytes());
        let mut lines: Vec<String> = rows.iter().map(canonical).collect();
        lines.sort();
        for l in lines {
            h.update(l.as_bytes());
            h.update(b"\n");
        }
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The newest `updated_at` among the collected rows that have one.
pub fn last_change(c: &Collected) -> Option<String> {
    c.tables.values().flatten().filter_map(|r| r.get("updated_at").and_then(|v| v.as_str())).max().map(String::from)
}
