//! Chapter detection. V1 targets "Chapter N. Title", plus Introduction / Prologue / Epilogue.
//! Heading styles raise confidence; heading-styled lines that match no pattern stay inside
//! the chapter as sub-headings (the review screen lets the author promote them).

use super::*;

#[derive(Debug, PartialEq)]
pub struct Heading {
    pub kind: &'static str,
    pub number_label: Option<String>,
    pub title: String,
    /// True when the title followed an explicit separator (`.`, `:`, dash).
    pub clean: bool,
}

const ONES: &[&str] = &[
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
    "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
];
const TENS: &[&str] = &["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];

fn is_roman(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| "IVXLCDMivxlcdm".contains(c)) && s.chars().all(|c| c.is_uppercase()) == s.chars().any(|c| c.is_uppercase()) && s.chars().all(|c| c.is_uppercase() || c.is_lowercase())
        && (s.chars().all(|c| c.is_uppercase()) || s.chars().all(|c| c.is_lowercase()))
}

fn is_spelled_word(w: &str) -> bool {
    let w = w.to_lowercase();
    ONES.contains(&w.as_str()) || TENS.contains(&w.as_str())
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

/// Recognizes a chapter-opening line.
pub fn parse_heading(text: &str) -> Option<Heading> {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 100 {
        return None;
    }
    let bare = t.trim_matches(|c: char| !c.is_alphanumeric());
    for (word, kind) in [("introduction", "introduction"), ("epilogue", "epilogue"), ("prologue", "prologue")] {
        if bare.eq_ignore_ascii_case(word) {
            let mut title = word.to_string();
            title[..1].make_ascii_uppercase();
            return Some(Heading { kind, number_label: None, title, clean: true });
        }
    }
    let lower = t.to_lowercase();
    if !lower.starts_with("chapter") {
        return None;
    }
    let after = &t["chapter".len()..];
    if !after.starts_with(|c: char| c.is_whitespace()) {
        return None; // "Chapters", "Chapterhouse"
    }
    let (label, rest) = take_number(after)?;
    let rest_trim = rest.trim_start();
    // separator?
    let sep_len = rest_trim.chars().next().filter(|c| matches!(c, '.' | ':' | '–' | '—' | '-')).map(char::len_utf8);
    let (title, clean) = match sep_len {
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
    Some(Heading { kind: "chapter", number_label: Some(label), title, clean })
}

struct Boundary {
    para_idx: usize,
    heading: Heading,
    confidence: f64,
}

pub fn detect(paras: &[Para]) -> Vec<ProposedChapter> {
    let mut bounds: Vec<Boundary> = vec![];
    for (i, p) in paras.iter().enumerate() {
        let text = p.text();
        if text.is_empty() || is_scene_break(&text) || matches!(p.kind, ParaKind::ListItem) {
            continue;
        }
        if let Some(h) = parse_heading(&text) {
            let styled = matches!(p.kind, ParaKind::Heading(_));
            let base: f64 = if styled { 0.98 } else { 0.8 };
            let confidence = if h.clean { base } else { base - 0.15 };
            bounds.push(Boundary { para_idx: i, heading: h, confidence });
        }
    }

    let mut out = vec![];
    let first_start = bounds.first().map(|b| b.para_idx).unwrap_or(paras.len());
    let front = &paras[..first_start];
    if front.iter().any(|p| !p.text().is_empty()) {
        let doc = paras_to_doc(front);
        let nothing_found = bounds.is_empty();
        out.push(ProposedChapter {
            kind: if nothing_found { "chapter".into() } else { "front_matter".into() },
            number_label: None,
            title: if nothing_found { "Untitled".into() } else { "Front matter".into() },
            confidence: if nothing_found { 0.0 } else { 0.5 },
            needs_review: true,
            word_count: doc_word_count(&doc),
            content: doc,
        });
    }
    for (n, b) in bounds.iter().enumerate() {
        let end = bounds.get(n + 1).map(|nb| nb.para_idx).unwrap_or(paras.len());
        let doc = paras_to_doc(&paras[b.para_idx + 1..end]);
        out.push(ProposedChapter {
            kind: b.heading.kind.to_string(),
            number_label: b.heading.number_label.clone(),
            title: b.heading.title.clone(),
            confidence: b.confidence,
            needs_review: b.confidence < 0.7,
            word_count: doc_word_count(&doc),
            content: doc,
        });
    }
    out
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
        assert_eq!(h("Chapter 3 The Road"), s("chapter", Some("3"), "The Road"));
        assert_eq!(h("Chapter 1—Arrival"), s("chapter", Some("1"), "Arrival"));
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
    fn special_chapters() {
        assert_eq!(h("Introduction"), s("introduction", None, "Introduction"));
        assert_eq!(h("  EPILOGUE. "), s("epilogue", None, "Epilogue"));
        assert_eq!(h("prologue"), s("prologue", None, "Prologue"));
        assert_eq!(h("Introduction to Magic"), None);
    }

    fn para(kind: ParaKind, text: &str) -> Para {
        let mut p = Para::new(kind);
        p.push(Run { text: text.into(), ..Default::default() });
        p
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
        let c = detect(&paras);
        let kinds: Vec<_> = c.iter().map(|c| c.kind.as_str()).collect();
        assert_eq!(kinds, ["front_matter", "introduction", "chapter", "chapter", "epilogue"]);
        assert!(c[0].needs_review);
        assert!(c[1].confidence > 0.9, "heading-styled match is high confidence");
        assert!(c[2].confidence < c[1].confidence);
        assert!(c[3].needs_review, "no separator lowers confidence below threshold");
        assert_eq!(c[2].word_count, 7); // 3 + 2 + the two-word sub-heading
        // scene break and unmatched heading stay inside chapter 1
        let content = c[2].content["content"].as_array().unwrap();
        assert!(content.iter().any(|n| n["type"] == "sceneBreak"));
        assert!(content.iter().any(|n| n["type"] == "heading" && n["attrs"]["level"] == 3));
    }

    #[test]
    fn no_headings_gives_single_review_chapter() {
        let c = detect(&[para(ParaKind::Normal, "Just some text.")]);
        assert_eq!(c.len(), 1);
        assert!(c[0].needs_review && c[0].confidence == 0.0);
    }

    #[test]
    fn empty_input() {
        assert!(detect(&[]).is_empty());
    }
}
