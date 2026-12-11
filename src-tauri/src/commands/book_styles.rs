//! Per-book style settings (IDEA.md 4.16, V2 Phase B): how the finished book looks. Trim size, margins, body
//! font, paragraph style, scene-break glyph, chapter headings and front/back matter. The DOCX exporter honours
//! them now (layout "book"); the EPUB and print exporters will reuse them through `export::style`.
//!
//! Stored as one JSON row per book in `book_style_settings` (migration 0006). A book without a row uses
//! [`StyleSettings::default`]; no row is ever required. Every write is validated here, so a stored row is
//! always valid, and an unreadable stored row falls back to the defaults rather than failing the export.
//!
//! This is separate from the older loose JSON config in `book_styles` (scene-break choice, words per page).
use super::books::require_book;
use crate::db::{now, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// (name, width mm, height mm). "custom" uses the stored width and height instead.
pub const TRIM_PRESETS: &[(&str, f64, f64)] = &[
    ("pocket", 108.0, 175.0),
    ("digest", 140.0, 216.0),
    ("trade", 152.0, 229.0),
    ("royal", 156.0, 234.0),
    ("a5", 148.0, 210.0),
    ("letter", 216.0, 279.0),
    ("a4", 210.0, 297.0),
];

/// (name, CSS fallback stack, is serif). Whitelisted so a settings row can never inject CSS or odd font names.
pub const FONTS: &[(&str, &str, bool)] = &[
    ("serif", "serif", true),
    ("sans-serif", "sans-serif", false),
    ("Georgia", "Georgia, 'Times New Roman', serif", true),
    ("Garamond", "Garamond, 'EB Garamond', 'Times New Roman', serif", true),
    ("Times New Roman", "'Times New Roman', Times, serif", true),
    ("Palatino", "Palatino, 'Palatino Linotype', 'Book Antiqua', serif", true),
    ("Baskerville", "Baskerville, 'Baskerville Old Face', 'Times New Roman', serif", true),
    ("Book Antiqua", "'Book Antiqua', Palatino, serif", true),
    ("Cambria", "Cambria, Georgia, serif", true),
    ("Calibri", "Calibri, Carlito, Arial, sans-serif", false),
    ("Arial", "Arial, Helvetica, sans-serif", false),
    ("Helvetica", "Helvetica, Arial, sans-serif", false),
    ("Verdana", "Verdana, Geneva, sans-serif", false),
];

pub const MIN_TRIM_W: f64 = 90.0;
pub const MAX_TRIM_W: f64 = 300.0;
pub const MIN_TRIM_H: f64 = 120.0;
pub const MAX_TRIM_H: f64 = 400.0;
pub const MIN_MARGIN: f64 = 5.0;
pub const MAX_MARGIN: f64 = 50.0;
pub const MIN_FONT_PT: f64 = 8.0;
pub const MAX_FONT_PT: f64 = 18.0;
pub const MIN_LINE_HEIGHT: f64 = 1.0;
pub const MAX_LINE_HEIGHT: f64 = 3.0;
pub const MAX_DROP_MM: f64 = 100.0;
pub const MAX_GLYPH_CHARS: usize = 8;
/// Smallest text block that is still a page: width and height left after the margins, in mm.
pub const MIN_TEXT_W: f64 = 50.0;
pub const MIN_TEXT_H: f64 = 80.0;

pub fn trim_preset(name: &str) -> Option<(f64, f64)> {
    TRIM_PRESETS.iter().find(|p| p.0 == name).map(|p| (p.1, p.2))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Trim {
    /// A preset name or "custom".
    pub preset: String,
    pub width_mm: f64,
    pub height_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Margins {
    pub inner_mm: f64,
    pub outer_mm: f64,
    pub top_mm: f64,
    pub bottom_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Body {
    pub font_family: String,
    pub font_size_pt: f64,
    pub line_height: f64,
    /// "indent" (first-line indent) or "spaced" (no indent, space between paragraphs).
    pub paragraph_style: String,
    /// The book's paragraph layout default (camelCase keys, matching the editor's paragraph attrs), usually set by
    /// an import. When absent, `paragraph_style` decides how paragraphs look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub para_defaults: Option<ParaDefaults>,
}

/// Indent, spacing, line height and alignment, in the same units and names as the paragraph node attrs.
pub type ParaDefaults = crate::import::ParaFormat;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ChapterStyle {
    /// "none" | "number" | "word" | "roman": how the chapter number is written ("Chapter 5", "Chapter Five", "Chapter V").
    pub number_format: String,
    pub show_title: bool,
    pub new_page: bool,
    /// Blank space above the chapter heading.
    pub drop_mm: f64,
}

/// One optional page of text.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MatterText {
    pub include: bool,
    pub text: String,
}

/// Front matter order is fixed: title page, copyright, dedication, epigraph. Back matter: acknowledgements, about the author.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Matter {
    pub title_page: bool,
    pub copyright: MatterText,
    pub dedication: MatterText,
    pub epigraph: MatterText,
    pub acknowledgements: MatterText,
    pub about_author: MatterText,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StyleSettings {
    pub trim: Trim,
    pub margins: Margins,
    pub body: Body,
    pub scene_break_glyph: String,
    pub chapter: ChapterStyle,
    pub matter: Matter,
}

impl Default for Trim {
    fn default() -> Self {
        let (w, h) = trim_preset("trade").unwrap_or((152.0, 229.0));
        Trim { preset: "trade".into(), width_mm: w, height_mm: h }
    }
}
impl Default for Margins {
    fn default() -> Self {
        Margins { inner_mm: 20.0, outer_mm: 15.0, top_mm: 20.0, bottom_mm: 20.0 }
    }
}
impl Default for Body {
    fn default() -> Self {
        Body { font_family: "Georgia".into(), font_size_pt: 11.0, line_height: 1.4, paragraph_style: "indent".into(), para_defaults: None }
    }
}
impl Default for ChapterStyle {
    fn default() -> Self {
        ChapterStyle { number_format: "number".into(), show_title: true, new_page: true, drop_mm: 20.0 }
    }
}
impl Default for Matter {
    fn default() -> Self {
        Matter {
            title_page: true,
            copyright: MatterText::default(),
            dedication: MatterText::default(),
            epigraph: MatterText::default(),
            acknowledgements: MatterText::default(),
            about_author: MatterText::default(),
        }
    }
}
impl Default for StyleSettings {
    fn default() -> Self {
        StyleSettings {
            trim: Trim::default(),
            margins: Margins::default(),
            body: Body::default(),
            scene_break_glyph: "* * *".into(),
            chapter: ChapterStyle::default(),
            matter: Matter::default(),
        }
    }
}

/// What the commands return: the settings in force and whether the book has saved any.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StyleState {
    pub settings: StyleSettings,
    /// False while the book still uses the built-in defaults (no row).
    pub saved: bool,
}

fn bad<T>(m: impl Into<String>) -> DbResult<T> {
    Err(DbError::Invalid(m.into()))
}

fn in_range(label: &str, v: f64, lo: f64, hi: f64, unit: &str) -> DbResult<()> {
    if !v.is_finite() || v < lo || v > hi {
        return bad(format!("{label} must be between {lo} and {hi} {unit}."));
    }
    Ok(())
}

impl MatterText {
    fn check(&self, label: &str, max: usize) -> DbResult<()> {
        if self.text.chars().count() > max {
            return bad(format!("{label} text is too long (limit {max} characters)."));
        }
        if self.text.chars().any(|c| c == '\0') {
            return bad(format!("{label} text contains an invalid character."));
        }
        Ok(())
    }
}

/// Range-checks a paragraph default (limits inclusive, as for paragraph attrs), then rounds it like the importer does.
fn checked_para_defaults(pd: ParaDefaults) -> DbResult<ParaDefaults> {
    use crate::import::{MAX_PARA_LINE_HEIGHT, MAX_PARA_PT, MIN_INDENT_FIRST_PT, MIN_PARA_LINE_HEIGHT, PARA_ALIGNS};
    let pts = [
        ("Paragraph first-line indent", pd.indent_first, MIN_INDENT_FIRST_PT),
        ("Paragraph left indent", pd.indent_left, 0.0),
        ("Paragraph right indent", pd.indent_right, 0.0),
        ("Paragraph space before", pd.space_before, 0.0),
        ("Paragraph space after", pd.space_after, 0.0),
    ];
    for (label, v, lo) in pts {
        if let Some(v) = v {
            in_range(label, v, lo, MAX_PARA_PT, "pt")?;
        }
    }
    if let Some(v) = pd.line_height {
        in_range("Paragraph line height", v, MIN_PARA_LINE_HEIGHT, MAX_PARA_LINE_HEIGHT, "(times the font size)")?;
    }
    if pd.align.as_deref().is_some_and(|a| !PARA_ALIGNS.contains(&a)) {
        return bad("Paragraph alignment must be 'left', 'center', 'right' or 'justify'.");
    }
    Ok(pd.normalised())
}

/// Sets width and height from the preset (a preset always wins over stored numbers) and checks every field.
pub fn normalize_and_validate(s: &mut StyleSettings) -> DbResult<()> {
    match trim_preset(&s.trim.preset) {
        Some((w, h)) => {
            s.trim.width_mm = w;
            s.trim.height_mm = h;
        }
        None if s.trim.preset == "custom" => {
            in_range("Page width", s.trim.width_mm, MIN_TRIM_W, MAX_TRIM_W, "mm")?;
            in_range("Page height", s.trim.height_mm, MIN_TRIM_H, MAX_TRIM_H, "mm")?;
        }
        None => return bad(format!("Unknown trim size '{}'.", s.trim.preset)),
    }
    let m = &s.margins;
    in_range("Inner margin", m.inner_mm, MIN_MARGIN, MAX_MARGIN, "mm")?;
    in_range("Outer margin", m.outer_mm, MIN_MARGIN, MAX_MARGIN, "mm")?;
    in_range("Top margin", m.top_mm, MIN_MARGIN, MAX_MARGIN, "mm")?;
    in_range("Bottom margin", m.bottom_mm, MIN_MARGIN, MAX_MARGIN, "mm")?;
    if s.trim.width_mm - m.inner_mm - m.outer_mm < MIN_TEXT_W {
        return bad(format!("The margins leave less than {MIN_TEXT_W} mm of text width on this page."));
    }
    if s.trim.height_mm - m.top_mm - m.bottom_mm < MIN_TEXT_H {
        return bad(format!("The margins leave less than {MIN_TEXT_H} mm of text height on this page."));
    }
    if !FONTS.iter().any(|f| f.0 == s.body.font_family) {
        return bad(format!("Unknown font '{}'. Choose one from the list.", s.body.font_family));
    }
    in_range("Font size", s.body.font_size_pt, MIN_FONT_PT, MAX_FONT_PT, "pt")?;
    in_range("Line height", s.body.line_height, MIN_LINE_HEIGHT, MAX_LINE_HEIGHT, "(times the font size)")?;
    if !matches!(s.body.paragraph_style.as_str(), "indent" | "spaced") {
        return bad("Paragraph style must be 'indent' or 'spaced'.");
    }
    if let Some(pd) = s.body.para_defaults.take() {
        let pd = checked_para_defaults(pd)?;
        s.body.para_defaults = (pd != ParaDefaults::default()).then_some(pd);
    }
    let glyph = s.scene_break_glyph.trim();
    if glyph.is_empty() || s.scene_break_glyph.chars().count() > MAX_GLYPH_CHARS || s.scene_break_glyph.chars().any(char::is_control) {
        return bad(format!("The scene-break symbol must be 1 to {MAX_GLYPH_CHARS} characters."));
    }
    if !matches!(s.chapter.number_format.as_str(), "none" | "number" | "word" | "roman") {
        return bad("Chapter number format must be 'none', 'number', 'word' or 'roman'.");
    }
    if s.chapter.number_format == "none" && !s.chapter.show_title {
        return bad("A chapter heading needs a number or a title. Turn one of them on.");
    }
    in_range("Space above chapter heading", s.chapter.drop_mm, 0.0, MAX_DROP_MM, "mm")?;
    let t = &s.matter;
    t.copyright.check("Copyright", 3000)?;
    t.dedication.check("Dedication", 1000)?;
    t.epigraph.check("Epigraph", 2000)?;
    t.acknowledgements.check("Acknowledgements", 10000)?;
    t.about_author.check("About the author", 5000)?;
    Ok(())
}

/// The book's settings, or the defaults when it has none. A stored row that no longer parses or validates is
/// ignored (defaults) so an export never fails over it.
pub fn get_style_settings(conn: &Connection, book_id: &str) -> DbResult<StyleState> {
    require_book(conn, book_id)?;
    let raw: Option<String> = conn.query_row("SELECT settings FROM book_style_settings WHERE book_id=?1", [book_id], |r| r.get(0)).optional()?;
    if let Some(raw) = raw {
        if let Ok(mut s) = serde_json::from_str::<StyleSettings>(&raw) {
            if normalize_and_validate(&mut s).is_ok() {
                return Ok(StyleState { settings: s, saved: true });
            }
        }
    }
    Ok(StyleState { settings: StyleSettings::default(), saved: false })
}

fn merge(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(b), Value::Object(p)) => {
            for (k, v) in p {
                match b.get_mut(k) {
                    Some(slot) if slot.is_object() && v.is_object() => merge(slot, v),
                    _ => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, p) => *b = p.clone(),
    }
}

/// Merges `patch` (a partial settings object; nested objects merge, other values replace) over the current
/// settings, validates the result and saves it. Nothing is written when validation fails.
pub fn update_style_settings(conn: &Connection, book_id: &str, patch: &Value) -> DbResult<StyleState> {
    if !patch.is_object() {
        return bad("Style settings must be an object.");
    }
    let cur = get_style_settings(conn, book_id)?;
    let mut v = serde_json::to_value(&cur.settings)?;
    merge(&mut v, patch);
    let mut next: StyleSettings = serde_json::from_value(v).map_err(|e| DbError::Invalid(format!("Invalid style settings: {e}")))?;
    normalize_and_validate(&mut next)?;
    save(conn, book_id, next)
}

/// Replaces the book's paragraph default as a whole (a merge patch would keep fields the new default leaves unset)
/// and saves the settings, keeping everything else. Nothing is written when validation fails.
pub fn set_para_defaults(conn: &Connection, book_id: &str, pd: ParaDefaults) -> DbResult<StyleState> {
    let mut next = get_style_settings(conn, book_id)?.settings;
    next.body.para_defaults = Some(pd);
    normalize_and_validate(&mut next)?;
    save(conn, book_id, next)
}

fn save(conn: &Connection, book_id: &str, s: StyleSettings) -> DbResult<StyleState> {
    conn.execute(
        "INSERT INTO book_style_settings (book_id, settings, updated_at) VALUES (?1,?2,?3)
         ON CONFLICT(book_id) DO UPDATE SET settings=excluded.settings, updated_at=excluded.updated_at",
        params![book_id, serde_json::to_string(&s)?, now()],
    )?;
    Ok(StyleState { settings: s, saved: true })
}

/// Puts the book's page layout back to the built-in defaults and returns it. The book's paragraph default (taken from
/// an import, or set in the editor) is not page layout and is kept; when there is none the settings row is removed.
pub fn reset_style_settings(conn: &Connection, book_id: &str) -> DbResult<StyleState> {
    require_book(conn, book_id)?;
    let keep = get_style_settings(conn, book_id)?.settings.body.para_defaults;
    conn.execute("DELETE FROM book_style_settings WHERE book_id=?1", [book_id])?;
    match keep {
        Some(pd) => set_para_defaults(conn, book_id, pd),
        None => get_style_settings(conn, book_id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::books::{create_book, delete_book};
    use crate::commands::chapters::ensure_default_book;
    use crate::db::open_in_memory;
    use serde_json::json;

    fn fx() -> (Connection, String) {
        let c = open_in_memory().unwrap();
        let b = ensure_default_book(&c).unwrap();
        (c, b.book_id)
    }
    fn invalid(c: &Connection, id: &str, patch: Value) -> String {
        match update_style_settings(c, id, &patch) {
            Err(DbError::Invalid(m)) => m,
            other => panic!("expected Invalid for {patch}, got {other:?}"),
        }
    }

    #[test]
    fn defaults_apply_without_a_row_and_are_valid() {
        let (c, id) = fx();
        let st = get_style_settings(&c, &id).unwrap();
        assert!(!st.saved);
        assert_eq!(st.settings, StyleSettings::default());
        let mut d = StyleSettings::default();
        normalize_and_validate(&mut d).unwrap();
        assert_eq!(d, StyleSettings::default());
        assert!(matches!(get_style_settings(&c, "nope"), Err(DbError::NotFound(_))));
        let n: i64 = c.query_row("SELECT count(*) FROM book_style_settings", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "reading never writes a row");
    }

    #[test]
    fn partial_updates_merge_and_persist() {
        let (c, id) = fx();
        let st = update_style_settings(&c, &id, &json!({"body": {"font_size_pt": 12.5}, "scene_break_glyph": "~"})).unwrap();
        assert!(st.saved);
        assert_eq!(st.settings.body.font_size_pt, 12.5);
        assert_eq!(st.settings.body.font_family, "Georgia", "other fields untouched");
        let st = update_style_settings(&c, &id, &json!({"matter": {"dedication": {"include": true, "text": "For Mira"}}})).unwrap();
        assert_eq!(st.settings.scene_break_glyph, "~", "earlier change kept");
        assert_eq!(get_style_settings(&c, &id).unwrap(), st);
        assert!(st.settings.matter.dedication.include && st.settings.matter.title_page);
    }

    #[test]
    fn presets_set_the_size_and_custom_uses_the_numbers() {
        let (c, id) = fx();
        let st = update_style_settings(&c, &id, &json!({"trim": {"preset": "a5", "width_mm": 1, "height_mm": 1}})).unwrap();
        assert_eq!((st.settings.trim.width_mm, st.settings.trim.height_mm), (148.0, 210.0), "a preset wins over stray numbers");
        let st = update_style_settings(&c, &id, &json!({"trim": {"preset": "custom", "width_mm": 130, "height_mm": 200}})).unwrap();
        assert_eq!((st.settings.trim.width_mm, st.settings.trim.height_mm), (130.0, 200.0));
        assert!(invalid(&c, &id, json!({"trim": {"width_mm": 50}})).contains("Page width"));
        assert!(invalid(&c, &id, json!({"trim": {"height_mm": 900}})).contains("Page height"));
        assert!(invalid(&c, &id, json!({"trim": {"preset": "huge"}})).contains("Unknown trim size"));
        for (name, _, _) in TRIM_PRESETS {
            update_style_settings(&c, &id, &json!({"trim": {"preset": name}})).unwrap();
        }
    }

    #[test]
    fn rejects_out_of_range_unknown_and_overlong_values_without_writing() {
        let (c, id) = fx();
        let before = update_style_settings(&c, &id, &json!({"body": {"font_size_pt": 10}})).unwrap();
        assert!(invalid(&c, &id, json!({"margins": {"inner_mm": 2}})).contains("Inner margin"));
        assert!(invalid(&c, &id, json!({"margins": {"outer_mm": 80}})).contains("Outer margin"));
        assert!(invalid(&c, &id, json!({"margins": {"top_mm": -1}})).contains("Top margin"));
        assert!(invalid(&c, &id, json!({"margins": {"bottom_mm": 51}})).contains("Bottom margin"));
        assert!(invalid(&c, &id, json!({"trim": {"preset": "custom", "width_mm": 100, "height_mm": 200}, "margins": {"inner_mm": 30, "outer_mm": 30}})).contains("text width"));
        assert!(invalid(&c, &id, json!({"trim": {"preset": "custom", "width_mm": 200, "height_mm": 130}, "margins": {"top_mm": 30, "bottom_mm": 30}})).contains("text height"));
        assert!(invalid(&c, &id, json!({"body": {"font_family": "Comic Sans; } body {"}})).contains("Unknown font"));
        assert!(invalid(&c, &id, json!({"body": {"font_size_pt": 4}})).contains("Font size"));
        assert!(invalid(&c, &id, json!({"body": {"line_height": 5}})).contains("Line height"));
        assert!(invalid(&c, &id, json!({"body": {"paragraph_style": "block"}})).contains("Paragraph style"));
        assert!(invalid(&c, &id, json!({"scene_break_glyph": ""})).contains("scene-break"));
        assert!(invalid(&c, &id, json!({"scene_break_glyph": "   "})).contains("scene-break"));
        assert!(invalid(&c, &id, json!({"scene_break_glyph": "123456789"})).contains("scene-break"));
        assert!(invalid(&c, &id, json!({"scene_break_glyph": "a\nb"})).contains("scene-break"));
        assert!(invalid(&c, &id, json!({"chapter": {"number_format": "arabic"}})).contains("number format"));
        assert!(invalid(&c, &id, json!({"chapter": {"number_format": "none", "show_title": false}})).contains("number or a title"));
        assert!(invalid(&c, &id, json!({"chapter": {"drop_mm": 101}})).contains("Space above"));
        assert!(invalid(&c, &id, json!({"matter": {"dedication": {"include": true, "text": "x".repeat(1001)}}})).contains("Dedication"));
        assert!(invalid(&c, &id, json!({"matter": {"about_author": {"text": "x".repeat(5001)}}})).contains("About the author"));
        assert!(invalid(&c, &id, json!({"matter": {"epigraph": {"text": "a\u{0}b"}}})).contains("invalid character"));
        assert!(invalid(&c, &id, json!({"no_such": 1})).contains("Invalid style settings"));
        assert!(invalid(&c, &id, json!({"body": {"font_size_pt": "big"}})).contains("Invalid style settings"));
        assert!(invalid(&c, &id, json!({"body": {"font_size_pt": null}})).contains("Invalid style settings"));
        assert!(invalid(&c, &id, json!([1])).contains("object"));
        assert_eq!(get_style_settings(&c, &id).unwrap(), before, "failed updates change nothing");
        // limits are inclusive
        update_style_settings(&c, &id, &json!({"matter": {"dedication": {"include": true, "text": "x".repeat(1000)}}, "scene_break_glyph": "12345678", "body": {"font_size_pt": 18, "line_height": 3}})).unwrap();
        assert!(matches!(update_style_settings(&c, "nope", &json!({})), Err(DbError::NotFound(_))));
    }

    #[test]
    fn reset_returns_the_defaults_and_removes_the_row() {
        let (c, id) = fx();
        update_style_settings(&c, &id, &json!({"scene_break_glyph": "~"})).unwrap();
        let st = reset_style_settings(&c, &id).unwrap();
        assert!(!st.saved);
        assert_eq!(st.settings, StyleSettings::default());
        let n: i64 = c.query_row("SELECT count(*) FROM book_style_settings", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
        reset_style_settings(&c, &id).unwrap();
    }

    #[test]
    fn reset_keeps_the_paragraph_default() {
        let (c, id) = fx();
        update_style_settings(&c, &id, &json!({"scene_break_glyph": "~", "body": {"font_size_pt": 14, "para_defaults": {"indentFirst": 18, "align": "justify"}}})).unwrap();
        let st = reset_style_settings(&c, &id).unwrap();
        assert_eq!(st.settings.scene_break_glyph, StyleSettings::default().scene_break_glyph);
        assert_eq!(st.settings.body.font_size_pt, Body::default().font_size_pt);
        assert_eq!(st.settings.body.para_defaults, Some(ParaDefaults { indent_first: Some(18.0), align: Some("justify".into()), ..Default::default() }));
        let again = get_style_settings(&c, &id).unwrap();
        assert_eq!(again.settings, st.settings, "what reset returned is what is stored");
    }

    #[test]
    fn an_unreadable_stored_row_falls_back_to_defaults() {
        let (c, id) = fx();
        for raw in ["not json", r#"{"body":{"font_family":"Wingdings"}}"#, r#"{"future":1}"#] {
            c.execute("INSERT OR REPLACE INTO book_style_settings (book_id, settings, updated_at) VALUES (?1,?2,'t')", params![id, raw]).unwrap();
            let st = get_style_settings(&c, &id).unwrap();
            assert!(!st.saved && st.settings == StyleSettings::default(), "{raw}");
        }
        // An older row missing newer fields still reads (serde defaults fill the gaps).
        c.execute("UPDATE book_style_settings SET settings='{\"scene_break_glyph\":\"~\"}' WHERE book_id=?1", [&id]).unwrap();
        let st = get_style_settings(&c, &id).unwrap();
        assert!(st.saved && st.settings.scene_break_glyph == "~" && st.settings.body == Body::default());
    }

    #[test]
    fn paragraph_defaults_are_optional_validated_and_normalised() {
        let (c, id) = fx();
        // A row saved before the field existed still loads, with no paragraph default.
        c.execute("INSERT INTO book_style_settings (book_id, settings, updated_at) VALUES (?1,?2,'t')",
            params![id, r#"{"body":{"font_family":"Georgia","font_size_pt":11,"line_height":1.4,"paragraph_style":"spaced"}}"#]).unwrap();
        let st = get_style_settings(&c, &id).unwrap();
        assert!(st.saved);
        assert_eq!(st.settings.body.para_defaults, None);
        assert_eq!(st.settings.body.paragraph_style, "spaced", "the older paragraph style is kept");
        assert!(!serde_json::to_string(&st.settings).unwrap().contains("para_defaults"), "an absent default is not written out");

        let st = update_style_settings(&c, &id, &json!({"body": {"para_defaults": {"indentFirst": 18.2, "spaceAfter": 0, "lineHeight": 1.52, "align": "justify"}}})).unwrap();
        let pd = st.settings.body.para_defaults.clone().unwrap();
        assert_eq!((pd.indent_first, pd.space_after, pd.line_height, pd.align.as_deref()), (Some(18.0), Some(0.0), Some(1.5), Some("justify")), "rounded like node attrs");
        assert_eq!(pd.indent_left, None);
        assert_eq!(get_style_settings(&c, &id).unwrap(), st, "round-trips through the stored row");
        let saved: String = c.query_row("SELECT settings FROM book_style_settings WHERE book_id=?1", [&id], |r| r.get(0)).unwrap();
        assert!(saved.contains(r#""para_defaults":{"indentFirst":18.0"#), "{saved}");

        let before = st;
        assert!(invalid(&c, &id, json!({"body": {"para_defaults": {"spaceAfter": 5000}}})).contains("Paragraph"));
        assert!(invalid(&c, &id, json!({"body": {"para_defaults": {"indentFirst": -361}}})).contains("Paragraph"));
        assert!(invalid(&c, &id, json!({"body": {"para_defaults": {"indentLeft": -1}}})).contains("Paragraph"));
        assert!(invalid(&c, &id, json!({"body": {"para_defaults": {"lineHeight": 0}}})).contains("Paragraph"));
        assert!(invalid(&c, &id, json!({"body": {"para_defaults": {"align": "middle"}}})).contains("Paragraph"));
        assert!(invalid(&c, &id, json!({"body": {"para_defaults": {"colour": "red"}}})).contains("Invalid style settings"));
        assert_eq!(get_style_settings(&c, &id).unwrap(), before, "failed updates change nothing");
        // limits are inclusive
        update_style_settings(&c, &id, &json!({"body": {"para_defaults": {"indentFirst": -360, "indentRight": 720, "spaceBefore": 720}}})).unwrap();
        // an empty default is no default; null clears it
        let st = update_style_settings(&c, &id, &json!({"body": {"para_defaults": null}})).unwrap();
        assert_eq!(st.settings.body.para_defaults, None);
        let st = update_style_settings(&c, &id, &json!({"body": {"para_defaults": {}}})).unwrap();
        assert_eq!(st.settings.body.para_defaults, None);
    }

    #[test]
    fn setting_the_paragraph_default_replaces_it_whole() {
        let (c, id) = fx();
        update_style_settings(&c, &id, &json!({"scene_break_glyph": "~", "body": {"para_defaults": {"indentFirst": 18, "align": "justify"}}})).unwrap();
        let st = set_para_defaults(&c, &id, ParaDefaults { space_after: Some(12.0), ..Default::default() }).unwrap();
        assert_eq!(st.settings.body.para_defaults, Some(ParaDefaults { space_after: Some(12.0), ..Default::default() }), "no fields left over from the old default");
        assert_eq!(st.settings.scene_break_glyph, "~", "other settings kept");
        assert_eq!(get_style_settings(&c, &id).unwrap(), st);
        assert!(matches!(set_para_defaults(&c, &id, ParaDefaults { space_after: Some(5000.0), ..Default::default() }), Err(DbError::Invalid(m)) if m.contains("Paragraph")));
    }

    #[test]
    fn styles_are_per_book_and_cascade_with_the_book() {
        let (c, a) = fx();
        let world: String = c.query_row("SELECT world_id FROM books WHERE id=?1", [&a], |r| r.get(0)).unwrap();
        let b = create_book(&c, &world, "Two", None, None).unwrap().book_id;
        update_style_settings(&c, &a, &json!({"scene_break_glyph": "A"})).unwrap();
        update_style_settings(&c, &b, &json!({"scene_break_glyph": "B"})).unwrap();
        assert_eq!(get_style_settings(&c, &a).unwrap().settings.scene_break_glyph, "A");
        assert_eq!(get_style_settings(&c, &b).unwrap().settings.scene_break_glyph, "B");
        delete_book(&c, &b, true).unwrap();
        let n: i64 = c.query_row("SELECT count(*) FROM book_style_settings WHERE book_id=?1", [&b], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "the row goes with the book");
        let n: i64 = c.query_row("SELECT count(*) FROM book_style_settings", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn migration_0006_applies_to_a_v5_database_and_keeps_every_row() {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        c.pragma_update(None, "foreign_keys", "ON").unwrap();
        crate::db::migrate_to(&c, 5).unwrap();
        c.execute_batch(
            "INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w','W','t','t');
             INSERT INTO books (id, world_id, title, created_at, updated_at) VALUES ('b','w','Book','t','t');
             INSERT INTO book_styles (book_id, config, updated_at) VALUES ('b','{\"words_per_page\":300}','t');",
        )
        .unwrap();
        crate::db::migrate(&c).unwrap();
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v as usize, crate::db::MIGRATIONS.len());
        let cfg: String = c.query_row("SELECT config FROM book_styles WHERE book_id='b'", [], |r| r.get(0)).unwrap();
        assert!(cfg.contains("300"), "the older config is untouched");
        assert!(!get_style_settings(&c, "b").unwrap().saved, "an old book needs no row");
    }
}
