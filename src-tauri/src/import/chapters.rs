//! Chapter detection.
//!
//! Signals, strongest first: a text pattern ("Chapter 3", "PART TWO", Prologue, ...) on a heading-styled
//! or visibly formatted (bold, centred, large, all caps, after a page break) line; then the heading style
//! level that splits the book sensibly (not assumed to be Heading 1); bare numbers ("1", "IV") only with a
//! heading cue and an increasing sequence. Scene breaks never split. Contents lists are recognised and set
//! aside, front matter is kept as reviewable items, and every split carries the reason it was made.

use super::doc::{blank_lines_are_breaks, body_default, build, doc_word_count, BuildCtx};
use super::*;
use std::collections::HashMap;

#[derive(Debug, PartialEq)]
pub struct Heading {
    pub kind: &'static str,
    pub number_label: Option<String>,
    pub title: String,
    /// True when the title followed an explicit separator (`.`, `:`, dash) or there is none.
    pub clean: bool,
}

const ONES: &[&str] = &[
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
    "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
];
const TENS: &[&str] = &["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];

fn is_roman(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| "IVXLCDMivxlcdm".contains(c))
        && (s.chars().all(|c| c.is_uppercase()) || s.chars().all(|c| c.is_lowercase()))
}

fn roman_value(s: &str) -> Option<u32> {
    if !is_roman(s) {
        return None;
    }
    let v = |c: char| -> i64 { match c.to_ascii_uppercase() {
        'I' => 1, 'V' => 5, 'X' => 10, 'L' => 50, 'C' => 100, 'D' => 500, _ => 1000,
    } };
    let cs: Vec<i64> = s.chars().map(v).collect();
    let mut total = 0i64;
    for (i, &n) in cs.iter().enumerate() {
        if cs.get(i + 1).is_some_and(|&m| m > n) { total -= n } else { total += n }
    }
    u32::try_from(total).ok().filter(|t| *t > 0)
}

fn is_spelled_word(w: &str) -> bool {
    let w = w.to_lowercase();
    ONES.contains(&w.as_str()) || TENS.contains(&w.as_str())
}

fn spelled_value(label: &str) -> Option<u32> {
    let l = label.to_lowercase().replace('-', " ");
    let mut total = 0;
    let mut any = false;
    for w in l.split_whitespace() {
        if let Some(i) = ONES.iter().position(|o| *o == w) {
            total += i as u32 + 1;
        } else if let Some(i) = TENS.iter().position(|o| *o == w) {
            total += (i as u32 + 2) * 10;
        } else {
            return None;
        }
        any = true;
    }
    any.then_some(total)
}

/// A chapter label's numeric value (digits, roman numerals or spelled-out numbers).
pub fn label_value(label: &str) -> Option<u32> {
    label.trim().parse().ok().or_else(|| roman_value(label.trim())).or_else(|| spelled_value(label))
}

/// Splits "twenty-one" / "Twenty One" style numbers; returns (label, rest) if `s` starts with one.
fn take_number(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    // digits
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() {
        return Some((digits.clone(), &s[digits.len()..]));
    }
    // first token (letters and hyphen)
    let tok_end = s.find(|c: char| !(c.is_alphabetic() || c == '-')).unwrap_or(s.len());
    let tok = &s[..tok_end];
    if tok.is_empty() {
        return None;
    }
    // hyphenated spelled number: twenty-one
    if let Some((a, b)) = tok.split_once('-') {
        if is_spelled_word(a) && TENS.contains(&a.to_lowercase().as_str()) && ONES[..9].contains(&b.to_lowercase().as_str()) {
            return Some((tok.to_string(), &s[tok_end..]));
        }
        return None;
    }
    // "twenty one" with a space
    if TENS.contains(&tok.to_lowercase().as_str()) {
        let after = s[tok_end..].trim_start();
        let w_end = after.find(|c: char| !c.is_alphabetic()).unwrap_or(after.len());
        let w = &after[..w_end];
        if ONES[..9].contains(&w.to_lowercase().as_str()) && s[tok_end..].starts_with(' ') {
            let used = s.len() - after.len() + w_end;
            return Some((s[..used].to_string(), &s[used..]));
        }
    }
    if is_spelled_word(tok) || (is_roman(tok) && tok.len() <= 8) {
        return Some((tok.to_string(), &s[tok_end..]));
    }
    None
}

fn sep_len(rest_trim: &str) -> Option<usize> {
    rest_trim.chars().next().filter(|c| matches!(c, '.' | ':' | '–' | '—' | '-')).map(char::len_utf8)
}

/// Words that open a named section, with the kind they map to.
fn special_word(bare: &str) -> Option<(&'static str, &'static str)> {
    let l = bare.to_lowercase();
    Some(match l.as_str() {
        "introduction" => ("introduction", "Introduction"),
        "prologue" => ("prologue", "Prologue"),
        "epilogue" => ("epilogue", "Epilogue"),
        "interlude" => ("chapter", "Interlude"),
        "foreword" => ("front_matter", "Foreword"),
        "preface" => ("front_matter", "Preface"),
        "dedication" => ("front_matter", "Dedication"),
        "epigraph" => ("front_matter", "Epigraph"),
        "copyright" | "copyright page" => ("front_matter", "Copyright"),
        "contents" | "table of contents" => ("front_matter", "Contents"),
        "afterword" => ("back_matter", "Afterword"),
        "acknowledgements" | "acknowledgments" | "acknowledgement" | "acknowledgment" => ("back_matter", "Acknowledgements"),
        "about the author" => ("back_matter", "About the author"),
        "appendix" => ("back_matter", "Appendix"),
        "glossary" => ("back_matter", "Glossary"),
        "author's note" | "author’s note" | "authors note" => ("back_matter", "Author's note"),
        "also by" => ("back_matter", "Also by"),
        _ => return None,
    })
}

fn has_prefix_ci(t: &str, word: &str) -> bool {
    t.get(..word.len()).is_some_and(|p| p.eq_ignore_ascii_case(word))
}

/// Recognizes a chapter-opening line: "Chapter N", "Part N", and the named sections.
pub fn parse_heading(text: &str) -> Option<Heading> {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 100 {
        return None;
    }
    let bare = t.trim_matches(|c: char| !c.is_alphanumeric());
    if let Some((kind, title)) = special_word(bare) {
        return Some(Heading { kind, number_label: None, title: title.to_string(), clean: true });
    }
    // "Prologue: The Storm", "Interlude - Mira"
    if let Some(i) = t.find(|c: char| matches!(c, ':' | '–' | '—' | '-' | '.')) {
        let (head, tail) = (t[..i].trim(), t[i..].chars().skip(1).collect::<String>());
        if let Some((kind, name)) = special_word(head.trim_matches(|c: char| !c.is_alphanumeric())) {
            if matches!(kind, "prologue" | "epilogue" | "introduction" | "chapter") && !tail.trim().is_empty() && name != "Contents" {
                return Some(Heading { kind, number_label: None, title: tail.trim().to_string(), clean: true });
            }
        }
    }
    let (word, kind) = if has_prefix_ci(t, "chapter") {
        ("chapter", "chapter")
    } else if has_prefix_ci(t, "part") {
        ("part", "part")
    } else if has_prefix_ci(t, "book") {
        ("book", "part")
    } else {
        return None;
    };
    let after = t.get(word.len()..)?;
    if !after.starts_with(|c: char| c.is_whitespace()) {
        return None; // "Chapters", "Chapterhouse", "Particular"
    }
    let (label, rest) = take_number(after)?;
    let rest_trim = rest.trim_start();
    let (title, clean) = match sep_len(rest_trim) {
        Some(n) => (rest_trim[n..].trim().to_string(), true),
        None => {
            if rest_trim.is_empty() {
                (String::new(), true)
            } else if rest.starts_with(|c: char| c.is_whitespace()) && !rest_trim.starts_with(|c: char| c.is_lowercase()) {
                (rest_trim.to_string(), false) // "Chapter 3 The Road"
            } else {
                return None; // "Chapter 3was", or a sentence like "Chapter one was..."
            }
        }
    };
    Some(Heading { kind, number_label: Some(label), title, clean })
}

/// A bare numbered heading: "7", "7.", "IV", "Seven", or with a title ("7. The Road", "IV: Rain").
/// Callers require a heading cue and an increasing sequence before trusting these.
pub fn parse_numbered(text: &str) -> Option<Heading> {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 80 {
        return None;
    }
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    let (label, rest): (String, &str) = if !digits.is_empty() {
        if digits.len() > 3 {
            return None;
        }
        (digits.clone(), &t[digits.len()..])
    } else {
        let tok_end = t.find(|c: char| !c.is_alphabetic()).unwrap_or(t.len());
        let tok = &t[..tok_end];
        if (is_roman(tok) && tok.chars().all(|c| c.is_uppercase()) && tok.len() <= 7) || is_spelled_word(tok) {
            (tok.to_string(), &t[tok_end..])
        } else {
            return None;
        }
    };
    let rest_trim = rest.trim();
    let rest_clean = rest_trim.trim_start_matches(|c: char| matches!(c, '.' | ':' | ')' | '–' | '—' | '-')).trim();
    if rest_trim.is_empty() || rest_clean.is_empty() {
        return Some(Heading { kind: "chapter", number_label: Some(label), title: String::new(), clean: true });
    }
    // a title must follow a separator and start like a title, not like a sentence
    let sep = rest_trim.starts_with(|c: char| matches!(c, '.' | ':' | ')' | '–' | '—' | '-'));
    if !sep || !rest_clean.starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit() || c == '“' || c == '"') {
        return None;
    }
    Some(Heading { kind: "chapter", number_label: Some(label), title: rest_clean.to_string(), clean: true })
}

// ---------------------------------------------------------------
// Detection
// ---------------------------------------------------------------

pub struct Detected {
    pub chapters: Vec<ProposedChapter>,
    pub split_note: String,
    /// The book's paragraph default (most common body format); `None` when nothing has a majority.
    pub para_default: Option<ParaFormat>,
}

struct Boundary {
    idx: usize,
    kind: &'static str,
    number_label: Option<String>,
    title: String,
    confidence: f64,
    reason: String,
    /// Heading level of the styled paragraph, if it was one.
    level: Option<u8>,
    /// Paragraphs after the heading that became its title ("Chapter 3" then "The Road").
    consumed: usize,
    numeric: bool,
    skip: bool,
}

fn style_label(l: u8) -> String {
    if l == 0 { "Title style".into() } else { format!("Heading {l}") }
}

fn quote(text: &str) -> String {
    let t: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > 40 { format!("{}…", t.chars().take(40).collect::<String>()) } else { t }
}

fn is_all_caps(t: &str) -> bool {
    let letters: Vec<char> = t.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() >= 3 && letters.iter().all(|c| !c.is_lowercase())
}

fn body_size(paras: &[Para]) -> Option<u32> {
    let mut tally: HashMap<u32, usize> = HashMap::new();
    for p in paras.iter().filter(|p| matches!(p.kind, ParaKind::Normal)) {
        let n = p.text().chars().count();
        if n > 0 {
            *tally.entry(p.size_hp().unwrap_or(0)).or_default() += n;
        }
    }
    tally.into_iter().max_by_key(|(s, n)| (*n, *s)).map(|(s, _)| s).filter(|s| *s > 0)
}

fn is_large(p: &Para, body: Option<u32>) -> bool {
    match (p.size_hp(), body) {
        (Some(s), Some(b)) => s > b && u64::from(s) * 4 >= u64::from(b) * 5,
        (Some(s), None) => s >= 28,
        _ => false,
    }
}

fn ends_with_page_number(t: &str) -> bool {
    let t = t.trim_end();
    let digits = t.chars().rev().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 || digits > 4 {
        return false;
    }
    let before = &t[..t.len() - digits];
    before.is_empty() || before.ends_with(|c: char| c.is_whitespace() || c == '.' || c == '\t')
}

fn words(p: &Para) -> usize {
    p.text().split_whitespace().count()
}

/// Inclusive paragraph ranges that are a contents list headed by a "Contents" label.
fn labelled_tocs(paras: &[Para]) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut i = 0;
    while i < paras.len() {
        let t = paras[i].text().to_lowercase();
        let label = matches!(t.trim_matches(|c: char| !c.is_alphanumeric()), "contents" | "table of contents");
        if !label || matches!(paras[i].kind, ParaKind::ListItem | ParaKind::TableRow) {
            i += 1;
            continue;
        }
        let mut last = i;
        let mut entries = 0;
        let mut j = i + 1;
        while j < paras.len() {
            let p = &paras[j];
            if p.is_blank() {
                j += 1;
                continue;
            }
            let t = p.text();
            // a real heading or a new page ends the list: the first chapter heading looks just like an entry
            if matches!(p.kind, ParaKind::Heading(_)) || p.page_break_before {
                break;
            }
            let entry = t.chars().count() <= 100
                && (parse_heading(&t).is_some() || parse_numbered(&t).is_some() || ends_with_page_number(&t) || p.toc
                    || matches!(p.kind, ParaKind::ListItem));
            if !entry {
                break;
            }
            entries += 1;
            last = j;
            j += 1;
        }
        if entries >= 2 {
            out.push((i, last));
            i = last + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// When blank paragraphs are spacing rather than scene breaks, each run of them between two body
/// paragraphs is folded into the previous paragraph's space after (one line per blank: the blank's size,
/// else the body size, times its line height, else 1.2; 12pt when no size is known), so the gap survives
/// the blanks being dropped. Leading and trailing blanks are not folded. Nothing is removed here.
fn fold_blank_spacing(paras: &[Para]) -> Vec<Para> {
    let mut out = paras.to_vec();
    if blank_lines_are_breaks(paras) {
        return out;
    }
    let body = |p: &Para| matches!(p.kind, ParaKind::Normal) && !p.is_blank() && !p.is_break();
    let body_pt = body_size(paras).map(|hp| f64::from(hp) / 2.0);
    let mut i = 0;
    while i < paras.len() {
        if !paras[i].is_blank() {
            i += 1;
            continue;
        }
        let start = i;
        while i < paras.len() && paras[i].is_blank() {
            i += 1;
        }
        if start == 0 || i == paras.len() || !body(&paras[start - 1]) || !body(&paras[i]) {
            continue;
        }
        let gap: f64 = paras[start..i]
            .iter()
            .map(|b| match b.size_hp().map(|hp| f64::from(hp) / 2.0).or(body_pt) {
                Some(pt) => pt * b.fmt.line_height.unwrap_or(1.2),
                None => 12.0,
            })
            .sum();
        let prev = &mut out[start - 1].fmt;
        prev.space_after = Some(prev.space_after.unwrap_or(0.0) + gap);
        *prev = std::mem::take(prev).normalised();
    }
    out
}

pub fn detect(parsed: &Parsed) -> Detected {
    let folded = fold_blank_spacing(&parsed.paras);
    let paras = &folded;
    let n = paras.len();
    let body = body_size(paras);
    let tocs = labelled_tocs(paras);
    let mut in_toc = vec![false; n];
    for &(a, b) in &tocs {
        for flag in in_toc.iter_mut().take(b + 1).skip(a) {
            *flag = true;
        }
    }

    let styled = |p: &Para| match p.kind {
        ParaKind::Heading(l) => Some(l),
        _ => None,
    };
    let cue = |p: &Para| p.centered || p.all_bold() || is_large(p, body) || is_all_caps(&p.text()) || p.page_break_before;
    let eligible: Vec<bool> = paras
        .iter()
        .enumerate()
        .map(|(i, p)| !in_toc[i] && !p.is_blank() && !p.is_break() && !matches!(p.kind, ParaKind::ListItem | ParaKind::TableRow) && !p.text().is_empty())
        .collect();

    // ---- 1. text patterns
    let mut bounds: Vec<Boundary> = vec![];
    for (i, p) in paras.iter().enumerate() {
        if !eligible[i] {
            continue;
        }
        let text = p.text();
        let lvl = styled(p);
        let has_cue = lvl.is_some() || cue(p);
        let basis = |matched: &str| -> (f64, String) {
            let (base, how) = match (lvl, has_cue) {
                (Some(l), _) => (0.98, format!("{} + text pattern \"{}\"", style_label(l), quote(matched))),
                (None, true) => (0.92, format!("formatted line, text pattern \"{}\"", quote(matched))),
                (None, false) => (0.8, format!("text pattern \"{}\"", quote(matched))),
            };
            (base, how)
        };
        if let Some(h) = parse_heading(&text) {
            let exact = special_word(text.trim().trim_matches(|c: char| !c.is_alphanumeric())).is_some();
            let named_with_title = h.number_label.is_none() && !exact;
            // a part needs a visible heading cue; a named section with a title ("Prologue: X") too
            if (h.kind == "part" || named_with_title) && !has_cue {
                continue;
            }
            let (base, reason) = basis(&text);
            let confidence = if h.clean { base } else { base - 0.15 };
            let skip = h.title == "Contents";
            // The export writes a part from its title alone, so a part keeps its whole line ("PART ONE: The Fall").
            let (label, title) = if h.kind == "part" { (None, text.trim().to_string()) } else { (h.number_label, h.title) };
            bounds.push(Boundary {
                idx: i, kind: h.kind, number_label: label, title, confidence, reason, level: lvl, consumed: 0, numeric: false, skip,
            });
        } else if has_cue {
            if let Some(h) = parse_numbered(&text) {
                let (base, reason) = basis(&text);
                let reason = if lvl.is_some() { reason } else { reason.replace("text pattern", "number") };
                bounds.push(Boundary {
                    idx: i, kind: h.kind, number_label: h.number_label, title: h.title, confidence: base - 0.1, reason, level: lvl, consumed: 0, numeric: true, skip: false,
                });
            }
        }
    }

    // bare numbers need an increasing run (or one numbered heading-styled line)
    {
        let nums: Vec<usize> = bounds.iter().enumerate().filter(|(_, b)| b.numeric).map(|(k, _)| k).collect();
        let vals: Vec<Option<u32>> = nums.iter().map(|&k| bounds[k].number_label.as_deref().and_then(label_value)).collect();
        let consecutive = vals.windows(2).filter(|w| matches!((w[0], w[1]), (Some(a), Some(b)) if a.checked_add(1) == Some(b))).count();
        let ok = if nums.len() >= 2 { consecutive * 10 >= (nums.len() - 1) * 6 } else { nums.first().is_some_and(|&k| bounds[k].level.is_some()) };
        if !ok {
            let drop: Vec<usize> = nums;
            let mut k = 0;
            bounds.retain(|_| {
                let keep = !drop.contains(&k);
                k += 1;
                keep
            });
        }
    }

    // ---- 2. a typed contents list (no "Contents" label): consecutive entries with almost nothing between them
    let mut typed_tocs: Vec<(usize, usize)> = vec![];
    {
        let end_of = |k: usize| bounds.get(k + 1).map(|b| b.idx).unwrap_or(n);
        let tiny: Vec<bool> = (0..bounds.len())
            .map(|k| paras[bounds[k].idx + 1..end_of(k)].iter().map(words).sum::<usize>() <= 8)
            .collect();
        let mut k = 0;
        let mut drop = vec![false; bounds.len()];
        while k < bounds.len() {
            if tiny[k] && bounds[k].kind != "front_matter" {
                let mut e = k;
                while e + 1 < bounds.len() && tiny[e + 1] && bounds[e + 1].kind != "front_matter" {
                    e += 1;
                }
                if e - k + 1 >= 3 && e + 1 < bounds.len() {
                    typed_tocs.push((bounds[k].idx, end_of(e).saturating_sub(1)));
                    for d in drop.iter_mut().take(e + 1).skip(k) {
                        *d = true;
                    }
                }
                k = e + 1;
            } else {
                k += 1;
            }
        }
        let mut i = 0;
        bounds.retain(|_| {
            let keep = !drop[i];
            i += 1;
            keep
        });
        for &(a, b) in &typed_tocs {
            for flag in in_toc.iter_mut().take(b + 1).skip(a) {
                *flag = true;
            }
        }
    }

    // ---- 3. which heading level splits the book
    let taken: Vec<usize> = bounds.iter().map(|b| b.idx).collect();
    let numbered_chapters = bounds.iter().filter(|b| b.kind == "chapter" && b.number_label.is_some()).count();
    let mut level_counts: HashMap<u8, usize> = HashMap::new();
    let mut styled_unmatched: Vec<(usize, u8)> = vec![];
    for (i, p) in paras.iter().enumerate() {
        if !eligible[i] || in_toc[i] || taken.contains(&i) || p.text().chars().count() > 150 {
            continue;
        }
        if let Some(l) = styled(p) {
            *level_counts.entry(l).or_default() += 1;
            styled_unmatched.push((i, l));
        }
    }
    let split_level: Option<u8>;
    let mut split_note = String::new();
    if numbered_chapters >= 2 {
        let mut tally: HashMap<u8, usize> = HashMap::new();
        for b in bounds.iter().filter(|b| b.kind == "chapter" && b.number_label.is_some()) {
            if let Some(l) = b.level {
                *tally.entry(l).or_default() += 1;
            }
        }
        split_level = tally.into_iter().max_by_key(|(l, c)| (*c, std::cmp::Reverse(*l))).map(|(l, _)| l);
        split_note = match split_level {
            Some(l) => format!("Chapters found by text pattern (Chapter N), styled as {}.", style_label(l)),
            None => "Chapters found by text pattern (Chapter N) on unstyled lines; heading styles were not used to split.".into(),
        };
    } else {
        for b in bounds.iter().filter(|b| b.kind == "chapter") {
            if let Some(l) = b.level {
                *level_counts.entry(l).or_default() += 1;
            }
        }
        let mut levels: Vec<(u8, usize)> = level_counts.iter().map(|(l, c)| (*l, *c)).collect();
        levels.sort();
        // a Title used once is the book's title, not a chapter
        let levels: Vec<(u8, usize)> = levels.into_iter().filter(|(l, c)| !(*l == 0 && *c == 1)).collect();
        let mut pick = levels.iter().find(|(_, c)| *c >= 3).map(|(l, _)| *l).or_else(|| {
            levels.iter().filter(|(_, c)| *c >= 2).max_by_key(|(l, c)| (*c, std::cmp::Reverse(*l))).map(|(l, _)| *l)
        }).or_else(|| levels.iter().find(|(_, c)| *c == 1).map(|(l, _)| *l).filter(|_| bounds.iter().all(|b| b.kind != "chapter" && b.kind != "part")));
        // A level whose headings have almost no text of their own (they are followed at once by a deeper
        // heading) holds part titles; when a deeper level has twice as many headings, that one is the chapters.
        let mut demoted = false;
        if let Some(l) = pick {
            let heading_idx: Vec<usize> = (0..n).filter(|&i| eligible[i] && styled(&paras[i]).is_some()).chain(bounds.iter().map(|b| b.idx)).collect();
            let own_words = |i: usize| {
                let next = heading_idx.iter().copied().filter(|&h| h > i).min().unwrap_or(n);
                paras[i + 1..next].iter().map(words).sum::<usize>()
            };
            let mine: Vec<usize> = styled_unmatched.iter().filter(|(_, x)| *x == l).map(|(i, _)| *i).collect();
            let tiny = mine.iter().filter(|&&i| own_words(i) < 20).count();
            if mine.len() >= 2 && tiny * 10 >= mine.len() * 6 {
                if let Some(d) = levels.iter().filter(|(lv, c)| *lv > l && *c >= 2 * mine.len()).map(|(lv, _)| *lv).min() {
                    pick = Some(d);
                    demoted = true;
                }
            }
        }
        split_level = pick;
        if let Some(l) = split_level {
            let c = level_counts.get(&l).copied().unwrap_or(0);
            split_note = format!("Chapters split at {} ({} found{}).", style_label(l), c, if c == 1 { "; only one, so check it" } else { "" });
            if demoted {
                split_note.push_str(" The shallower level has no text of its own, so it was treated as part titles.");
            }
            if levels.iter().any(|(sl, _)| *sl < l) {
                split_note.push_str(" Shallower headings are treated as part titles when there are two or more.");
            }
        }
    }
    if let Some(l) = split_level {
        let single = level_counts.get(&l).copied().unwrap_or(0) == 1 && numbered_chapters < 2;
        let mut shallower: HashMap<u8, Vec<usize>> = HashMap::new();
        for &(i, lv) in &styled_unmatched {
            if lv == l {
                bounds.push(Boundary {
                    idx: i, kind: "chapter", number_label: None, title: paras[i].text(), confidence: if single { 0.6 } else { 0.9 },
                    reason: style_label(lv), level: Some(lv), consumed: 0, numeric: false, skip: false,
                });
            } else if lv < l {
                shallower.entry(lv).or_default().push(i);
            }
        }
        for (lv, idxs) in shallower {
            if idxs.len() >= 2 {
                for i in idxs {
                    bounds.push(Boundary {
                        idx: i, kind: "part", number_label: None, title: paras[i].text(), confidence: 0.75,
                        reason: format!("{} (above the chapter level: part title)", style_label(lv)), level: Some(lv), consumed: 0, numeric: false, skip: false,
                    });
                }
            }
        }
    }
    bounds.sort_by_key(|b| b.idx);
    bounds.dedup_by_key(|b| b.idx);
    if split_note.is_empty() {
        split_note = if bounds.is_empty() { "No chapter headings were found.".into() } else { "Sections found by text pattern.".into() };
    }

    // ---- 4. "Chapter 3" followed by a title line
    for k in 0..bounds.len() {
        if bounds[k].title.is_empty() && matches!(bounds[k].kind, "chapter" | "part") && bounds[k].number_label.is_some() {
            let next_boundary = bounds.get(k + 1).map(|b| b.idx).unwrap_or(n);
            let mut j = bounds[k].idx + 1;
            while j < next_boundary && paras[j].is_blank() {
                j += 1;
            }
            if j < next_boundary && eligible[j] {
                let p = &paras[j];
                let t = p.text();
                let short = t.chars().count() <= 70 && t.split_whitespace().count() <= 10;
                let titled = styled(p).is_some() || cue(p) || p.style.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("subtitle"));
                if short && titled && !matches!(p.kind, ParaKind::ListItem) && !p.has_image() {
                    bounds[k].title = t.trim().to_string();
                    bounds[k].consumed = j - bounds[k].idx;
                    bounds[k].reason.push_str(" + title line");
                }
            }
        }
    }

    // ---- 5. build the items, all against one book default
    let book_default = body_default(paras);
    let ctx = BuildCtx {
        images: &parsed.images,
        notes: &parsed.notes,
        comments: &parsed.comments,
        heading_base: split_level.unwrap_or(1),
        blank_breaks: blank_lines_are_breaks(paras),
        default: &book_default,
    };
    let mut out: Vec<ProposedChapter> = vec![];
    let first_start = bounds.first().map(|b| b.idx).unwrap_or(n);
    let nothing_found = bounds.is_empty();
    let item = |kind: &str, label: Option<String>, title: String, confidence: f64, reason: String, skip: bool, slice: &[Para], extra: Vec<(usize, String)>| {
        let built = build(slice, &ctx, extra);
        let wc = doc_word_count(&built.doc);
        ProposedChapter {
            kind: kind.to_string(), number_label: label, title, confidence, needs_review: confidence < 0.7 && !skip, word_count: wc, content: built.doc, reason,
            flags: if skip { vec![Flag { code: "skip".into(), message: "Looks like front matter that isn't manuscript text; it is left out unless you include it.".into() }] } else { vec![] },
            suggest_skip: skip, counts: built.counts, notes: built.notes,
        }
    };

    // front matter (or the whole file when nothing was found)
    let front = &paras[..first_start];
    if front.iter().any(|p| !p.is_blank() || !p.comments.is_empty()) {
        if nothing_found {
            out.push(item("chapter", None, "Untitled".into(), 0.0, "No chapter headings found: the whole file is one item".into(), false, front, vec![]));
        } else {
            // cut points: page breaks and the edges of contents lists
            let mut cuts: Vec<usize> = vec![0];
            for (i, p) in front.iter().enumerate().skip(1) {
                if p.page_break_before && !front[..i].iter().all(|q| q.is_blank()) {
                    cuts.push(i);
                }
            }
            for &(a, b) in tocs.iter().chain(typed_tocs.iter()) {
                if a < first_start {
                    cuts.push(a);
                    if b + 1 < first_start {
                        cuts.push(b + 1);
                    }
                }
            }
            cuts.sort_unstable();
            cuts.dedup();
            let mut segs: Vec<(usize, usize)> = vec![];
            for (ci, &s) in cuts.iter().enumerate() {
                let e = cuts.get(ci + 1).copied().unwrap_or(first_start);
                if front[s..e].iter().any(|p| !p.is_blank() || !p.comments.is_empty()) {
                    segs.push((s, e));
                }
            }
            let multi = segs.len() > 1;
            for (si, &(s, e)) in segs.iter().enumerate() {
                let slice = &front[s..e];
                let text: String = slice.iter().map(|p| p.text()).collect::<Vec<_>>().join("\n");
                let lc = text.to_lowercase();
                let first_line = slice.iter().map(|p| p.text()).find(|t| !t.is_empty()).unwrap_or_default().to_lowercase();
                let wc = text.split_whitespace().count();
                let is_toc = in_toc[s..e].iter().filter(|f| **f).count() * 2 >= slice.iter().filter(|p| !p.is_blank()).count().max(1);
                let (title, skip, reason): (&str, bool, &str) = if is_toc || first_line.trim_matches(|c: char| !c.is_alphanumeric()) == "contents" {
                    ("Contents", true, "Contents list")
                } else if lc.contains('©') || lc.contains("copyright") || lc.contains("all rights reserved") || lc.contains("isbn") {
                    ("Copyright page", true, "Copyright notice")
                } else if (first_line.starts_with("for ") || first_line.starts_with("to ") || first_line.starts_with("dedicat") || first_line.starts_with("in memory")) && wc <= 30 && (multi || wc <= 12) {
                    ("Dedication", false, "Dedication")
                } else if multi && si == 0 && wc <= 25 {
                    ("Title page", true, "Title page (first page, separated by a page break)")
                } else {
                    ("Front matter", false, if multi { "Page before the first chapter" } else { "Text before the first chapter" })
                };
                let mut it = item("front_matter", None, title.to_string(), 0.5, reason.to_string(), skip, slice, vec![]);
                it.needs_review = !skip;
                out.push(it);
            }
        }
    }

    for (k, b) in bounds.iter().enumerate() {
        let end = bounds.get(k + 1).map(|nb| nb.idx).unwrap_or(n);
        let start = (b.idx + 1 + b.consumed).min(end);
        let slice: Vec<Para> = paras[start..end].to_vec();
        let mut extra: Vec<(usize, String)> = vec![];
        for p in &paras[b.idx..=(b.idx + b.consumed).min(n - 1)] {
            for &c in &p.comments {
                extra.push((c, p.text()));
            }
        }
        let mut it = item(b.kind, b.number_label.clone(), b.title.clone(), b.confidence, b.reason.clone(), b.skip, &slice, extra);
        it.needs_review = b.confidence < 0.7 && !b.skip;
        out.push(it);
    }

    flag_lengths(&mut out);
    let para_default = Some(book_default).filter(|d| *d != ParaFormat::default());
    Detected { chapters: out, split_note, para_default }
}

/// Very short or very long auto-detected chapters are flagged so the review screen can point at them.
fn flag_lengths(items: &mut [ProposedChapter]) {
    let mut counts: Vec<i64> = items.iter().filter(|c| c.kind == "chapter" && c.confidence > 0.0).map(|c| c.word_count).collect();
    counts.sort_unstable();
    let median = counts.get(counts.len() / 2).copied().unwrap_or(0);
    let many = counts.len() >= 4;
    for c in items.iter_mut() {
        if c.suggest_skip || c.confidence == 0.0 {
            continue;
        }
        let kind_counts = matches!(c.kind.as_str(), "chapter" | "introduction" | "prologue" | "epilogue");
        if c.word_count == 0 && !matches!(c.kind.as_str(), "part") {
            c.flags.push(Flag { code: "empty".into(), message: "No text under this heading.".into() });
        } else if c.kind == "chapter" && c.word_count < 100 {
            c.flags.push(Flag { code: "short".into(), message: format!("Very short ({} words). A heading may have split a chapter, or this may be a scene title.", c.word_count) });
        }
        if kind_counts && (c.word_count > 15_000 || (many && median > 0 && c.word_count > 5 * median && c.word_count > 5_000)) {
            c.flags.push(Flag { code: "long".into(), message: format!("Very long ({} words). A chapter heading may be missing here; use \"Start new chapter here\" to split it.", c.word_count) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(t: &str) -> Option<(String, Option<String>, String)> {
        parse_heading(t).map(|h| (h.kind.to_string(), h.number_label, h.title))
    }
    fn s(a: &str, b: Option<&str>, c: &str) -> Option<(String, Option<String>, String)> {
        Some((a.into(), b.map(Into::into), c.into()))
    }

    #[test]
    fn chapter_patterns() {
        assert_eq!(h("Chapter 12. The Long Table"), s("chapter", Some("12"), "The Long Table"));
        assert_eq!(h("Chapter IV: Rain"), s("chapter", Some("IV"), "Rain"));
        assert_eq!(h("CHAPTER Twenty-One – Fire"), s("chapter", Some("Twenty-One"), "Fire"));
        assert_eq!(h("Chapter twenty one. Fire"), s("chapter", Some("twenty one"), "Fire"));
        assert_eq!(h("Chapter Seven"), s("chapter", Some("Seven"), ""));
        assert_eq!(h("CHAPTER ONE"), s("chapter", Some("ONE"), ""));
        assert_eq!(h("Chapter 3 The Road"), s("chapter", Some("3"), "The Road"));
        assert_eq!(h("Chapter 1—Arrival"), s("chapter", Some("1"), "Arrival"));
    }

    #[test]
    fn part_and_named_sections() {
        assert_eq!(h("Part One"), s("part", Some("One"), ""));
        assert_eq!(h("PART II: The Fall"), s("part", Some("II"), "The Fall"));
        assert_eq!(h("Book Two"), s("part", Some("Two"), ""));
        assert_eq!(h("Interlude"), s("chapter", None, "Interlude"));
        assert_eq!(h("Prologue: Before the Storm"), s("prologue", None, "Before the Storm"));
        assert_eq!(h("Afterword"), s("back_matter", None, "Afterword"));
        assert_eq!(h("Acknowledgments"), s("back_matter", None, "Acknowledgements"));
        assert_eq!(h("Foreword"), s("front_matter", None, "Foreword"));
        assert_eq!(h("Particular things"), None);
        assert_eq!(h("Part of the problem"), None);
    }

    #[test]
    fn numbered_only_headings() {
        let n = |t: &str| parse_numbered(t).map(|h| (h.number_label.unwrap(), h.title));
        assert_eq!(n("7"), Some(("7".into(), "".into())));
        assert_eq!(n("12."), Some(("12".into(), "".into())));
        assert_eq!(n("IV"), Some(("IV".into(), "".into())));
        assert_eq!(n("IV. Rain"), Some(("IV".into(), "Rain".into())));
        assert_eq!(n("3: The Road"), Some(("3".into(), "The Road".into())));
        assert_eq!(n("Seven"), Some(("Seven".into(), "".into())));
        assert_eq!(n("1999 was a year"), None);
        assert_eq!(n("I went home"), None);
        assert_eq!(n("12345"), None);
    }

    #[test]
    fn non_headings_rejected() {
        assert_eq!(h("Chapter one was the hardest to write."), None);
        assert_eq!(h("Chapters of my life"), None);
        assert_eq!(h("Chapter"), None);
        assert_eq!(h("In Chapter 4 we saw"), None);
        assert_eq!(h(&format!("Chapter 1. {}", "x".repeat(120))), None);
    }

    #[test]
    fn odd_unicode_never_panics() {
        for t in ["Chapteŕ 1", "ÇHAPTER 1", "İntroduction", "Chapter\u{a0}5", "ＣＨＡＰＴＥＲ 1", "Ch\u{0301}apter 2", "chap", "Par", "Bo", "章 1", "Chapter ١٢", "Part\u{200b}1", "\u{fffd}\u{fffd}", "ǅ ǆ Ǉ"] {
            let _ = parse_heading(t);
            let _ = parse_numbered(t);
        }
        assert_eq!(h("Chapter\u{a0}5"), s("chapter", Some("5"), ""));
    }

    #[test]
    fn special_chapters() {
        assert_eq!(h("Introduction"), s("introduction", None, "Introduction"));
        assert_eq!(h("  EPILOGUE. "), s("epilogue", None, "Epilogue"));
        assert_eq!(h("prologue"), s("prologue", None, "Prologue"));
        assert_eq!(h("Introduction to Magic"), None);
    }

    #[test]
    fn roman_and_spelled_values() {
        assert_eq!(label_value("IV"), Some(4));
        assert_eq!(label_value("xiv"), Some(14));
        assert_eq!(label_value("Twenty-One"), Some(21));
        assert_eq!(label_value("seven"), Some(7));
        assert_eq!(label_value("12"), Some(12));
        assert_eq!(label_value("zzz"), None);
    }

    fn para(kind: ParaKind, text: &str) -> Para {
        let mut p = Para::new(kind);
        p.push(Run { text: text.into(), ..Default::default() });
        p
    }
    fn parsed(paras: Vec<Para>) -> Parsed {
        Parsed { paras, ..Default::default() }
    }

    #[test]
    fn splits_chapters_and_scores_confidence() {
        let paras = vec![
            para(ParaKind::Normal, "My Book by Me"),
            para(ParaKind::Heading(1), "Introduction"),
            para(ParaKind::Normal, "Intro words here."),
            para(ParaKind::Normal, "Chapter 1. Start"),
            para(ParaKind::Normal, "One two three."),
            para(ParaKind::Normal, "***"),
            para(ParaKind::Normal, "Four five."),
            para(ParaKind::Heading(2), "A Subsection"),
            para(ParaKind::Normal, "Chapter 2 The Road"),
            para(ParaKind::Normal, "Six."),
            para(ParaKind::Normal, "Epilogue"),
            para(ParaKind::Normal, "End."),
        ];
        let d = detect(&parsed(paras));
        let c = &d.chapters;
        let kinds: Vec<_> = c.iter().map(|c| c.kind.as_str()).collect();
        assert_eq!(kinds, ["front_matter", "introduction", "chapter", "chapter", "epilogue"]);
        assert!(c[0].needs_review);
        assert!(c[1].confidence > 0.9, "heading-styled match is high confidence");
        assert!(c[2].confidence < c[1].confidence);
        assert!(c[3].needs_review, "no separator lowers confidence below threshold");
        assert_eq!(c[2].word_count, 7); // 3 + 2 + the two-word sub-heading
        // scene break and unmatched heading stay inside chapter 1; the sub-heading is one level under the chapter title
        let content = c[2].content["content"].as_array().unwrap();
        assert!(content.iter().any(|n| n["type"] == "sceneBreak"));
        assert!(content.iter().any(|n| n["type"] == "heading" && n["attrs"]["level"] == 2));
        assert!(c[2].reason.contains("text pattern \"Chapter 1. Start\""));
        assert!(c[1].reason.starts_with("Heading 1"));
    }

    #[test]
    fn no_headings_gives_single_review_chapter() {
        let d = detect(&parsed(vec![para(ParaKind::Normal, "Just some text.")]));
        assert_eq!(d.chapters.len(), 1);
        assert!(d.chapters[0].needs_review && d.chapters[0].confidence == 0.0);
        assert!(d.chapters[0].reason.contains("No chapter headings"));
    }

    #[test]
    fn blank_line_spacing_becomes_space_after() {
        let body = |t: &str| {
            let mut p = para(ParaKind::Normal, t);
            p.style_size_hp = Some(24); // 12pt
            p.fmt = ParaFormat { space_after: Some(0.0), ..Default::default() };
            p
        };
        let blank = || Para::new(ParaKind::Normal);
        let paras = vec![
            blank(), // leading: not folded
            body("One."), blank(),
            body("Two."), blank(),
            body("Three."), blank(), blank(),
            body("Four."), blank(),
            body("Five."), blank(),
            body("Six."),
            blank(), // trailing: not folded
        ];
        let d = detect(&parsed(paras));
        // one 12pt line at the 1.2 default line height per blank
        assert_eq!(d.para_default, Some(ParaFormat { space_after: Some(14.5), ..Default::default() }));
        let c = d.chapters[0].content["content"].as_array().unwrap();
        let types: Vec<&str> = c.iter().map(|n| n["type"].as_str().unwrap()).collect();
        assert_eq!(types, ["paragraph"; 6], "the blank paragraphs are still removed");
        let after: Vec<Value> = c.iter().map(|n| n["attrs"]["spaceAfter"].clone()).collect();
        let j = |v: f64| serde_json::json!(v);
        assert_eq!(after, [Value::Null, Value::Null, j(29.0), Value::Null, Value::Null, j(0.0)]);

        // a blank with its own size and line height counts that line
        let mut tall = blank();
        tall.style_size_hp = Some(20);
        tall.fmt.line_height = Some(2.0);
        let d = detect(&parsed(vec![body("A."), tall, body("B."), blank(), body("C.")]));
        let c = d.chapters[0].content["content"].as_array().unwrap();
        let after: Vec<Value> = c.iter().map(|n| n["attrs"]["spaceAfter"].clone()).collect();
        assert_eq!(after, [j(20.0), j(14.5), j(0.0)], "10pt double spaced, then a body-size line");
        let unknown = |mut p: Para| { p.style_size_hp = None; p };
        let d = detect(&parsed(vec![unknown(body("A.")), blank(), unknown(body("B.")), blank(), unknown(body("C."))]));
        assert_eq!(d.para_default.and_then(|f| f.space_after), Some(12.0), "12pt per blank when the size is unknown");
    }

    #[test]
    fn blank_lines_used_as_scene_breaks_are_not_folded() {
        let mut paras: Vec<Para> = (0..30).map(|i| para(ParaKind::Normal, &format!("Body {i}."))).collect();
        paras.insert(15, Para::new(ParaKind::Normal));
        let d = detect(&parsed(paras));
        let c = d.chapters[0].content["content"].as_array().unwrap();
        assert_eq!(c.iter().filter(|n| n["type"] == "sceneBreak").count(), 1);
        assert!(c.iter().all(|n| n.get("attrs").is_none() || n["type"] == "sceneBreak"), "no space after added");
        assert_eq!(d.para_default, None);
    }

    #[test]
    fn one_book_default_across_all_chapters() {
        let indented = ParaFormat { indent_first: Some(36.0), ..Default::default() };
        let body = |t: &str| {
            let mut p = para(ParaKind::Normal, t);
            p.fmt = indented.clone();
            p
        };
        let mut flush = para(ParaKind::Normal, "Flush opening line.");
        flush.fmt = ParaFormat { indent_first: Some(0.0), ..Default::default() };
        let paras = vec![
            para(ParaKind::Heading(1), "Chapter 1"),
            flush,
            body("One."),
            body("Two."),
            para(ParaKind::Heading(1), "Chapter 2"),
            body("Three."),
            body("Four."),
        ];
        let d = detect(&parsed(paras));
        assert_eq!(d.para_default, Some(indented));
        let all: Vec<&Value> = d.chapters.iter().flat_map(|c| c.content["content"].as_array().unwrap()).filter(|n| n["type"] == "paragraph").collect();
        assert_eq!(all.len(), 5);
        assert_eq!(all.iter().filter(|n| n.get("attrs").is_some()).count(), 1);
        assert_eq!(all[0]["attrs"], serde_json::json!({"indentFirst": 0.0}));
        assert_eq!(serde_json::to_value(&d.para_default).unwrap(), serde_json::json!({"indentFirst": 36.0}));
        assert_eq!(detect(&parsed(vec![para(ParaKind::Normal, "x")])).para_default, None);
    }

    #[test]
    fn empty_input() {
        assert!(detect(&parsed(vec![])).chapters.is_empty());
    }
}
