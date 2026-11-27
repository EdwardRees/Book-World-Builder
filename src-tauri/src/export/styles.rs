//! Layout presets and the static OOXML parts that depend on them (styles, numbering, settings, footer).

use super::style::{mm_to_twips, pt_to_twips, ResolvedStyle};
use crate::db::{DbError, DbResult};

/// US Letter, in twips.
pub const PAGE_W: u32 = 12240;
pub const PAGE_H: u32 = 15840;
pub const MARGIN: u32 = 1440;
/// Text width in EMU (6.5 in) and the tallest an inline image may be (8 in).
pub const TEXT_WIDTH_EMU: i64 = 5_943_600;
pub const MAX_IMAGE_HEIGHT_EMU: i64 = 7_315_200;

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub name: &'static str,
    pub font: String,
    /// Body size in half-points.
    pub size: u32,
    /// Line spacing in 240ths of a line (480 = double).
    pub line: u32,
    /// Space after each paragraph, in twips.
    pub after: u32,
    /// First-line indent of body paragraphs, in twips.
    pub first_indent: u32,
    pub h1_size: u32,
    pub h2_size: u32,
    pub h3_size: u32,
    /// Blank space above a chapter heading, in twips.
    pub h1_before: u32,
    /// Whether each chapter heading starts a new page.
    pub h1_page_break: bool,
}

/// The "book" layout: everything comes from the book's style settings.
pub fn layout_from_style(s: &ResolvedStyle) -> Layout {
    let half = |pt: f64| (pt * 2.0).round().max(2.0) as u32;
    Layout {
        name: "book",
        font: s.font_concrete.clone(),
        size: half(s.font_size_pt),
        line: (s.line_height * 240.0).round().max(240.0) as u32,
        after: pt_to_twips(s.paragraph_gap_pt()),
        first_indent: pt_to_twips(s.first_indent_pt()),
        h1_size: half(s.font_size_pt * 1.8),
        h2_size: half(s.font_size_pt * 1.4),
        h3_size: half(s.font_size_pt * 1.15),
        h1_before: mm_to_twips(s.chapter_drop_mm),
        h1_page_break: s.chapter_new_page,
    }
}

/// Page size and margins of the section, in twips: (width, height, top, bottom, inner, outer, mirrored).
/// The fixed presets keep US Letter with 1 inch margins; the "book" layout uses the style's trim and margins.
pub fn page_geometry(style: Option<&ResolvedStyle>) -> (u32, u32, u32, u32, u32, u32, bool) {
    match style {
        Some(s) => (
            mm_to_twips(s.page_w_mm),
            mm_to_twips(s.page_h_mm),
            mm_to_twips(s.margin_top_mm),
            mm_to_twips(s.margin_bottom_mm),
            mm_to_twips(s.margin_inner_mm),
            mm_to_twips(s.margin_outer_mm),
            true,
        ),
        None => (PAGE_W, PAGE_H, MARGIN, MARGIN, MARGIN, MARGIN, false),
    }
}

/// 'manuscript': Times New Roman 12 pt, double spaced, 1 in margins, first-line indent.
/// 'clean': Georgia 11 pt, 1.15 spacing, spaced paragraphs, no indent.
pub fn layout(preset: &str) -> DbResult<Layout> {
    match preset {
        "manuscript" => Ok(Layout {
            name: "manuscript", font: "Times New Roman".into(), size: 24, line: 480, after: 0, first_indent: 720,
            h1_size: 24, h2_size: 24, h3_size: 24, h1_before: 2880, h1_page_break: true,
        }),
        "clean" => Ok(Layout {
            name: "clean", font: "Georgia".into(), size: 22, line: 276, after: 160, first_indent: 0,
            h1_size: 40, h2_size: 30, h3_size: 25, h1_before: 480, h1_page_break: true,
        }),
        other => Err(DbError::Invalid(format!("Unknown layout '{other}'. Use 'manuscript' or 'clean'."))),
    }
}

pub const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

#[allow(clippy::too_many_arguments)]
fn style(id: &str, name: &str, based: Option<&str>, next: Option<&str>, ppr: &str, rpr: &str, extra: &str) -> String {
    let based = based.map(|b| format!(r#"<w:basedOn w:val="{b}"/>"#)).unwrap_or_default();
    let next = next.map(|n| format!(r#"<w:next w:val="{n}"/>"#)).unwrap_or_default();
    let ppr = if ppr.is_empty() { String::new() } else { format!("<w:pPr>{ppr}</w:pPr>") };
    let rpr = if rpr.is_empty() { String::new() } else { format!("<w:rPr>{rpr}</w:rPr>") };
    format!(r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/>{based}{next}{extra}{ppr}{rpr}</w:style>"#)
}

pub fn styles_xml(l: &Layout, lang: &str) -> String {
    let lang = crate::export::docx::xml_escape(lang);
    let xml_attr = crate::export::docx::xml_escape;
    let f = xml_attr(&l.font);
    let sz = |n: u32| format!(r#"<w:sz w:val="{n}"/><w:szCs w:val="{n}"/>"#);
    let spacing = |before: u32, after: u32, line: u32| format!(r#"<w:spacing w:before="{before}" w:after="{after}" w:line="{line}" w:lineRule="auto"/>"#);
    let mut s = String::new();
    s.push_str(&format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{NS_W}">"#));
    s.push_str(&format!(
        r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{f}" w:hAnsi="{f}" w:eastAsia="{f}" w:cs="{f}"/>{}<w:lang w:val="{lang}" w:eastAsia="{lang}" w:bidi="ar-SA"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>{}</w:pPr></w:pPrDefault></w:docDefaults>"#,
        sz(l.size),
        spacing(0, l.after, l.line)
    ));
    s.push_str(r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>"#);
    s.push_str(r#"<w:style w:type="character" w:default="1" w:styleId="DefaultParagraphFont"><w:name w:val="Default Paragraph Font"/><w:uiPriority w:val="1"/><w:semiHidden/></w:style>"#);
    // Body text carries the manuscript's first-line indent.
    let body_ind = if l.first_indent > 0 { format!(r#"<w:ind w:firstLine="{}"/>"#, l.first_indent) } else { String::new() };
    s.push_str(&style("BodyText", "Body Text", Some("Normal"), None, &body_ind, "", "<w:qFormat/>"));
    // Chapter headings: real Heading 1, centred, each on a new page.
    let h1_ppr = format!(
        r#"<w:keepNext/><w:keepLines/>{}{}<w:jc w:val="center"/><w:outlineLvl w:val="0"/>"#,
        if l.h1_page_break { "<w:pageBreakBefore/>" } else { "" },
        spacing(l.h1_before, 480, 240)
    );
    s.push_str(&style("Heading1", "heading 1", Some("Normal"), Some("BodyText"), &h1_ppr, &format!("<w:b/><w:bCs/>{}", sz(l.h1_size)), "<w:uiPriority w:val=\"9\"/><w:qFormat/>"));
    let h2_ppr = format!(r#"<w:keepNext/><w:keepLines/>{}<w:outlineLvl w:val="1"/>"#, spacing(240, 120, 240));
    s.push_str(&style("Heading2", "heading 2", Some("Normal"), Some("BodyText"), &h2_ppr, &format!("<w:b/><w:bCs/>{}", sz(l.h2_size)), "<w:uiPriority w:val=\"9\"/><w:qFormat/>"));
    let h3_ppr = format!(r#"<w:keepNext/><w:keepLines/>{}<w:outlineLvl w:val="2"/>"#, spacing(200, 100, 240));
    s.push_str(&style("Heading3", "heading 3", Some("Normal"), Some("BodyText"), &h3_ppr, &format!("<w:b/><w:bCs/><w:i/><w:iCs/>{}", sz(l.h3_size)), "<w:uiPriority w:val=\"9\"/><w:qFormat/>"));
    // Block quote: indented both sides.
    let quote_rpr = if l.name == "clean" { "<w:i/><w:iCs/>" } else { "" };
    s.push_str(&style("Quote", "Quote", Some("Normal"), None, r#"<w:ind w:left="720" w:right="720"/>"#, quote_rpr, "<w:uiPriority w:val=\"29\"/><w:qFormat/>"));
    // Custom blocks: a letter is an indented block set in italics-free body text; thread messages
    // ("Sender: text") are indented, the right-hand side further than the left.
    s.push_str(&style("Letter", "Letter", Some("Normal"), None, &format!(r#"<w:ind w:left="720" w:right="720"/>{}"#, spacing(0, l.after.max(120), l.line)), "", "<w:qFormat/>"));
    s.push_str(&style("TextThread", "Text Thread", Some("Normal"), None, &format!(r#"<w:ind w:left="720" w:right="1440"/>{}"#, spacing(0, 80, 240)), "", "<w:qFormat/>"));
    s.push_str(&style("TextThreadRight", "Text Thread Right", Some("TextThread"), None, r#"<w:ind w:left="1440" w:right="720"/>"#, "", "<w:qFormat/>"));
    s.push_str(&style("ListParagraph", "List Paragraph", Some("Normal"), None, r#"<w:ind w:left="720"/>"#, "", "<w:uiPriority w:val=\"34\"/><w:qFormat/>"));
    s.push_str(&style("CodeBlock", "Code Block", Some("Normal"), None, &spacing(0, 0, 240), r#"<w:rFonts w:ascii="Courier New" w:hAnsi="Courier New" w:cs="Courier New"/>"#, ""));
    s.push_str(&style("SceneBreak", "Scene Break", Some("Normal"), Some("BodyText"), &format!("<w:keepLines/>{}<w:jc w:val=\"center\"/>", spacing(0, 0, l.line)), "", "<w:qFormat/>"));
    s.push_str(&style("Caption", "caption", Some("Normal"), None, &format!("{}<w:jc w:val=\"center\"/>", spacing(60, 200, 240)), &format!("<w:i/><w:iCs/>{}", sz(l.size.saturating_sub(2).max(18))), "<w:uiPriority w:val=\"35\"/><w:qFormat/>"));
    // Front and back matter (book layout). Deliberately not Heading 1: they are not chapters, so they stay out of
    // the table of contents and are not read back as chapters when the file is imported again.
    s.push_str(&style("MatterHeading", "Matter Heading", Some("Normal"), Some("MatterBody"), &format!("<w:keepNext/><w:pageBreakBefore/>{}<w:jc w:val=\"center\"/>", spacing(l.h1_before, 480, 240)), &format!("<w:b/><w:bCs/>{}", sz(l.h2_size)), "<w:qFormat/>"));
    s.push_str(&style("MatterBody", "Matter Body", Some("Normal"), None, &spacing(0, l.after.max(120), l.line), "", "<w:qFormat/>"));
    s.push_str(&style("MatterSmall", "Matter Small", Some("Normal"), None, &spacing(0, 120, 276), &sz(l.size.saturating_sub(2).max(16)), "<w:qFormat/>"));
    s.push_str(&style("MatterCentered", "Matter Centered", Some("Normal"), None, &format!(r#"{}<w:ind w:left="720" w:right="720"/><w:jc w:val="center"/>"#, spacing(0, 200, l.line)), "<w:i/><w:iCs/>", "<w:qFormat/>"));
    s.push_str(&style("BookTitle", "Book Title", Some("Normal"), Some("BookSubtitle"), &format!("{}<w:jc w:val=\"center\"/>", spacing(3600, 240, 240)), &format!("<w:b/><w:bCs/>{}", sz(56)), "<w:qFormat/>"));
    s.push_str(&style("BookSubtitle", "Book Subtitle", Some("Normal"), Some("BookAuthor"), &format!("{}<w:jc w:val=\"center\"/>", spacing(0, 240, 240)), &format!("<w:i/><w:iCs/>{}", sz(32)), "<w:qFormat/>"));
    s.push_str(&style("BookAuthor", "Book Author", Some("Normal"), None, &format!("{}<w:jc w:val=\"center\"/>", spacing(480, 0, 240)), &sz(28), "<w:qFormat/>"));
    s.push_str(&style("TOCHeading", "TOC Heading", Some("Normal"), Some("TOC1"), &format!("<w:keepNext/><w:pageBreakBefore/>{}<w:jc w:val=\"center\"/>", spacing(0, 360, 240)), &format!("<w:b/><w:bCs/>{}", sz(32)), "<w:uiPriority w:val=\"39\"/>"));
    s.push_str(&style("TOC1", "toc 1", Some("Normal"), None, &spacing(0, 120, 276), "", "<w:uiPriority w:val=\"39\"/>"));
    s.push_str(&style("Footer", "footer", Some("Normal"), None, &format!("{}<w:jc w:val=\"center\"/>", spacing(0, 0, 240)), "", ""));
    s.push_str(&style("CommentText", "annotation text", Some("Normal"), None, &spacing(0, 0, 240), &sz(20), ""));
    s.push_str(r#"<w:style w:type="character" w:styleId="CommentReference"><w:name w:val="annotation reference"/><w:basedOn w:val="DefaultParagraphFont"/><w:rPr><w:sz w:val="16"/><w:szCs w:val="16"/></w:rPr></w:style>"#);
    s.push_str("</w:styles>");
    s
}

/// Two abstract definitions (0 = bullets, 1 = decimal/letter/roman) and the shared bullet `num` (id 1).
/// Each ordered list adds its own `num` (see `add_ordered_num`) so numbering restarts per list.
pub fn numbering_xml(ordered_starts: &[(u32, u32, i64)]) -> String {
    let mut s = String::new();
    s.push_str(&format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="{NS_W}">"#));
    s.push_str(r#"<w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="hybridMultilevel"/>"#);
    for lvl in 0..9u32 {
        let glyph = ["•", "◦", "▪"][(lvl % 3) as usize];
        s.push_str(&format!(
            r#"<w:lvl w:ilvl="{lvl}"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="{glyph}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{}" w:hanging="360"/></w:pPr></w:lvl>"#,
            720 * (lvl + 1)
        ));
    }
    s.push_str(r#"</w:abstractNum><w:abstractNum w:abstractNumId="1"><w:multiLevelType w:val="hybridMultilevel"/>"#);
    for lvl in 0..9u32 {
        let fmt = ["decimal", "lowerLetter", "lowerRoman"][(lvl % 3) as usize];
        s.push_str(&format!(
            r#"<w:lvl w:ilvl="{lvl}"><w:start w:val="1"/><w:numFmt w:val="{fmt}"/><w:lvlText w:val="%{}."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{}" w:hanging="360"/></w:pPr></w:lvl>"#,
            lvl + 1,
            720 * (lvl + 1)
        ));
    }
    s.push_str(r#"</w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#);
    // (numId, ilvl, start)
    for (num_id, ilvl, start) in ordered_starts {
        s.push_str(&format!(
            r#"<w:num w:numId="{num_id}"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="{ilvl}"><w:startOverride w:val="{start}"/></w:lvlOverride></w:num>"#
        ));
    }
    s.push_str("</w:numbering>");
    s
}

/// `updateFields` asks Word to refresh the table of contents (and page numbers) when the file opens.
/// `mirror` makes the inner margin the one next to the spine on both facing pages.
pub fn settings_xml(update_fields: bool, mirror: bool) -> String {
    let uf = if update_fields { r#"<w:updateFields w:val="true"/>"# } else { "" };
    let mm = if mirror { "<w:mirrorMargins/>" } else { "" };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{NS_W}">{mm}<w:defaultTabStop w:val="720"/>{uf}<w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#
    )
}

/// Centred page number.
pub fn footer_xml() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:ftr xmlns:w="{NS_W}"><w:p><w:pPr><w:pStyle w:val="Footer"/></w:pPr><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:ftr>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets() {
        assert_eq!(layout("manuscript").unwrap().line, 480);
        assert_eq!(layout("clean").unwrap().first_indent, 0);
        assert!(layout("fancy").is_err());
    }
}
