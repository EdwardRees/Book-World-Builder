//! Full-text search (FTS5) over entries and chapters, and the alias-aware manuscript find.
//!
//! The indexes (`entries_fts`, `chapters_fts`, and `facts_fts` from migration 0011) are maintained by SQL triggers, so every write
//! path keeps them in sync. Entry bodies are indexed through the derived `entries.body_text` column (plain
//! text, never TipTap JSON); chapters through `chapters.plain_text`.
//!
//! User input never reaches FTS5 syntax: [`fts_query`] reduces it to word tokens and emits each as a quoted
//! prefix term (`"mir"*`), joined by AND.
//!
//! Snippets mark matches with the control characters [`HIT_START`] / [`HIT_END`] instead of HTML, because the
//! text is user content. The UI splits on them (`snippetParts` in `src/lib/wiki/snippet.ts`).

use crate::db::DbResult;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const HIT_START: char = '\u{1}';
pub const HIT_END: char = '\u{2}';
const MAX_TOKENS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchScope {
    All,
    Entries,
    Chapters,
    /// Only story-lens fact text (`facts_fts`, migration 0011).
    Facts,
}

/// A story-lens fact whose text matched. The lens page opens it at `/lens?mode=fact&fact=<id>`.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct FactHit {
    pub id: String,
    /// Matches wrapped in HIT_START/HIT_END.
    pub snippet: String,
    pub is_true: bool,
    pub about_entry_id: Option<String>,
    pub about_entry_name: Option<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct EntryHit {
    pub id: String,
    pub name: String,
    pub slug: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    pub summary: Option<String>,
    pub snippet: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct ChapterHit {
    pub chapter_id: String,
    pub book_id: String,
    pub book_title: String,
    pub kind: String,
    pub number_label: Option<String>,
    pub title: String,
    pub position: i64,
    /// Text around the match; None when the chapter was found only through an entry's aliases and has
    /// no readable context. Matches are wrapped in HIT_START/HIT_END.
    pub snippet: Option<String>,
    /// Entries (by name) whose name or aliases appear in the chapter, for alias-expanded finds.
    pub via_entries: Vec<ViaEntry>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct ViaEntry {
    pub entry_id: String,
    pub name: String,
    pub mention_count: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq, Default)]
pub struct SearchResults {
    pub entries: Vec<EntryHit>,
    pub chapters: Vec<ChapterHit>,
    /// Facts whose text matches (scope `all` and `facts`).
    pub facts: Vec<FactHit>,
}

/// Turns free text into a safe FTS5 query, or None when it has no searchable word.
pub fn fts_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .take(MAX_TOKENS)
        .map(|t| format!("\"{}\"*", t.replace('"', "\"\"")))
        .collect();
    if terms.is_empty() { None } else { Some(terms.join(" ")) }
}

fn entry_hits(conn: &Connection, world_id: &str, q: &str, limit: usize) -> DbResult<Vec<EntryHit>> {
    let mut st = conn.prepare(
        "SELECT f.entry_id, snippet(entries_fts, -1, ?3, ?4, '…', 14), e.name, e.slug, e.type, e.summary
         FROM entries_fts f JOIN entries e ON e.id = f.entry_id
         WHERE entries_fts MATCH ?1 AND f.world_id = ?2
         ORDER BY bm25(entries_fts, 0, 0, 10, 6, 3, 1), e.name COLLATE NOCASE LIMIT ?5",
    )?;
    let rows = st.query_map(params![q, world_id, HIT_START.to_string(), HIT_END.to_string(), limit as i64], |r| {
        Ok(EntryHit { id: r.get(0)?, snippet: r.get(1)?, name: r.get(2)?, slug: r.get(3)?, entry_type: r.get(4)?, summary: r.get(5)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Facts of the world whose text matches. Joined back to `facts` (and its subject entry, which may be gone) at query
/// time, so an index row without a live fact never shows.
fn fact_hits(conn: &Connection, world_id: &str, q: &str, limit: usize) -> DbResult<Vec<FactHit>> {
    let mut st = conn.prepare(
        "SELECT x.id, snippet(facts_fts, 2, ?3, ?4, '…', 16), x.is_true, e.id, e.name
         FROM facts_fts f JOIN facts x ON x.id = f.fact_id AND x.world_id = f.world_id
         LEFT JOIN entries e ON e.id = x.about_entry_id
         WHERE facts_fts MATCH ?1 AND f.world_id = ?2
         ORDER BY bm25(facts_fts, 0, 0, 1), x.created_at, x.id LIMIT ?5",
    )?;
    let rows = st.query_map(params![q, world_id, HIT_START.to_string(), HIT_END.to_string(), limit as i64], |r| {
        Ok(FactHit { id: r.get(0)?, snippet: r.get(1)?, is_true: r.get::<_, i64>(2)? != 0, about_entry_id: r.get(3)?, about_entry_name: r.get(4)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Chapter id, ordering key (story order) and display fields.
type ChapterRow = ((i64, String, String, i64), ChapterHit);

fn chapter_row(conn: &Connection, id: &str, snippet: Option<String>) -> DbResult<Option<ChapterRow>> {
    Ok(conn
        .query_row(
            "SELECT b.series_order, b.created_at, b.id, c.position, c.id, b.title, c.kind, c.number_label, c.title
             FROM chapters c JOIN books b ON b.id = c.book_id WHERE c.id=?1",
            [id],
            |r| {
                Ok((
                    (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?),
                    ChapterHit {
                        chapter_id: r.get(4)?,
                        book_id: r.get(2)?,
                        book_title: r.get(5)?,
                        kind: r.get(6)?,
                        number_label: r.get(7)?,
                        title: r.get(8)?,
                        position: r.get(3)?,
                        snippet: snippet.clone(),
                        via_entries: vec![],
                    },
                ))
            },
        )
        .optional()?)
}

fn chapter_text_hits(conn: &Connection, world_id: &str, q: &str, limit: usize) -> DbResult<Vec<ChapterRow>> {
    let mut st = conn.prepare(
        "SELECT chapter_id, snippet(chapters_fts, -1, ?3, ?4, '…', 16) FROM chapters_fts
         WHERE chapters_fts MATCH ?1 AND world_id = ?2 ORDER BY bm25(chapters_fts, 0, 0, 5, 1) LIMIT ?5",
    )?;
    let found: Vec<(String, String)> = st
        .query_map(params![q, world_id, HIT_START.to_string(), HIT_END.to_string(), limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut out = vec![];
    for (id, snip) in found {
        if let Some(row) = chapter_row(conn, &id, Some(snip))? {
            out.push(row);
        }
    }
    Ok(out)
}

/// Searches entry names, aliases, summaries and bodies, chapter titles and text, and story-lens fact text. Results are ranked by
/// relevance (names weigh most). Blank or symbol-only input gives empty results.
pub fn search(conn: &Connection, world_id: &str, query: &str, scope: SearchScope, limit: usize) -> DbResult<SearchResults> {
    let Some(q) = fts_query(query) else { return Ok(SearchResults::default()) };
    let limit = limit.clamp(1, 200);
    let mut res = SearchResults::default();
    if matches!(scope, SearchScope::All | SearchScope::Entries) {
        res.entries = entry_hits(conn, world_id, &q, limit)?;
    }
    if matches!(scope, SearchScope::All | SearchScope::Chapters) {
        res.chapters = chapter_text_hits(conn, world_id, &q, limit)?.into_iter().map(|(_, c)| c).collect();
    }
    if matches!(scope, SearchScope::All | SearchScope::Facts) {
        res.facts = fact_hits(conn, world_id, &q, limit)?;
    }
    Ok(res)
}

// ---------------------------------------------------------------
// Manuscript find with alias expansion
// ---------------------------------------------------------------

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct FoundEntry {
    pub entry_id: String,
    pub name: String,
    pub slug: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    /// The alias that equals the query (the entry's name when `via_name`).
    pub matched: String,
    /// Every name the find expanded to.
    pub terms: Vec<String>,
}

#[derive(Debug, Serialize, Clone, PartialEq, Default)]
pub struct ManuscriptFind {
    /// Entries whose name or alias is exactly the query (ignoring case); their chapters are included below.
    pub entries: Vec<FoundEntry>,
    /// Chapters in story order: text matches for the query plus, when `expand_aliases`, chapters where any
    /// alias of a matched entry appears (from the mentions index).
    pub chapters: Vec<ChapterHit>,
}

fn context_snippet(text: &str, char_offset: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let start = char_offset.saturating_sub(40);
    let end = (char_offset + 80).min(chars.len());
    let mut s: String = chars[start.min(chars.len())..end].iter().collect::<String>().replace('\n', " ");
    if start > 0 {
        s.insert(0, '…');
    }
    if end < chars.len() {
        s.push('…');
    }
    s
}

/// Manuscript find. Always a prefix text search of chapter titles and text. With `expand_aliases`, a query
/// that is exactly an entry's name or alias also finds every chapter where *any* of that entry's names
/// appear, using the mentions index (so searching "Mira" finds "the Ferrywoman"), in story order. Ambiguous
/// aliases the author has not resolved are not counted by the scanner, so they are not found this way either.
pub fn find_in_manuscript(conn: &Connection, world_id: &str, query: &str, expand_aliases: bool, limit: usize) -> DbResult<ManuscriptFind> {
    let limit = limit.clamp(1, 500);
    let mut merged: HashMap<String, ChapterRow> = HashMap::new();
    if let Some(q) = fts_query(query) {
        for (key, hit) in chapter_text_hits(conn, world_id, &q, limit)? {
            merged.insert(hit.chapter_id.clone(), (key, hit));
        }
    }
    let mut found: Vec<FoundEntry> = vec![];
    let wanted = query.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if expand_aliases && !wanted.is_empty() {
        let mut st = conn.prepare(
            "SELECT e.id, e.name, e.type, a.alias, e.slug FROM aliases a JOIN entries e ON e.id = a.entry_id
             WHERE e.world_id=?1 ORDER BY e.name COLLATE NOCASE, e.id, (a.kind='primary') DESC, a.alias COLLATE NOCASE",
        )?;
        let rows: Vec<(String, String, String, String, String)> =
            st.query_map([world_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<Result<_, _>>()?;
        let mut by_entry: Vec<(String, String, String, String, Vec<String>)> = vec![];
        for (id, name, ty, alias, slug) in rows {
            match by_entry.last_mut() {
                Some(e) if e.0 == id => e.4.push(alias),
                _ => by_entry.push((id, name, ty, slug, vec![alias])),
            }
        }
        for (id, name, ty, slug, aliases) in by_entry {
            let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
            let matched = std::iter::once(&name).chain(aliases.iter()).find(|a| norm(a) == wanted).cloned();
            if let Some(matched) = matched {
                let mut terms = aliases.clone();
                if !terms.contains(&name) {
                    terms.insert(0, name.clone());
                }
                found.push(FoundEntry { entry_id: id, name, slug, entry_type: ty, matched, terms });
            }
        }
        let mut st = conn.prepare(
            "SELECT m.chapter_id, m.mention_count, m.first_offset, c.plain_text FROM mentions m
             JOIN chapters c ON c.id = m.chapter_id WHERE m.entry_id=?1",
        )?;
        for f in &found {
            let rows: Vec<(String, i64, Option<i64>, String)> = st
                .query_map([&f.entry_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<Result<_, _>>()?;
            for (chapter_id, count, offset, text) in rows {
                let via = ViaEntry { entry_id: f.entry_id.clone(), name: f.name.clone(), mention_count: count };
                if let Some((_, hit)) = merged.get_mut(&chapter_id) {
                    hit.via_entries.push(via);
                    continue;
                }
                let snippet = offset.map(|o| context_snippet(&text, o.max(0) as usize));
                if let Some((key, mut hit)) = chapter_row(conn, &chapter_id, snippet)? {
                    hit.via_entries.push(via);
                    merged.insert(chapter_id, (key, hit));
                }
            }
        }
    }
    let mut out: Vec<ChapterRow> = merged.into_values().collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(ManuscriptFind { entries: found, chapters: out.into_iter().map(|(_, c)| c).take(limit).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::*;
    use crate::commands::entries::*;
    use crate::db::open_in_memory;
    use serde_json::json;

    fn setup() -> (Connection, crate::commands::chapters::BookInfo) {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        (conn, b)
    }
    fn doc(t: &str) -> String {
        json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":t}]}]}).to_string()
    }
    fn chapter(conn: &Connection, b: &crate::commands::chapters::BookInfo, title: &str, text: &str) -> String {
        let ch = create_chapter(conn, &b.book_id, "chapter", None, title, None).unwrap();
        save_chapter_content(conn, &ch.id, &doc(text), 300).unwrap();
        ch.id
    }
    fn entry_ids(r: &SearchResults) -> Vec<&str> {
        r.entries.iter().map(|e| e.name.as_str()).collect()
    }
    fn fts_rows(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn bundled_sqlite_has_fts5() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE VIRTUAL TABLE t USING fts5(x); INSERT INTO t(x) VALUES ('hello world');").unwrap();
        let n: i64 = conn.query_row("SELECT count(*) FROM t WHERE t MATCH 'hel*'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn query_builder_quotes_everything() {
        assert_eq!(fts_query("Mira cole").unwrap(), "\"Mira\"* \"cole\"*");
        assert_eq!(fts_query("  \"quoted\" AND NOT (x) ").unwrap(), "\"quoted\"* \"AND\"* \"NOT\"* \"x\"*");
        assert_eq!(fts_query("it's").unwrap(), "\"it\"* \"s\"*");
        assert_eq!(fts_query("Zoë-Ann").unwrap(), "\"Zoë\"* \"Ann\"*");
        assert!(fts_query("").is_none());
        assert!(fts_query(" \"*^-:() ").is_none());
        assert_eq!(fts_query(&"a ".repeat(40)).unwrap().matches('*').count(), MAX_TOKENS);
    }

    #[test]
    fn special_characters_never_cause_a_syntax_error() {
        let (conn, b) = setup();
        create_entry(&conn, &b.world_id, "character", "Mira").unwrap();
        chapter(&conn, &b, "One", "Mira said \"hello\" (twice) * ^ - : NEAR/2 OR AND NOT");
        for q in [
            "\"", "\"\"", "'", "*", "^", "(", ")", "-", ":", "a:b", "x AND", "OR", "NOT", "NEAR(a b)", "col:val", "mira*", "\\", "%", "_",
            "title:one", "{a b}", "a\"b", "--", "😀", "\0", "\n", "Mira\"; DROP TABLE entries;--", "+-*/",
        ] {
            search(&conn, &b.world_id, q, SearchScope::All, 20).unwrap_or_else(|e| panic!("{q:?}: {e}"));
            find_in_manuscript(&conn, &b.world_id, q, true, 20).unwrap_or_else(|e| panic!("{q:?}: {e}"));
        }
        let r = search(&conn, &b.world_id, "NEAR/9 \"hello\"", SearchScope::Chapters, 10).unwrap();
        assert_eq!(r.chapters.len(), 0, "'near' is just a word, and it matches nothing here");
        assert_eq!(search(&conn, &b.world_id, "hello twice", SearchScope::Chapters, 10).unwrap().chapters.len(), 1);
        assert!(search(&conn, &b.world_id, "   ", SearchScope::All, 10).unwrap().entries.is_empty());
    }

    #[test]
    fn entries_are_indexed_on_create_update_alias_and_delete() {
        let (conn, b) = setup();
        let w = &b.world_id;
        let e = create_entry(&conn, w, "character", "Mira Cole").unwrap().summary.id;
        assert_eq!(entry_ids(&search(&conn, w, "mira", SearchScope::Entries, 10).unwrap()), vec!["Mira Cole"]);
        assert_eq!(entry_ids(&search(&conn, w, "col", SearchScope::Entries, 10).unwrap()), vec!["Mira Cole"], "prefix match");

        update_entry(&conn, &e, EntryUpdate { summary: Some(Some("A ferrywoman of the delta".into())), ..Default::default() }).unwrap();
        assert_eq!(entry_ids(&search(&conn, w, "ferrywoman delta", SearchScope::Entries, 10).unwrap()), vec!["Mira Cole"]);

        let body = json!({"type":"doc","content":[{"type":"paragraph","content":[
            {"type":"text","text":"She hides a lantern "},{"type":"wikiLink","attrs":{"target":"Old Harbour","entryId":null}},{"type":"text","text":" beneath."}]}]});
        update_entry(&conn, &e, EntryUpdate { body: Some(body.to_string()), ..Default::default() }).unwrap();
        let r = search(&conn, w, "lantern", SearchScope::Entries, 10).unwrap();
        assert_eq!(entry_ids(&r), vec!["Mira Cole"]);
        assert!(r.entries[0].snippet.contains(HIT_START), "match is marked");
        assert!(!r.entries[0].snippet.contains("\"type\""), "no JSON syntax is indexed");
        assert!(search(&conn, w, "attrs entryId", SearchScope::Entries, 10).unwrap().entries.is_empty());
        assert_eq!(entry_ids(&search(&conn, w, "harbour", SearchScope::Entries, 10).unwrap()), vec!["Mira Cole"], "link text is searchable");

        add_alias(&conn, &e, "the Ferryman's Daughter", "title", false, false).unwrap();
        assert_eq!(entry_ids(&search(&conn, w, "daughter", SearchScope::Entries, 10).unwrap()), vec!["Mira Cole"]);
        let a = get_entry(&conn, &e).unwrap().aliases.into_iter().find(|a| a.alias.starts_with("the Ferry")).unwrap();
        update_alias(&conn, &a.id, AliasUpdate { alias: Some("the Heron".into()), ..Default::default() }).unwrap();
        assert!(search(&conn, w, "daughter", SearchScope::Entries, 10).unwrap().entries.is_empty());
        assert_eq!(entry_ids(&search(&conn, w, "heron", SearchScope::Entries, 10).unwrap()), vec!["Mira Cole"]);
        delete_alias(&conn, &a.id).unwrap();
        assert!(search(&conn, w, "heron", SearchScope::Entries, 10).unwrap().entries.is_empty());

        update_entry(&conn, &e, EntryUpdate { name: Some("Miranda Cole".into()), ..Default::default() }).unwrap();
        assert_eq!(entry_ids(&search(&conn, w, "miranda", SearchScope::Entries, 10).unwrap()), vec!["Miranda Cole"]);
        assert_eq!(fts_rows(&conn, "entries_fts"), 1, "no duplicate rows after updates");

        delete_entry(&conn, &e).unwrap();
        assert!(search(&conn, w, "miranda", SearchScope::All, 10).unwrap().entries.is_empty());
        assert_eq!(fts_rows(&conn, "entries_fts"), 0);
    }

    #[test]
    fn diacritics_and_case_are_ignored() {
        let (conn, b) = setup();
        create_entry(&conn, &b.world_id, "place", "Zoë's Café").unwrap();
        assert_eq!(entry_ids(&search(&conn, &b.world_id, "CAFE zoe", SearchScope::All, 10).unwrap()), vec!["Zoë's Café"]);
    }

    #[test]
    fn chapters_are_indexed_on_save_title_change_and_delete() {
        let (conn, b) = setup();
        let w = &b.world_id;
        let c = chapter(&conn, &b, "The Ferry", "The lantern swung over the black water.");
        let r = search(&conn, w, "lantern water", SearchScope::Chapters, 10).unwrap();
        assert_eq!(r.chapters.len(), 1);
        assert_eq!(r.chapters[0].chapter_id, c);
        assert!(r.chapters[0].snippet.as_ref().unwrap().contains(HIT_START));
        assert!(r.entries.is_empty(), "scope");
        assert_eq!(search(&conn, w, "ferry", SearchScope::Chapters, 10).unwrap().chapters.len(), 1, "titles are searched");

        save_chapter_content(&conn, &c, &doc("Now only fog remained."), 300).unwrap();
        assert!(search(&conn, w, "lantern", SearchScope::Chapters, 10).unwrap().chapters.is_empty());
        assert_eq!(search(&conn, w, "fog", SearchScope::Chapters, 10).unwrap().chapters.len(), 1);
        update_chapter_meta(&conn, &c, ChapterMeta { title: Some("Harbour".into()), ..Default::default() }).unwrap();
        assert!(search(&conn, w, "ferry", SearchScope::Chapters, 10).unwrap().chapters.is_empty());
        assert_eq!(search(&conn, w, "harbour", SearchScope::Chapters, 10).unwrap().chapters.len(), 1);
        assert_eq!(fts_rows(&conn, "chapters_fts"), 1);

        delete_chapter(&conn, &c).unwrap();
        assert_eq!(fts_rows(&conn, "chapters_fts"), 0);
    }

    #[test]
    fn deleting_a_book_clears_its_chapters_from_the_index() {
        let (conn, b) = setup();
        chapter(&conn, &b, "A", "alpha");
        chapter(&conn, &b, "B", "beta");
        assert_eq!(fts_rows(&conn, "chapters_fts"), 2);
        conn.execute("DELETE FROM books WHERE id=?1", [&b.book_id]).unwrap();
        assert_eq!(fts_rows(&conn, "chapters_fts"), 0);
    }

    #[test]
    fn restoring_a_revision_updates_the_index() {
        let (conn, b) = setup();
        let c = chapter(&conn, &b, "A", "first words");
        create_manual_revision(&conn, &c).unwrap();
        save_chapter_content(&conn, &c, &doc("second words"), 300).unwrap();
        let rev = list_revisions(&conn, &c).unwrap().last().unwrap().id.clone();
        restore_revision(&conn, &rev).unwrap();
        let hit = |q: &str| search(&conn, &b.world_id, q, SearchScope::Chapters, 5).unwrap().chapters.len();
        assert_eq!(hit("first") + hit("second"), 1);
    }

    #[test]
    fn results_are_scoped_to_the_world_and_ranked_by_relevance() {
        let (conn, b) = setup();
        let w = &b.world_id;
        let other = "other-world";
        conn.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES (?1,'Other','2020','2020')", [other]).unwrap();
        create_entry(&conn, other, "character", "Mira Elsewhere").unwrap();
        let named = create_entry(&conn, w, "character", "Mira").unwrap().summary.id;
        let mentioned = create_entry(&conn, w, "place", "Harbour").unwrap().summary.id;
        update_entry(&conn, &mentioned, EntryUpdate { summary: Some(Some("Where Mira once sailed from".into())), ..Default::default() }).unwrap();
        let r = search(&conn, w, "mira", SearchScope::Entries, 10).unwrap();
        assert_eq!(r.entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), vec![named.as_str(), mentioned.as_str()]);
    }

    #[test]
    fn manuscript_find_expands_to_aliases_via_mentions() {
        let (conn, b) = setup();
        let w = &b.world_id;
        let mira = create_entry(&conn, w, "character", "Mira Cole").unwrap().summary.id;
        add_alias(&conn, &mira, "Mira", "nickname", false, false).unwrap();
        add_alias(&conn, &mira, "the Ferrywoman", "title", false, false).unwrap();
        let c1 = chapter(&conn, &b, "One", "The Ferrywoman poled the boat across.");
        let c2 = chapter(&conn, &b, "Two", "Nobody mentioned anyone here.");
        let c3 = chapter(&conn, &b, "Three", "Later, Mira smiled. Mira Cole waved.");

        // plain text search finds only literal text
        let plain = find_in_manuscript(&conn, w, "mira", false, 50).unwrap();
        assert_eq!(plain.chapters.iter().map(|c| c.chapter_id.as_str()).collect::<Vec<_>>(), vec![c3.as_str()]);
        assert!(plain.entries.is_empty());

        // expanded: also the chapter where only an alias appears, in story order
        let f = find_in_manuscript(&conn, w, "Mira", true, 50).unwrap();
        assert_eq!(f.entries.len(), 1);
        assert_eq!(f.entries[0].matched, "Mira");
        assert!(f.entries[0].terms.contains(&"the Ferrywoman".to_string()));
        assert_eq!(f.chapters.iter().map(|c| c.chapter_id.as_str()).collect::<Vec<_>>(), vec![c1.as_str(), c3.as_str()]);
        assert!(!f.chapters.iter().any(|c| c.chapter_id == c2));
        let alias_only = &f.chapters[0];
        assert_eq!(alias_only.via_entries[0].name, "Mira Cole");
        assert!(alias_only.snippet.as_ref().unwrap().contains("Ferrywoman"), "context around the alias is shown");
        assert!(f.chapters[1].snippet.as_ref().unwrap().contains(HIT_START), "a literal match keeps its marked snippet");
        assert_eq!(f.chapters[1].via_entries.len(), 1, "and also records the entry");

        // searching by an alias works the same way, ignoring case and spacing
        let g = find_in_manuscript(&conn, w, "  THE   ferrywoman ", true, 50).unwrap();
        assert_eq!(g.entries[0].entry_id, mira);
        assert_eq!(g.chapters.len(), 2);

        // a query that is not an exact name/alias expands nothing
        let h = find_in_manuscript(&conn, w, "Mir", true, 50).unwrap();
        assert!(h.entries.is_empty());
        assert_eq!(h.chapters.len(), 1, "text prefix match only");
        // blank query
        assert!(find_in_manuscript(&conn, w, "  ", true, 50).unwrap().chapters.is_empty());
    }

    #[test]
    fn existing_data_is_indexed_by_the_migration_backfill() {
        // A version-1 database with data, upgraded by the real migration path.
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch(crate::db::MIGRATIONS[0].1).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','W','t','t')", []).unwrap();
        conn.execute("INSERT INTO books (id, world_id, title, series_order, created_at, updated_at) VALUES ('b','w','B',1,'t','t')", []).unwrap();
        conn.execute("INSERT INTO chapters (id, book_id, position, title, plain_text, created_at, updated_at) VALUES ('c','b',1,'T','harbour fog','t','t')", []).unwrap();
        let body = json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Sails from [[Harbour]] at dawn"}]}]}).to_string();
        conn.execute("INSERT INTO entries (id, world_id, type, name, slug, body, created_at, updated_at) VALUES ('e1','w','character','Ann','ann',?1,'t','t')", [&body]).unwrap();
        conn.execute("INSERT INTO entries (id, world_id, type, name, slug, created_at, updated_at) VALUES ('e2','w','place','Harbour','harbour','t','t')", []).unwrap();
        conn.execute("INSERT INTO aliases (id, entry_id, alias, kind) VALUES ('a1','e1','Ann','primary'), ('a2','e1','the Sailor','title')", []).unwrap();

        crate::db::migrate(&conn).unwrap();
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v as usize, crate::db::MIGRATIONS.len());
        let r = search(&conn, "w", "dawn", SearchScope::All, 10).unwrap();
        assert_eq!(entry_ids(&r), vec!["Ann"], "bodies are indexed as text");
        assert_eq!(search(&conn, "w", "sailor", SearchScope::Entries, 10).unwrap().entries.len(), 1, "aliases too");
        assert_eq!(search(&conn, "w", "fog", SearchScope::Chapters, 10).unwrap().chapters.len(), 1);
        let l = crate::commands::links::entry_links(&conn, "e1").unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].target.as_ref().unwrap().id, "e2", "links are backfilled and resolved");
        // idempotent
        crate::db::migrate(&conn).unwrap();
        assert_eq!(fts_rows(&conn, "entries_fts"), 2);
        let (t, b): (Option<String>, Option<String>) =
            conn.query_row("SELECT template_id, builtin_template FROM entries WHERE id='e1'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert!(t.is_none() && b.is_none(), "existing entries are untouched");
    }

    fn fact(conn: &Connection, world: &str, text: &str, about: Option<&str>) -> String {
        use crate::commands::knowledge::{create_fact, FactEdit};
        create_fact(conn, world, FactEdit { text: text.into(), about_entry_id: about.map(str::to_string), is_true: true, from_chapter_id: None, reveal_chapter_id: None }).unwrap().id
    }
    fn fact_ids(r: &SearchResults) -> Vec<&str> {
        r.facts.iter().map(|f| f.id.as_str()).collect()
    }

    #[test]
    fn fact_text_is_searchable_and_follows_edits_and_deletes() {
        use crate::commands::knowledge::{delete_fact, update_fact, FactEdit};
        let (conn, b) = setup();
        let w = &b.world_id;
        let mira = create_entry(&conn, w, "character", "Mira Cole").unwrap().summary.id;
        let f1 = fact(&conn, w, "The ferrywoman is the lost heir", Some(&mira));
        let f2 = fact(&conn, w, "Zoë keeps a café secret", None);
        let r = search(&conn, w, "heir", SearchScope::Facts, 10).unwrap();
        assert_eq!(fact_ids(&r), [f1.as_str()]);
        assert_eq!((r.facts[0].about_entry_name.as_deref(), r.facts[0].is_true), (Some("Mira Cole"), true));
        assert!(r.facts[0].snippet.contains(HIT_START) && r.facts[0].snippet.contains(HIT_END), "matches are marked");
        assert!(r.entries.is_empty() && r.chapters.is_empty(), "facts scope returns only facts");
        assert_eq!(fact_ids(&search(&conn, w, "he", SearchScope::Facts, 10).unwrap()), [f1.as_str()], "prefix match");
        assert_eq!(fact_ids(&search(&conn, w, "CAFE", SearchScope::All, 10).unwrap()), [f2.as_str()], "case and diacritics are folded; scope all includes facts");
        assert!(search(&conn, w, "heir", SearchScope::Entries, 10).unwrap().facts.is_empty());
        assert!(search(&conn, w, "heir", SearchScope::Chapters, 10).unwrap().facts.is_empty());
        // facts never leak into entry or chapter search through body_text
        assert!(search(&conn, w, "heir", SearchScope::All, 10).unwrap().entries.is_empty());
        // hostile input is quoted, not parsed
        for q in ["\"", "heir OR", "NEAR(", "heir*", "a:b", "-heir", "(heir"] {
            search(&conn, w, q, SearchScope::Facts, 10).unwrap_or_else(|e| panic!("{q:?}: {e}"));
        }
        // an edit replaces the old words; the subject entry going away keeps the fact (and its hit)
        update_fact(&conn, &f1, FactEdit { text: "The ferrywoman is a decoy".into(), about_entry_id: Some(mira.clone()), is_true: false, from_chapter_id: None, reveal_chapter_id: None }).unwrap();
        assert!(search(&conn, w, "heir", SearchScope::Facts, 10).unwrap().facts.is_empty());
        let r = search(&conn, w, "decoy", SearchScope::Facts, 10).unwrap();
        assert_eq!((fact_ids(&r), r.facts[0].is_true), (vec![f1.as_str()], false));
        delete_entry(&conn, &mira).unwrap();
        let r = search(&conn, w, "decoy", SearchScope::Facts, 10).unwrap();
        assert_eq!((fact_ids(&r), r.facts[0].about_entry_name.clone()), (vec![f1.as_str()], None));
        delete_fact(&conn, &f1).unwrap();
        assert!(search(&conn, w, "decoy", SearchScope::Facts, 10).unwrap().facts.is_empty());
        assert_eq!(fts_rows(&conn, "facts_fts"), 1, "no stale rows");
    }

    #[test]
    fn fact_search_is_limited_to_the_world_and_a_world_delete_clears_the_index() {
        let (conn, b) = setup();
        conn.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','Other','t','t')", []).unwrap();
        fact(&conn, &b.world_id, "shared words here", None);
        fact(&conn, "w2", "shared words there", None);
        assert_eq!(search(&conn, &b.world_id, "shared", SearchScope::Facts, 10).unwrap().facts.len(), 1);
        assert_eq!(search(&conn, "w2", "shared", SearchScope::Facts, 10).unwrap().facts.len(), 1);
        conn.execute("DELETE FROM worlds WHERE id='w2'", []).unwrap();
        assert_eq!(fts_rows(&conn, "facts_fts"), 1);
        assert!(search(&conn, "w2", "shared", SearchScope::Facts, 10).unwrap().facts.is_empty());
    }
}
