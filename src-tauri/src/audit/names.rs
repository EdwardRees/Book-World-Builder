//! `unknown_name_candidate`: recurring capitalized names in the manuscript that no entry, alias
//! or glossary term covers (IDEA.md 4.9.3). Pure text analysis: a single pass over each chapter's
//! plain text with hash-map counting, so it stays fast on a 100k-word book.
//!
//! The hard part is telling names from words that are merely capitalized because they start a
//! sentence. The rules, in short:
//!   * A candidate is a run of 1-4 capitalized words separated by single spaces ("Mira",
//!     "Lord Aldric"). Possessives count for the stem ("Mira's" -> "Mira"); contractions ("Don't",
//!     "I'll") never do; ALL-CAPS words and single letters never do.
//!   * Leading stoplist words are stripped ("The Black Gate" -> "Black Gate"), and so are
//!     whole runs that are just a stoplist word or a bare title.
//!   * Where a run starts a sentence its first word proves nothing. A single word seen only there
//!     counts towards the total but not as "mid-sentence" evidence. A longer run whose first word
//!     is not a title ("Suddenly Mira ran") is resolved at the end: it counts as the full phrase
//!     if that phrase was also seen mid-sentence, otherwise only the remainder ("Mira") is counted.
//!   * A single word qualifies when it occurs at least [`MIN_OCCURRENCES`] times in total and is
//!     capitalized mid-sentence at least twice more often than it is written in lowercase
//!     (`mid >= 2 && mid > lower`), or once mid-sentence and never in lowercase. A phrase of two or
//!     more words needs one mid-sentence occurrence.

use super::ChapterRef;
use std::collections::{HashMap, HashSet};
use unicode_segmentation::UnicodeSegmentation;

/// A candidate must occur at least this many times in the manuscript.
pub const MIN_OCCURRENCES: i64 = 3;
/// Runs of more capitalized words than this are headings or titles, not names.
pub const MAX_RUN_WORDS: usize = 4;
/// At most this many candidates are reported (most frequent first).
pub const MAX_CANDIDATES: usize = 200;

/// Capitalized words that are not names: sentence openers, pronouns, interjections, calendar words,
/// honorific abbreviations and structural words. English only. Lowercase.
pub const STOPLIST: &[&str] = &[
    // articles, conjunctions, prepositions
    "the", "a", "an", "and", "but", "or", "nor", "so", "yet", "if", "when", "while", "as", "at", "in", "on", "of", "to",
    "for", "with", "by", "from", "into", "onto", "upon", "over", "under", "after", "before", "because", "although",
    "though", "unless", "until", "since", "than", "that", "then", "there", "here", "this", "these", "those", "what",
    "where", "who", "whom", "whose", "why", "how", "which", "whether", "both", "either", "neither", "each", "every",
    "all", "any", "some", "no", "not", "nor", "only", "even", "just", "still", "now", "once", "again", "also", "too",
    "very", "rather", "perhaps", "maybe", "never", "always", "often", "soon", "later", "meanwhile", "suddenly",
    "finally", "instead", "however", "otherwise", "besides", "nothing", "something", "everything", "anything",
    "nobody", "somebody", "everyone", "someone", "anyone", "one", "two", "three", "first", "second", "last", "next",
    "another", "other", "such", "many", "most", "more", "much", "few", "several", "little", "like", "about",
    // pronouns and determiners
    "i", "me", "my", "mine", "myself", "we", "us", "our", "ours", "you", "your", "yours", "he", "him", "his", "himself",
    "she", "her", "hers", "herself", "it", "its", "itself", "they", "them", "their", "theirs", "themselves",
    // auxiliaries and common verbs that open sentences
    "is", "are", "was", "were", "be", "been", "am", "do", "does", "did", "have", "has", "had", "will", "would",
    "shall", "should", "can", "could", "may", "might", "must", "let", "come", "go", "look", "listen", "wait", "stop",
    "see", "tell", "take", "give", "get", "put", "run", "stay",
    // interjections and address
    "yes", "oh", "ah", "well", "hey", "hello", "hi", "please", "thanks", "thank", "sorry", "okay", "ok", "right",
    "good", "great", "enough", "welcome", "goodbye", "alas", "ha", "hm", "hmm", "um", "uh",
    // abbreviations (honorifics are in TITLES)
    "sr", "jr", "vs", "etc",
    // calendar
    "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november",
    "december", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday",
    // structural words from chapter headings and book matter
    "chapter", "part", "book", "prologue", "epilogue", "act", "scene", "contents", "introduction", "appendix",
];

/// Titles that make a following capitalized word a name ("Lord Aldric"). A title on its own is not a
/// candidate. English only. Lowercase.
pub const TITLES: &[&str] = &[
    "lord", "lady", "sir", "dame", "king", "queen", "prince", "princess", "duke", "duchess", "count", "countess",
    "baron", "baroness", "emperor", "empress", "captain", "commander", "general", "colonel", "major", "sergeant",
    "lieutenant", "admiral", "master", "mistress", "professor", "father", "mother", "brother", "sister", "uncle",
    "aunt", "grandmother", "grandfather", "saint", "doctor", "mr", "mrs", "ms", "dr", "prof", "st", "miss", "madam",
    "madame",
];

/// Honorific abbreviations whose period does not end a sentence ("Mr. Aldric").
const ABBREVIATIONS: &[&str] = &["mr", "mrs", "ms", "dr", "st", "prof", "sr", "jr", "capt", "col", "gen", "lt", "sgt"];

/// One chapter's text, in story order.
pub struct ChapterText {
    pub chapter_id: String,
    pub kind: String,
    pub number_label: Option<String>,
    pub title: String,
    pub plain_text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NameCandidate {
    /// Normalized lowercase key; the dismissal subject.
    pub key: String,
    /// As first written in the text.
    pub name: String,
    pub count: i64,
    pub chapters: Vec<ChapterRef>,
}

fn is_stop(w: &str) -> bool {
    STOPLIST.contains(&w)
}
fn is_title(w: &str) -> bool {
    TITLES.contains(&w)
}

fn norm_apos(s: &str) -> String {
    s.replace(['\u{2019}', '\u{02BC}'], "'")
}

/// Lowercased words of a name or alias joined by single spaces. Apostrophes are normalised.
pub fn normalize_name(s: &str) -> String {
    let mut out = String::new();
    for (_, w) in s.unicode_word_indices() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&norm_apos(w).to_lowercase());
    }
    out
}

/// Builds the set of names the scan must ignore: each string, plus the same without a leading
/// article ("the Marsh" also yields "marsh").
pub fn known_set<'a>(names: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
    let mut set = HashSet::new();
    for n in names {
        let k = normalize_name(n);
        if k.is_empty() {
            continue;
        }
        for art in ["the ", "a ", "an "] {
            if let Some(rest) = k.strip_prefix(art) {
                set.insert(rest.to_string());
            }
        }
        set.insert(k);
    }
    set
}

#[derive(Clone, Copy, PartialEq)]
enum Class {
    /// Capitalized word; the flag says the token was a possessive (ends the run).
    Cap { possessive: bool },
    Lower,
    Other,
}

/// Splits "Mira's" into ("Mira", true). Contractions ("Don't") are `None`: never part of a name.
fn split_apostrophe(w: &str) -> Option<(&str, bool)> {
    match w.find(['\'', '\u{2019}', '\u{02BC}']) {
        None => Some((w, false)),
        Some(i) => {
            let tail = &w[i..];
            let after: &str = &tail[tail.chars().next().map_or(1, |c| c.len_utf8())..];
            if (after == "s" || after == "S") && i > 0 {
                Some((&w[..i], true))
            } else {
                None
            }
        }
    }
}

fn classify(w: &str) -> (Class, &str) {
    let Some((head, possessive)) = split_apostrophe(w) else { return (Class::Other, w) };
    let mut chars = head.chars();
    let Some(first) = chars.next() else { return (Class::Other, head) };
    if !head.chars().all(char::is_alphabetic) {
        return (Class::Other, head);
    }
    if first.is_uppercase() {
        let n = head.chars().count();
        let has_lower = head.chars().any(char::is_lowercase);
        if n >= 2 && has_lower {
            return (Class::Cap { possessive }, head);
        }
        return (Class::Other, head);
    }
    if first.is_lowercase() && !possessive {
        return (Class::Lower, head);
    }
    (Class::Other, head)
}

/// Whether the word starting at byte `start` begins a sentence (or paragraph). Opening and closing
/// quotes and brackets are transparent; a line break always starts a sentence.
fn starts_sentence(text: &str, start: usize) -> bool {
    let mut chars = text[..start].chars().rev();
    let mut prev = None;
    for c in chars.by_ref() {
        if c == '\n' || c == '\r' {
            return true;
        }
        if c.is_whitespace() || matches!(c, '"' | '\u{201C}' | '\u{201D}' | '\u{2018}' | '\u{2019}' | '\'' | '(' | '[' | '\u{00AB}' | '\u{00BB}' | '*' | '_') {
            continue;
        }
        prev = Some(c);
        break;
    }
    match prev {
        None => true,
        Some('.') => {
            // "Mr. Aldric": an honorific abbreviation does not end the sentence.
            let before = text[..start].trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\u{201D}' | '\u{2019}' | '\''));
            let before = &before[..before.len().saturating_sub(1)];
            let word: String = before.chars().rev().take_while(|c| c.is_alphabetic()).collect::<Vec<_>>().into_iter().rev().collect();
            !ABBREVIATIONS.contains(&word.to_lowercase().as_str())
        }
        Some('!' | '?' | '\u{2026}') => true,
        Some(_) => false,
    }
}

#[derive(Default)]
struct Stat {
    name: String,
    total: i64,
    mid: i64,
    /// (chapter index, count) in chapter order.
    chapters: Vec<(usize, i64)>,
}

impl Stat {
    fn add(&mut self, chapter: usize, mid: bool) {
        self.total += 1;
        if mid {
            self.mid += 1;
        }
        match self.chapters.last_mut() {
            Some((c, n)) if *c == chapter => *n += 1,
            _ => self.chapters.push((chapter, 1)),
        }
    }
}

/// A sentence-initial run of 2+ words whose first word proves nothing; resolved after the pass.
struct Pending {
    chapter: usize,
    full_key: String,
    rest_key: String,
    rest_name: String,
    rest_words: Vec<String>,
}

struct Scan<'k> {
    known: &'k HashSet<String>,
    stats: HashMap<String, Stat>,
    lower: HashMap<String, i64>,
    pending: Vec<Pending>,
}

fn known_any(known: &HashSet<String>, words: &[String]) -> bool {
    for i in 0..words.len() {
        let mut s = String::new();
        for w in &words[i..] {
            if !s.is_empty() {
                s.push(' ');
            }
            s.push_str(w);
            if known.contains(&s) {
                return true;
            }
        }
    }
    false
}

struct RunWord {
    /// Byte offsets of the word in the chapter text (stem only for possessives).
    start: usize,
    end: usize,
    lower: String,
}

impl<'k> Scan<'k> {
    fn flush(&mut self, text: &str, chapter: usize, run: &mut Vec<RunWord>, sentence_start: bool) {
        let words = std::mem::take(run);
        let skip = words.iter().take_while(|w| is_stop(&w.lower)).count();
        let words = &words[skip..];
        if words.is_empty() || words.len() > MAX_RUN_WORDS {
            return;
        }
        let lowers: Vec<String> = words.iter().map(|w| w.lower.clone()).collect();
        if words.len() == 1 && (is_title(&lowers[0]) || is_stop(&lowers[0])) {
            return;
        }
        if known_any(self.known, &lowers) {
            return;
        }
        let key = lowers.join(" ");
        let display = |ws: &[RunWord]| text[ws[0].start..ws[ws.len() - 1].end].to_string();
        let first_at_start = skip == 0 && sentence_start;
        let strong_title = words.len() >= 2 && is_title(&lowers[0]);
        if !first_at_start || strong_title {
            let st = self.stats.entry(key).or_default();
            if st.name.is_empty() {
                st.name = display(words);
            }
            st.add(chapter, true);
        } else if words.len() == 1 {
            let st = self.stats.entry(key).or_default();
            if st.name.is_empty() {
                st.name = display(words);
            }
            st.add(chapter, false);
        } else {
            self.pending.push(Pending {
                chapter,
                full_key: key,
                rest_key: lowers[1..].join(" "),
                rest_name: display(&words[1..]),
                rest_words: lowers[1..].to_vec(),
            });
            // Remember how the full phrase is written, in case it is confirmed.
            let st = self.stats.entry(lowers.join(" ")).or_default();
            if st.name.is_empty() {
                st.name = display(words);
            }
        }
    }

    fn scan_chapter(&mut self, idx: usize, text: &str) {
        let mut run: Vec<RunWord> = Vec::new();
        let mut run_start_sentence = false;
        let mut prev_end = 0usize;
        let mut prev_abbrev = false;
        for (start, w) in text.unicode_word_indices() {
            let (class, head) = classify(w);
            match class {
                Class::Cap { possessive } => {
                    let lower = norm_apos(head).to_lowercase();
                    let gap = &text[prev_end..start];
                    let joins = !run.is_empty() && (gap == " " || (gap == ". " && prev_abbrev));
                    if !joins {
                        self.flush(text, idx, &mut run, run_start_sentence);
                        run_start_sentence = starts_sentence(text, start);
                    }
                    prev_abbrev = ABBREVIATIONS.contains(&lower.as_str());
                    run.push(RunWord { start, end: start + head.len(), lower });
                    if possessive {
                        self.flush(text, idx, &mut run, run_start_sentence);
                    }
                }
                Class::Lower => {
                    self.flush(text, idx, &mut run, run_start_sentence);
                    *self.lower.entry(norm_apos(head).to_lowercase()).or_insert(0) += 1;
                }
                Class::Other => self.flush(text, idx, &mut run, run_start_sentence),
            }
            prev_end = start + w.len();
        }
        self.flush(text, idx, &mut run, run_start_sentence);
    }
}

/// Finds recurring capitalized names that `known` (normalized, see [`known_set`]) does not cover.
/// Chapters must be in story order.
pub fn scan_candidates(chapters: &[ChapterText], known: &HashSet<String>) -> Vec<NameCandidate> {
    let mut scan = Scan { known, stats: HashMap::new(), lower: HashMap::new(), pending: Vec::new() };
    for (i, ch) in chapters.iter().enumerate() {
        scan.scan_chapter(i, &ch.plain_text);
    }

    // Resolve sentence-initial phrases against a snapshot so the outcome is order independent.
    let pending = std::mem::take(&mut scan.pending);
    let mut to_full: Vec<(usize, String)> = Vec::new();
    let mut to_rest: Vec<(usize, String, String)> = Vec::new();
    for p in &pending {
        if scan.stats.get(&p.full_key).is_some_and(|s| s.mid >= 1) {
            to_full.push((p.chapter, p.full_key.clone()));
        } else if !(p.rest_words.len() == 1 && (is_title(&p.rest_words[0]) || is_stop(&p.rest_words[0])))
            && !known_any(known, &p.rest_words)
        {
            to_rest.push((p.chapter, p.rest_key.clone(), p.rest_name.clone()));
        }
    }
    for (ch, key) in to_full {
        if let Some(st) = scan.stats.get_mut(&key) {
            st.add(ch, false);
        }
    }
    for (ch, key, name) in to_rest {
        let st = scan.stats.entry(key).or_default();
        if st.name.is_empty() {
            st.name = name;
        }
        st.add(ch, true);
    }

    let mut out: Vec<NameCandidate> = scan
        .stats
        .into_iter()
        .filter(|(key, st)| {
            if st.total < MIN_OCCURRENCES {
                return false;
            }
            if key.contains(' ') {
                return st.mid >= 1;
            }
            let lower = scan.lower.get(key).copied().unwrap_or(0);
            (st.mid >= 2 && st.mid > lower) || (st.mid >= 1 && lower == 0)
        })
        .map(|(key, st)| NameCandidate {
            key,
            name: st.name,
            count: st.total,
            chapters: st
                .chapters
                .iter()
                .map(|(i, n)| {
                    let c = &chapters[*i];
                    ChapterRef {
                        chapter_id: c.chapter_id.clone(),
                        kind: c.kind.clone(),
                        number_label: c.number_label.clone(),
                        title: c.title.clone(),
                        count: *n,
                    }
                })
                .collect(),
        })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
    out.truncate(MAX_CANDIDATES);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(text: &str) -> ChapterText {
        ChapterText { chapter_id: "c1".into(), kind: "chapter".into(), number_label: Some("1".into()), title: "T".into(), plain_text: text.into() }
    }
    fn names(chapters: &[ChapterText], known: &[&str]) -> Vec<String> {
        scan_candidates(chapters, &known_set(known.iter().copied())).into_iter().map(|c| c.name).collect()
    }

    #[test]
    fn finds_a_recurring_mid_sentence_name_with_counts_and_chapters() {
        let c1 = ch("The road was long. She followed Mira home. Later Mira laughed.");
        let mut c2 = ch("Nobody saw Mira leave.");
        c2.chapter_id = "c2".into();
        let r = scan_candidates(&[c1, c2], &known_set([]));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].name, "Mira");
        assert_eq!(r[0].count, 3);
        assert_eq!(r[0].chapters.iter().map(|c| (c.chapter_id.as_str(), c.count)).collect::<Vec<_>>(), vec![("c1", 2), ("c2", 1)]);
    }

    #[test]
    fn below_threshold_is_ignored() {
        assert!(names(&[ch("She met Mira. Mira smiled.")], &[]).is_empty());
    }

    #[test]
    fn sentence_starters_pronouns_and_i_are_not_names() {
        let t = "The sun rose. The wind fell. The day ended. But I knew. But he ran. But she hid. \
                 He said that I could. I said that He could. It was late. It was dark. It rained. And then. And so. And yet.";
        assert!(names(&[ch(t)], &[]).is_empty());
    }

    #[test]
    fn sentence_initial_only_word_is_not_a_name_even_if_never_lowercase() {
        let t = "Gradually it grew dark. Gradually it grew cold. Gradually it grew still. Gradually it ended.";
        assert!(names(&[ch(t)], &[]).is_empty());
    }

    #[test]
    fn a_name_that_often_starts_sentences_still_counts_with_midsentence_evidence() {
        let t = "Aldric rode on. Aldric slept. Aldric woke. The guards feared Aldric.";
        assert_eq!(names(&[ch(t)], &[]), vec!["Aldric"]);
    }

    #[test]
    fn months_weekdays_and_titles_alone_are_not_names() {
        let t = "On Monday we left. In March it rained; by March we knew; after March, Friday came. We left on Friday and Friday ended. \
                 They greeted the King. They bowed to the King. They obeyed the King. Said Dr Smith and Mr Jones.";
        let r = names(&[ch(t)], &[]);
        assert!(!r.iter().any(|n| ["Monday", "March", "Friday", "King"].contains(&n.as_str())), "{r:?}");
    }

    #[test]
    fn contractions_do_not_create_names() {
        let t = "I'm sure. I'll go. I'd stay. Don't ask. Don't go. Don't cry. We said I'm fine, I'll be, I'd know.";
        assert!(names(&[ch(t)], &[]).is_empty());
    }

    #[test]
    fn known_names_aliases_and_possessives_are_excluded() {
        let t = "Then Mira ran. Then Mira's cloak fell. They saw Mira. They saw Mira’s hat. Aldric spoke to Mira. Said Lord Aldric. Saw Lord Aldric. Heard Lord Aldric.";
        assert!(names(&[ch(t)], &["Mira", "Aldric"]).is_empty());
        // Without the entries both are reported.
        let r = names(&[ch(t)], &[]);
        assert!(r.contains(&"Mira".to_string()), "{r:?}");
    }

    #[test]
    fn possessive_forms_count_towards_the_name() {
        let t = "We loved Brann's hat. We saw Brann’s horse. We heard Brann's voice.";
        assert_eq!(names(&[ch(t)], &[]), vec!["Brann"]);
    }

    #[test]
    fn two_word_names_and_titled_names_are_kept_whole() {
        let t = "They met Lord Aldric. They fed Lord Aldric. They obeyed Lord Aldric. Lord Aldric rode.";
        let r = scan_candidates(&[ch(t)], &known_set([]));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].name, "Lord Aldric");
        assert_eq!(r[0].count, 4);
    }

    #[test]
    fn honorific_abbreviation_does_not_split_the_name() {
        let t = "We saw Mr. Fenwick. We heard Mr. Fenwick. We left Mr. Fenwick.";
        assert_eq!(names(&[ch(t)], &[]), vec!["Mr. Fenwick"]);
    }

    #[test]
    fn leading_stopwords_and_sentence_initial_adverbs_are_stripped_from_runs() {
        let t = "Suddenly Mira ran. Then Mira fell. Finally Mira stood. They saw The Black Gate. They feared The Black Gate. They left The Black Gate.";
        let r = names(&[ch(t)], &[]);
        assert!(r.contains(&"Mira".to_string()), "{r:?}");
        assert!(r.contains(&"Black Gate".to_string()), "{r:?}");
        assert!(!r.iter().any(|n| n.starts_with("Suddenly") || n.starts_with("Then")), "{r:?}");
    }

    #[test]
    fn sentence_initial_unknown_first_word_is_dropped_unless_phrase_seen_mid_sentence() {
        let t = "Quickly Mira ran. Quickly Mira hid. Quickly Mira left. Quickly Mira slept.";
        assert_eq!(names(&[ch(t)], &[]), vec!["Mira"]);
        // When the full phrase also occurs mid-sentence it is kept whole.
        let t = "Mira Valen ran. Mira Valen hid. We saw Mira Valen. We heard Mira Valen.";
        assert_eq!(names(&[ch(t)], &[]), vec!["Mira Valen"]);
    }

    #[test]
    fn dialogue_quotes_are_transparent_to_sentence_start() {
        let t = "\"Come here,\" Brann said. \"Brann, come.\" He said, \"Brann!\" Then Brann left.";
        let r = scan_candidates(&[ch(t)], &known_set([]));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].name, "Brann");
        assert_eq!(r[0].count, 4);
    }

    #[test]
    fn common_words_capitalized_in_headings_but_usually_lowercase_are_not_flagged() {
        let t = "He opened the gate. The gate creaked. She saw the Gate once. We passed the Gate twice. A gate is a gate. Gate guards.";
        assert!(names(&[ch(t)], &[]).is_empty());
    }

    #[test]
    fn all_caps_shouting_and_long_title_runs_are_ignored() {
        let t = "NOBODY moved. NOBODY spoke. NOBODY breathed. Read The Fall Of The House Of Usher. Read The Fall Of The House Of Usher. Read The Fall Of The House Of Usher.";
        assert!(names(&[ch(t)], &[]).is_empty());
    }

    #[test]
    fn sorted_by_count_then_name() {
        let t = "See Zed. See Zed. See Zed. See Ann. See Ann. See Ann. See Bob. See Bob. See Bob. See Bob.";
        assert_eq!(names(&[ch(t)], &[]), vec!["Bob", "Ann", "Zed"]);
    }

    #[test]
    fn a_hundred_thousand_word_manuscript_scans_quickly() {
        let paragraph = "The old road wound past the mill and Mira walked it slowly. \"Come along,\" Mira said, and Brann Hale followed. \
                         But the wind was cold, and I knew it. Then Mira laughed at Lord Aldric's hat. On Monday the river rose in March. ";
        let words_per = paragraph.split_whitespace().count();
        let text = paragraph.repeat(100_000 / words_per + 1);
        let chapters: Vec<ChapterText> = (0..20)
            .map(|i| ChapterText {
                chapter_id: format!("c{i}"),
                kind: "chapter".into(),
                number_label: Some(i.to_string()),
                title: String::new(),
                plain_text: text[..text.len() / 20].to_string(),
            })
            .collect();
        let started = std::time::Instant::now();
        let r = scan_candidates(&chapters, &known_set(["Brann Hale"]));
        let took = started.elapsed();
        assert!(took.as_millis() < 2000, "scan took {took:?}");
        let found: Vec<&str> = r.iter().map(|c| c.name.as_str()).collect();
        assert!(found.contains(&"Mira"), "{found:?}");
        assert!(found.contains(&"Lord Aldric"), "{found:?}");
        assert!(!found.iter().any(|n| n.contains("Brann") || *n == "Monday" || *n == "March" || *n == "The"), "{found:?}");
    }
}
