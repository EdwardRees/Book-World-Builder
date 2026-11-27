//! Mention scanner (IDEA.md 4.6). Mentions are derived data: they are rebuilt
//! from `chapters.plain_text` and the alias list, never edited by hand.
//!
//! The matching itself ([`Scanner`]) is pure and has no database access; the
//! functions further down load aliases once and persist results.

use crate::commands::books::STORY_ORDER;
use crate::db::{DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use unicode_segmentation::UnicodeSegmentation;

// ---------------------------------------------------------------
// Pure scanner
// ---------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct AliasDef {
    pub entry_id: String,
    pub alias: String,
    pub case_sensitive: bool,
    pub ambiguous: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EntryMention {
    pub entry_id: String,
    pub mention_count: i64,
    /// Character (not byte) offset into the scanned text.
    pub first_offset: i64,
}

/// An ambiguous alias string that occurs in the text. These are never counted
/// towards `EntryMention`; they are surfaced for the author to resolve.
#[derive(Debug, Clone, PartialEq)]
pub struct AmbiguousHit {
    /// Lowercased alias text.
    pub alias: String,
    pub count: i64,
    pub candidates: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScanResult {
    pub entries: Vec<EntryMention>,
    pub ambiguous: Vec<AmbiguousHit>,
}

struct Pattern {
    entry_id: String,
    /// Word tokens, apostrophes normalised, lowercased unless case sensitive.
    tokens: Vec<String>,
    /// Text between consecutive tokens (whitespace collapsed); len = tokens - 1.
    gaps: Vec<String>,
    case_sensitive: bool,
    ambiguous: bool,
    /// Lowercased display key used to group ambiguous hits.
    key: String,
}

pub struct Scanner {
    /// Keyed by the lowercased, apostrophe-normalised first token.
    index: HashMap<String, Vec<Pattern>>,
}

fn norm_token(t: &str, case_sensitive: bool) -> String {
    let s = t.replace(['\u{2019}', '\u{02BC}'], "'");
    if case_sensitive { s } else { s.to_lowercase() }
}

/// Collapses runs of non-newline whitespace to one space. Newlines are kept so
/// a name can't match across paragraphs.
fn collapse_gap(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for c in s.chars() {
        if c.is_whitespace() && c != '\n' {
            if !in_ws {
                out.push(' ');
            }
            in_ws = true;
        } else {
            in_ws = false;
            out.push(c);
        }
    }
    out
}

/// "Mira's" / "Mira’s" -> "Mira". None when the word isn't possessive.
fn possessive_stem(w: &str) -> Option<&str> {
    let r = w.strip_suffix(['s', 'S'])?;
    let r = r.strip_suffix(['\'', '\u{2019}', '\u{02BC}'])?;
    if r.is_empty() { None } else { Some(r) }
}

fn build_pattern(def: &AliasDef) -> Option<Pattern> {
    let alias = def.alias.trim();
    let words: Vec<(usize, &str)> = alias.unicode_word_indices().collect();
    if words.is_empty() {
        return None;
    }
    let tokens = words.iter().map(|(_, w)| norm_token(w, def.case_sensitive)).collect();
    let gaps = words
        .windows(2)
        .map(|p| collapse_gap(&alias[p[0].0 + p[0].1.len()..p[1].0]))
        .collect();
    Some(Pattern {
        entry_id: def.entry_id.clone(),
        tokens,
        gaps,
        case_sensitive: def.case_sensitive,
        ambiguous: def.ambiguous,
        key: collapse_gap(&norm_token(alias, false)),
    })
}

impl Scanner {
    pub fn new(aliases: &[AliasDef]) -> Scanner {
        let mut index: HashMap<String, Vec<Pattern>> = HashMap::new();
        for def in aliases {
            if let Some(p) = build_pattern(def) {
                let first = p.first_key();
                index.entry(first).or_default().push(p);
            }
        }
        Scanner { index }
    }

    /// Returns the end byte offset if `p` matches starting at token `i`.
    fn match_at(p: &Pattern, toks: &[(usize, &str)], i: usize, text: &str) -> Option<usize> {
        let n = p.tokens.len();
        if i + n > toks.len() {
            return None;
        }
        let mut end = 0;
        for k in 0..n {
            let (s, w) = toks[i + k];
            let last = k == n - 1;
            if k > 0 {
                let (ps, pw) = toks[i + k - 1];
                if collapse_gap(&text[ps + pw.len()..s]) != p.gaps[k - 1] {
                    return None;
                }
            }
            if norm_token(w, p.case_sensitive) == p.tokens[k] {
                end = s + w.len();
            } else if last {
                match possessive_stem(w) {
                    Some(st) if norm_token(st, p.case_sensitive) == p.tokens[k] => end = s + st.len(),
                    _ => return None,
                }
            } else {
                return None;
            }
        }
        Some(end)
    }

    /// One left-to-right pass. At each position the longest matching alias
    /// wins (most words, then most characters) and the scan resumes after it,
    /// so overlapping matches are never double counted.
    pub fn scan(&self, text: &str) -> ScanResult {
        let toks: Vec<(usize, &str)> = text.unicode_word_indices().collect();
        // entry_id -> (count, first byte offset)
        let mut counts: HashMap<&str, (i64, usize)> = HashMap::new();
        let mut amb: HashMap<&str, (i64, BTreeSet<&str>)> = HashMap::new();

        let mut i = 0;
        while i < toks.len() {
            let (start, w) = toks[i];
            let k1 = norm_token(w, false);
            let k2 = possessive_stem(w).map(|s| norm_token(s, false));
            let mut best: Option<(usize, usize)> = None;
            let mut winners: Vec<&Pattern> = Vec::new();
            for key in std::iter::once(&k1).chain(k2.as_ref()) {
                let Some(ps) = self.index.get(key) else { continue };
                for p in ps {
                    let Some(end) = Self::match_at(p, &toks, i, text) else { continue };
                    let score = (p.tokens.len(), end);
                    match best {
                        Some(b) if score < b => {}
                        Some(b) if score == b => winners.push(p),
                        _ => {
                            best = Some(score);
                            winners.clear();
                            winners.push(p);
                        }
                    }
                }
            }
            let Some((n, _)) = best else {
                i += 1;
                continue;
            };
            let mut seen: BTreeSet<&str> = BTreeSet::new();
            let mut ambiguous_here: Option<&str> = None;
            for p in &winners {
                if p.ambiguous {
                    ambiguous_here.get_or_insert(p.key.as_str());
                } else if seen.insert(p.entry_id.as_str()) {
                    let e = counts.entry(p.entry_id.as_str()).or_insert((0, start));
                    e.0 += 1;
                }
            }
            if let Some(key) = ambiguous_here {
                let e = amb.entry(key).or_insert((0, BTreeSet::new()));
                e.0 += 1;
                e.1.extend(winners.iter().map(|p| p.entry_id.as_str()));
            }
            i += n;
        }

        let mut entries: Vec<EntryMention> = counts
            .into_iter()
            .map(|(id, (count, byte))| EntryMention {
                entry_id: id.to_string(),
                mention_count: count,
                first_offset: text[..byte].chars().count() as i64,
            })
            .collect();
        entries.sort_by(|a, b| a.first_offset.cmp(&b.first_offset).then_with(|| a.entry_id.cmp(&b.entry_id)));
        let mut ambiguous: Vec<AmbiguousHit> = amb
            .into_iter()
            .map(|(alias, (count, c))| AmbiguousHit {
                alias: alias.to_string(),
                count,
                candidates: c.into_iter().map(String::from).collect(),
            })
            .collect();
        ambiguous.sort_by(|a, b| a.alias.cmp(&b.alias));
        ScanResult { entries, ambiguous }
    }
}

impl Pattern {
    fn first_key(&self) -> String {
        // Tokens may be case-preserved; the index is always lowercase.
        self.tokens[0].to_lowercase()
    }
}

// ---------------------------------------------------------------
// Persistence
// ---------------------------------------------------------------

pub fn load_aliases(conn: &Connection, world_id: &str) -> DbResult<Vec<AliasDef>> {
    let mut st = conn.prepare(
        "SELECT a.entry_id, a.alias, a.case_sensitive, a.ambiguous
         FROM aliases a JOIN entries e ON e.id = a.entry_id WHERE e.world_id = ?1",
    )?;
    let rows = st.query_map([world_id], |r| {
        Ok(AliasDef { entry_id: r.get(0)?, alias: r.get(1)?, case_sensitive: r.get::<_, i64>(2)? != 0, ambiguous: r.get::<_, i64>(3)? != 0 })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn scanner_for_world(conn: &Connection, world_id: &str) -> DbResult<Scanner> {
    Ok(Scanner::new(&load_aliases(conn, world_id)?))
}

pub fn world_of_book(conn: &Connection, book_id: &str) -> DbResult<String> {
    conn.query_row("SELECT world_id FROM books WHERE id=?1", [book_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("book {book_id}")))
}

pub(crate) fn world_of_chapter(conn: &Connection, chapter_id: &str) -> DbResult<String> {
    conn.query_row(
        "SELECT b.world_id FROM chapters c JOIN books b ON b.id = c.book_id WHERE c.id = ?1",
        [chapter_id],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| DbError::NotFound(format!("chapter {chapter_id}")))
}

/// Replaces one chapter's mention rows. Callers provide the transaction.
fn rescan_with(conn: &Connection, scanner: &Scanner, chapter_id: &str) -> DbResult<()> {
    let plain: String = conn
        .query_row("SELECT plain_text FROM chapters WHERE id=?1", [chapter_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("chapter {chapter_id}")))?;
    let result = scanner.scan(&plain);
    conn.execute("DELETE FROM mentions WHERE chapter_id=?1", [chapter_id])?;
    let mut ins = conn.prepare(
        "INSERT INTO mentions (chapter_id, entry_id, mention_count, first_offset) VALUES (?1,?2,?3,?4)",
    )?;
    for m in &result.entries {
        ins.execute(params![chapter_id, m.entry_id, m.mention_count, m.first_offset])?;
    }
    Ok(())
}

/// Rescans one chapter. Does not open a transaction: call inside the caller's.
pub fn rescan_chapter(conn: &Connection, chapter_id: &str) -> DbResult<()> {
    let world = world_of_chapter(conn, chapter_id)?;
    let scanner = scanner_for_world(conn, &world)?;
    rescan_with(conn, &scanner, chapter_id)
}

/// Rescans the given chapters, loading the alias list once.
pub fn rescan_chapters(conn: &Connection, world_id: &str, chapter_ids: &[String]) -> DbResult<()> {
    let scanner = scanner_for_world(conn, world_id)?;
    for id in chapter_ids {
        rescan_with(conn, &scanner, id)?;
    }
    Ok(())
}

fn world_chapter_ids(conn: &Connection, world_id: &str) -> DbResult<Vec<String>> {
    let mut st = conn.prepare(&format!(
        "SELECT c.id FROM chapters c JOIN books b ON b.id = c.book_id WHERE b.world_id = ?1 ORDER BY {STORY_ORDER}"
    ))?;
    let rows = st.query_map([world_id], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Rescans every chapter in the world. Does not open a transaction.
pub fn rescan_world(conn: &Connection, world_id: &str) -> DbResult<()> {
    let ids = world_chapter_ids(conn, world_id)?;
    rescan_chapters(conn, world_id, &ids)
}

// ---------------------------------------------------------------
// Ambiguous alias review
// ---------------------------------------------------------------

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct AmbiguousCandidate {
    pub entry_id: String,
    pub name: String,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct ChapterAmbiguous {
    pub alias: String,
    pub count: i64,
    pub candidates: Vec<AmbiguousCandidate>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct AmbiguousChapterCount {
    pub chapter_id: String,
    pub kind: String,
    pub number_label: Option<String>,
    pub title: String,
    pub count: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct AmbiguousReviewItem {
    pub alias: String,
    pub total_count: i64,
    pub candidates: Vec<AmbiguousCandidate>,
    pub chapters: Vec<AmbiguousChapterCount>,
}

fn candidates(conn: &Connection, ids: &[String]) -> DbResult<Vec<AmbiguousCandidate>> {
    let mut st = conn.prepare("SELECT name FROM entries WHERE id=?1")?;
    let mut out = Vec::new();
    for id in ids {
        if let Some(name) = st.query_row([id], |r| r.get::<_, String>(0)).optional()? {
            out.push(AmbiguousCandidate { entry_id: id.clone(), name });
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

/// Which ambiguous alias strings occur in one chapter, and how often.
pub fn chapter_ambiguous(conn: &Connection, chapter_id: &str) -> DbResult<Vec<ChapterAmbiguous>> {
    let world = world_of_chapter(conn, chapter_id)?;
    let scanner = scanner_for_world(conn, &world)?;
    let plain: String = conn.query_row("SELECT plain_text FROM chapters WHERE id=?1", [chapter_id], |r| r.get(0))?;
    scan_ambiguous(conn, &scanner, &plain)
}

fn scan_ambiguous(conn: &Connection, scanner: &Scanner, plain: &str) -> DbResult<Vec<ChapterAmbiguous>> {
    scanner
        .scan(plain)
        .ambiguous
        .into_iter()
        .map(|h| Ok(ChapterAmbiguous { alias: h.alias, count: h.count, candidates: candidates(conn, &h.candidates)? }))
        .collect()
}

/// Every ambiguous alias that occurs anywhere in the world, with candidates
/// and per-chapter counts. Computed on demand; it is never persisted.
pub fn ambiguous_review_list(conn: &Connection, world_id: &str) -> DbResult<Vec<AmbiguousReviewItem>> {
    let scanner = scanner_for_world(conn, world_id)?;
    let mut st = conn.prepare(&format!(
        "SELECT c.id, c.kind, c.number_label, c.title, c.plain_text FROM chapters c
         JOIN books b ON b.id = c.book_id WHERE b.world_id = ?1 ORDER BY {STORY_ORDER}"
    ))?;
    let chapters: Vec<(String, String, Option<String>, String, String)> = st
        .query_map([world_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
        .collect::<Result<_, _>>()?;
    let mut items: Vec<AmbiguousReviewItem> = Vec::new();
    for (id, kind, number_label, title, plain) in chapters {
        for hit in scan_ambiguous(conn, &scanner, &plain)? {
            let cc = AmbiguousChapterCount { chapter_id: id.clone(), kind: kind.clone(), number_label: number_label.clone(), title: title.clone(), count: hit.count };
            match items.iter_mut().find(|i| i.alias == hit.alias) {
                Some(item) => {
                    item.total_count += hit.count;
                    item.chapters.push(cc);
                    for c in hit.candidates {
                        if !item.candidates.iter().any(|x| x.entry_id == c.entry_id) {
                            item.candidates.push(c);
                        }
                    }
                }
                None => items.push(AmbiguousReviewItem { alias: hit.alias, total_count: hit.count, candidates: hit.candidates, chapters: vec![cc] }),
            }
        }
    }
    items.sort_by(|a, b| b.total_count.cmp(&a.total_count).then_with(|| a.alias.cmp(&b.alias)));
    Ok(items)
}

// ---------------------------------------------------------------
// Tests
// ---------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    fn def(entry: &str, alias: &str, cs: bool, amb: bool) -> AliasDef {
        AliasDef { entry_id: entry.into(), alias: alias.into(), case_sensitive: cs, ambiguous: amb }
    }
    fn simple(entry: &str, alias: &str) -> AliasDef {
        def(entry, alias, false, false)
    }
    fn counts(defs: &[AliasDef], text: &str) -> Vec<(String, i64)> {
        let mut v: Vec<_> = Scanner::new(defs).scan(text).entries.into_iter().map(|m| (m.entry_id, m.mention_count)).collect();
        v.sort();
        v
    }
    fn c(id: &str, n: i64) -> (String, i64) {
        (id.to_string(), n)
    }

    #[test]
    fn empty_text_and_no_aliases() {
        assert_eq!(Scanner::new(&[simple("a", "Mira")]).scan(""), ScanResult::default());
        assert_eq!(Scanner::new(&[]).scan("Mira walked"), ScanResult::default());
        assert!(counts(&[simple("a", "   "), simple("b", "?!")], "Mira ?!").is_empty());
    }

    #[test]
    fn counts_and_offsets() {
        let r = Scanner::new(&[simple("a", "Mira"), simple("b", "Tomas")]).scan("Hello. Tomas met Mira. Mira left.");
        assert_eq!(r.entries.len(), 2);
        assert_eq!(r.entries[0], EntryMention { entry_id: "b".into(), mention_count: 1, first_offset: 7 });
        assert_eq!(r.entries[1], EntryMention { entry_id: "a".into(), mention_count: 2, first_offset: 17 });
    }

    #[test]
    fn case_insensitive_by_default() {
        assert_eq!(counts(&[simple("a", "Mira")], "mira MIRA Mira"), [c("a", 3)]);
    }

    #[test]
    fn whole_words_only() {
        assert_eq!(counts(&[simple("a", "Mira")], "Miranda admired Mirador"), []);
    }

    #[test]
    fn possessives_straight_and_curly() {
        assert_eq!(counts(&[simple("a", "Mira")], "Mira's cat, Mira\u{2019}s dog, and MIRA'S hat."), [c("a", 3)]);
        // plural possessive: trailing apostrophe is outside the word
        assert_eq!(counts(&[simple("a", "Williams")], "the Williams' house"), [c("a", 1)]);
        // not a possessive
        assert_eq!(counts(&[simple("a", "Mira")], "Mira'd gone"), []);
    }

    #[test]
    fn curly_apostrophe_in_alias() {
        assert_eq!(counts(&[simple("a", "O\u{2019}Brien")], "O'Brien and O\u{2019}Brien\u{2019}s"), [c("a", 2)]);
    }

    #[test]
    fn longest_first_and_no_double_count() {
        let defs = [simple("a", "Mira"), simple("b", "Mira Cole"), simple("c", "Cole")];
        // "Mira Cole" consumes both words; neither Mira nor Cole is counted.
        assert_eq!(counts(&defs, "Mira Cole arrived."), [c("b", 1)]);
        assert_eq!(counts(&defs, "Mira arrived. Cole left. Mira Cole's hat."), [c("a", 1), c("b", 1), c("c", 1)]);
    }

    #[test]
    fn multi_word_aliases() {
        let defs = [simple("f", "the Ferrywoman")];
        assert_eq!(counts(&defs, "Then The  Ferrywoman spoke; the\tferrywoman's boat."), [c("f", 2)]);
        // newline between words breaks the match (different paragraphs)
        assert_eq!(counts(&defs, "the\nFerrywoman"), []);
        // punctuation inside an alias must match
        assert_eq!(counts(&[simple("d", "Dr. Vane")], "Dr. Vane and Dr Vane"), [c("d", 1)]);
        assert_eq!(counts(&[simple("m", "Anne-Marie")], "Anne-Marie and Anne Marie"), [c("m", 1)]);
    }

    #[test]
    fn case_sensitive_common_words() {
        let defs = [def("w", "Will", true, false), def("g", "Grace", true, false)];
        assert_eq!(counts(&defs, "I will go. Will came. Will's coat. Say grace. Grace smiled."), [c("g", 1), c("w", 2)]);
    }

    #[test]
    fn ambiguous_aliases_are_not_counted_but_reported() {
        let defs = [def("a", "Mara", false, true), def("b", "Mara", false, true), simple("a", "Mara Vey")];
        let r = Scanner::new(&defs).scan("Mara spoke. Mara Vey nodded. Mara's hand.");
        assert_eq!(r.entries.iter().map(|e| (e.entry_id.as_str(), e.mention_count)).collect::<Vec<_>>(), [("a", 1)]);
        assert_eq!(r.ambiguous, [AmbiguousHit { alias: "mara".into(), count: 2, candidates: vec!["a".into(), "b".into()] }]);
    }

    #[test]
    fn longer_unambiguous_alias_beats_ambiguous_prefix() {
        let defs = [def("a", "Grace", false, true), simple("b", "Grace Hall")];
        let r = Scanner::new(&defs).scan("Grace Hall");
        assert_eq!(r.entries.len(), 1);
        assert!(r.ambiguous.is_empty());
    }

    #[test]
    fn unicode_names_and_boundaries() {
        let defs = [simple("a", "Éowyn"), simple("b", "Zoë"), simple("c", "Œdipe"), simple("d", "李明")];
        let text = "“Éowyn,” said Zoë. (ÉOWYN!) Œdipe—Zoë's friend… 李明 smiled.";
        assert_eq!(counts(&defs, text), [c("a", 2), c("b", 2), c("c", 1), c("d", 1)]);
    }

    #[test]
    fn punctuation_boundaries() {
        assert_eq!(counts(&[simple("a", "Mira")], "\"Mira!\" (Mira) Mira, Mira. Mira; Mira: Mira-"), [c("a", 7)]);
    }

    #[test]
    fn offsets_are_character_based() {
        let r = Scanner::new(&[simple("a", "Mira")]).scan("Éé ñ Mira");
        assert_eq!(r.entries[0].first_offset, 5);
    }

    #[test]
    fn shared_unambiguous_alias_counts_for_both() {
        assert_eq!(counts(&[simple("a", "Sam"), simple("b", "sam")], "Sam ran"), [c("a", 1), c("b", 1)]);
    }

    #[test]
    fn same_entry_two_aliases_same_span_counts_once() {
        assert_eq!(counts(&[simple("a", "Mira"), def("a", "Mira", true, false)], "Mira"), [c("a", 1)]);
    }

    #[test]
    fn possessive_alias_defined_explicitly_wins() {
        assert_eq!(counts(&[simple("a", "Mira"), simple("b", "Mira's")], "Mira's"), [c("b", 1)]);
    }

    /// Shared with the TypeScript matcher (src/lib/mentions.test.ts): both must agree.
    #[test]
    fn parity_with_typescript_fixture() {
        #[derive(serde::Deserialize)]
        struct A { entry: String, alias: String, #[serde(rename = "caseSensitive")] cs: bool, ambiguous: bool }
        #[derive(serde::Deserialize)]
        struct Amb { alias: String, count: i64, candidates: Vec<String> }
        #[derive(serde::Deserialize)]
        struct Case {
            name: String,
            aliases: Vec<A>,
            text: String,
            entries: Vec<(String, i64)>,
            ambiguous: Vec<Amb>,
            #[serde(rename = "firstOffsets", default)]
            first_offsets: HashMap<String, i64>,
        }
        let cases: Vec<Case> = serde_json::from_str(include_str!("../../../src/lib/mentions-parity.json")).unwrap();
        assert!(cases.len() > 20);
        for case in cases {
            let defs: Vec<AliasDef> = case.aliases.iter().map(|a| def(&a.entry, &a.alias, a.cs, a.ambiguous)).collect();
            let r = Scanner::new(&defs).scan(&case.text);
            let mut got: Vec<(String, i64)> = r.entries.iter().map(|m| (m.entry_id.clone(), m.mention_count)).collect();
            got.sort();
            assert_eq!(got, case.entries, "entries: {}", case.name);
            for (id, off) in &case.first_offsets {
                let m = r.entries.iter().find(|m| &m.entry_id == id).unwrap();
                assert_eq!(m.first_offset, *off, "offset: {}", case.name);
            }
            let amb: Vec<(String, i64, Vec<String>)> = r.ambiguous.iter().map(|h| (h.alias.clone(), h.count, h.candidates.clone())).collect();
            let want: Vec<(String, i64, Vec<String>)> = case.ambiguous.into_iter().map(|h| (h.alias, h.count, h.candidates)).collect();
            assert_eq!(amb, want, "ambiguous: {}", case.name);
        }
    }
}
