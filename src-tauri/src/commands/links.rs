//! Wiki links (IDEA.md 4.9 and the schema notes): `[[Name]]` references between entries.
//!
//! Storage. In an entry body a link is either an inline `wikiLink` node (`attrs: { target, entryId }`, what the
//! editor produces) or plain `[[text]]` typed inside a text node (what an import, a paste or a body without
//! the extension produces). Both are recognised here and in `src/lib/wiki/links.ts`, which must agree
//! (they share `src/lib/wikilinks-parity.json`).
//!
//! `entry_links` is derived data, rebuilt (never hand-edited) whenever a body is saved and for the whole world
//! whenever names, aliases or entries change (`rebuild_world_links`, hooked next to the mention rescan).
//! A NULL `target_entry_id` marks a broken link.
//!
//! Resolution of one link, first match wins:
//!  1. the node's stored `entryId`, if that entry still exists in the world (a hint that survives renames);
//!  2. the text against entry names, then against aliases (non-ambiguous before ambiguous), case-insensitively
//!     with full Unicode lowercasing; if several entries tie, the one created first wins (ids are time-ordered);
//!  3. the text slugified, against live slugs, then against `slug_redirects`.

use super::entries::{entry_appearances, slugify, Appearance};
use crate::db::{DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

// ---------------------------------------------------------------
// Extraction (pure)
// ---------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct LinkRef {
    /// The link text, trimmed with inner whitespace collapsed.
    pub target: String,
    /// The entry id stored on a `wikiLink` node, if any. A hint only.
    pub entry_id: Option<String>,
}

pub fn normalize_target(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Plain-text `[[target]]` occurrences: the equivalent of the regex `\[\[([^\[\]\n]+)\]\]`, left to right,
/// non-overlapping; blank targets are skipped.
pub fn scan_text_links(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i + 1 < chars.len() {
        if chars[i] == '[' && chars[i + 1] == '[' {
            let mut j = i + 2;
            while j < chars.len() && !matches!(chars[j], '[' | ']' | '\n') {
                j += 1;
            }
            if j > i + 2 && j + 1 < chars.len() && chars[j] == ']' && chars[j + 1] == ']' {
                let t = normalize_target(&chars[i + 2..j].iter().collect::<String>());
                if !t.is_empty() {
                    out.push(t);
                }
                i = j + 2;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Every link in a TipTap document, in document order (duplicates kept).
pub fn extract_links(doc: &Value) -> Vec<LinkRef> {
    fn flush(buf: &mut String, out: &mut Vec<LinkRef>) {
        for target in scan_text_links(buf) {
            out.push(LinkRef { target, entry_id: None });
        }
        buf.clear();
    }
    fn walk(node: &Value, out: &mut Vec<LinkRef>) {
        let Some(children) = node.get("content").and_then(Value::as_array) else { return };
        let mut buf = String::new();
        for c in children {
            match c.get("type").and_then(Value::as_str) {
                Some("text") => buf.push_str(c.get("text").and_then(Value::as_str).unwrap_or("")),
                Some("wikiLink") => {
                    flush(&mut buf, out);
                    let attrs = c.get("attrs");
                    let target = attrs.and_then(|a| a.get("target")).and_then(Value::as_str).map(normalize_target).unwrap_or_default();
                    if !target.is_empty() {
                        let entry_id = attrs.and_then(|a| a.get("entryId")).and_then(Value::as_str).map(str::to_string);
                        out.push(LinkRef { target, entry_id });
                    }
                }
                _ => {
                    // hard breaks and block children end a run of text, so a link can't span them
                    flush(&mut buf, out);
                    walk(c, out);
                }
            }
        }
        flush(&mut buf, out);
    }
    let mut out = vec![];
    walk(doc, &mut out);
    out
}

pub fn extract_links_from_body(body: &str) -> Vec<LinkRef> {
    serde_json::from_str::<Value>(body).map(|d| extract_links(&d)).unwrap_or_default()
}

// ---------------------------------------------------------------
// Resolution
// ---------------------------------------------------------------

pub struct Resolver {
    ids: HashSet<String>,
    /// lowercased name/alias -> (priority, entry id); lower priority wins, then the earlier id.
    by_text: HashMap<String, (u8, String)>,
    by_slug: HashMap<String, String>,
    by_redirect: HashMap<String, String>,
}

impl Resolver {
    pub fn load(conn: &Connection, world_id: &str) -> DbResult<Resolver> {
        let mut r = Resolver { ids: HashSet::new(), by_text: HashMap::new(), by_slug: HashMap::new(), by_redirect: HashMap::new() };
        let mut st = conn.prepare("SELECT id, name, slug FROM entries WHERE world_id=?1 ORDER BY id")?;
        for row in st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))? {
            let (id, name, slug) = row?;
            r.add_text(&name, 0, &id);
            r.by_slug.insert(slug, id.clone());
            r.ids.insert(id);
        }
        let mut st = conn.prepare(
            "SELECT a.entry_id, a.alias, a.ambiguous FROM aliases a JOIN entries e ON e.id = a.entry_id
             WHERE e.world_id=?1 ORDER BY a.entry_id",
        )?;
        for row in st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))? {
            let (id, alias, ambiguous) = row?;
            r.add_text(&alias, if ambiguous != 0 { 2 } else { 1 }, &id);
        }
        let mut st = conn.prepare("SELECT old_slug, entry_id FROM slug_redirects WHERE world_id=?1")?;
        for row in st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (old, id) = row?;
            r.by_redirect.insert(old, id);
        }
        Ok(r)
    }

    fn add_text(&mut self, text: &str, priority: u8, id: &str) {
        let key = normalize_target(text).to_lowercase();
        if key.is_empty() {
            return;
        }
        match self.by_text.get(&key) {
            Some((p, existing)) if (*p, existing.as_str()) <= (priority, id) => {}
            _ => {
                self.by_text.insert(key, (priority, id.to_string()));
            }
        }
    }

    pub fn resolve(&self, link: &LinkRef) -> Option<String> {
        if let Some(id) = &link.entry_id {
            if self.ids.contains(id) {
                return Some(id.clone());
            }
        }
        let key = normalize_target(&link.target).to_lowercase();
        if let Some((_, id)) = self.by_text.get(&key) {
            return Some(id.clone());
        }
        let slug = slugify(&link.target);
        self.by_slug.get(&slug).or_else(|| self.by_redirect.get(&slug)).cloned()
    }
}

// ---------------------------------------------------------------
// Persistence
// ---------------------------------------------------------------

fn write_links(conn: &Connection, resolver: &Resolver, entry_id: &str, body: &str) -> DbResult<()> {
    conn.execute("DELETE FROM entry_links WHERE source_entry_id=?1", [entry_id])?;
    let mut seen = HashSet::new();
    let mut ins = conn.prepare("INSERT INTO entry_links (source_entry_id, target_entry_id, target_text) VALUES (?1,?2,?3)")?;
    for l in extract_links_from_body(body) {
        // (source, target_text) is the primary key: the first occurrence of a text decides
        if seen.insert(l.target.clone()) {
            ins.execute(params![entry_id, resolver.resolve(&l), l.target])?;
        }
    }
    Ok(())
}

/// Rebuilds one entry's links from its stored body. Call inside the save transaction.
pub fn rebuild_entry_links(conn: &Connection, entry_id: &str) -> DbResult<()> {
    let (world_id, body): (String, String) = conn
        .query_row("SELECT world_id, body FROM entries WHERE id=?1", [entry_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("entry {entry_id}")))?;
    let resolver = Resolver::load(conn, &world_id)?;
    write_links(conn, &resolver, entry_id, &body)
}

/// Re-resolves every link of every entry in the world (names, aliases or entries changed). Cheap at book scale.
/// Does not open a transaction.
pub fn rebuild_world_links(conn: &Connection, world_id: &str) -> DbResult<()> {
    let resolver = Resolver::load(conn, world_id)?;
    let mut st = conn.prepare("SELECT id, body FROM entries WHERE world_id=?1")?;
    let rows: Vec<(String, String)> = st.query_map([world_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    for (id, body) in rows {
        write_links(conn, &resolver, &id, &body)?;
    }
    Ok(())
}

/// Run once by `db::migrate` right after migration 0002: fills `entries.body_text` and `entry_links` for
/// bodies written before the wiki existed. Idempotent.
pub fn backfill_after_wiki_migration(conn: &Connection) -> DbResult<()> {
    let mut st = conn.prepare("SELECT id, body FROM entries")?;
    let rows: Vec<(String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    for (id, body) in rows {
        let text = super::entries::body_plain_text(&body);
        if !text.is_empty() {
            conn.execute("UPDATE entries SET body_text=?1 WHERE id=?2", params![text, id])?;
        }
    }
    let worlds: Vec<String> =
        conn.prepare("SELECT id FROM worlds")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    for w in worlds {
        rebuild_world_links(conn, &w)?;
    }
    Ok(())
}

// ---------------------------------------------------------------
// Queries
// ---------------------------------------------------------------

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct LinkTarget {
    pub id: String,
    pub name: String,
    pub slug: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    pub summary: Option<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct EntryLinkRow {
    pub target_text: String,
    /// None for a broken link.
    pub target: Option<LinkTarget>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Backlink {
    pub source_id: String,
    pub source_name: String,
    pub source_slug: String,
    #[serde(rename = "source_type")]
    pub source_type: String,
    pub source_summary: Option<String>,
    /// The `[[text]]` the source used (several if it links in different ways).
    pub texts: Vec<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BrokenLink {
    pub source_id: String,
    pub source_name: String,
    pub source_slug: String,
    #[serde(rename = "source_type")]
    pub source_type: String,
    pub target_text: String,
}

fn require_entry(conn: &Connection, id: &str) -> DbResult<()> {
    let n: i64 = conn.query_row("SELECT count(*) FROM entries WHERE id=?1", [id], |r| r.get(0))?;
    if n == 0 { Err(DbError::NotFound(format!("entry {id}"))) } else { Ok(()) }
}

/// The links an entry's body makes, resolved (feeds the reading view's link rendering and previews).
pub fn entry_links(conn: &Connection, entry_id: &str) -> DbResult<Vec<EntryLinkRow>> {
    require_entry(conn, entry_id)?;
    let mut st = conn.prepare(
        "SELECT l.target_text, t.id, t.name, t.slug, t.type, t.summary
         FROM entry_links l LEFT JOIN entries t ON t.id = l.target_entry_id
         WHERE l.source_entry_id=?1 ORDER BY l.target_text COLLATE NOCASE",
    )?;
    let rows = st.query_map([entry_id], |r| {
        let id: Option<String> = r.get(1)?;
        Ok(EntryLinkRow {
            target_text: r.get(0)?,
            target: match id {
                Some(id) => Some(LinkTarget { id, name: r.get(2)?, slug: r.get(3)?, entry_type: r.get(4)?, summary: r.get(5)? }),
                None => None,
            },
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Entries whose body links to `entry_id` (self-links excluded), by name.
pub fn entry_backlinks(conn: &Connection, entry_id: &str) -> DbResult<Vec<Backlink>> {
    require_entry(conn, entry_id)?;
    let mut st = conn.prepare(
        "SELECT s.id, s.name, s.slug, s.type, s.summary, l.target_text
         FROM entry_links l JOIN entries s ON s.id = l.source_entry_id
         WHERE l.target_entry_id=?1 AND s.id<>?1 ORDER BY s.name COLLATE NOCASE, s.id, l.target_text COLLATE NOCASE, l.target_text",
    )?;
    let rows = st.query_map([entry_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?, r.get::<_, String>(5)?))
    })?;
    let mut out: Vec<Backlink> = vec![];
    for row in rows {
        let (source_id, source_name, source_slug, source_type, source_summary, text) = row?;
        match out.last_mut() {
            Some(b) if b.source_id == source_id => b.texts.push(text),
            _ => out.push(Backlink { source_id, source_name, source_slug, source_type, source_summary, texts: vec![text] }),
        }
    }
    Ok(out)
}

/// Every unresolved link in the world (feeds the world audit, step 16).
pub fn broken_links(conn: &Connection, world_id: &str) -> DbResult<Vec<BrokenLink>> {
    let mut st = conn.prepare(
        "SELECT s.id, s.name, s.slug, s.type, l.target_text
         FROM entry_links l JOIN entries s ON s.id = l.source_entry_id
         WHERE s.world_id=?1 AND l.target_entry_id IS NULL
         ORDER BY s.name COLLATE NOCASE, s.id, l.target_text COLLATE NOCASE",
    )?;
    let rows = st.query_map([world_id], |r| {
        Ok(BrokenLink { source_id: r.get(0)?, source_name: r.get(1)?, source_slug: r.get(2)?, source_type: r.get(3)?, target_text: r.get(4)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct SlugResolution {
    pub entry_id: String,
    /// The entry's current slug.
    pub slug: String,
    /// True when `slug` asked for was an old one (the caller should redirect to `slug`).
    pub redirected: bool,
}

/// Looks a wiki URL slug up: live slugs first, then `slug_redirects`.
pub fn resolve_slug(conn: &Connection, world_id: &str, slug: &str) -> DbResult<Option<SlugResolution>> {
    if let Some((id, s)) = conn
        .query_row("SELECT id, slug FROM entries WHERE world_id=?1 AND slug=?2", params![world_id, slug], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .optional()?
    {
        return Ok(Some(SlugResolution { entry_id: id, slug: s, redirected: false }));
    }
    Ok(conn
        .query_row(
            "SELECT e.id, e.slug FROM slug_redirects r JOIN entries e ON e.id = r.entry_id WHERE r.world_id=?1 AND r.old_slug=?2",
            params![world_id, slug],
            |r| Ok(SlugResolution { entry_id: r.get(0)?, slug: r.get(1)?, redirected: true }),
        )
        .optional()?)
}

/// The earliest chapter (story order) that mentions the entry.
pub fn first_appearance(conn: &Connection, entry_id: &str) -> DbResult<Option<Appearance>> {
    Ok(entry_appearances(conn, entry_id)?.into_iter().next())
}

// ---------------------------------------------------------------
// Tests
// ---------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::ensure_default_book;
    use crate::commands::entries::*;
    use crate::db::open_in_memory;
    use serde_json::json;

    fn link_node(target: &str, id: Option<&str>) -> Value {
        json!({"type":"wikiLink","attrs":{"target":target,"entryId":id}})
    }
    fn para(content: Vec<Value>) -> Value {
        json!({"type":"paragraph","content":content})
    }
    fn txt(t: &str) -> Value {
        json!({"type":"text","text":t})
    }
    fn doc(blocks: Vec<Value>) -> String {
        json!({"type":"doc","content":blocks}).to_string()
    }
    fn targets(v: &[LinkRef]) -> Vec<&str> {
        v.iter().map(|l| l.target.as_str()).collect()
    }

    fn setup() -> (Connection, String) {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        (conn, b.world_id)
    }
    fn body(conn: &Connection, id: &str, d: String) {
        update_entry(conn, id, EntryUpdate { body: Some(d), ..Default::default() }).unwrap();
    }
    fn links(conn: &Connection, id: &str) -> Vec<(String, Option<String>)> {
        entry_links(conn, id).unwrap().into_iter().map(|l| (l.target_text, l.target.map(|t| t.id))).collect()
    }

    #[test]
    fn scans_plain_text_links() {
        assert_eq!(scan_text_links("see [[Mira]] and [[ the  Ferrywoman ]]!"), vec!["Mira", "the Ferrywoman"]);
        assert_eq!(scan_text_links("[[a]][[b]]"), vec!["a", "b"]);
        assert_eq!(scan_text_links("[[[x]]]"), vec!["x"]);
        assert!(scan_text_links("[[]] [[   ]] [[a\nb]] [[open").is_empty());
        assert!(scan_text_links("[single] ]]no[[").is_empty());
        assert_eq!(scan_text_links("[[Zoë’s Home]]"), vec!["Zoë’s Home"]);
    }

    #[test]
    fn extracts_nodes_and_raw_text_in_order() {
        let d: Value = serde_json::from_str(&doc(vec![
            para(vec![txt("Met "), link_node("Mira", Some("id1")), txt(" and [[Bran]] today")]),
            json!({"type":"bulletList","content":[{"type":"listItem","content":[para(vec![txt("[[Deep]]")])]}]}),
            para(vec![txt("[[split"), json!({"type":"hardBreak"}), txt("line]]")]),
            para(vec![json!({"type":"text","text":"[[Mi","marks":[{"type":"bold"}]}), txt("ra]]")]),
            para(vec![link_node("  ", None)]),
        ]))
        .unwrap();
        let l = extract_links(&d);
        assert_eq!(targets(&l), vec!["Mira", "Bran", "Deep", "Mira"]);
        assert_eq!(l[0].entry_id.as_deref(), Some("id1"));
        assert_eq!(l[1].entry_id, None);
    }

    #[test]
    fn extraction_survives_odd_input() {
        assert!(extract_links_from_body("{}").is_empty());
        assert!(extract_links_from_body("not json").is_empty());
        assert!(extract_links(&json!({"type":"doc","content":[{"type":"wikiLink"}]})).is_empty());
    }

    #[test]
    fn parity_with_typescript_fixture() {
        #[derive(serde::Deserialize)]
        struct Case {
            name: String,
            text: String,
            targets: Vec<String>,
        }
        let cases: Vec<Case> = serde_json::from_str(include_str!("../../../src/lib/wikilinks-parity.json")).unwrap();
        assert!(cases.len() > 5);
        for c in cases {
            assert_eq!(scan_text_links(&c.text), c.targets, "{}", c.name);
        }
    }

    #[test]
    fn resolves_names_aliases_and_redirects_case_insensitively() {
        let (conn, w) = setup();
        let mira = create_entry(&conn, &w, "character", "Mira Cole").unwrap().summary.id;
        add_alias(&conn, &mira, "the Ferrywoman", "title", false, false).unwrap();
        let home = create_entry(&conn, &w, "place", "Old Harbour").unwrap().summary.id;
        update_entry(&conn, &home, EntryUpdate { name: Some("New Harbour".into()), ..Default::default() }).unwrap();
        let src = create_entry(&conn, &w, "concept", "Notes").unwrap().summary.id;
        body(&conn, &src, doc(vec![para(vec![txt("[[MIRA cole]] [[the ferrywoman]] [[old harbour]] [[new-harbour]] [[Zoë]] [[nobody]]")])]));
        let got: HashMap<_, _> = links(&conn, &src).into_iter().collect();
        assert_eq!(got["MIRA cole"].as_deref(), Some(mira.as_str()));
        assert_eq!(got["the ferrywoman"].as_deref(), Some(mira.as_str()));
        // 'old harbour' is no longer a name: it resolves through the slug redirect
        assert_eq!(got["old harbour"].as_deref(), Some(home.as_str()));
        assert_eq!(got["new-harbour"].as_deref(), Some(home.as_str()), "slug form resolves too");
        assert_eq!(got["Zoë"], None);
        assert_eq!(got["nobody"], None);
    }

    #[test]
    fn unicode_names_resolve_case_insensitively() {
        let (conn, w) = setup();
        let z = create_entry(&conn, &w, "character", "Éowyn Ærin").unwrap().summary.id;
        let src = create_entry(&conn, &w, "concept", "S").unwrap().summary.id;
        body(&conn, &src, doc(vec![para(vec![txt("[[éowyn ærin]]")])]));
        assert_eq!(links(&conn, &src), vec![("éowyn ærin".to_string(), Some(z))]);
    }

    #[test]
    fn name_beats_alias_and_ambiguous_aliases_lose() {
        let (conn, w) = setup();
        let a = create_entry(&conn, &w, "character", "Will").unwrap().summary.id;
        let b = create_entry(&conn, &w, "character", "William").unwrap().summary.id;
        add_alias(&conn, &b, "will", "nickname", false, true).unwrap(); // ambiguous alias on William
        let c = create_entry(&conn, &w, "character", "Bill").unwrap().summary.id;
        add_alias(&conn, &c, "Wills", "nickname", false, false).unwrap();
        let d = create_entry(&conn, &w, "character", "Wilma").unwrap().summary.id;
        add_alias(&conn, &d, "Wills", "nickname", false, false).unwrap(); // tie: earlier entry wins
        let src = create_entry(&conn, &w, "concept", "S").unwrap().summary.id;
        body(&conn, &src, doc(vec![para(vec![txt("[[Will]] [[Wills]]")])]));
        let got: HashMap<_, _> = links(&conn, &src).into_iter().collect();
        assert_eq!(got["Will"].as_deref(), Some(a.as_str()), "a name beats an alias");
        assert_eq!(got["Wills"].as_deref(), Some(c.as_str()), "ties go to the earlier entry");
    }

    #[test]
    fn stored_id_survives_a_rename_and_falls_back_after_delete() {
        let (conn, w) = setup();
        let mira = create_entry(&conn, &w, "character", "Mira").unwrap().summary.id;
        let src = create_entry(&conn, &w, "concept", "S").unwrap().summary.id;
        body(&conn, &src, doc(vec![para(vec![link_node("Mira", Some(&mira)), txt(" [[Mira]]")])]));
        assert_eq!(links(&conn, &src), vec![("Mira".to_string(), Some(mira.clone()))]);
        // rename: 'Mira' stops being a name, but the stored id (and the slug redirect) keep the link alive
        update_entry(&conn, &mira, EntryUpdate { name: Some("Miranda".into()), ..Default::default() }).unwrap();
        assert_eq!(links(&conn, &src), vec![("Mira".to_string(), Some(mira.clone()))]);
        delete_entry(&conn, &mira).unwrap();
        assert_eq!(links(&conn, &src), vec![("Mira".to_string(), None)]);
    }

    #[test]
    fn rebuild_on_save_replaces_the_rows_and_dedupes() {
        let (conn, w) = setup();
        let a = create_entry(&conn, &w, "character", "Ann").unwrap().summary.id;
        let src = create_entry(&conn, &w, "concept", "S").unwrap().summary.id;
        body(&conn, &src, doc(vec![para(vec![txt("[[Ann]] [[Ann]] [[ann]] [[Gone]]")])]));
        assert_eq!(links(&conn, &src).len(), 3, "exact text is the key; 'Ann' twice is one row");
        body(&conn, &src, doc(vec![para(vec![txt("plain")])]));
        assert!(links(&conn, &src).is_empty());
        body(&conn, &src, doc(vec![para(vec![txt("[[Ann]]")])]));
        assert_eq!(links(&conn, &src), vec![("Ann".to_string(), Some(a))]);
        // an update that doesn't touch the body keeps the rows
        update_entry(&conn, &src, EntryUpdate { summary: Some(Some("x".into())), ..Default::default() }).unwrap();
        assert_eq!(links(&conn, &src).len(), 1);
    }

    #[test]
    fn world_changes_re_resolve_every_entry() {
        let (conn, w) = setup();
        let src = create_entry(&conn, &w, "concept", "S").unwrap().summary.id;
        body(&conn, &src, doc(vec![para(vec![txt("[[Bran]] [[the Smith]]")])]));
        assert!(links(&conn, &src).iter().all(|l| l.1.is_none()));
        // creating the entry resolves the broken link
        let bran = create_entry(&conn, &w, "character", "Bran").unwrap().summary.id;
        let got: HashMap<_, _> = links(&conn, &src).into_iter().collect();
        assert_eq!(got["Bran"].as_deref(), Some(bran.as_str()));
        assert_eq!(got["the Smith"], None);
        // adding an alias resolves another
        let alias = add_alias(&conn, &bran, "the Smith", "title", false, false).unwrap();
        let got: HashMap<_, _> = links(&conn, &src).into_iter().collect();
        assert_eq!(got["the Smith"].as_deref(), Some(bran.as_str()));
        // editing then deleting the alias breaks it again
        let aid = alias.aliases.iter().find(|a| a.alias == "the Smith").unwrap().id.clone();
        update_alias(&conn, &aid, AliasUpdate { alias: Some("the Mason".into()), ..Default::default() }).unwrap();
        assert_eq!(links(&conn, &src).into_iter().find(|l| l.0 == "the Smith").unwrap().1, None);
        // deleting the target entry breaks its links
        delete_entry(&conn, &bran).unwrap();
        assert!(links(&conn, &src).iter().all(|l| l.1.is_none()));
        let n: i64 = conn.query_row("SELECT count(*) FROM entry_links WHERE source_entry_id=?1", [&src], |r| r.get(0)).unwrap();
        assert_eq!(n, 2, "the rows stay, with a NULL target");
    }

    #[test]
    fn backlinks_group_by_source_and_skip_self() {
        let (conn, w) = setup();
        let t = create_entry(&conn, &w, "place", "Harbour").unwrap().summary.id;
        let a = create_entry(&conn, &w, "character", "Ann").unwrap().summary.id;
        let b = create_entry(&conn, &w, "event", "Battle").unwrap().summary.id;
        body(&conn, &a, doc(vec![para(vec![txt("[[Harbour]] and [[harbour]]")])]));
        body(&conn, &b, doc(vec![para(vec![txt("[[Harbour]] [[Ann]]")])]));
        body(&conn, &t, doc(vec![para(vec![txt("[[Harbour]] self")])]));
        let bl = entry_backlinks(&conn, &t).unwrap();
        assert_eq!(bl.iter().map(|b| b.source_name.as_str()).collect::<Vec<_>>(), vec!["Ann", "Battle"]);
        assert_eq!(bl[0].texts, vec!["Harbour", "harbour"]);
        assert_eq!(bl[0].source_type, "character");
        assert_eq!(entry_backlinks(&conn, &a).unwrap().len(), 1);
        assert!(entry_backlinks(&conn, "nope").is_err());
    }

    #[test]
    fn broken_links_are_listed_per_world() {
        let (conn, w) = setup();
        let a = create_entry(&conn, &w, "character", "Ann").unwrap().summary.id;
        create_entry(&conn, &w, "character", "Bob").unwrap();
        body(&conn, &a, doc(vec![para(vec![txt("[[Bob]] [[Nobody]] [[Nowhere]]")])]));
        let bl = broken_links(&conn, &w).unwrap();
        assert_eq!(bl.iter().map(|b| b.target_text.as_str()).collect::<Vec<_>>(), vec!["Nobody", "Nowhere"]);
        assert_eq!(bl[0].source_name, "Ann");
        assert!(broken_links(&conn, "other-world").unwrap().is_empty());
    }

    #[test]
    fn slug_resolution_follows_redirects() {
        let (conn, w) = setup();
        let e = create_entry(&conn, &w, "character", "Mira").unwrap().summary.id;
        update_entry(&conn, &e, EntryUpdate { name: Some("Miranda".into()), ..Default::default() }).unwrap();
        let live = resolve_slug(&conn, &w, "miranda").unwrap().unwrap();
        assert!(!live.redirected && live.entry_id == e);
        let old = resolve_slug(&conn, &w, "mira").unwrap().unwrap();
        assert!(old.redirected && old.slug == "miranda");
        assert!(resolve_slug(&conn, &w, "nobody").unwrap().is_none());
        assert!(resolve_slug(&conn, "other", "miranda").unwrap().is_none());
    }

    #[test]
    fn entry_links_resolve_targets_for_display() {
        let (conn, w) = setup();
        let a = create_entry(&conn, &w, "character", "Ann").unwrap().summary.id;
        update_entry(&conn, &a, EntryUpdate { summary: Some(Some("A sailor".into())), ..Default::default() }).unwrap();
        let s = create_entry(&conn, &w, "concept", "S").unwrap().summary.id;
        body(&conn, &s, doc(vec![para(vec![txt("[[Ann]] [[Zed]]")])]));
        let l = entry_links(&conn, &s).unwrap();
        assert_eq!(l[0].target.as_ref().unwrap().summary.as_deref(), Some("A sailor"));
        assert_eq!(l[0].target.as_ref().unwrap().slug, "ann");
        assert!(l[1].target.is_none());
    }

    #[test]
    fn first_appearance_is_the_earliest_chapter() {
        use crate::commands::chapters::*;
        let (conn, w) = setup();
        let book = ensure_default_book(&conn).unwrap();
        let e = create_entry(&conn, &w, "character", "Mira").unwrap().summary.id;
        let c1 = create_chapter(&conn, &book.book_id, "chapter", None, "One", None).unwrap();
        let c2 = create_chapter(&conn, &book.book_id, "chapter", None, "Two", None).unwrap();
        let text = |t: &str| json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":t}]}]}).to_string();
        assert!(first_appearance(&conn, &e).unwrap().is_none());
        save_chapter_content(&conn, &c2.id, &text("Mira arrives."), 300).unwrap();
        assert_eq!(first_appearance(&conn, &e).unwrap().unwrap().chapter_id, c2.id);
        save_chapter_content(&conn, &c1.id, &text("Mira first."), 300).unwrap();
        assert_eq!(first_appearance(&conn, &e).unwrap().unwrap().chapter_id, c1.id);
    }
}
