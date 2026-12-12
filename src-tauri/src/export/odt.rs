//! TipTap JSON -> OpenDocument Text (.odt), written by hand and zipped with the `zip` crate, like the DOCX exporter.
//!
//! The package follows ODF 1.2: `mimetype` first and stored, `META-INF/manifest.xml` listing every part,
//! `content.xml` (body and automatic styles), `styles.xml` (named styles, page layout, footer), `meta.xml`, and
//! `Pictures/*`. Chapter headings are real `text:h` outline-level-1 headings; everything else mirrors the DOCX
//! export (same layouts, matter pages, scene breaks, letters, text threads, image alt text).
//!
//! Named paragraph styles live in `styles.xml`; `content.xml` holds text-span styles and automatic paragraph
//! styles that only add paragraph properties (page breaks, matter spacing, a paragraph's own indent / spacing /
//! line height / alignment). The ODT importer reads character formatting from `content.xml`, so keeping
//! character properties out of the paragraph styles stops a round trip from turning whole paragraphs bold.

use super::docx::{chapter_heading, effective_scene_break, marks_of, xml_escape, Marks, FLEURON, STARS};
use super::style::{self, MatterKind, MatterPage};
use super::styles::{self, Layout};
use super::{ornament_extent, ornament_size, ExportBook, ExportChapter, ExportOptions, ImageData, ImageSource};
use crate::commands::chapters::extract_plain_text;
use crate::db::{DbError, DbResult};
use crate::import::ParaFormat;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
use std::rc::Rc;

pub use super::docx::Built;

pub const MIMETYPE: &str = "application/vnd.oasis.opendocument.text";
const CODE_FONT: &str = "Courier New";
const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0""#;
const XML_DECL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>"#;

// ---- units ----

fn inch(twips: u32) -> String {
    format!("{:.4}in", twips as f64 / 1440.0)
}
fn pct(line_240ths: u32) -> String {
    format!("{}%", (line_240ths as f64 * 100.0 / 240.0).round() as u32)
}
fn pt(half_points: u32) -> String {
    if half_points % 2 == 0 { format!("{}pt", half_points / 2) } else { format!("{}.5pt", half_points / 2) }
}

// ---- text ----

/// Escapes text for element content and maps tabs, line breaks and runs of spaces to their ODF elements (ODF
/// collapses plain whitespace). Characters XML 1.0 cannot carry are dropped.
fn text_xml(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            ' ' => {
                let start = i;
                while i < chars.len() && chars[i] == ' ' {
                    i += 1;
                }
                let n = i - start;
                // The first space of a run stays literal unless the run starts the text node.
                if start > 0 {
                    out.push(' ');
                    if n > 1 {
                        out.push_str(&format!(r#"<text:s text:c="{}"/>"#, n - 1));
                    }
                } else {
                    out.push_str(&format!(r#"<text:s text:c="{n}"/>"#));
                }
                continue;
            }
            '\t' => out.push_str("<text:tab/>"),
            '\n' => out.push_str("<text:line-break/>"),
            '\r' => {}
            c => out.push_str(&xml_escape(&c.to_string())),
        }
        i += 1;
    }
    out
}

fn mark_mask(m: Marks) -> u8 {
    (m.bold as u8) | (m.italic as u8) << 1 | (m.underline as u8) << 2 | (m.small_caps as u8) << 3 | (m.strike as u8) << 4 | (m.code as u8) << 5
}

fn span_style_xml(mask: u8) -> String {
    let mut a = String::new();
    if mask & 1 != 0 { a.push_str(r#" fo:font-weight="bold""#); }
    if mask & 2 != 0 { a.push_str(r#" fo:font-style="italic""#); }
    if mask & 4 != 0 { a.push_str(r#" style:text-underline-style="solid" style:text-underline-width="auto" style:text-underline-color="font-color""#); }
    if mask & 8 != 0 { a.push_str(r#" fo:font-variant="small-caps""#); }
    if mask & 16 != 0 { a.push_str(r#" style:text-line-through-style="solid""#); }
    if mask & 32 != 0 { a.push_str(&format!(r#" style:font-name="{CODE_FONT}""#)); }
    format!(r#"<style:style style:name="T{mask}" style:family="text"><style:text-properties{a}/></style:style>"#)
}

// ---- named styles (styles.xml) ----

fn pstyle(name: &str, parent: Option<&str>, next: Option<&str>, outline: Option<u8>, ppr: &str, tpr: &str) -> String {
    let display = if name.contains("_20_") { format!(r#" style:display-name="{}""#, name.replace("_20_", " ")) } else { String::new() };
    let parent = parent.map(|p| format!(r#" style:parent-style-name="{p}""#)).unwrap_or_default();
    let next = next.map(|n| format!(r#" style:next-style-name="{n}""#)).unwrap_or_default();
    let outline = outline.map(|o| format!(r#" style:default-outline-level="{o}""#)).unwrap_or_default();
    let ppr = if ppr.is_empty() { String::new() } else { format!("<style:paragraph-properties{ppr}/>") };
    let tpr = if tpr.is_empty() { String::new() } else { format!("<style:text-properties{tpr}/>") };
    format!(r#"<style:style style:name="{name}"{display} style:family="paragraph"{parent}{next}{outline} style:class="text">{ppr}{tpr}</style:style>"#)
}

fn font_faces(font: &str) -> String {
    let one = |f: &str| format!(r#"<style:font-face style:name="{}" svg:font-family="{}" style:font-pitch="variable"/>"#, xml_escape(f), xml_escape(&format!("'{f}'")));
    let mut s = String::from("<office:font-face-decls>");
    s.push_str(&one(font));
    if font != CODE_FONT {
        s.push_str(&one(CODE_FONT));
    }
    s.push_str("</office:font-face-decls>");
    s
}

fn lang_attrs(lang: &str) -> String {
    let mut it = lang.split(['-', '_']);
    let l = it.next().filter(|l| !l.is_empty()).unwrap_or("en");
    let c = it.next().filter(|c| !c.is_empty());
    let mut s = format!(r#" fo:language="{}""#, xml_escape(l));
    if let Some(c) = c {
        s.push_str(&format!(r#" fo:country="{}""#, xml_escape(c)));
    }
    s
}

#[allow(clippy::too_many_arguments)]
fn styles_xml(l: &Layout, lang: &str, geom: (u32, u32, u32, u32, u32, u32, bool), title_page: bool) -> String {
    let (pw, ph, mt, mb, mi, mo, mirror) = geom;
    let font = xml_escape(&l.font);
    let mut s = format!(r#"{XML_DECL}<office:document-styles {NS} office:version="1.2">"#);
    s.push_str(&font_faces(&l.font));
    s.push_str("<office:styles>");
    s.push_str(&format!(
        r#"<style:default-style style:family="paragraph"><style:paragraph-properties fo:orphans="2" fo:widows="2"/><style:text-properties style:font-name="{font}" fo:font-size="{}"{}/></style:default-style>"#,
        pt(l.size),
        lang_attrs(lang)
    ));
    let ml = |left: u32, right: u32| format!(r#" fo:margin-left="{}" fo:margin-right="{}""#, inch(left), inch(right));
    let sp = |before: u32, after: u32, line: u32| format!(r#" fo:margin-top="{}" fo:margin-bottom="{}" fo:line-height="{}""#, inch(before), inch(after), pct(line));
    let sz = |n: u32| format!(r#" fo:font-size="{}""#, pt(n));
    let bold = r#" fo:font-weight="bold""#;
    let italic = r#" fo:font-style="italic""#;
    // Standard carries the layout's paragraph spacing; everything else is based on it.
    s.push_str(&pstyle("Standard", None, None, None, &sp(0, l.after, l.line), ""));
    s.push_str(&pstyle("Text_20_body", Some("Standard"), None, None, &format!(r#" fo:text-indent="{}""#, inch(l.first_indent)), ""));
    let h1 = format!(
        r#"{} fo:keep-with-next="always" fo:keep-together="always" fo:text-align="center" fo:text-indent="0in"{}"#,
        sp(l.h1_before, 480, 240),
        if l.h1_page_break { r#" fo:break-before="page""# } else { "" }
    );
    s.push_str(&pstyle("Heading_20_1", Some("Standard"), Some("Text_20_body"), Some(1), &h1, &format!("{bold}{}", sz(l.h1_size))));
    let keep = r#" fo:keep-with-next="always" fo:keep-together="always" fo:text-indent="0in""#;
    s.push_str(&pstyle("Heading_20_2", Some("Standard"), Some("Text_20_body"), Some(2), &format!("{}{keep}", sp(240, 120, 240)), &format!("{bold}{}", sz(l.h2_size))));
    s.push_str(&pstyle("Heading_20_3", Some("Standard"), Some("Text_20_body"), Some(3), &format!("{}{keep}", sp(200, 100, 240)), &format!("{bold}{italic}{}", sz(l.h3_size))));
    s.push_str(&pstyle("Quote", Some("Standard"), None, None, &ml(720, 720), if l.name == "clean" { italic } else { "" }));
    s.push_str(&pstyle("Letter", Some("Standard"), None, None, &format!("{}{}", ml(720, 720), sp(0, l.after.max(120), l.line)), ""));
    s.push_str(&pstyle("TextThread", Some("Standard"), None, None, &format!("{}{}", ml(720, 1440), sp(0, 80, 240)), ""));
    s.push_str(&pstyle("TextThreadRight", Some("TextThread"), None, None, &ml(1440, 720), ""));
    s.push_str(&pstyle("ListParagraph", Some("Standard"), None, None, r#" fo:text-indent="0in""#, ""));
    s.push_str(&pstyle("Preformatted_20_Text", Some("Standard"), None, None, &sp(0, 0, 240), &format!(r#" style:font-name="{CODE_FONT}""#)));
    s.push_str(&pstyle("SceneBreak", Some("Standard"), Some("Text_20_body"), None, &format!(r#"{} fo:text-align="center" fo:text-indent="0in" fo:keep-together="always""#, sp(0, 0, l.line)), ""));
    s.push_str(&pstyle("Caption", Some("Standard"), None, None, &format!(r#"{} fo:text-align="center" fo:text-indent="0in""#, sp(60, 200, 240)), &format!("{italic}{}", sz(l.size.saturating_sub(2).max(18)))));
    s.push_str(&pstyle("ImagePara", Some("Standard"), None, None, r#" fo:text-align="center" fo:text-indent="0in""#, ""));
    s.push_str(&pstyle("ImageParaCaptioned", Some("ImagePara"), None, None, r#" fo:keep-with-next="always""#, ""));
    // Front and back matter: deliberately not headings, so they stay out of the outline and the contents list and
    // are not read back as chapters.
    s.push_str(&pstyle("MatterHeading", Some("Standard"), Some("MatterBody"), None, &format!(r#"{} fo:keep-with-next="always" fo:break-before="page" fo:text-align="center" fo:text-indent="0in""#, sp(l.h1_before, 480, 240)), &format!("{bold}{}", sz(l.h2_size))));
    s.push_str(&pstyle("MatterBody", Some("Standard"), None, None, &format!(r#"{} fo:text-indent="0in""#, sp(0, l.after.max(120), l.line)), ""));
    s.push_str(&pstyle("MatterSmall", Some("Standard"), None, None, &format!(r#"{} fo:text-indent="0in""#, sp(0, 120, 276)), &sz(l.size.saturating_sub(2).max(16))));
    s.push_str(&pstyle("MatterCentered", Some("Standard"), None, None, &format!(r#"{}{} fo:text-align="center" fo:text-indent="0in""#, sp(0, 200, l.line), ml(720, 720)), italic));
    s.push_str(&pstyle("BookTitle", Some("Standard"), Some("BookSubtitle"), None, &format!(r#"{} fo:text-align="center" fo:text-indent="0in""#, sp(3600, 240, 240)), &format!("{bold}{}", sz(56))));
    s.push_str(&pstyle("BookSubtitle", Some("Standard"), Some("BookAuthor"), None, &format!(r#"{} fo:text-align="center" fo:text-indent="0in""#, sp(0, 240, 240)), &format!("{italic}{}", sz(32))));
    s.push_str(&pstyle("BookAuthor", Some("Standard"), None, None, &format!(r#"{} fo:text-align="center" fo:text-indent="0in""#, sp(480, 0, 240)), &sz(28)));
    s.push_str(&pstyle("Contents_20_Heading", Some("Standard"), Some("Contents_20_1"), None, &format!(r#"{} fo:keep-with-next="always" fo:break-before="page" fo:text-align="center" fo:text-indent="0in""#, sp(0, 360, 240)), &format!("{bold}{}", sz(32))));
    s.push_str(&pstyle("Contents_20_1", Some("Standard"), None, None, &format!(r#"{} fo:text-indent="0in""#, sp(0, 120, 276)), ""));
    s.push_str(&pstyle("Footer", Some("Standard"), None, None, &format!(r#"{} fo:text-align="center" fo:text-indent="0in""#, sp(0, 0, 240)), &sz(20)));
    // Outline numbering off: chapter headings carry their own "Chapter N." text.
    s.push_str(r#"<text:outline-style style:name="Outline">"#);
    for lvl in 1..=3 {
        s.push_str(&format!(r#"<text:outline-level-style text:level="{lvl}" style:num-format=""/>"#));
    }
    s.push_str("</text:outline-style></office:styles>");

    // Page: US Letter with 1 inch margins for the presets; the book style's trim and margins for "book". The footer sits
    // inside the bottom margin like in the Word export: the page margin below it is the footer distance.
    let hf = 720.min(mt / 2).min(mb / 2).max(1);
    let usage = if mirror { "mirrored" } else { "all" };
    s.push_str(&format!(
        r#"<office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="{}" fo:page-height="{}" fo:margin-top="{}" fo:margin-bottom="{}" fo:margin-left="{}" fo:margin-right="{}" style:print-orientation="portrait" style:page-usage="{usage}" style:writing-mode="lr-tb"/><style:footer-style><style:header-footer-properties fo:min-height="{}" fo:margin-top="0in"/></style:footer-style></style:page-layout></office:automatic-styles>"#,
        inch(pw), inch(ph), inch(mt), inch(hf), inch(mi), inch(mo), inch(mb.saturating_sub(hf).max(1))
    ));
    let footer = r#"<style:footer><text:p text:style-name="Footer"><text:page-number text:select-page="current">1</text:page-number></text:p></style:footer>"#;
    s.push_str("<office:master-styles>");
    if title_page {
        // No page number on the title page; the page after it falls back to Standard.
        s.push_str(r#"<style:master-page style:name="Title_Page" style:page-layout-name="pm1" style:next-style-name="Standard"/>"#);
    }
    s.push_str(&format!(r#"<style:master-page style:name="Standard" style:page-layout-name="pm1">{footer}</style:master-page>"#));
    s.push_str("</office:master-styles></office:document-styles>");
    s
}

// ---- body ----

#[derive(Clone, Copy, Default)]
struct Ctx {
    quote: bool,
    letter: bool,
    list_depth: u32,
}

struct Builder<'a> {
    opts: &'a ExportOptions,
    book: &'a ExportBook,
    images: &'a mut dyn ImageSource,
    body: String,
    /// Bit set of the text-span style masks in use (bit `n` = style `T{n}`).
    spans: u64,
    /// Automatic paragraph styles: (name, xml), plus a key -> name index to share identical ones.
    autos: Vec<String>,
    auto_names: HashMap<String, String>,
    lists: Vec<String>,
    /// (file name, data); asset id -> file name.
    media: Vec<(String, Rc<ImageData>)>,
    media_name: HashMap<String, String>,
    frames: u32,
    comments: u32,
    warnings: Vec<String>,
    webp: usize,
    unreadable: usize,
    /// Widest and tallest an inline image may be, in inches.
    max_w: f64,
    max_h: f64,
}

impl<'a> Builder<'a> {
    fn children(n: &Value) -> &[Value] {
        n.get("content").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
    }

    fn run(&mut self, text: &str, m: Marks) -> String {
        let inner = text_xml(text);
        if inner.is_empty() {
            return inner;
        }
        let mask = mark_mask(m);
        if mask == 0 {
            return inner;
        }
        self.spans |= 1u64 << mask;
        format!(r#"<text:span text:style-name="T{mask}">{inner}</text:span>"#)
    }

    fn inline(&mut self, nodes: &[Value]) -> String {
        let mut out = String::new();
        for n in nodes {
            match n.get("type").and_then(Value::as_str) {
                Some("text") => {
                    if let Some(t) = n.get("text").and_then(Value::as_str) {
                        out.push_str(&self.run(t, marks_of(n)));
                    }
                }
                Some("hardBreak") => out.push_str("<text:line-break/>"),
                _ => {
                    if let Some(c) = n.get("content").and_then(Value::as_array) {
                        out.push_str(&self.inline(c));
                    }
                }
            }
        }
        out
    }

    /// A paragraph style with extra properties on top of a named one (page break, extra space above, a master page).
    fn auto_para(&mut self, parent: &str, ppr: &str, master: Option<&str>) -> String {
        let key = format!("{parent}|{ppr}|{}", master.unwrap_or(""));
        if let Some(n) = self.auto_names.get(&key) {
            return n.clone();
        }
        let name = format!("P{}", self.autos.len() + 1);
        let m = master.map(|m| format!(r#" style:master-page-name="{m}""#)).unwrap_or_default();
        self.autos.push(format!(r#"<style:style style:name="{name}" style:family="paragraph" style:parent-style-name="{parent}"{m}><style:paragraph-properties{ppr}/></style:style>"#));
        self.auto_names.insert(key, name.clone());
        name
    }

    fn p(&mut self, style: &str, content: &str) {
        if content.is_empty() {
            self.body.push_str(&format!(r#"<text:p text:style-name="{style}"/>"#));
        } else {
            self.body.push_str(&format!(r#"<text:p text:style-name="{style}">{content}</text:p>"#));
        }
    }

    fn blocks(&mut self, nodes: &[Value], ctx: Ctx) {
        for n in nodes {
            self.block(n, ctx);
        }
    }

    fn text_para(&mut self, n: &Value, ctx: Ctx) {
        let content = self.inline(Self::children(n));
        let style = if ctx.list_depth > 0 {
            "ListParagraph"
        } else if ctx.letter {
            "Letter"
        } else if ctx.quote {
            "Quote"
        } else {
            "Text_20_body"
        };
        // The book default is for top-level body paragraphs only, as in the editor.
        let default = if style == "Text_20_body" { self.book.para_default.as_ref() } else { None };
        let style = self.formatted(style, &style::para_format(n, default));
        self.p(&style, &content);
    }

    /// `style` itself, or a shared automatic style on top of it carrying the format's set fields.
    fn formatted(&mut self, style: &str, f: &ParaFormat) -> String {
        let pt = |v: f64| format!("{}pt", style::fmt_num(v));
        let mut ppr = String::new();
        for (attr, v) in [("text-indent", f.indent_first), ("margin-left", f.indent_left), ("margin-right", f.indent_right), ("margin-top", f.space_before), ("margin-bottom", f.space_after)] {
            if let Some(v) = v {
                ppr.push_str(&format!(r#" fo:{attr}="{}""#, pt(v)));
            }
        }
        if let Some(lh) = f.line_height {
            ppr.push_str(&format!(r#" fo:line-height="{}%""#, (lh * 100.0).round() as i64));
        }
        if let Some(a) = f.align.as_deref().and_then(style::align_keyword) {
            ppr.push_str(&format!(r#" fo:text-align="{a}""#));
        }
        if ppr.is_empty() { style.to_string() } else { self.auto_para(style, &ppr, None) }
    }

    fn block(&mut self, n: &Value, ctx: Ctx) {
        match n.get("type").and_then(Value::as_str) {
            Some("paragraph") => self.text_para(n, ctx),
            Some("heading") => {
                // Chapter titles own outline level 1; in-chapter headings start at level 2.
                let level = n.pointer("/attrs/level").and_then(Value::as_u64).unwrap_or(2);
                let lvl = if level >= 3 { 3 } else { 2 };
                let content = self.inline(Self::children(n));
                let style = self.formatted(&format!("Heading_20_{lvl}"), &style::para_format(n, None));
                self.body.push_str(&format!(r#"<text:h text:style-name="{style}" text:outline-level="{lvl}">{content}</text:h>"#));
            }
            Some("blockquote") => self.blocks(Self::children(n), Ctx { quote: true, ..ctx }),
            Some("letter") => self.blocks(Self::children(n), Ctx { letter: true, ..ctx }),
            Some("textThread") => self.text_thread(n),
            Some("bulletList") => self.list(n, ctx, None),
            Some("orderedList") => {
                let start = n.pointer("/attrs/start").and_then(Value::as_i64).filter(|s| *s >= 0).unwrap_or(1);
                self.list(n, ctx, Some(start));
            }
            Some("codeBlock") => {
                let text: String = Self::children(n).iter().filter_map(|c| c.get("text").and_then(Value::as_str)).collect();
                for line in text.split('\n') {
                    let x = text_xml(line);
                    self.p("Preformatted_20_Text", &x);
                }
            }
            Some("horizontalRule") => self.scene_break("default", None, None),
            Some("sceneBreak") => {
                let style = n.pointer("/attrs/style").and_then(Value::as_str).unwrap_or("default").to_string();
                let asset = n.pointer("/attrs/assetId").and_then(Value::as_str).map(str::to_string);
                let size = n.pointer("/attrs/size");
                self.scene_break(&style, asset.as_deref(), size);
            }
            Some("image") => self.image(n),
            Some(_) | None => {
                let kids = Self::children(n);
                if kids.is_empty() {
                    return;
                }
                let inline_only = kids.iter().all(|k| matches!(k.get("type").and_then(Value::as_str), Some("text") | Some("hardBreak")));
                if inline_only {
                    self.text_para(n, ctx);
                } else {
                    self.blocks(kids, ctx);
                }
            }
        }
    }

    /// One paragraph per message: bold "Sender: " then the body. Right-side messages are indented further.
    fn text_thread(&mut self, n: &Value) {
        for msg in Self::children(n) {
            let parts = Self::children(msg);
            let sender: String = parts.first().map(extract_plain_text).unwrap_or_default().trim().to_string();
            let body = match parts.get(1) {
                Some(b) => self.inline(Self::children(b)),
                None => String::new(),
            };
            if sender.is_empty() && body.is_empty() {
                continue;
            }
            let style = if msg.pointer("/attrs/side").and_then(Value::as_str) == Some("right") { "TextThreadRight" } else { "TextThread" };
            let label = if sender.is_empty() { String::new() } else { self.run(&format!("{sender}: "), Marks { bold: true, ..Marks::default() }) };
            self.p(style, &format!("{label}{body}"));
        }
    }

    /// An automatic list style defining all nine levels; `start` applies to the level the list sits on.
    fn list_style(&mut self, ordered_start: Option<i64>, depth: u32) -> String {
        let name = format!("L{}", self.lists.len() + 1);
        let mut x = format!(r#"<text:list-style style:name="{name}">"#);
        for lvl in 1..=9u32 {
            let pos = 0.5 * lvl as f64;
            let props = format!(
                r#"<style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="listtab" text:list-tab-stop-position="{pos:.2}in" fo:text-indent="-0.25in" fo:margin-left="{pos:.2}in"/></style:list-level-properties>"#
            );
            match ordered_start {
                None => {
                    let glyph = ["•", "◦", "▪"][((lvl - 1) % 3) as usize];
                    x.push_str(&format!(r#"<text:list-level-style-bullet text:level="{lvl}" text:bullet-char="{glyph}">{props}</text:list-level-style-bullet>"#));
                }
                Some(start) => {
                    let fmt = ["1", "a", "i"][((lvl - 1) % 3) as usize];
                    let sv = if lvl == depth + 1 { format!(r#" text:start-value="{start}""#) } else { String::new() };
                    x.push_str(&format!(r#"<text:list-level-style-number text:level="{lvl}" style:num-suffix="." style:num-format="{fmt}"{sv}>{props}</text:list-level-style-number>"#));
                }
            }
        }
        x.push_str("</text:list-style>");
        self.lists.push(x);
        name
    }

    fn list(&mut self, n: &Value, ctx: Ctx, ordered_start: Option<i64>) {
        let items = Self::children(n);
        if items.is_empty() {
            return;
        }
        let depth = ctx.list_depth.min(8);
        let style = self.list_style(ordered_start, depth);
        self.body.push_str(&format!(r#"<text:list text:style-name="{style}">"#));
        let inner = Ctx { list_depth: ctx.list_depth + 1, ..ctx };
        for item in items {
            self.body.push_str("<text:list-item>");
            let kids = Self::children(item);
            if kids.is_empty() {
                self.p("ListParagraph", "");
            } else {
                self.blocks(kids, inner);
            }
            self.body.push_str("</text:list-item>");
        }
        self.body.push_str("</text:list>");
    }

    fn scene_break(&mut self, style: &str, asset: Option<&str>, own_size: Option<&Value>) {
        let (s, a) = effective_scene_break(self.book, style, asset);
        if s == "asset" {
            if let Some(id) = a.as_deref() {
                if let Some(img) = self.images.image(id) {
                    let alt = if img.alt.trim().is_empty() { "Scene break ornament".to_string() } else { img.alt.trim().to_string() };
                    let frame = self.frame(id, &img, &alt, ornament_size(own_size, self.book.scene_break_size), (1.0, 0.4));
                    self.p("SceneBreak", &frame);
                    return;
                }
            }
        }
        let custom = self.book.style.as_ref().map(|s| s.scene_break_glyph.as_str()).filter(|g| !g.is_empty());
        let glyph = if s == "fleuron" { FLEURON } else { custom.unwrap_or(STARS) };
        let x = text_xml(glyph);
        self.p("SceneBreak", &x);
    }

    fn image(&mut self, n: &Value) {
        let id = n.pointer("/attrs/assetId").and_then(Value::as_str).unwrap_or("").to_string();
        let own_alt = n.pointer("/attrs/alt").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let caption = n.pointer("/attrs/caption").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let img = if id.is_empty() { None } else { self.images.image(&id) };
        let style = if caption.is_empty() { "ImagePara" } else { "ImageParaCaptioned" };
        match img {
            Some(img) => {
                let alt = if own_alt.is_empty() { img.alt.trim().to_string() } else { own_alt };
                let frame = self.frame(&id, &img, &alt, None, (self.max_w, self.max_h));
                self.p(style, &frame);
            }
            None => {
                self.unreadable += 1;
                let text = if own_alt.is_empty() { "[Image unavailable]".to_string() } else { format!("[Image unavailable: {own_alt}]") };
                let x = self.run(&text, Marks { italic: true, ..Default::default() });
                self.p("ImagePara", &x);
            }
        }
        if !caption.is_empty() {
            let x = text_xml(&caption);
            self.p("Caption", &x);
        }
    }

    /// An as-character picture scaled to fit the `fit` box (inches), never enlarged, or sized as a share of the text width when `size` is set. Alt text goes in `svg:desc`.
    fn frame(&mut self, asset_id: &str, img: &Rc<ImageData>, alt: &str, size: Option<u32>, fit: (f64, f64)) -> String {
        let file = match self.media_name.get(asset_id) {
            Some(f) => f.clone(),
            None => {
                let name = format!("image{}.{}", self.media.len() + 1, img.ext);
                if img.ext == "webp" {
                    self.webp += 1;
                }
                self.media.push((name.clone(), img.clone()));
                self.media_name.insert(asset_id.to_string(), name.clone());
                name
            }
        };
        let (w, h) = match (img.width, img.height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => (w as f64 / 96.0, h as f64 / 96.0),
            _ => (4.0, 3.0),
        };
        let (ew, eh) = ornament_extent(size, w, h, self.max_w, self.max_h, fit);
        let (cw, ch) = (ew.max(0.01), eh.max(0.01));
        self.frames += 1;
        let n = self.frames;
        let desc = if alt.trim().is_empty() { String::new() } else { format!("<svg:desc>{}</svg:desc>", xml_escape(alt.trim())) };
        format!(
            r#"<draw:frame draw:style-name="fr1" draw:name="Image{n}" text:anchor-type="as-char" svg:width="{cw:.3}in" svg:height="{ch:.3}in" draw:z-index="0"><draw:image xlink:href="Pictures/{file}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/>{desc}</draw:frame>"#
        )
    }

    fn title_page(&mut self) {
        let b = self.book;
        // The first paragraph switches to the "Title_Page" master page (no page number).
        let first = self.auto_para("BookTitle", "", Some("Title_Page"));
        let t = text_xml(&b.title);
        self.p(&first, &t);
        if let Some(s) = b.subtitle.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            self.p("BookSubtitle", &text_xml(s));
        }
        if let Some(a) = b.author.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            self.p("BookAuthor", &text_xml(a));
        }
    }

    /// One front or back matter page. The first paragraph starts a new page; headed pages use a non-chapter style.
    fn matter_page(&mut self, m: &MatterPage) {
        let mut first = true;
        if let Some(h) = m.heading {
            self.p("MatterHeading", &text_xml(h));
            first = false;
        }
        for text in &m.paragraphs {
            let (style, before) = match m.kind {
                MatterKind::Copyright => ("MatterSmall", None),
                MatterKind::Dedication => ("MatterCentered", if first { Some(2880) } else { None }),
                MatterKind::Epigraph => ("MatterCentered", if first { Some(2400) } else { None }),
                _ => ("MatterBody", None),
            };
            let mut ppr = String::new();
            if first && m.heading.is_none() {
                ppr.push_str(r#" fo:break-before="page""#);
            }
            if let Some(b) = before {
                ppr.push_str(&format!(r#" fo:margin-top="{}""#, inch(b)));
            }
            let name = if ppr.is_empty() { style.to_string() } else { self.auto_para(style, &ppr, None) };
            self.p(&name, &text_xml(text));
            first = false;
        }
    }

    /// A table-of-contents index whose body is only a placeholder (LibreOffice fills it in on "Update Index"). Real
    /// entries would be read back as chapter headings by the importer, which skips this element.
    fn toc(&mut self) {
        self.body.push_str(concat!(
            r#"<text:table-of-content text:protected="false" text:name="Table of Contents1">"#,
            r#"<text:table-of-content-source text:outline-level="1"><text:index-title-template text:style-name="Contents_20_Heading">Contents</text:index-title-template>"#,
            r#"<text:table-of-content-entry-template text:outline-level="1" text:style-name="Contents_20_1"><text:index-entry-text/><text:index-entry-tab-stop style:type="right" style:leader-char="."/><text:index-entry-page-number/></text:table-of-content-entry-template></text:table-of-content-source>"#,
            r#"<text:index-body><text:index-title text:name="Table of Contents1_Head"><text:p text:style-name="Contents_20_Heading">Contents</text:p></text:index-title>"#,
            r#"<text:p text:style-name="Contents_20_1">Right-click here and choose Update Index to build the table of contents.</text:p></text:index-body></text:table-of-content>"#,
        ));
    }

    fn chapter(&mut self, c: &ExportChapter) {
        let text = match &self.book.style {
            Some(s) => style::chapter_heading(&c.kind, c.number_label.as_deref(), &c.title, s.number_format, s.show_chapter_title),
            None => chapter_heading(c),
        };
        let notes_text = if self.opts.notes == "comments" { extract_plain_text(&c.notes) } else { String::new() };
        let paras: Vec<&str> = notes_text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let mut annotation = String::new();
        if !paras.is_empty() {
            self.comments += 1;
            annotation.push_str(&format!(
                r#"<office:annotation office:name="note{}"><dc:creator>Author notes</dc:creator><dc:date>{}</dc:date>"#,
                self.comments,
                chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S")
            ));
            for p in &paras {
                annotation.push_str(&format!(r#"<text:p text:style-name="Standard">{}</text:p>"#, text_xml(p)));
            }
            annotation.push_str("</office:annotation>");
        }
        self.body.push_str(&format!(r#"<text:h text:style-name="Heading_20_1" text:outline-level="1">{annotation}{}</text:h>"#, text_xml(&text)));
        self.blocks(Self::children(&c.content), Ctx::default());
    }
}

// ---- package ----

fn manifest_xml(parts: &[(String, String)]) -> String {
    let mut s = format!(r#"{XML_DECL}<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2"><manifest:file-entry manifest:full-path="/" manifest:version="1.2" manifest:media-type="{MIMETYPE}"/>"#);
    for (path, mime) in parts {
        s.push_str(&format!(r#"<manifest:file-entry manifest:full-path="{}" manifest:media-type="{}"/>"#, xml_escape(path), xml_escape(mime)));
    }
    s.push_str("</manifest:manifest>");
    s
}

fn image_mime(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

pub fn build(book: &ExportBook, chapters: &[ExportChapter], opts: &ExportOptions, images: &mut dyn ImageSource) -> DbResult<Built> {
    let resolved = book.style.as_ref();
    let layout: Layout = match resolved {
        Some(s) => styles::layout_from_style(s),
        None => styles::layout(&opts.layout)?,
    };
    let geom = styles::page_geometry(resolved);
    let (max_w, max_h) = match resolved {
        Some(s) => (s.text_width_mm() / 25.4, s.text_height_mm() / 25.4 - 0.1),
        None => (styles::TEXT_WIDTH_EMU as f64 / 914_400.0, styles::MAX_IMAGE_HEIGHT_EMU as f64 / 914_400.0),
    };
    let title_page = resolved.map(|s| s.title_page).unwrap_or(opts.title_page);
    let mut b = Builder {
        opts, book, images, body: String::new(), spans: 0, autos: vec![], auto_names: HashMap::new(), lists: vec![], media: vec![],
        media_name: HashMap::new(), frames: 0, comments: 0, warnings: vec![], webp: 0, unreadable: 0, max_w, max_h,
    };
    if title_page {
        b.title_page();
    }
    for m in resolved.map(|s| s.front.as_slice()).unwrap_or(&[]) {
        b.matter_page(m);
    }
    if opts.toc {
        b.toc();
    }
    for c in chapters {
        b.chapter(c);
    }
    for m in resolved.map(|s| s.back.as_slice()).unwrap_or(&[]) {
        b.matter_page(m);
    }
    if b.webp > 0 {
        b.warnings.push(format!("{} WebP image(s) were embedded as WebP; some versions of Word and LibreOffice may not display them.", b.webp));
    }
    if b.unreadable > 0 {
        b.warnings.push(format!("{} image(s) could not be read from the app folder and were replaced by a placeholder line.", b.unreadable));
    }

    let mut autos = String::new();
    for mask in 1..64u8 {
        if b.spans & (1u64 << mask) != 0 {
            autos.push_str(&span_style_xml(mask));
        }
    }
    autos.push_str(&b.autos.concat());
    autos.push_str(&b.lists.concat());
    if !b.media.is_empty() {
        autos.push_str(r#"<style:style style:name="fr1" style:family="graphic"><style:graphic-properties style:wrap="none" style:vertical-pos="top" style:vertical-rel="baseline"/></style:style>"#);
    }
    let content = format!(
        r#"{XML_DECL}<office:document-content {NS} office:version="1.2">{}<office:automatic-styles>{autos}</office:automatic-styles><office:body><office:text>{}</office:text></office:body></office:document-content>"#,
        font_faces(&layout.font),
        b.body
    );
    let styles = styles_xml(&layout, &book.language, geom, title_page);
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let meta = format!(
        r#"{XML_DECL}<office:document-meta {NS} office:version="1.2"><office:meta><meta:generator>InkAlly</meta:generator><dc:title>{}</dc:title><dc:creator>{}</dc:creator><dc:language>{}</dc:language><meta:creation-date>{now}</meta:creation-date><dc:date>{now}</dc:date></office:meta></office:document-meta>"#,
        xml_escape(&book.title),
        xml_escape(book.author.as_deref().unwrap_or("")),
        xml_escape(&book.language),
    );

    let mut parts: Vec<(String, String)> = vec![
        ("content.xml".into(), "text/xml".into()),
        ("styles.xml".into(), "text/xml".into()),
        ("meta.xml".into(), "text/xml".into()),
    ];
    for (name, img) in &b.media {
        parts.push((format!("Pictures/{name}"), image_mime(img.ext).into()));
    }
    let manifest = manifest_xml(&parts);

    let zerr = |e: zip::result::ZipError| DbError::Invalid(format!("Could not build the .odt: {e}"));
    let ioerr = |e: std::io::Error| DbError::Invalid(format!("Could not build the .odt: {e}"));
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let deflate = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let mut put = |name: &str, data: &[u8], o: zip::write::SimpleFileOptions| -> DbResult<()> {
            z.start_file(name, o).map_err(zerr)?;
            z.write_all(data).map_err(ioerr)
        };
        // ODF: the first entry is `mimetype`, stored, so file(1) and friends can sniff the type at a fixed offset.
        put("mimetype", MIMETYPE.as_bytes(), stored)?;
        put("META-INF/manifest.xml", manifest.as_bytes(), deflate)?;
        put("content.xml", content.as_bytes(), deflate)?;
        put("styles.xml", styles.as_bytes(), deflate)?;
        put("meta.xml", meta.as_bytes(), deflate)?;
        for (name, img) in &b.media {
            put(&format!("Pictures/{name}"), &img.bytes, stored)?;
        }
        z.finish().map_err(zerr)?;
    }
    Ok(Built { bytes: buf.into_inner(), warnings: b.warnings })
}

#[cfg(test)]
mod tests;
