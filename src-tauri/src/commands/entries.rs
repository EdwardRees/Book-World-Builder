use super::books::STORY_ORDER;
use super::chapters::double_option;
use super::links;
use crate::db::{new_id, now, DbError, DbResult};
use super::chapters::extract_plain_text;
use crate::mentions;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

pub const ENTRY_TYPES: &[&str] =
    &["character", "faction", "family", "place", "item", "event", "concept", "system", "other"];
const ALIAS_KINDS: &[&str] = &["primary", "alias", "nickname", "title", "former"];

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct AliasCollision {
    pub entry_id: String,
    pub entry_name: String,
    pub alias_id: String,
    pub alias: String,
    /// Whether the other entry's alias is already marked ambiguous.
    pub ambiguous: bool,
}

#[derive(Debug, Serialize, Clone)]
pub struct Alias {
    pub id: String,
    pub entry_id: String,
    pub alias: String,
    pub kind: String,
    pub case_sensitive: bool,
    pub ambiguous: bool,
    /// Other entries in the world with the same alias (case-insensitive).
    pub collisions: Vec<AliasCollision>,
}

#[derive(Debug, Serialize, Clone)]
pub struct EntrySummary {
    pub id: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    pub name: String,
    pub slug: String,
    pub subtype: Option<String>,
    pub summary: Option<String>,
    pub parent_id: Option<String>,
    /// Writer-chosen position within its type; None until the writer orders that type.
    pub sort_order: Option<i64>,
    /// The writer's own group within the type (see `entry_groups`); None when ungrouped.
    pub group_id: Option<String>,
    /// Number of this entry's aliases that collide with another entry's.
    pub collision_count: i64,
}

#[derive(Debug, Serialize, Clone)]
pub struct Entry {
    #[serde(flatten)]
    pub summary: EntrySummary,
    pub world_id: String,
    /// Infobox fields (JSON object).
    pub fields: Value,
    /// TipTap JSON, serialized.
    pub body: String,
    pub notes: String,
    pub aliases: Vec<Alias>,
    /// Profile image (an asset id), if any.
    pub profile_asset_id: Option<String>,
    /// The infobox template: an author template id (`entry_templates.id`), a built-in `builtin:<name>`
    /// reference, or none (the default for the entry's type and subtype applies).
    pub template_ref: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct EntryUpdate {
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub entry_type: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub subtype: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub summary: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub parent_id: Option<Option<String>>,
    pub fields: Option<Value>,
    pub body: Option<String>,
    pub notes: Option<String>,
    /// An image asset in the same world; null removes the profile image.
    #[serde(default, deserialize_with = "double_option")]
    pub profile_asset_id: Option<Option<String>>,
    /// `builtin:<name>`, an author template id in the same world, or null for the default.
    #[serde(default, deserialize_with = "double_option")]
    pub template_ref: Option<Option<String>>,
}

#[derive(Debug, Deserialize, Default)]
pub struct AliasUpdate {
    pub alias: Option<String>,
    pub kind: Option<String>,
    pub case_sensitive: Option<bool>,
    pub ambiguous: Option<bool>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Appearance {
    pub chapter_id: String,
    pub book_id: String,
    pub book_title: String,
    pub kind: String,
    pub number_label: Option<String>,
    pub title: String,
    pub position: i64,
    pub mention_count: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct ChapterEntryMention {
    pub entry_id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    pub slug: String,
    pub mention_count: i64,
    pub first_offset: Option<i64>,
}

// ---------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------

/// `builtin:` followed by 1-40 lowercase letters, digits, `_` or `-`.
pub fn valid_builtin_ref(r: &str) -> bool {
    r.strip_prefix("builtin:")
        .is_some_and(|n| !n.is_empty() && n.len() <= 40 && n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-'))
}

/// Derived plain text of a stored body (what full-text search indexes). Never fails: unparsable bodies give "".
pub fn body_plain_text(body: &str) -> String {
    serde_json::from_str::<Value>(body).map(|d| extract_plain_text(&d)).unwrap_or_default()
}

pub const MAX_LIST_ITEMS: usize = 50;
pub const MAX_LIST_TEXT: usize = 200;
pub const MAX_LIST_NOTE: usize = 500;

/// A "list" field value is an array of `{text, note?}` objects. Any array that holds an object must be a valid
/// list (other JSON is left alone, as before): at most 50 items, each with non-blank `text` (200 characters) and
/// an optional `note` (500).
fn validate_fields(fields: &Value) -> DbResult<()> {
    let o = fields.as_object().ok_or_else(|| DbError::Invalid("fields must be a JSON object".into()))?;
    for (key, v) in o {
        let Some(items) = v.as_array().filter(|a| a.iter().any(Value::is_object)) else { continue };
        let bad = |m: String| DbError::Invalid(format!("List '{key}': {m}"));
        if items.len() > MAX_LIST_ITEMS {
            return Err(bad(format!("at most {MAX_LIST_ITEMS} items")));
        }
        for (i, it) in items.iter().enumerate() {
            let n = i + 1;
            let obj = it.as_object().ok_or_else(|| bad(format!("item {n} must be an object with text")))?;
            if let Some(k) = obj.keys().find(|k| *k != "text" && *k != "note") {
                return Err(bad(format!("item {n} has an unknown property '{k}'")));
            }
            let text = obj.get("text").and_then(Value::as_str).map(str::trim).unwrap_or("");
            if text.is_empty() {
                return Err(bad(format!("item {n} needs some text")));
            }
            if text.chars().count() > MAX_LIST_TEXT {
                return Err(bad(format!("item {n} is too long (max {MAX_LIST_TEXT} characters)")));
            }
            match obj.get("note") {
                None | Some(Value::Null) => {}
                Some(Value::String(note)) if note.chars().count() <= MAX_LIST_NOTE => {}
                Some(Value::String(_)) => return Err(bad(format!("item {n}'s note is too long (max {MAX_LIST_NOTE} characters)"))),
                Some(_) => return Err(bad(format!("item {n}'s note must be text"))),
            }
        }
    }
    Ok(())
}

/// The text of list-field items (`text` and `note`), one per line, so full-text search finds them.
pub fn fields_search_text(fields: &Value) -> String {
    let mut out: Vec<&str> = Vec::new();
    for v in fields.as_object().into_iter().flat_map(|o| o.values()) {
        for it in v.as_array().into_iter().flatten() {
            for k in ["text", "note"] {
                if let Some(t) = it.get(k).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()) {
                    out.push(t);
                }
            }
        }
    }
    out.join("\n")
}

/// What `entries.body_text` (and so the search index) holds: the body's plain text plus list-field items.
fn index_text(body: &str, fields: &Value, states: &str) -> String {
    [body_plain_text(body), fields_search_text(fields), states.to_string()]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Recomputes `body_text` (and so the search index, through its trigger) from the entry's body, list fields and
/// per-book states. Called when a state changes.
pub(crate) fn reindex_entry(conn: &Connection, id: &str) -> DbResult<()> {
    let (body, fields): (String, String) = conn.query_row("SELECT body, fields FROM entries WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let fields: Value = serde_json::from_str(&fields).unwrap_or(Value::Null);
    let text = index_text(&body, &fields, &super::book_states::states_search_text(conn, id)?);
    conn.execute("UPDATE entries SET body_text=?1 WHERE id=?2 AND body_text<>?1", params![text, id])?;
    Ok(())
}

/// Everything derived from names, aliases and the set of entries: mentions in chapters and wiki links.
/// Call inside the changing transaction.
fn world_changed(conn: &Connection, world_id: &str) -> DbResult<()> {
    mentions::rescan_world(conn, world_id)?;
    links::rebuild_world_links(conn, world_id)
}

/// Resolves a `template_ref` into the (template_id, builtin_template) column pair.
fn template_columns(conn: &Connection, world_id: &str, r: Option<&str>) -> DbResult<(Option<String>, Option<String>)> {
    match r {
        None => Ok((None, None)),
        Some(r) if r.starts_with("builtin:") => {
            if valid_builtin_ref(r) {
                Ok((None, Some(r.to_string())))
            } else {
                Err(DbError::Invalid(format!("'{r}' is not a valid built-in template reference")))
            }
        }
        Some(id) => {
            let ok: i64 =
                conn.query_row("SELECT count(*) FROM entry_templates WHERE id=?1 AND world_id=?2", params![id, world_id], |r| r.get(0))?;
            if ok == 0 {
                return Err(DbError::Invalid("That template isn't available in this world.".into()));
            }
            Ok((Some(id.to_string()), None))
        }
    }
}

pub(super) fn check_type(t: &str) -> DbResult<()> {
    if ENTRY_TYPES.contains(&t) { Ok(()) } else { Err(DbError::Invalid(format!("unknown entry type '{t}'"))) }
}

fn check_alias_kind(k: &str) -> DbResult<()> {
    if ALIAS_KINDS.contains(&k) { Ok(()) } else { Err(DbError::Invalid(format!("unknown alias kind '{k}'"))) }
}

fn clean_name(s: &str, what: &str) -> DbResult<String> {
    let t = s.trim();
    if t.is_empty() {
        return Err(DbError::Invalid(format!("{what} can't be empty")));
    }
    Ok(t.to_string())
}

fn clean_opt(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in name.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
            dash = false;
        } else if !out.is_empty() && !dash && !matches!(c, '\'' | '\u{2019}') {
            out.push('-');
            dash = true;
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "entry".to_string() } else { out }
}

/// A slug is taken if another entry uses it, or another entry once did.
fn slug_taken(conn: &Connection, world_id: &str, slug: &str, exclude: Option<&str>) -> DbResult<bool> {
    let ex = exclude.unwrap_or("");
    let a: i64 = conn.query_row(
        "SELECT count(*) FROM entries WHERE world_id=?1 AND slug=?2 AND id<>?3",
        params![world_id, slug, ex],
        |r| r.get(0),
    )?;
    let b: i64 = conn.query_row(
        "SELECT count(*) FROM slug_redirects WHERE world_id=?1 AND old_slug=?2 AND entry_id<>?3",
        params![world_id, slug, ex],
        |r| r.get(0),
    )?;
    Ok(a + b > 0)
}

pub fn unique_slug(conn: &Connection, world_id: &str, name: &str, exclude: Option<&str>) -> DbResult<String> {
    let base = slugify(name);
    let mut candidate = base.clone();
    let mut n = 2;
    while slug_taken(conn, world_id, &candidate, exclude)? {
        candidate = format!("{base}-{n}");
        n += 1;
    }
    Ok(candidate)
}

fn entry_world(conn: &Connection, entry_id: &str) -> DbResult<String> {
    conn.query_row("SELECT world_id FROM entries WHERE id=?1", [entry_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("entry {entry_id}")))
}

fn validate_doc_string(s: &str, what: &str) -> DbResult<()> {
    let v: Value = serde_json::from_str(s)?;
    let ok = v.as_object().is_some_and(|o| o.is_empty()) || v.get("type").and_then(Value::as_str) == Some("doc");
    if ok { Ok(()) } else { Err(DbError::Invalid(format!("{what} must be a TipTap 'doc' node"))) }
}

fn check_parent(conn: &Connection, id: &str, world_id: &str, parent: &str) -> DbResult<()> {
    if parent == id {
        return Err(DbError::Invalid("An entry can't be its own parent.".into()));
    }
    let pw = entry_world(conn, parent)?;
    if pw != world_id {
        return Err(DbError::Invalid("Parent must be in the same world.".into()));
    }
    let mut cur = parent.to_string();
    for _ in 0..10_000 {
        let next: Option<String> =
            conn.query_row("SELECT parent_id FROM entries WHERE id=?1", [&cur], |r| r.get(0)).optional()?.flatten();
        match next {
            Some(n) if n == id => {
                return Err(DbError::Invalid("That would make the hierarchy a loop.".into()));
            }
            Some(n) => cur = n,
            None => return Ok(()),
        }
    }
    Err(DbError::Invalid("Parent chain is too deep.".into()))
}

pub(crate) struct AliasRow {
    pub(crate) id: String,
    pub(crate) entry_id: String,
    pub(crate) entry_name: String,
    pub(crate) alias: String,
    pub(crate) kind: String,
    pub(crate) case_sensitive: bool,
    pub(crate) ambiguous: bool,
}

pub(crate) fn world_alias_rows(conn: &Connection, world_id: &str) -> DbResult<Vec<AliasRow>> {
    let mut st = conn.prepare(
        "SELECT a.id, a.entry_id, e.name, a.alias, a.kind, a.case_sensitive, a.ambiguous
         FROM aliases a JOIN entries e ON e.id = a.entry_id WHERE e.world_id = ?1
         ORDER BY (a.kind='primary') DESC, a.alias COLLATE NOCASE",
    )?;
    let rows = st.query_map([world_id], |r| {
        Ok(AliasRow {
            id: r.get(0)?,
            entry_id: r.get(1)?,
            entry_name: r.get(2)?,
            alias: r.get(3)?,
            kind: r.get(4)?,
            case_sensitive: r.get::<_, i64>(5)? != 0,
            ambiguous: r.get::<_, i64>(6)? != 0,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// lowercased alias -> every alias row in the world with that text
pub(crate) fn collision_index(rows: &[AliasRow]) -> HashMap<String, Vec<&AliasRow>> {
    let mut m: HashMap<String, Vec<&AliasRow>> = HashMap::new();
    for r in rows {
        m.entry(r.alias.trim().to_lowercase()).or_default().push(r);
    }
    m
}

fn collisions_for(idx: &HashMap<String, Vec<&AliasRow>>, a: &AliasRow) -> Vec<AliasCollision> {
    idx.get(&a.alias.trim().to_lowercase())
        .map(|v| {
            v.iter()
                .filter(|o| o.entry_id != a.entry_id)
                .map(|o| AliasCollision {
                    entry_id: o.entry_id.clone(),
                    entry_name: o.entry_name.clone(),
                    alias_id: o.id.clone(),
                    alias: o.alias.clone(),
                    ambiguous: o.ambiguous,
                })
                .collect()
        })
        .unwrap_or_default()
}

const SUMMARY_COLS: &str = "id, type, name, slug, subtype, summary, parent_id, sort_order, group_id";

fn row_summary(r: &rusqlite::Row) -> rusqlite::Result<EntrySummary> {
    Ok(EntrySummary {
        id: r.get(0)?,
        entry_type: r.get(1)?,
        name: r.get(2)?,
        slug: r.get(3)?,
        subtype: r.get(4)?,
        summary: r.get(5)?,
        parent_id: r.get(6)?,
        sort_order: r.get(7)?,
        group_id: r.get(8)?,
        collision_count: 0,
    })
}

// ---------------------------------------------------------------
// Entries
// ---------------------------------------------------------------

pub fn create_entry(conn: &Connection, world_id: &str, entry_type: &str, name: &str) -> DbResult<Entry> {
    check_type(entry_type)?;
    let name = clean_name(name, "Name")?;
    let exists: i64 = conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    if exists == 0 {
        return Err(DbError::NotFound(format!("world {world_id}")));
    }
    let tx = conn.unchecked_transaction()?;
    let (id, ts) = (new_id(), now());
    let slug = unique_slug(&tx, world_id, &name, None)?;
    // In a type the writer has ordered, a new entry goes last; in an untouched one it stays unplaced.
    let last: Option<i64> = tx.query_row("SELECT max(sort_order) FROM entries WHERE world_id=?1 AND type=?2", params![world_id, entry_type], |r| r.get(0))?;
    tx.execute(
        "INSERT INTO entries (id, world_id, type, name, slug, created_at, updated_at, sort_order) VALUES (?1,?2,?3,?4,?5,?6,?6,?7)",
        params![id, world_id, entry_type, name, slug, ts, last.map(|m| m + 1)],
    )?;
    tx.execute(
        "INSERT INTO aliases (id, entry_id, alias, kind) VALUES (?1,?2,?3,'primary')",
        params![new_id(), id, name],
    )?;
    world_changed(&tx, world_id)?;
    tx.commit()?;
    get_entry(conn, &id)
}

pub fn get_entry(conn: &Connection, id: &str) -> DbResult<Entry> {
    let (mut summary, world_id, fields, body, notes, updated_at, profile_asset_id, template_ref) = conn
        .query_row(
            &format!(
                "SELECT {SUMMARY_COLS}, world_id, fields, body, notes, updated_at, profile_asset_id,
                        COALESCE(template_id, builtin_template) FROM entries WHERE id=?1"
            ),
            [id],
            |r| Ok((row_summary(r)?, r.get::<_, String>(9)?, r.get::<_, String>(10)?, r.get(11)?, r.get(12)?, r.get(13)?, r.get(14)?, r.get(15)?)),
        )
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("entry {id}")))?;
    let rows = world_alias_rows(conn, &world_id)?;
    let idx = collision_index(&rows);
    let aliases: Vec<Alias> = rows
        .iter()
        .filter(|a| a.entry_id == id)
        .map(|a| Alias {
            id: a.id.clone(),
            entry_id: a.entry_id.clone(),
            alias: a.alias.clone(),
            kind: a.kind.clone(),
            case_sensitive: a.case_sensitive,
            ambiguous: a.ambiguous,
            collisions: collisions_for(&idx, a),
        })
        .collect();
    summary.collision_count = aliases.iter().filter(|a| !a.collisions.is_empty()).count() as i64;
    let fields = serde_json::from_str(&fields).unwrap_or(Value::Object(Default::default()));
    Ok(Entry { summary, world_id, fields, body, notes, aliases, profile_asset_id, template_ref, updated_at })
}

/// Summary rows only, alphabetical for every caller. Each summary carries its `sort_order`; the World page applies the
/// writer's own order itself (`groupEntries`).
pub fn list_entries(conn: &Connection, world_id: &str, entry_type: Option<&str>) -> DbResult<Vec<EntrySummary>> {
    summaries(conn, world_id, entry_type, "name COLLATE NOCASE, id")
}

fn summaries(conn: &Connection, world_id: &str, entry_type: Option<&str>, order_by: &str) -> DbResult<Vec<EntrySummary>> {
    if let Some(t) = entry_type {
        check_type(t)?;
    }
    let mut st = conn.prepare(&format!(
        "SELECT {SUMMARY_COLS} FROM entries WHERE world_id=?1 AND (?2 IS NULL OR type=?2) ORDER BY {order_by}"
    ))?;
    let mut out: Vec<EntrySummary> = st.query_map(params![world_id, entry_type], row_summary)?.collect::<Result<_, _>>()?;
    let rows = world_alias_rows(conn, world_id)?;
    let idx = collision_index(&rows);
    let mut per_entry: HashMap<&str, i64> = HashMap::new();
    for a in &rows {
        if idx.get(&a.alias.trim().to_lowercase()).is_some_and(|v| v.iter().any(|o| o.entry_id != a.entry_id)) {
            *per_entry.entry(a.entry_id.as_str()).or_insert(0) += 1;
        }
    }
    for e in &mut out {
        e.collision_count = per_entry.get(e.id.as_str()).copied().unwrap_or(0);
    }
    Ok(out)
}

/// Places the entries of one type in the given order (positions 1..n), in one transaction. The list must hold every
/// entry of that type in the world exactly once.
pub fn reorder_entries(conn: &Connection, world_id: &str, entry_type: &str, ordered_ids: &[String]) -> DbResult<Vec<EntrySummary>> {
    check_type(entry_type)?;
    let mut a: Vec<String> = conn
        .prepare("SELECT id FROM entries WHERE world_id=?1 AND type=?2")?
        .query_map(params![world_id, entry_type], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut b: Vec<String> = ordered_ids.to_vec();
    a.sort_unstable();
    b.sort_unstable();
    if a != b {
        return Err(DbError::Invalid("reorder list must contain every entry of that type exactly once".into()));
    }
    let tx = conn.unchecked_transaction()?;
    for (i, id) in ordered_ids.iter().enumerate() {
        tx.execute("UPDATE entries SET sort_order=?1 WHERE id=?2", params![(i + 1) as i64, id])?;
    }
    tx.commit()?;
    summaries(conn, world_id, Some(entry_type), "(sort_order IS NULL), sort_order, name COLLATE NOCASE, id")
}

/// Forgets the writer's order for one type, so it lists alphabetically again.
pub fn clear_entry_order(conn: &Connection, world_id: &str, entry_type: &str) -> DbResult<Vec<EntrySummary>> {
    check_type(entry_type)?;
    conn.execute("UPDATE entries SET sort_order=NULL WHERE world_id=?1 AND type=?2", params![world_id, entry_type])?;
    list_entries(conn, world_id, Some(entry_type))
}

/// Updates an entry. Keys of `fields` that start with `_` are reserved (structured life dates) and belong to
/// `timeline::set_life_dates`: incoming values are still validated, but the stored ones always win (a missing one is
/// kept, a stale or different one is ignored), so a save made from stale form data can neither drop nor revert them.
pub fn update_entry(conn: &Connection, id: &str, u: EntryUpdate) -> DbResult<Entry> {
    update_entry_impl(conn, id, u, true)
}

pub(crate) fn update_entry_impl(conn: &Connection, id: &str, u: EntryUpdate, keep_reserved: bool) -> DbResult<Entry> {
    let cur = get_entry(conn, id)?;
    let world_id = cur.world_id.clone();
    let tx = conn.unchecked_transaction()?;

    let name = match &u.name {
        Some(n) => clean_name(n, "Name")?,
        None => cur.summary.name.clone(),
    };
    let renamed = name != cur.summary.name;
    let mut slug = cur.summary.slug.clone();
    if renamed {
        let new_slug = unique_slug(&tx, &world_id, &name, Some(id))?;
        if new_slug != slug {
            tx.execute(
                "INSERT OR REPLACE INTO slug_redirects (world_id, old_slug, entry_id) VALUES (?1,?2,?3)",
                params![world_id, slug, id],
            )?;
            // a live slug always wins over a redirect of our own
            tx.execute("DELETE FROM slug_redirects WHERE world_id=?1 AND old_slug=?2", params![world_id, new_slug])?;
            slug = new_slug;
        }
        // keep the primary alias in step with the name
        tx.execute("DELETE FROM aliases WHERE entry_id=?1 AND alias=?2 AND kind<>'primary'", params![id, name])?;
        let n = tx.execute("UPDATE aliases SET alias=?1 WHERE entry_id=?2 AND kind='primary'", params![name, id])?;
        if n == 0 {
            tx.execute("INSERT INTO aliases (id, entry_id, alias, kind) VALUES (?1,?2,?3,'primary')", params![new_id(), id, name])?;
        }
    }
    let entry_type = match &u.entry_type {
        Some(t) => {
            check_type(t)?;
            t.clone()
        }
        None => cur.summary.entry_type.clone(),
    };
    let subtype = match u.subtype {
        Some(v) => clean_opt(v),
        None => cur.summary.subtype.clone(),
    };
    let summary = match u.summary {
        Some(v) => clean_opt(v),
        None => cur.summary.summary.clone(),
    };
    let parent_id = match u.parent_id {
        Some(Some(p)) => {
            check_parent(&tx, id, &world_id, &p)?;
            // Containment is place-in-place: a place can only sit inside another place.
            if entry_type == "place" {
                let parent_type: String = tx.query_row("SELECT type FROM entries WHERE id=?1", [&p], |r| r.get(0))?;
                if parent_type != "place" {
                    return Err(DbError::Invalid("A place can only be inside another place (a region, a kingdom, a continent...).".into()));
                }
            }
            Some(p)
        }
        Some(None) => None,
        None => cur.summary.parent_id.clone(),
    };
    let fields = match u.fields {
        Some(f) => {
            validate_fields(&f)?;
            super::timeline::validate_life_fields(&tx, &world_id, &f)?;
            let mut f = f;
            if keep_reserved {
                if let Some(new) = f.as_object_mut() {
                    // The stored reserved keys are authoritative: an incoming value (stale or not) is dropped.
                    new.retain(|k, _| !k.starts_with('_'));
                    if let Some(old) = cur.fields.as_object() {
                        for (k, v) in old.iter().filter(|(k, _)| k.starts_with('_')) {
                            new.insert(k.clone(), v.clone());
                        }
                    }
                }
            }
            f
        }
        None => cur.fields.clone(),
    };
    let body = match u.body {
        Some(b) => {
            validate_doc_string(&b, "body")?;
            b
        }
        None => cur.body.clone(),
    };
    let notes = match u.notes {
        Some(n) => {
            validate_doc_string(&n, "notes")?;
            n
        }
        None => cur.notes.clone(),
    };
    let profile_asset_id = match u.profile_asset_id {
        Some(Some(a)) => {
            let ok: i64 = tx.query_row(
                "SELECT count(*) FROM assets WHERE id=?1 AND world_id=?2 AND mime_type LIKE 'image/%'",
                params![a, world_id],
                |r| r.get(0),
            )?;
            if ok == 0 {
                return Err(DbError::Invalid("That image is not available in this world".into()));
            }
            Some(a)
        }
        Some(None) => None,
        None => cur.profile_asset_id.clone(),
    };
    let (template_id, builtin_template) = match &u.template_ref {
        Some(r) => template_columns(&tx, &world_id, r.as_deref())?,
        None => tx.query_row("SELECT template_id, builtin_template FROM entries WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?,
    };
    let body_changed = body != cur.body;
    let body_text = if body_changed || fields != cur.fields { index_text(&body, &fields, &super::book_states::states_search_text(&tx, id)?) } else { tx.query_row("SELECT body_text FROM entries WHERE id=?1", [id], |r| r.get(0))? };
    // A type change drops the old position: unplaced in an untouched group, last in an ordered one.
    let sort_order: Option<i64> = if entry_type != cur.summary.entry_type {
        let last: Option<i64> = tx.query_row(
            "SELECT max(sort_order) FROM entries WHERE world_id=?1 AND type=?2 AND id<>?3",
            params![world_id, entry_type, id],
            |r| r.get(0),
        )?;
        last.map(|m| m + 1)
    } else {
        cur.summary.sort_order
    };
    tx.execute(
        "UPDATE entries SET name=?1, slug=?2, type=?3, subtype=?4, summary=?5, parent_id=?6, fields=?7, body=?8,
                notes=?9, profile_asset_id=?10, template_id=?11, builtin_template=?12, body_text=?13, updated_at=?14, sort_order=?16,
                group_id=CASE WHEN ?17 THEN NULL ELSE group_id END WHERE id=?15",
        params![
            name, slug, entry_type, subtype, summary, parent_id, fields.to_string(), body, notes, profile_asset_id,
            template_id, builtin_template, body_text, now(), id, sort_order, entry_type != cur.summary.entry_type
        ],
    )?;
    if renamed {
        world_changed(&tx, &world_id)?; // every entry's links may resolve differently now
    } else if body_changed {
        links::rebuild_entry_links(&tx, id)?;
    }
    tx.commit()?;
    get_entry(conn, id)
}

/// Deletes an entry; its aliases, mentions and redirects cascade, and children
/// lose their parent.
pub fn delete_entry(conn: &Connection, id: &str) -> DbResult<()> {
    let world_id = entry_world(conn, id)?;
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM entries WHERE id=?1", [id])?;
    world_changed(&tx, &world_id)?;
    tx.commit()?;
    Ok(())
}

// ---------------------------------------------------------------
// Aliases
// ---------------------------------------------------------------

fn alias_entry(conn: &Connection, alias_id: &str) -> DbResult<(String, String, String)> {
    conn.query_row("SELECT entry_id, kind, alias FROM aliases WHERE id=?1", [alias_id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })
    .optional()?
    .ok_or_else(|| DbError::NotFound(format!("alias {alias_id}")))
}

fn alias_has_word(s: &str) -> bool {
    s.chars().any(char::is_alphanumeric)
}

fn alias_exists(conn: &Connection, entry_id: &str, alias: &str, except: Option<&str>) -> DbResult<bool> {
    let n: i64 = conn.query_row(
        "SELECT count(*) FROM aliases WHERE entry_id=?1 AND alias=?2 AND id<>?3",
        params![entry_id, alias, except.unwrap_or("")],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

pub fn add_alias(
    conn: &Connection,
    entry_id: &str,
    alias: &str,
    kind: &str,
    case_sensitive: bool,
    ambiguous: bool,
) -> DbResult<Entry> {
    check_alias_kind(kind)?;
    if kind == "primary" {
        return Err(DbError::Invalid("An entry has exactly one primary alias: its name.".into()));
    }
    let alias = clean_name(alias, "Alias")?;
    if !alias_has_word(&alias) {
        return Err(DbError::Invalid("An alias needs at least one letter or digit.".into()));
    }
    let world_id = entry_world(conn, entry_id)?;
    if alias_exists(conn, entry_id, &alias, None)? {
        return Err(DbError::Invalid(format!("This entry already has the alias '{alias}'.")));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO aliases (id, entry_id, alias, kind, case_sensitive, ambiguous) VALUES (?1,?2,?3,?4,?5,?6)",
        params![new_id(), entry_id, alias, kind, case_sensitive as i64, ambiguous as i64],
    )?;
    world_changed(&tx, &world_id)?;
    tx.commit()?;
    get_entry(conn, entry_id)
}

/// The primary alias is the entry's name: only its flags can change here.
pub fn update_alias(conn: &Connection, alias_id: &str, u: AliasUpdate) -> DbResult<Entry> {
    let (entry_id, cur_kind, cur_alias) = alias_entry(conn, alias_id)?;
    let world_id = entry_world(conn, &entry_id)?;
    let primary = cur_kind == "primary";
    let kind = match &u.kind {
        Some(k) => {
            check_alias_kind(k)?;
            if primary && k != "primary" || !primary && k == "primary" {
                return Err(DbError::Invalid("The primary alias can't be changed to or from another kind.".into()));
            }
            k.clone()
        }
        None => cur_kind,
    };
    let alias = match &u.alias {
        Some(a) => {
            let a = clean_name(a, "Alias")?;
            if primary && a != cur_alias {
                return Err(DbError::Invalid("Rename the entry to change its primary alias.".into()));
            }
            if !alias_has_word(&a) {
                return Err(DbError::Invalid("An alias needs at least one letter or digit.".into()));
            }
            if alias_exists(conn, &entry_id, &a, Some(alias_id))? {
                return Err(DbError::Invalid(format!("This entry already has the alias '{a}'.")));
            }
            a
        }
        None => cur_alias,
    };
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE aliases SET alias=?1, kind=?2,
             case_sensitive=COALESCE(?3, case_sensitive), ambiguous=COALESCE(?4, ambiguous) WHERE id=?5",
        params![alias, kind, u.case_sensitive.map(i64::from), u.ambiguous.map(i64::from), alias_id],
    )?;
    world_changed(&tx, &world_id)?;
    tx.commit()?;
    get_entry(conn, &entry_id)
}

pub fn delete_alias(conn: &Connection, alias_id: &str) -> DbResult<Entry> {
    let (entry_id, kind, _) = alias_entry(conn, alias_id)?;
    if kind == "primary" {
        return Err(DbError::Invalid("The primary alias can't be deleted.".into()));
    }
    let world_id = entry_world(conn, &entry_id)?;
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM aliases WHERE id=?1", [alias_id])?;
    world_changed(&tx, &world_id)?;
    tx.commit()?;
    get_entry(conn, &entry_id)
}

// ---------------------------------------------------------------
// Mention queries
// ---------------------------------------------------------------

/// Sets (or, with `None`, clears) the chapter at which an entry becomes public in the published wiki. The chapter
/// must belong to the entry's world. NULL means "revealed from the start".
pub fn set_entry_reveal(conn: &Connection, entry_id: &str, chapter_id: Option<&str>) -> DbResult<()> {
    let world_id = entry_world(conn, entry_id)?;
    if let Some(c) = chapter_id {
        let ok: i64 = conn.query_row(
            "SELECT count(*) FROM chapters c JOIN books b ON b.id = c.book_id WHERE c.id=?1 AND b.world_id=?2",
            params![c, world_id],
            |r| r.get(0),
        )?;
        if ok == 0 {
            return Err(DbError::Invalid("That chapter isn't in this entry's world.".into()));
        }
    }
    conn.execute("UPDATE entries SET reveal_chapter_id=?1 WHERE id=?2", params![chapter_id, entry_id])?;
    Ok(())
}

/// Chapters an entry appears in, in reading order (book order, then position).
pub fn entry_appearances(conn: &Connection, entry_id: &str) -> DbResult<Vec<Appearance>> {
    entry_world(conn, entry_id)?;
    let mut st = conn.prepare(&format!(
        "SELECT c.id, b.id, b.title, c.kind, c.number_label, c.title, c.position, m.mention_count
         FROM mentions m JOIN chapters c ON c.id = m.chapter_id JOIN books b ON b.id = c.book_id
         WHERE m.entry_id = ?1 ORDER BY {STORY_ORDER}"
    ))?;
    let rows = st.query_map([entry_id], |r| {
        Ok(Appearance {
            chapter_id: r.get(0)?,
            book_id: r.get(1)?,
            book_title: r.get(2)?,
            kind: r.get(3)?,
            number_label: r.get(4)?,
            title: r.get(5)?,
            position: r.get(6)?,
            mention_count: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Entries present in a chapter (every entry type; filter by `type` in the UI),
/// in order of first appearance.
pub fn chapter_characters(conn: &Connection, chapter_id: &str) -> DbResult<Vec<ChapterEntryMention>> {
    let mut st = conn.prepare(
        "SELECT e.id, e.name, e.type, e.slug, m.mention_count, m.first_offset
         FROM mentions m JOIN entries e ON e.id = m.entry_id WHERE m.chapter_id = ?1
         ORDER BY m.first_offset, e.name COLLATE NOCASE",
    )?;
    let rows = st.query_map([chapter_id], |r| {
        Ok(ChapterEntryMention {
            entry_id: r.get(0)?,
            name: r.get(1)?,
            entry_type: r.get(2)?,
            slug: r.get(3)?,
            mention_count: r.get(4)?,
            first_offset: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// One matchable alias with its entry's display data, for client-side highlighting.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct WorldAlias {
    pub entry_id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    pub alias: String,
    pub case_sensitive: bool,
    pub ambiguous: bool,
}

/// Every alias in the world with the owning entry's name and type.
pub fn list_world_aliases(conn: &Connection, world_id: &str) -> DbResult<Vec<WorldAlias>> {
    let mut st = conn.prepare(
        "SELECT a.entry_id, e.name, e.type, a.alias, a.case_sensitive, a.ambiguous
         FROM aliases a JOIN entries e ON e.id = a.entry_id WHERE e.world_id = ?1
         ORDER BY e.name COLLATE NOCASE, a.alias COLLATE NOCASE",
    )?;
    let rows = st.query_map([world_id], |r| {
        Ok(WorldAlias {
            entry_id: r.get(0)?,
            name: r.get(1)?,
            entry_type: r.get(2)?,
            alias: r.get(3)?,
            case_sensitive: r.get::<_, i64>(4)? != 0,
            ambiguous: r.get::<_, i64>(5)? != 0,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// ---------------------------------------------------------------
// Tests
// ---------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::*;
    use crate::commands::search::{search, SearchScope};
    use crate::db::open_in_memory;
    use serde_json::json;

    fn doc(text: &str) -> String {
        json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":text}]}]}).to_string()
    }

    fn setup() -> (Connection, BookInfo) {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        (conn, b)
    }

    fn chapter(conn: &Connection, b: &BookInfo, title: &str, text: &str) -> String {
        let ch = create_chapter(conn, &b.book_id, "chapter", None, title, None).unwrap();
        save_chapter_content(conn, &ch.id, &doc(text), 300).unwrap();
        ch.id
    }

    fn count_for(conn: &Connection, chapter: &str, entry: &str) -> Option<i64> {
        conn.query_row(
            "SELECT mention_count FROM mentions WHERE chapter_id=?1 AND entry_id=?2",
            [chapter, entry],
            |r| r.get(0),
        )
        .optional()
        .unwrap()
    }

    #[test]
    fn create_makes_primary_alias_and_unique_slugs() {
        let (conn, b) = setup();
        let a = create_entry(&conn, &b.world_id, "character", "Mira Cole").unwrap();
        assert_eq!(a.summary.slug, "mira-cole");
        assert_eq!(a.aliases.len(), 1);
        assert_eq!((a.aliases[0].kind.as_str(), a.aliases[0].alias.as_str()), ("primary", "Mira Cole"));
        let b2 = create_entry(&conn, &b.world_id, "place", "Mira  Cole!").unwrap();
        assert_eq!(b2.summary.slug, "mira-cole-2");
        let b3 = create_entry(&conn, &b.world_id, "item", "mira cole").unwrap();
        assert_eq!(b3.summary.slug, "mira-cole-3");
        assert_eq!(create_entry(&conn, &b.world_id, "item", "???").unwrap().summary.slug, "entry");
        assert_eq!(slugify("Zoë's  Home"), "zoës-home");
    }

    #[test]
    fn rejects_bad_type_and_blank_name() {
        let (conn, b) = setup();
        assert!(create_entry(&conn, &b.world_id, "monster", "X").is_err());
        assert!(create_entry(&conn, &b.world_id, "character", "   ").is_err());
        assert!(create_entry(&conn, "nope", "character", "X").is_err());
        let e = create_entry(&conn, &b.world_id, "character", "X").unwrap();
        assert!(update_entry(&conn, &e.summary.id, EntryUpdate { entry_type: Some("zzz".into()), ..Default::default() }).is_err());
        assert!(update_entry(&conn, &e.summary.id, EntryUpdate { fields: Some(json!([1])), ..Default::default() }).is_err());
        assert!(update_entry(&conn, &e.summary.id, EntryUpdate { body: Some("{\"type\":\"p\"}".into()), ..Default::default() }).is_err());
    }

    #[test]
    fn list_fields_are_validated_stored_and_indexed() {
        let (conn, b) = setup();
        let e = create_entry(&conn, &b.world_id, "system", "Tidecalling").unwrap().summary.id;
        let upd = |f: Value| update_entry(&conn, &e, EntryUpdate { fields: Some(f), ..Default::default() });
        let msg = |f: Value| upd(f).unwrap_err().to_string();
        assert!(msg(json!({"limits": [{"text": "  "}]})).contains("needs some text"));
        assert!(msg(json!({"limits": [{"note": "x"}]})).contains("needs some text"));
        assert!(msg(json!({"limits": [{"text": "x", "extra": 1}]})).contains("unknown property"));
        assert!(msg(json!({"limits": [{"text": "x".repeat(MAX_LIST_TEXT + 1)}]})).contains("too long"));
        assert!(msg(json!({"limits": [{"text": "x", "note": "n".repeat(MAX_LIST_NOTE + 1)}]})).contains("note is too long"));
        assert!(msg(json!({"limits": [{"text": "x", "note": 5}]})).contains("must be text"));
        assert!(msg(json!({"limits": [{"text": "x"}, "y"]})).contains("must be an object"));
        let many: Vec<Value> = (0..=MAX_LIST_ITEMS).map(|i| json!({"text": format!("t{i}")})).collect();
        assert!(msg(json!({"limits": many})).contains("at most 50"));
        assert!(upd(json!({"died": ["x"], "empty": []})).is_ok(), "arrays without objects are left alone");

        let u = upd(json!({"costs": [{"text": "A year of memory", "note": "per great working"}], "limits": [{"text": "Cannot cross running water"}]})).unwrap();
        assert_eq!(u.fields["costs"][0]["note"], "per great working");
        let w = &b.world_id;
        let ids = |q: &str| search(&conn, w, q, SearchScope::Entries, 10).unwrap().entries.into_iter().map(|e| e.name).collect::<Vec<_>>();
        assert_eq!(ids("memory"), ["Tidecalling"]);
        assert_eq!(ids("great working"), ["Tidecalling"], "notes are searchable");
        assert_eq!(ids("running water"), ["Tidecalling"]);
        add_alias(&conn, &e, "the Pull", "nickname", false, false).unwrap();
        assert_eq!(ids("pull"), ["Tidecalling"], "still found by alias");

        // body edits keep the list text, list edits keep the body text
        update_entry(&conn, &e, EntryUpdate { body: Some(doc("Moon-bound")), ..Default::default() }).unwrap();
        assert_eq!(ids("water"), ["Tidecalling"]);
        assert_eq!(ids("moon"), ["Tidecalling"]);
        upd(json!({"costs": []})).unwrap();
        assert!(ids("memory").is_empty(), "removed items leave the index");
        assert_eq!(ids("moon"), ["Tidecalling"]);
    }

    #[test]
    fn list_filters_by_type_and_returns_summaries() {
        let (conn, b) = setup();
        create_entry(&conn, &b.world_id, "place", "Zed").unwrap();
        create_entry(&conn, &b.world_id, "character", "bob").unwrap();
        create_entry(&conn, &b.world_id, "character", "Alice").unwrap();
        let all: Vec<_> = list_entries(&conn, &b.world_id, None).unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(all, ["Alice", "bob", "Zed"]);
        assert_eq!(list_entries(&conn, &b.world_id, Some("character")).unwrap().len(), 2);
        assert!(list_entries(&conn, &b.world_id, Some("bogus")).is_err());
    }

    #[test]
    fn update_fields_and_clearing() {
        let (conn, b) = setup();
        let e = create_entry(&conn, &b.world_id, "character", "Mira").unwrap();
        let u = update_entry(&conn, &e.summary.id, EntryUpdate {
            subtype: Some(Some(" hero ".into())),
            summary: Some(Some("A ferrier.".into())),
            fields: Some(json!({"role":"protagonist"})),
            notes: Some(doc("secret")),
            ..Default::default()
        }).unwrap();
        assert_eq!(u.summary.subtype.as_deref(), Some("hero"));
        assert_eq!(u.fields["role"], "protagonist");
        assert!(u.notes.contains("secret"));
        let u = update_entry(&conn, &e.summary.id, EntryUpdate { subtype: Some(None), ..Default::default() }).unwrap();
        assert_eq!(u.summary.subtype, None);
        assert_eq!(u.summary.summary.as_deref(), Some("A ferrier.")); // untouched
    }

    #[test]
    fn rename_syncs_primary_alias_and_writes_redirect() {
        let (conn, b) = setup();
        let e = create_entry(&conn, &b.world_id, "character", "Mira").unwrap();
        add_alias(&conn, &e.summary.id, "Mir", "nickname", false, false).unwrap();
        let u = update_entry(&conn, &e.summary.id, EntryUpdate { name: Some("Mira Cole".into()), ..Default::default() }).unwrap();
        assert_eq!(u.summary.slug, "mira-cole");
        let primary: Vec<_> = u.aliases.iter().filter(|a| a.kind == "primary").collect();
        assert_eq!(primary.len(), 1);
        assert_eq!(primary[0].alias, "Mira Cole");
        assert_eq!(u.aliases.len(), 2);
        let target: String = conn
            .query_row("SELECT entry_id FROM slug_redirects WHERE world_id=?1 AND old_slug='mira'", [&b.world_id], |r| r.get(0))
            .unwrap();
        assert_eq!(target, e.summary.id);
        // old slug is reserved: a new "Mira" doesn't take it
        let other = create_entry(&conn, &b.world_id, "character", "Mira").unwrap();
        assert_eq!(other.summary.slug, "mira-2");
        // case-only rename keeps the slug and writes no redirect
        let n_before: i64 = conn.query_row("SELECT count(*) FROM slug_redirects", [], |r| r.get(0)).unwrap();
        update_entry(&conn, &e.summary.id, EntryUpdate { name: Some("MIRA COLE".into()), ..Default::default() }).unwrap();
        let n_after: i64 = conn.query_row("SELECT count(*) FROM slug_redirects", [], |r| r.get(0)).unwrap();
        assert_eq!(n_before, n_after);
    }

    #[test]
    fn rename_onto_existing_secondary_alias_text_is_deduped() {
        let (conn, b) = setup();
        let e = create_entry(&conn, &b.world_id, "character", "Mira").unwrap();
        add_alias(&conn, &e.summary.id, "Lady Cole", "title", false, false).unwrap();
        let u = update_entry(&conn, &e.summary.id, EntryUpdate { name: Some("Lady Cole".into()), ..Default::default() }).unwrap();
        assert_eq!(u.aliases.len(), 1);
        assert_eq!(u.aliases[0].kind, "primary");
    }

    #[test]
    fn rename_back_reclaims_old_slug() {
        let (conn, b) = setup();
        let e = create_entry(&conn, &b.world_id, "character", "Mira").unwrap();
        update_entry(&conn, &e.summary.id, EntryUpdate { name: Some("Kay".into()), ..Default::default() }).unwrap();
        let u = update_entry(&conn, &e.summary.id, EntryUpdate { name: Some("Mira".into()), ..Default::default() }).unwrap();
        assert_eq!(u.summary.slug, "mira");
        let n: i64 = conn.query_row("SELECT count(*) FROM slug_redirects WHERE old_slug='mira'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn parent_cycles_are_rejected() {
        let (conn, b) = setup();
        let a = create_entry(&conn, &b.world_id, "place", "Region").unwrap().summary.id;
        let c = create_entry(&conn, &b.world_id, "place", "City").unwrap().summary.id;
        let d = create_entry(&conn, &b.world_id, "place", "District").unwrap().summary.id;
        let set = |id: &str, p: Option<&str>| {
            update_entry(&conn, id, EntryUpdate { parent_id: Some(p.map(String::from)), ..Default::default() })
        };
        set(&c, Some(&a)).unwrap();
        set(&d, Some(&c)).unwrap();
        assert!(set(&a, Some(&a)).is_err());
        assert!(set(&a, Some(&c)).is_err());
        assert!(set(&a, Some(&d)).is_err());
        assert_eq!(get_entry(&conn, &a).unwrap().summary.parent_id, None);
        assert!(set(&d, Some("missing")).is_err());
        set(&d, None).unwrap();
        set(&a, Some(&d)).unwrap(); // fine now
        // deleting a parent orphans children
        delete_entry(&conn, &d).unwrap();
        assert_eq!(get_entry(&conn, &a).unwrap().summary.parent_id, None);
    }

    #[test]
    fn alias_crud_and_primary_protection() {
        let (conn, b) = setup();
        let e = create_entry(&conn, &b.world_id, "character", "Mira").unwrap();
        let id = &e.summary.id;
        let primary = e.aliases[0].id.clone();
        assert!(delete_alias(&conn, &primary).is_err());
        assert!(add_alias(&conn, id, "X", "primary", false, false).is_err());
        assert!(add_alias(&conn, id, "X", "bogus", false, false).is_err());
        assert!(add_alias(&conn, id, "  ", "alias", false, false).is_err());
        assert!(add_alias(&conn, id, "!!", "alias", false, false).is_err());
        let e = add_alias(&conn, id, "Miri", "nickname", false, false).unwrap();
        assert!(add_alias(&conn, id, "Miri", "alias", false, false).is_err());
        let miri = e.aliases.iter().find(|a| a.alias == "Miri").unwrap().id.clone();
        let e = update_alias(&conn, &miri, AliasUpdate { case_sensitive: Some(true), ambiguous: Some(true), kind: Some("title".into()), ..Default::default() }).unwrap();
        let a = e.aliases.iter().find(|a| a.id == miri).unwrap();
        assert!((a.case_sensitive, a.ambiguous, a.kind.as_str()) == (true, true, "title"));
        // primary: flags only
        assert!(update_alias(&conn, &primary, AliasUpdate { alias: Some("Other".into()), ..Default::default() }).is_err());
        assert!(update_alias(&conn, &primary, AliasUpdate { kind: Some("alias".into()), ..Default::default() }).is_err());
        assert!(update_alias(&conn, &miri, AliasUpdate { kind: Some("primary".into()), ..Default::default() }).is_err());
        update_alias(&conn, &primary, AliasUpdate { case_sensitive: Some(true), ..Default::default() }).unwrap();
        // duplicate text via edit
        add_alias(&conn, id, "Mi", "alias", false, false).unwrap();
        assert!(update_alias(&conn, &miri, AliasUpdate { alias: Some("Mi".into()), ..Default::default() }).is_err());
        let e = delete_alias(&conn, &miri).unwrap();
        assert!(e.aliases.iter().all(|a| a.id != miri));
        assert_eq!(delete_alias(&conn, "nope").is_err(), true);
    }

    #[test]
    fn alias_collisions_are_flagged_case_insensitively_and_not_auto_ambiguous() {
        let (conn, b) = setup();
        let a = create_entry(&conn, &b.world_id, "character", "Mara").unwrap();
        let c = create_entry(&conn, &b.world_id, "character", "Marcus").unwrap();
        assert_eq!(get_entry(&conn, &a.summary.id).unwrap().summary.collision_count, 0);
        let c = add_alias(&conn, &c.summary.id, "mara", "nickname", false, false).unwrap();
        assert_eq!(c.summary.collision_count, 1);
        let nick = c.aliases.iter().find(|x| x.alias == "mara").unwrap();
        assert_eq!(nick.collisions.len(), 1);
        assert_eq!(nick.collisions[0].entry_name, "Mara");
        assert!(!nick.ambiguous && !nick.collisions[0].ambiguous); // author's choice
        let a = get_entry(&conn, &a.summary.id).unwrap();
        assert_eq!(a.aliases[0].collisions[0].entry_name, "Marcus");
        let list = list_entries(&conn, &b.world_id, None).unwrap();
        assert!(list.iter().all(|e| e.collision_count == 1));
        // same entry twice is not a collision
        let a = add_alias(&conn, &a.summary.id, "MARA", "alias", false, false).unwrap();
        assert_eq!(a.aliases.iter().find(|x| x.alias == "MARA").unwrap().collisions.len(), 1);
        // resolving: delete the nickname
        let c = delete_alias(&conn, &nick.id).unwrap();
        assert_eq!(c.summary.collision_count, 0);
    }

    #[test]
    fn world_aliases_carry_entry_name_and_type() {
        let (conn, b) = setup();
        let mira = create_entry(&conn, &b.world_id, "character", "Mira").unwrap().summary.id;
        create_entry(&conn, &b.world_id, "place", "Harbor").unwrap();
        add_alias(&conn, &mira, "Miri", "nickname", true, false).unwrap();
        let v = list_world_aliases(&conn, &b.world_id).unwrap();
        assert_eq!(v.len(), 3);
        let miri = v.iter().find(|a| a.alias == "Miri").unwrap();
        assert_eq!((miri.name.as_str(), miri.entry_type.as_str(), miri.case_sensitive, miri.ambiguous), ("Mira", "character", true, false));
        assert!(v.iter().any(|a| a.alias == "Harbor" && a.entry_type == "place"));
        assert!(list_world_aliases(&conn, "no-such-world").unwrap().is_empty());
    }

    #[test]
    fn saving_a_chapter_updates_mentions() {
        let (conn, b) = setup();
        let mira = create_entry(&conn, &b.world_id, "character", "Mira").unwrap().summary.id;
        let ch = create_chapter(&conn, &b.book_id, "chapter", None, "One", None).unwrap().id;
        assert_eq!(count_for(&conn, &ch, &mira), None);
        save_chapter_content(&conn, &ch, &doc("Mira ran. Mira's boat sank."), 300).unwrap();
        assert_eq!(count_for(&conn, &ch, &mira), Some(2));
        save_chapter_content(&conn, &ch, &doc("Nobody here."), 300).unwrap();
        assert_eq!(count_for(&conn, &ch, &mira), None);
        save_chapter_content(&conn, &ch, &doc("Hi Mira"), 300).unwrap();
        let first: i64 = conn.query_row("SELECT first_offset FROM mentions WHERE chapter_id=?1", [&ch], |r| r.get(0)).unwrap();
        assert_eq!(first, 3);
    }

    #[test]
    fn alias_and_entry_changes_rescan_all_chapters() {
        let (conn, b) = setup();
        let c1 = chapter(&conn, &b, "One", "The Ferrywoman waited. Mira came.");
        let c2 = chapter(&conn, &b, "Two", "Ferry. The Ferrywoman left.");
        let mira = create_entry(&conn, &b.world_id, "character", "Mira").unwrap();
        assert_eq!(count_for(&conn, &c1, &mira.summary.id), Some(1)); // creation rescans
        assert_eq!(count_for(&conn, &c2, &mira.summary.id), None);
        let e = add_alias(&conn, &mira.summary.id, "the Ferrywoman", "title", false, false).unwrap();
        assert_eq!(count_for(&conn, &c1, &mira.summary.id), Some(2));
        assert_eq!(count_for(&conn, &c2, &mira.summary.id), Some(1));
        // appearances: reading order with counts
        let ap = entry_appearances(&conn, &mira.summary.id).unwrap();
        assert_eq!(ap.iter().map(|a| (a.title.as_str(), a.mention_count)).collect::<Vec<_>>(), [("One", 2), ("Two", 1)]);
        let ch = chapter_characters(&conn, &c1).unwrap();
        assert_eq!((ch[0].name.as_str(), ch[0].mention_count), ("Mira", 2));
        // edit alias to case-sensitive: "The" at start no longer matches lowercase "the"
        let al = e.aliases.iter().find(|a| a.alias == "the Ferrywoman").unwrap().id.clone();
        update_alias(&conn, &al, AliasUpdate { case_sensitive: Some(true), ..Default::default() }).unwrap();
        assert_eq!(count_for(&conn, &c1, &mira.summary.id), Some(1));
        // ambiguous: not counted any more
        update_alias(&conn, &al, AliasUpdate { case_sensitive: Some(false), ambiguous: Some(true), ..Default::default() }).unwrap();
        assert_eq!(count_for(&conn, &c1, &mira.summary.id), Some(1));
        assert_eq!(count_for(&conn, &c2, &mira.summary.id), None);
        // delete alias
        delete_alias(&conn, &al).unwrap();
        assert_eq!(count_for(&conn, &c1, &mira.summary.id), Some(1));
        // rename entry: old name stops matching, new one does
        update_entry(&conn, &mira.summary.id, EntryUpdate { name: Some("Ferry".into()), ..Default::default() }).unwrap();
        assert_eq!(count_for(&conn, &c1, &mira.summary.id), None);
        assert_eq!(count_for(&conn, &c2, &mira.summary.id), Some(1));
        // delete entry cascades
        delete_entry(&conn, &mira.summary.id).unwrap();
        let n: i64 = conn.query_row("SELECT count(*) FROM mentions", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn appearances_follow_book_then_chapter_order() {
        let (conn, b) = setup();
        let c1 = chapter(&conn, &b, "One", "Mira");
        let c2 = chapter(&conn, &b, "Two", "Mira Mira");
        let mira = create_entry(&conn, &b.world_id, "character", "Mira").unwrap().summary.id;
        reorder_chapters(&conn, &b.book_id, &[c2.clone(), c1.clone()]).unwrap();
        // second book earlier in the series than the first
        conn.execute(
            "INSERT INTO books (id, world_id, title, series_order, created_at, updated_at) VALUES ('b0', ?1, 'Prequel', 0, 'x', 'x')",
            [&b.world_id],
        ).unwrap();
        let p = create_chapter(&conn, "b0", "prologue", None, "Pro", None).unwrap().id;
        save_chapter_content(&conn, &p, &doc("Mira"), 300).unwrap();
        let ap = entry_appearances(&conn, &mira).unwrap();
        assert_eq!(ap.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Pro", "Two", "One"]);
        assert_eq!(ap[0].book_title, "Prequel");
        assert!(entry_appearances(&conn, "missing").is_err());
    }

    #[test]
    fn ambiguous_review_list_reports_candidates_and_chapters() {
        let (conn, b) = setup();
        let c1 = chapter(&conn, &b, "One", "Mara spoke. Mara left.");
        let c2 = chapter(&conn, &b, "Two", "Then Mara's hat. Nothing else.");
        let a = create_entry(&conn, &b.world_id, "character", "Mara Vey").unwrap();
        let x = create_entry(&conn, &b.world_id, "character", "Mara Holt").unwrap();
        add_alias(&conn, &a.summary.id, "Mara", "nickname", false, true).unwrap();
        add_alias(&conn, &x.summary.id, "Mara", "nickname", false, true).unwrap();
        // not counted
        assert_eq!(count_for(&conn, &c1, &a.summary.id), None);
        let list = mentions::ambiguous_review_list(&conn, &b.world_id).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].alias.as_str(), list[0].total_count), ("mara", 3));
        let names: Vec<_> = list[0].candidates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Mara Holt", "Mara Vey"]);
        assert_eq!(list[0].chapters.iter().map(|c| (c.title.as_str(), c.count)).collect::<Vec<_>>(), [("One", 2), ("Two", 1)]);
        let per = mentions::chapter_ambiguous(&conn, &c2).unwrap();
        assert_eq!((per[0].alias.as_str(), per[0].count), ("mara", 1));
        // resolve by un-flagging one: it then counts, and the list shrinks accordingly
        let al = get_entry(&conn, &a.summary.id).unwrap().aliases.into_iter().find(|a| a.alias == "Mara").unwrap();
        update_alias(&conn, &al.id, AliasUpdate { ambiguous: Some(false), ..Default::default() }).unwrap();
        assert_eq!(count_for(&conn, &c1, &a.summary.id), Some(2));
    }

    #[test]
    fn import_commit_scans_new_chapters() {
        use crate::import::commit::{commit_import, ImportChapter};
        let (conn, b) = setup();
        let mira = create_entry(&conn, &b.world_id, "character", "Mira").unwrap().summary.id;
        commit_import(&conn, &b.book_id, "m.docx", "docx", false, vec![ImportChapter {
            kind: "chapter".into(), number_label: Some("1".into()), title: "A".into(), confidence: None,
            content: serde_json::from_str(&doc("Mira, Mira, Mira")).unwrap(), notes: None,
        }], None).unwrap();
        let n: i64 = conn.query_row("SELECT mention_count FROM mentions WHERE entry_id=?1", [&mira], |r| r.get(0)).unwrap();
        assert_eq!(n, 3);
    }

    // ---- entry_order ----
    fn names(v: &[EntrySummary]) -> Vec<&str> {
        v.iter().map(|e| e.name.as_str()).collect()
    }

    fn three(conn: &Connection, w: &str) -> Vec<String> {
        ["Cara", "Abe", "Bea"].iter().map(|n| create_entry(conn, w, "character", n).unwrap().summary.id).collect()
    }

    #[test]
    fn entry_order_list_is_alphabetical_until_ordered() {
        let (conn, b) = setup();
        three(&conn, &b.world_id);
        let l = list_entries(&conn, &b.world_id, Some("character")).unwrap();
        assert_eq!(names(&l), ["Abe", "Bea", "Cara"]);
        assert!(l.iter().all(|e| e.sort_order.is_none()));
    }

    #[test]
    fn entry_order_reorder_sets_positions_and_lists_ordered_first() {
        let (conn, b) = setup();
        let ids = three(&conn, &b.world_id);
        create_entry(&conn, &b.world_id, "place", "Yonder").unwrap();
        create_entry(&conn, &b.world_id, "place", "Alcove").unwrap();
        let out = reorder_entries(&conn, &b.world_id, "character", &[ids[0].clone(), ids[1].clone(), ids[2].clone()]).unwrap();
        assert_eq!(names(&out), ["Cara", "Abe", "Bea"]);
        assert_eq!(out.iter().map(|e| e.sort_order).collect::<Vec<_>>(), [Some(1), Some(2), Some(3)]);
        let places = list_entries(&conn, &b.world_id, Some("place")).unwrap();
        assert_eq!(names(&places), ["Alcove", "Yonder"]);
        assert!(places.iter().all(|e| e.sort_order.is_none()));
    }

    #[test]
    fn entry_order_reorder_rejects_a_wrong_list() {
        let (conn, b) = setup();
        let ids = three(&conn, &b.world_id);
        let place = create_entry(&conn, &b.world_id, "place", "Yonder").unwrap().summary.id;
        let other_world = {
            conn.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
            let id = create_entry(&conn, "w2", "character", "Zoe").unwrap().summary.id;
            id
        };
        let (c, a, bea) = (ids[0].clone(), ids[1].clone(), ids[2].clone());
        let bad: Vec<Vec<String>> = vec![
            vec![c.clone(), a.clone()],
            vec![c.clone(), a.clone(), bea.clone(), place.clone()],
            vec![c.clone(), a.clone(), a.clone()],
            vec![c.clone(), a.clone(), place.clone()],
            vec![c.clone(), a.clone(), other_world.clone()],
        ];
        for list in bad {
            assert!(matches!(reorder_entries(&conn, &b.world_id, "character", &list), Err(DbError::Invalid(_))), "{list:?}");
        }
        let l = list_entries(&conn, &b.world_id, Some("character")).unwrap();
        assert_eq!(names(&l), ["Abe", "Bea", "Cara"]);
        assert!(l.iter().all(|e| e.sort_order.is_none()));
    }

    #[test]
    fn entry_order_unordered_entries_follow_ordered_ones_by_name() {
        let (conn, b) = setup();
        let ids = three(&conn, &b.world_id);
        reorder_entries(&conn, &b.world_id, "character", &[ids[0].clone()]).unwrap_err();
        // order only Cara: the list must hold all three, so order all, then null two through a raw update
        reorder_entries(&conn, &b.world_id, "character", &ids).unwrap();
        conn.execute("UPDATE entries SET sort_order=NULL WHERE id<>?1", [&ids[0]]).unwrap();
        conn.execute(
            "INSERT INTO entries (id, world_id, type, name, slug, created_at, updated_at) VALUES ('raw1',?1,'character','Aaron','aaron','t','t')",
            [&b.world_id],
        )
        .unwrap();
        let l = list_entries(&conn, &b.world_id, Some("character")).unwrap();
        assert_eq!(names(&l), ["Aaron", "Abe", "Bea", "Cara"], "list_entries is always alphabetical");
        let so: Vec<_> = l.iter().map(|e| e.sort_order.is_some()).collect();
        assert_eq!(so, [false, false, false, true]);
    }

    #[test]
    fn entry_order_list_entries_stays_alphabetical_for_every_caller() {
        let (conn, b) = setup();
        let ids = three(&conn, &b.world_id);
        let p = vec![
            create_entry(&conn, &b.world_id, "place", "Yonder").unwrap().summary.id,
            create_entry(&conn, &b.world_id, "place", "Alcove").unwrap().summary.id,
        ];
        reorder_entries(&conn, &b.world_id, "character", &ids).unwrap();
        reorder_entries(&conn, &b.world_id, "place", &p).unwrap();
        let all = list_entries(&conn, &b.world_id, None).unwrap();
        let chars: Vec<_> = all.iter().filter(|e| e.entry_type == "character").map(|e| e.name.as_str()).collect();
        let places: Vec<_> = all.iter().filter(|e| e.entry_type == "place").map(|e| e.name.as_str()).collect();
        assert_eq!(chars, ["Abe", "Bea", "Cara"]);
        assert_eq!(places, ["Alcove", "Yonder"]);
        assert_eq!(names(&list_entries(&conn, &b.world_id, Some("character")).unwrap()), ["Abe", "Bea", "Cara"]);
        assert_eq!(names(&list_entries(&conn, &b.world_id, Some("place")).unwrap()), ["Alcove", "Yonder"]);
        assert!(all.iter().all(|e| e.sort_order.is_some()));
    }

    #[test]
    fn entry_order_new_entry_in_an_ordered_group_goes_last() {
        let (conn, b) = setup();
        let ids = three(&conn, &b.world_id);
        let z = create_entry(&conn, &b.world_id, "character", "Zed").unwrap();
        assert_eq!(z.summary.sort_order, None, "untouched group stays alphabetical");
        let ids: Vec<String> = vec![ids[0].clone(), ids[1].clone(), ids[2].clone(), z.summary.id.clone()];
        reorder_entries(&conn, &b.world_id, "character", &ids).unwrap();
        let n = create_entry(&conn, &b.world_id, "character", "Aaa").unwrap();
        assert_eq!(n.summary.sort_order, Some(5));
        let l = list_entries(&conn, &b.world_id, Some("character")).unwrap();
        assert_eq!(l.iter().find(|e| e.name == "Aaa").unwrap().sort_order, Some(5));
        assert_eq!(create_entry(&conn, &b.world_id, "place", "P").unwrap().summary.sort_order, None);
    }

    #[test]
    fn entry_order_clear_returns_to_alphabetical_for_that_type_only() {
        let (conn, b) = setup();
        let ids = three(&conn, &b.world_id);
        let p = vec![
            create_entry(&conn, &b.world_id, "place", "Yonder").unwrap().summary.id,
            create_entry(&conn, &b.world_id, "place", "Alcove").unwrap().summary.id,
        ];
        reorder_entries(&conn, &b.world_id, "character", &ids).unwrap();
        reorder_entries(&conn, &b.world_id, "place", &p).unwrap();
        let out = clear_entry_order(&conn, &b.world_id, "character").unwrap();
        assert_eq!(names(&out), ["Abe", "Bea", "Cara"]);
        assert!(out.iter().all(|e| e.sort_order.is_none()));
        let places = list_entries(&conn, &b.world_id, Some("place")).unwrap();
        assert_eq!(names(&places), ["Alcove", "Yonder"]);
        assert_eq!(places.iter().map(|e| e.sort_order).collect::<Vec<_>>(), [Some(2), Some(1)], "places keep their order");
    }

    #[test]
    fn entry_order_changing_type_resets_sort_order() {
        let (conn, b) = setup();
        let ids = three(&conn, &b.world_id);
        let item = create_entry(&conn, &b.world_id, "item", "Orb").unwrap().summary.id;
        let ty = |id: &str, t: &str| update_entry(&conn, id, EntryUpdate { entry_type: Some(t.into()), ..Default::default() }).unwrap();
        reorder_entries(&conn, &b.world_id, "character", &ids).unwrap();
        // same-type update keeps it
        let kept = update_entry(&conn, &ids[0], EntryUpdate { summary: Some(Some("x".into())), ..Default::default() }).unwrap();
        assert_eq!(kept.summary.sort_order, Some(1));
        // into an unordered group -> NULL
        assert_eq!(ty(&ids[1], "place").summary.sort_order, None);
        // into an ordered group -> appended
        let moved = ty(&item, "character");
        assert_eq!(moved.summary.sort_order, Some(4));
        // moving the only placed entry of a group elsewhere leaves a group with no placed rows
        assert_eq!(ty(&ids[1], "character").summary.sort_order, Some(5));
    }
}
