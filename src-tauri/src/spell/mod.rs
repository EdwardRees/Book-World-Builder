//! Dictionary-based spell-check (IDEA.md 4.12). Hunspell-compatible dictionaries are checked with
//! the pure-Rust `spellbook` crate, so results are identical on every OS (unlike webview spell-check).
//!
//! Dictionaries are bundled under `dict/` (see THIRD_PARTY_NOTICES.md for licenses). To add a
//! language, drop `<id>.aff`/`<id>.dic` + its license into `dict/`, add a row to [`DICTIONARIES`]
//! and map the `books.language` codes to it in [`dictionary_id`].

use crate::db::DbResult;
use rusqlite::Connection;
use spellbook::Dictionary;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

struct Bundled {
    id: &'static str,
    aff: &'static str,
    dic: &'static str,
}

const DICTIONARIES: &[Bundled] = &[Bundled {
    id: "en_US",
    aff: include_str!("dict/en_US.aff"),
    dic: include_str!("dict/en_US.dic"),
}];

/// Maps a `books.language` value ("en", "en-US", "en_us", ...) to a bundled dictionary id.
pub fn dictionary_id(language: &str) -> Option<&'static str> {
    let l = language.trim().to_lowercase().replace('_', "-");
    match l.as_str() {
        "en" | "en-us" => Some("en_US"),
        _ => None,
    }
}

/// Loads bundled dictionaries once, on first use, and keeps them for the life of the app.
#[derive(Default)]
pub struct Speller {
    loaded: Mutex<HashMap<&'static str, Arc<Dictionary>>>,
}

impl Speller {
    pub fn new() -> Self {
        Self::default()
    }

    /// The dictionary for a language code, or None when no dictionary is bundled for it.
    pub fn for_language(&self, language: &str) -> Option<Arc<Dictionary>> {
        self.load(dictionary_id(language)?)
    }

    pub fn load(&self, id: &'static str) -> Option<Arc<Dictionary>> {
        let mut map = self.loaded.lock().ok()?;
        if let Some(d) = map.get(id) {
            return Some(d.clone());
        }
        let b = DICTIONARIES.iter().find(|b| b.id == id)?;
        let started = std::time::Instant::now();
        let dict = match Dictionary::new(b.aff, b.dic) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("spell: failed to load dictionary {id}: {e}");
                return None;
            }
        };
        eprintln!("spell: loaded dictionary {id} in {} ms", started.elapsed().as_millis());
        let d = Arc::new(dict);
        map.insert(id, d.clone());
        Some(d)
    }
}

fn norm_apostrophes(s: &str) -> String {
    s.replace(['\u{2019}', '\u{2018}', '\u{02BC}'], "'")
}

/// Letters (with combining marks), joined by single apostrophes: "don't", "Zhar'ok".
/// Hyphens split words, so "Al-Mira" is two words.
pub fn split_words(s: &str) -> Vec<String> {
    let s = norm_apostrophes(s);
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let letter = c.is_alphabetic() || (!cur.is_empty() && is_mark(c));
        let apos_inside = c == '\'' && !cur.is_empty() && chars.get(i + 1).is_some_and(|n| n.is_alphabetic());
        if letter || apos_inside {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F)
}

/// Lowercased words that are never flagged in a world: glossary terms marked "ignore spell-check",
/// and every entry name and alias (multi-word names are split into words; the whole string is
/// kept too, so an apostrophe term like "D'Arcy" is matched as written).
pub fn world_ignore_words(conn: &Connection, world_id: &str) -> DbResult<HashSet<String>> {
    let mut out = HashSet::new();
    let mut add = |s: &str| {
        let n = norm_apostrophes(s).to_lowercase();
        if !n.trim().is_empty() {
            out.insert(n.trim().to_string());
        }
        for w in split_words(s) {
            out.insert(w.to_lowercase());
        }
    };
    let mut st = conn.prepare("SELECT term FROM glossary_terms WHERE world_id=?1 AND ignore_spellcheck=1")?;
    for t in st.query_map([world_id], |r| r.get::<_, String>(0))? {
        add(&t?);
    }
    let mut st = conn.prepare("SELECT name FROM entries WHERE world_id=?1")?;
    for t in st.query_map([world_id], |r| r.get::<_, String>(0))? {
        add(&t?);
    }
    let mut st = conn.prepare(
        "SELECT a.alias FROM aliases a JOIN entries e ON e.id = a.entry_id WHERE e.world_id=?1",
    )?;
    for t in st.query_map([world_id], |r| r.get::<_, String>(0))? {
        add(&t?);
    }
    Ok(out)
}

fn is_ignored(word: &str, ignore: &HashSet<String>) -> bool {
    let lower = word.to_lowercase();
    if ignore.contains(&lower) {
        return true;
    }
    // "Mira's" is fine when "Mira" is.
    lower.strip_suffix("'s").is_some_and(|base| ignore.contains(base))
}

/// Batch check: returns the distinct words (as given, apostrophes normalized) that are misspelled.
pub fn check_words(dict: &Dictionary, words: &[String], ignore: &HashSet<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut bad = Vec::new();
    for w in words {
        let w = norm_apostrophes(w);
        if !seen.insert(w.clone()) {
            continue;
        }
        if w.chars().count() < 2 || is_ignored(&w, ignore) || dict.check(&w) {
            continue;
        }
        bad.push(w);
    }
    bad
}

/// Up to `limit` suggestions for a misspelled word, best first.
pub fn suggest(dict: &Dictionary, word: &str, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    dict.suggest(&norm_apostrophes(word), &mut out);
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::ensure_default_book;
    use crate::commands::entries::{add_alias, create_entry};
    use crate::commands::glossary::{create_glossary_term, GlossaryInput};
    use crate::db::open_in_memory;

    fn dict() -> Arc<Dictionary> {
        Speller::new().for_language("en").expect("en_US bundled")
    }
    fn words(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn language_codes_map_to_bundled_dictionaries() {
        assert_eq!(dictionary_id("en"), Some("en_US"));
        assert_eq!(dictionary_id("en-US"), Some("en_US"));
        assert_eq!(dictionary_id("EN_us"), Some("en_US"));
        assert_eq!(dictionary_id("fr"), None);
        assert!(Speller::new().for_language("fr").is_none());
    }

    #[test]
    fn flags_misspellings_and_accepts_good_words() {
        let d = dict();
        let bad = check_words(&d, &words(&["house", "House", "don't", "don\u{2019}t", "recieve", "wrold", "wrold"]), &HashSet::new());
        assert_eq!(bad, ["recieve", "wrold"]); // distinct, in order
        assert!(check_words(&d, &words(&["The", "quick", "brown", "foxes", "jumped", "over", "lazy"]), &HashSet::new()).is_empty());
    }

    #[test]
    fn ignore_list_suppresses_words_and_possessives() {
        let d = dict();
        let ignore: HashSet<String> = ["zharok".to_string()].into();
        assert_eq!(check_words(&d, &words(&["Zharok", "Zharok's", "Zhorak"]), &HashSet::new()), ["Zharok", "Zharok's", "Zhorak"]);
        assert_eq!(check_words(&d, &words(&["Zharok", "ZHAROK", "Zharok's", "Zhorak"]), &ignore), ["Zhorak"]);
    }

    #[test]
    fn suggestions_exist_for_a_near_miss() {
        let d = dict();
        let s = suggest(&d, "recieve", 5);
        assert!(!s.is_empty() && s.len() <= 5);
        assert!(s.iter().any(|w| w == "receive"), "{s:?}");
        assert!(suggest(&d, "wrold", 3).contains(&"world".to_string()));
    }

    #[test]
    fn splits_words_on_hyphens_and_keeps_inner_apostrophes() {
        assert_eq!(split_words("Al-Mira"), ["Al", "Mira"]);
        assert_eq!(split_words("D\u{2019}Arcy's 'quoted' x"), ["D'Arcy's", "quoted", "x"]);
        assert_eq!(split_words("Port Mirelle"), ["Port", "Mirelle"]);
        assert!(split_words("123 -- ...").is_empty());
    }

    #[test]
    fn world_ignore_list_comes_from_glossary_entries_and_aliases() {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        let w = &b.world_id;
        let mira = create_entry(&conn, w, "character", "Mira Vellacott").unwrap().summary.id;
        add_alias(&conn, &mira, "Miri", "nickname", false, false).unwrap();
        create_glossary_term(&conn, w, GlossaryInput { term: "Zhar'ok".into(), ..Default::default() }).unwrap();
        create_glossary_term(
            &conn,
            w,
            GlossaryInput { term: "Flurb".into(), ignore_spellcheck: Some(false), ..Default::default() },
        )
        .unwrap();
        let set = world_ignore_words(&conn, w).unwrap();
        for expect in ["mira", "vellacott", "mira vellacott", "miri", "zhar'ok"] {
            assert!(set.contains(expect), "missing {expect}: {set:?}");
        }
        assert!(!set.contains("flurb")); // ignore_spellcheck = 0 stays flagged
        let d = dict();
        assert_eq!(check_words(&d, &words(&["Vellacott", "Miri", "Zhar'ok", "Flurb"]), &set), ["Flurb"]);
        assert!(world_ignore_words(&conn, "other-world").unwrap().is_empty());
    }

    #[test]
    fn five_thousand_words_check_quickly() {
        let d = dict();
        let base = ["the", "quick", "brown", "fox", "jumps", "over", "a", "lazy", "dog", "while", "wondering", "about", "recieve"];
        let all: Vec<String> = (0..5000).map(|i| format!("{}{}", base[i % base.len()], if i % 7 == 0 { "x" } else { "" })).collect();
        let t = std::time::Instant::now();
        let bad = check_words(&d, &all, &HashSet::new());
        assert!(!bad.is_empty());
        assert!(t.elapsed().as_millis() < 2000, "{:?}", t.elapsed());
    }
}
