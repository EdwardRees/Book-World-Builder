//! Book style resolved into neutral values (millimetres, points, plain strings) that every exporter can read:
//! DOCX today, EPUB and print PDF later. No XML, CSS or database access here; converters turn these numbers
//! into their own units. Also holds the chapter-heading text rule, so all formats number chapters alike.
use crate::commands::book_styles::{StyleSettings, FONTS};
use crate::import::ParaFormat;

/// First-line indent for "indent" paragraphs, in ems.
pub const INDENT_EM: f64 = 1.5;
/// Space after a paragraph for "spaced" paragraphs, in ems.
pub const PARAGRAPH_GAP_EM: f64 = 0.8;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParagraphStyle {
    Indent,
    Spaced,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NumberFormat {
    None,
    Number,
    Word,
    Roman,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MatterKind {
    Copyright,
    Dedication,
    Epigraph,
    Acknowledgements,
    AboutAuthor,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatterPage {
    pub kind: MatterKind,
    /// A visible heading, for the kinds that have one (acknowledgements, about the author).
    pub heading: Option<&'static str>,
    /// Paragraphs, split on blank lines; single line breaks inside a paragraph are kept as '\n'.
    pub paragraphs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedStyle {
    pub page_w_mm: f64,
    pub page_h_mm: f64,
    pub margin_inner_mm: f64,
    pub margin_outer_mm: f64,
    pub margin_top_mm: f64,
    pub margin_bottom_mm: f64,
    /// The chosen name as stored (for example "Georgia" or "serif").
    pub font_name: String,
    /// A concrete family name for formats without font fallbacks (generic "serif" becomes Times New Roman).
    pub font_concrete: String,
    /// A CSS `font-family` value with fallbacks, built from the whitelist (safe to embed).
    pub font_css: String,
    pub font_size_pt: f64,
    pub line_height: f64,
    pub paragraph: ParagraphStyle,
    pub scene_break_glyph: String,
    pub number_format: NumberFormat,
    pub show_chapter_title: bool,
    pub chapter_new_page: bool,
    pub chapter_drop_mm: f64,
    pub title_page: bool,
    /// Front matter after the title page, in order: copyright, dedication, epigraph. Empty or excluded ones are left out.
    pub front: Vec<MatterPage>,
    /// Back matter, in order: acknowledgements, about the author.
    pub back: Vec<MatterPage>,
}

impl ResolvedStyle {
    pub fn text_width_mm(&self) -> f64 {
        self.page_w_mm - self.margin_inner_mm - self.margin_outer_mm
    }
    pub fn text_height_mm(&self) -> f64 {
        self.page_h_mm - self.margin_top_mm - self.margin_bottom_mm
    }
    /// First-line indent in points ("indent" paragraphs only).
    pub fn first_indent_pt(&self) -> f64 {
        if self.paragraph == ParagraphStyle::Indent { INDENT_EM * self.font_size_pt } else { 0.0 }
    }
    /// Space after each paragraph in points ("spaced" paragraphs only).
    pub fn paragraph_gap_pt(&self) -> f64 {
        if self.paragraph == ParagraphStyle::Spaced { PARAGRAPH_GAP_EM * self.font_size_pt } else { 0.0 }
    }
}

pub fn mm_to_twips(mm: f64) -> u32 {
    (mm * 1440.0 / 25.4).round().max(0.0) as u32
}
pub fn mm_to_emu(mm: f64) -> i64 {
    (mm * 36000.0).round() as i64
}
pub fn pt_to_twips(pt: f64) -> u32 {
    (pt * 20.0).round().max(0.0) as u32
}

fn paragraphs_of(text: &str) -> Vec<String> {
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    norm.split("\n\n").map(|p| p.trim_matches('\n').trim().to_string()).filter(|p| !p.is_empty()).collect()
}

fn page(kind: MatterKind, heading: Option<&'static str>, m: &crate::commands::book_styles::MatterText) -> Option<MatterPage> {
    if !m.include {
        return None;
    }
    let paragraphs = paragraphs_of(&m.text);
    if paragraphs.is_empty() {
        return None;
    }
    Some(MatterPage { kind, heading, paragraphs })
}

/// Settings are assumed valid (they come from `book_styles::get_style_settings`).
pub fn resolve(s: &StyleSettings) -> ResolvedStyle {
    let css = FONTS.iter().find(|f| f.0 == s.body.font_family).map(|f| f.1).unwrap_or("serif");
    let font_concrete = match s.body.font_family.as_str() {
        "serif" => "Times New Roman".to_string(),
        "sans-serif" => "Arial".to_string(),
        other => other.to_string(),
    };
    let m = &s.matter;
    ResolvedStyle {
        page_w_mm: s.trim.width_mm,
        page_h_mm: s.trim.height_mm,
        margin_inner_mm: s.margins.inner_mm,
        margin_outer_mm: s.margins.outer_mm,
        margin_top_mm: s.margins.top_mm,
        margin_bottom_mm: s.margins.bottom_mm,
        font_name: s.body.font_family.clone(),
        font_concrete,
        font_css: css.to_string(),
        font_size_pt: s.body.font_size_pt,
        line_height: s.body.line_height,
        paragraph: if s.body.paragraph_style == "spaced" { ParagraphStyle::Spaced } else { ParagraphStyle::Indent },
        scene_break_glyph: s.scene_break_glyph.trim().to_string(),
        number_format: match s.chapter.number_format.as_str() {
            "none" => NumberFormat::None,
            "word" => NumberFormat::Word,
            "roman" => NumberFormat::Roman,
            _ => NumberFormat::Number,
        },
        show_chapter_title: s.chapter.show_title,
        chapter_new_page: s.chapter.new_page,
        chapter_drop_mm: s.chapter.drop_mm,
        title_page: m.title_page,
        front: [
            page(MatterKind::Copyright, None, &m.copyright),
            page(MatterKind::Dedication, None, &m.dedication),
            page(MatterKind::Epigraph, None, &m.epigraph),
        ]
        .into_iter()
        .flatten()
        .collect(),
        back: [
            page(MatterKind::Acknowledgements, Some("Acknowledgements"), &m.acknowledgements),
            page(MatterKind::AboutAuthor, Some("About the Author"), &m.about_author),
        ]
        .into_iter()
        .flatten()
        .collect(),
    }
}

// ---- paragraph formats ----
//
// Paragraph and heading nodes may carry `indentFirst`, `indentLeft`, `indentRight`, `spaceBefore`, `spaceAfter` (points),
// `lineHeight` (a multiplier) and `align` (left | center | right | justify). Exporters write only the fields that are
// set, so anything unset falls through to the exporter's own paragraph style (the book style or the layout preset).

/// A node's own paragraph format. Only numbers (and a whitelisted alignment) are read, then rounded and clamped like
/// the importer's values; null, strings and other types count as absent. Exporters build markup from these numbers only.
pub fn fmt_from_node(n: &serde_json::Value) -> ParaFormat {
    let attrs = n.get("attrs");
    let num = |k: &str| attrs.and_then(|a| a.get(k)).and_then(serde_json::Value::as_f64);
    ParaFormat {
        indent_first: num("indentFirst"),
        indent_left: num("indentLeft"),
        indent_right: num("indentRight"),
        space_before: num("spaceBefore"),
        space_after: num("spaceAfter"),
        line_height: num("lineHeight"),
        align: attrs.and_then(|a| a.get("align")).and_then(serde_json::Value::as_str).map(str::to_string),
    }
    .normalised()
}

/// The format to write for a node: its own values over `default`. Pass the book default (`ExportBook::para_default`)
/// only for top-level body paragraphs, as the editor does; headings, list items, quotes, letters and messages keep
/// their own look apart from explicit attrs. Nodes other than paragraphs and headings have no format.
pub fn para_format(n: &serde_json::Value, default: Option<&ParaFormat>) -> ParaFormat {
    if !matches!(n.get("type").and_then(serde_json::Value::as_str), Some("paragraph") | Some("heading")) {
        return ParaFormat::default();
    }
    let own = fmt_from_node(n);
    match default {
        Some(d) => own.merged_over(&d.clone().normalised()),
        None => own,
    }
}

/// A number for markup: at most three decimals, no trailing zeros, never "-0".
pub fn fmt_num(v: f64) -> String {
    let s = format!("{:.3}", v + 0.0);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".to_string() } else { s.to_string() }
}

/// The alignment as CSS / ODF `text-align` (from the whitelist only).
pub fn align_keyword(a: &str) -> Option<&'static str> {
    match a {
        "left" => Some("left"),
        "center" => Some("center"),
        "right" => Some("right"),
        "justify" => Some("justify"),
        _ => None,
    }
}

/// Inline CSS for a format, in the editor's order and units (pt, unitless line height); "" when nothing is set.
pub fn para_css(f: &ParaFormat) -> String {
    let pt = |prop: &str, v: Option<f64>| v.map(|v| format!("{prop}: {}pt", fmt_num(v)));
    [
        pt("text-indent", f.indent_first),
        pt("margin-left", f.indent_left),
        pt("margin-right", f.indent_right),
        pt("margin-top", f.space_before),
        pt("margin-bottom", f.space_after),
        f.line_height.map(|v| format!("line-height: {}", fmt_num(v))),
        f.align.as_deref().and_then(align_keyword).map(|a| format!("text-align: {a}")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("; ")
}

// ---- chapter numbers ----

const ONES: [&str; 20] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen",
    "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
];
const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
const ROMAN: [(u32, &str); 13] =
    [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")];

pub fn to_roman(mut n: u32) -> Option<String> {
    if !(1..=3999).contains(&n) {
        return None;
    }
    let mut s = String::new();
    for (v, r) in ROMAN {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    Some(s)
}

fn from_roman(s: &str) -> Option<u32> {
    let val = |c: char| match c.to_ascii_uppercase() {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        'D' => Some(500),
        'M' => Some(1000),
        _ => None,
    };
    let vals: Vec<u32> = s.chars().map(val).collect::<Option<_>>()?;
    if vals.is_empty() {
        return None;
    }
    let mut total = 0;
    for (i, v) in vals.iter().enumerate() {
        if vals.get(i + 1).is_some_and(|n| n > v) { total -= *v as i64 } else { total += *v as i64 }
    }
    let n = u32::try_from(total).ok()?;
    // Only accept canonical numerals, so a word such as "mix" is not read as a number.
    (to_roman(n)?.eq_ignore_ascii_case(s)).then_some(n)
}

pub fn to_words(n: u32) -> Option<String> {
    let cap = |s: &str| {
        let mut c = s.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    };
    match n {
        1..=19 => Some(cap(ONES[n as usize])),
        20..=99 => {
            let t = TENS[(n / 10) as usize];
            Some(if n % 10 == 0 { cap(t) } else { format!("{}-{}", cap(t), cap(ONES[(n % 10) as usize])) })
        }
        _ => None,
    }
}

fn from_words(s: &str) -> Option<u32> {
    let lower = s.trim().to_lowercase().replace('-', " ");
    let mut total = 0;
    let mut any = false;
    for w in lower.split_whitespace() {
        let v = if let Some(i) = ONES.iter().position(|o| *o == w).filter(|i| *i > 0) {
            i as u32
        } else if let Some(i) = TENS.iter().position(|t| !t.is_empty() && *t == w) {
            (i * 10) as u32
        } else {
            return None;
        };
        total += v;
        any = true;
    }
    (any && (1..=99).contains(&total)).then_some(total)
}

/// Reads a chapter label written as digits ("12"), a roman numeral ("XII") or words ("Twelve", "twenty-one").
pub fn parse_chapter_number(label: &str) -> Option<u32> {
    let t = label.trim();
    if t.is_empty() {
        return None;
    }
    if t.chars().all(|c| c.is_ascii_digit()) && t.len() <= 6 {
        return t.parse().ok().filter(|n| *n > 0);
    }
    from_roman(t).or_else(|| from_words(t))
}

/// The number as the style writes it, or the label unchanged when it cannot be converted.
pub fn format_chapter_number(label: &str, fmt: NumberFormat) -> String {
    let label = label.trim();
    let converted = parse_chapter_number(label).and_then(|n| match fmt {
        NumberFormat::None => None,
        NumberFormat::Number => Some(n.to_string()),
        NumberFormat::Word => to_words(n).or_else(|| Some(n.to_string())),
        NumberFormat::Roman => to_roman(n),
    });
    converted.unwrap_or_else(|| label.to_string())
}

/// The heading for a chapter: "Chapter N. Title" for numbered chapters (the form the importer reads back),
/// "Chapter N" when the title is hidden, just the title when numbers are off. Other kinds (prologue,
/// epilogue, ...) always show their own title.
pub fn chapter_heading(kind: &str, number_label: Option<&str>, title: &str, fmt: NumberFormat, show_title: bool) -> String {
    let title = title.trim();
    let label = number_label.map(str::trim).filter(|l| !l.is_empty());
    if kind != "chapter" {
        if !title.is_empty() {
            return title.to_string();
        }
        return match kind {
            "front_matter" => "Front matter",
            "back_matter" => "Back matter",
            "prologue" => "Prologue",
            "introduction" => "Introduction",
            "epilogue" => "Epilogue",
            "part" => "Part",
            _ => "Untitled",
        }
        .to_string();
    }
    match (fmt, label) {
        (NumberFormat::None, _) | (_, None) => {
            if title.is_empty() { "Chapter".to_string() } else { title.to_string() }
        }
        (f, Some(l)) => {
            let n = format_chapter_number(l, f);
            if show_title && !title.is_empty() { format!("Chapter {n}. {title}") } else { format!("Chapter {n}") }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::book_styles::{MatterText, StyleSettings};

    #[test]
    fn numbers_convert_between_digits_words_and_roman() {
        assert_eq!(parse_chapter_number("12"), Some(12));
        assert_eq!(parse_chapter_number("XII"), Some(12));
        assert_eq!(parse_chapter_number("xiv"), Some(14));
        assert_eq!(parse_chapter_number("Twelve"), Some(12));
        assert_eq!(parse_chapter_number("twenty-one"), Some(21));
        assert_eq!(parse_chapter_number("Twenty One"), Some(21));
        assert_eq!(parse_chapter_number("IC"), None, "non-canonical numerals are not numbers");
        assert_eq!(parse_chapter_number("IIII"), None);
        assert_eq!(parse_chapter_number("0"), None);
        assert_eq!(parse_chapter_number("5A"), None);
        assert_eq!(parse_chapter_number(""), None);
        assert_eq!(to_roman(1994).as_deref(), Some("MCMXCIV"));
        assert_eq!(to_roman(0), None);
        assert_eq!(to_words(40).as_deref(), Some("Forty"));
        assert_eq!(to_words(99).as_deref(), Some("Ninety-Nine"));
        assert_eq!(to_words(100), None);
        assert_eq!(format_chapter_number("5", NumberFormat::Word), "Five");
        assert_eq!(format_chapter_number("v", NumberFormat::Number), "5");
        assert_eq!(format_chapter_number("Five", NumberFormat::Roman), "V");
        assert_eq!(format_chapter_number("150", NumberFormat::Word), "150", "too large for words: digits");
        assert_eq!(format_chapter_number("5A", NumberFormat::Roman), "5A", "unparsable labels are kept");
    }

    #[test]
    fn headings_follow_the_number_format_and_title_switch() {
        let h = |k, l, t, f, s| chapter_heading(k, l, t, f, s);
        assert_eq!(h("chapter", Some("5"), "The Road", NumberFormat::Number, true), "Chapter 5. The Road");
        assert_eq!(h("chapter", Some("5"), "The Road", NumberFormat::Word, true), "Chapter Five. The Road");
        assert_eq!(h("chapter", Some("5"), "The Road", NumberFormat::Roman, true), "Chapter V. The Road");
        assert_eq!(h("chapter", Some("5"), "The Road", NumberFormat::Roman, false), "Chapter V");
        assert_eq!(h("chapter", Some("5"), "The Road", NumberFormat::None, true), "The Road");
        assert_eq!(h("chapter", Some("5"), "", NumberFormat::Number, true), "Chapter 5");
        assert_eq!(h("chapter", None, "Untitled run", NumberFormat::Number, true), "Untitled run");
        assert_eq!(h("chapter", None, "", NumberFormat::Number, true), "Chapter");
        assert_eq!(h("epilogue", None, "Epilogue", NumberFormat::Word, false), "Epilogue");
        assert_eq!(h("prologue", Some("1"), "", NumberFormat::Roman, true), "Prologue");
    }

    #[test]
    fn resolves_geometry_fonts_and_matter() {
        let mut s = StyleSettings::default();
        s.body.font_family = "serif".into();
        s.body.paragraph_style = "spaced".into();
        s.scene_break_glyph = " ~ ".into();
        s.matter.dedication = MatterText { include: true, text: "For Mira\nand Bram\n\n\nAlways".into() };
        s.matter.copyright = MatterText { include: true, text: "   ".into() };
        s.matter.epigraph = MatterText { include: false, text: "Hidden".into() };
        s.matter.about_author = MatterText { include: true, text: "Writes.".into() };
        let r = resolve(&s);
        assert_eq!((r.page_w_mm, r.page_h_mm), (152.0, 229.0));
        assert_eq!(r.text_width_mm(), 152.0 - 35.0);
        assert_eq!(r.font_concrete, "Times New Roman");
        assert_eq!(r.font_css, "serif");
        assert_eq!(r.scene_break_glyph, "~");
        assert_eq!((r.first_indent_pt(), r.paragraph_gap_pt() > 0.0), (0.0, true));
        assert_eq!(r.front.len(), 1, "blank and excluded pages are left out");
        assert_eq!(r.front[0].kind, MatterKind::Dedication);
        assert_eq!(r.front[0].paragraphs, vec!["For Mira\nand Bram", "Always"]);
        assert_eq!(r.back.len(), 1);
        assert_eq!(r.back[0].heading, Some("About the Author"));
        assert_eq!(mm_to_twips(25.4), 1440);
        assert_eq!(mm_to_emu(25.4), 914_400);
        assert_eq!(pt_to_twips(12.0), 240);
    }

    #[test]
    fn matter_keeps_its_fixed_order() {
        let mut s = StyleSettings::default();
        let on = |t: &str| MatterText { include: true, text: t.into() };
        s.matter.epigraph = on("e");
        s.matter.copyright = on("c");
        s.matter.dedication = on("d");
        s.matter.about_author = on("b");
        s.matter.acknowledgements = on("a");
        let r = resolve(&s);
        let k: Vec<_> = r.front.iter().map(|p| p.kind).collect();
        assert_eq!(k, [MatterKind::Copyright, MatterKind::Dedication, MatterKind::Epigraph]);
        let k: Vec<_> = r.back.iter().map(|p| p.kind).collect();
        assert_eq!(k, [MatterKind::Acknowledgements, MatterKind::AboutAuthor]);
    }

    #[test]
    fn node_formats_are_typed_clamped_and_null_means_absent() {
        use crate::import::ParaFormat;
        use serde_json::json;
        let n = |a: serde_json::Value| json!({"type": "paragraph", "attrs": a});
        assert_eq!(
            fmt_from_node(&n(json!({"indentFirst": 36, "spaceAfter": 12.2, "lineHeight": 1.52, "align": "justify", "level": 2}))),
            ParaFormat { indent_first: Some(36.0), space_after: Some(12.0), line_height: Some(1.5), align: Some("justify".into()), ..Default::default() }
        );
        let junk = json!({"indentFirst": null, "indentLeft": "12pt", "indentRight": true, "spaceBefore": [1], "spaceAfter": {"a": 1}, "lineHeight": null, "align": "middle"});
        assert_eq!(fmt_from_node(&n(junk)), ParaFormat::default());
        assert_eq!(fmt_from_node(&json!({"type": "paragraph"})), ParaFormat::default());
        assert_eq!(fmt_from_node(&n(json!({"indentFirst": -9999, "spaceBefore": 9999, "indentLeft": -5, "lineHeight": 0}))),
            ParaFormat { indent_first: Some(-360.0), space_before: Some(720.0), indent_left: Some(0.0), line_height: Some(0.5), ..Default::default() });
        let fmt = ParaFormat { indent_first: Some(-18.0), indent_left: Some(36.0), line_height: Some(1.25), align: Some("center".into()), ..Default::default() };
        assert_eq!(para_css(&fmt), "text-indent: -18pt; margin-left: 36pt; line-height: 1.25; text-align: center");
        assert_eq!(para_css(&ParaFormat { indent_first: Some(-0.0), ..Default::default() }), "text-indent: 0pt");
        assert_eq!(para_css(&ParaFormat::default()), "");
    }

    #[test]
    fn effective_format_merges_the_book_default_only_where_asked() {
        use crate::import::ParaFormat;
        use serde_json::json;
        let default = ParaFormat { indent_first: Some(18.0), align: Some("justify".into()), ..Default::default() };
        let p = json!({"type": "paragraph", "attrs": {"indentFirst": 0, "align": null}});
        assert_eq!(para_format(&p, Some(&default)), ParaFormat { indent_first: Some(0.0), align: Some("justify".into()), ..Default::default() });
        assert_eq!(para_format(&p, None), ParaFormat { indent_first: Some(0.0), ..Default::default() });
        let other = json!({"type": "textBody", "attrs": {"indentFirst": 10}});
        assert_eq!(para_format(&other, Some(&default)), ParaFormat::default(), "only paragraphs and headings carry formats");
    }
}
