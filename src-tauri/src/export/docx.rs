//! TipTap JSON -> WordprocessingML, written by hand (no DOCX crate) and zipped with the `zip` crate.
//!
//! Only what the app's editor produces is mapped. Anything unknown keeps its text and loses its
//! styling; nothing app-only (mentions, highlights, ids) is ever written.

use super::style::{self, MatterKind, MatterPage};
use crate::import::ParaFormat;
use super::styles::{self, Layout};
use super::{ornament_extent, ornament_size, ExportBook, ExportChapter, ExportOptions, ImageData, ImageSource};
use crate::commands::chapters::extract_plain_text;
use crate::db::{DbError, DbResult};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
use std::rc::Rc;

const EMU_PER_PX: i64 = 9525;
pub(super) const FLEURON: &str = "❦";
pub(super) const STARS: &str = "* * *";

/// Escapes text for XML and drops characters XML 1.0 cannot carry (Word refuses the whole file over one).
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

/// The heading written for a chapter: `Chapter N. Title` for numbered chapters, otherwise the title.
pub fn chapter_heading(c: &ExportChapter) -> String {
    let title = c.title.trim();
    let label = c.number_label.as_deref().map(str::trim).filter(|l| !l.is_empty());
    if c.kind == "chapter" {
        return match (label, title.is_empty()) {
            (Some(l), true) => format!("Chapter {l}"),
            (Some(l), false) => format!("Chapter {l}. {title}"),
            (None, false) => title.to_string(),
            (None, true) => "Chapter".to_string(),
        };
    }
    if !title.is_empty() {
        return title.to_string();
    }
    match c.kind.as_str() {
        "front_matter" => "Front matter",
        "back_matter" => "Back matter",
        "prologue" => "Prologue",
        "introduction" => "Introduction",
        "epilogue" => "Epilogue",
        "part" => "Part",
        _ => "Untitled",
    }
    .to_string()
}

#[derive(Default, Clone, Copy)]
pub(super) struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub small_caps: bool,
    pub strike: bool,
    pub code: bool,
}

pub(super) fn marks_of(node: &Value) -> Marks {
    let mut m = Marks::default();
    for mark in node.get("marks").and_then(Value::as_array).into_iter().flatten() {
        match mark.get("type").and_then(Value::as_str) {
            Some("bold") => m.bold = true,
            Some("italic") => m.italic = true,
            Some("underline") => m.underline = true,
            Some("smallCaps") => m.small_caps = true,
            Some("strike") => m.strike = true,
            Some("code") => m.code = true,
            _ => {} // links, mentions, highlights...: text only
        }
    }
    m
}

fn run(text: &str, m: Marks) -> String {
    let mut rpr = String::new();
    if m.code {
        rpr.push_str(r#"<w:rFonts w:ascii="Courier New" w:hAnsi="Courier New" w:cs="Courier New"/>"#);
    }
    if m.bold { rpr.push_str("<w:b/><w:bCs/>"); }
    if m.italic { rpr.push_str("<w:i/><w:iCs/>"); }
    if m.small_caps { rpr.push_str("<w:smallCaps/>"); }
    if m.strike { rpr.push_str("<w:strike/>"); }
    if m.underline { rpr.push_str(r#"<w:u w:val="single"/>"#); }
    let rpr = if rpr.is_empty() { String::new() } else { format!("<w:rPr>{rpr}</w:rPr>") };
    let mut inner = String::new();
    let mut buf = String::new();
    let flush = |buf: &mut String, inner: &mut String| {
        if !buf.is_empty() {
            inner.push_str(&format!(r#"<w:t xml:space="preserve">{}</w:t>"#, xml_escape(buf)));
            buf.clear();
        }
    };
    for c in text.chars() {
        match c {
            '\t' => { flush(&mut buf, &mut inner); inner.push_str("<w:tab/>"); }
            '\n' => { flush(&mut buf, &mut inner); inner.push_str("<w:br/>"); }
            '\r' => {}
            c => buf.push(c),
        }
    }
    flush(&mut buf, &mut inner);
    if inner.is_empty() {
        return String::new();
    }
    format!("<w:r>{rpr}{inner}</w:r>")
}

/// Paragraph properties, emitted in schema order.
#[derive(Default)]
struct PPr<'a> {
    style: Option<&'a str>,
    keep_next: bool,
    page_break: bool,
    /// Space above and below, in twips (override the style's).
    before: Option<u32>,
    after: Option<u32>,
    /// Line spacing in 240ths of a line (`w:lineRule="auto"`).
    line: Option<u32>,
    /// Indents in twips; a negative first-line indent is written as a hanging indent.
    ind_left: Option<u32>,
    ind_right: Option<u32>,
    ind_first: Option<i64>,
    num: Option<(u32, u32)>,
    jc: Option<&'a str>,
}

impl<'a> PPr<'a> {
    /// Adds a paragraph format's set fields (values are already clamped by `style::fmt_from_node`).
    fn with_fmt(mut self, f: &ParaFormat) -> Self {
        let tw = |pt: f64| (pt * 20.0).round() as i64;
        if let Some(v) = f.space_before { self.before = Some(tw(v).max(0) as u32); }
        if let Some(v) = f.space_after { self.after = Some(tw(v).max(0) as u32); }
        if let Some(v) = f.line_height { self.line = Some((v * 240.0).round().max(1.0) as u32); }
        if let Some(v) = f.indent_left { self.ind_left = Some(tw(v).max(0) as u32); }
        if let Some(v) = f.indent_right { self.ind_right = Some(tw(v).max(0) as u32); }
        if let Some(v) = f.indent_first { self.ind_first = Some(tw(v)); }
        if let Some(j) = f.align.as_deref().and_then(style::align_keyword) {
            self.jc = Some(if j == "justify" { "both" } else { j });
        }
        self
    }

    fn xml(&self) -> String {
        let mut s = String::new();
        if let Some(st) = self.style { s.push_str(&format!(r#"<w:pStyle w:val="{st}"/>"#)); }
        if self.keep_next { s.push_str("<w:keepNext/>"); }
        if self.page_break { s.push_str("<w:pageBreakBefore/>"); }
        if let Some((id, lvl)) = self.num { s.push_str(&format!(r#"<w:numPr><w:ilvl w:val="{lvl}"/><w:numId w:val="{id}"/></w:numPr>"#)); }
        if self.before.is_some() || self.after.is_some() || self.line.is_some() {
            s.push_str("<w:spacing");
            if let Some(b) = self.before { s.push_str(&format!(r#" w:before="{b}""#)); }
            if let Some(a) = self.after { s.push_str(&format!(r#" w:after="{a}""#)); }
            if let Some(l) = self.line { s.push_str(&format!(r#" w:line="{l}" w:lineRule="auto""#)); }
            s.push_str("/>");
        }
        if self.ind_left.is_some() || self.ind_right.is_some() || self.ind_first.is_some() {
            s.push_str("<w:ind");
            if let Some(l) = self.ind_left { s.push_str(&format!(r#" w:left="{l}""#)); }
            if let Some(r) = self.ind_right { s.push_str(&format!(r#" w:right="{r}""#)); }
            match self.ind_first {
                Some(f) if f < 0 => s.push_str(&format!(r#" w:hanging="{}""#, -f)),
                Some(f) => s.push_str(&format!(r#" w:firstLine="{f}""#)),
                None => {}
            }
            s.push_str("/>");
        }
        if let Some(j) = self.jc { s.push_str(&format!(r#"<w:jc w:val="{j}"/>"#)); }
        if s.is_empty() { s } else { format!("<w:pPr>{s}</w:pPr>") }
    }
}

fn para(p: PPr, content: &str) -> String {
    format!("<w:p>{}{content}</w:p>", p.xml())
}

#[derive(Clone, Copy, Default)]
struct Ctx {
    quote: bool,
    letter: bool,
    list_depth: u32,
}

#[derive(Clone, Copy)]
struct Choice<'a> {
    style: &'a str,
    asset_id: Option<&'a str>,
}

struct MediaFile {
    name: String,
    bytes: Rc<ImageData>,
}

struct Builder<'a> {
    opts: &'a ExportOptions,
    book: &'a ExportBook,
    images: &'a mut dyn ImageSource,
    body: String,
    media: Vec<MediaFile>,
    /// asset id -> (relationship id, media file name)
    media_rel: HashMap<String, (String, String)>,
    next_docpr: u32,
    ordered: Vec<(u32, u32, i64)>,
    next_num: u32,
    used_lists: bool,
    comments: Vec<String>,
    /// Set by a list item for its first paragraph.
    pending_num: Option<(u32, u32)>,
    warnings: Vec<String>,
    webp: usize,
    unreadable: usize,
    /// Widest and tallest an inline image may be, in EMU (from the page and margins).
    max_img_w: i64,
    max_img_h: i64,
}

fn image_rid(n: usize) -> String {
    format!("rId{}", 10 + n)
}

impl<'a> Builder<'a> {
    fn inline(&self, nodes: &[Value]) -> String {
        let mut out = String::new();
        for n in nodes {
            match n.get("type").and_then(Value::as_str) {
                Some("text") => {
                    if let Some(t) = n.get("text").and_then(Value::as_str) {
                        out.push_str(&run(t, marks_of(n)));
                    }
                }
                Some("hardBreak") => out.push_str("<w:r><w:br/></w:r>"),
                _ => {
                    if let Some(c) = n.get("content").and_then(Value::as_array) {
                        out.push_str(&self.inline(c));
                    }
                }
            }
        }
        out
    }

    fn children(n: &Value) -> &[Value] {
        n.get("content").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
    }

    fn blocks(&mut self, nodes: &[Value], ctx: Ctx) {
        for n in nodes {
            self.block(n, ctx);
        }
    }

    fn text_para(&mut self, n: &Value, ctx: Ctx) {
        let content = self.inline(Self::children(n));
        let num = self.pending_num.take();
        let style = if num.is_some() || ctx.list_depth > 0 {
            "ListParagraph"
        } else if ctx.letter {
            "Letter"
        } else if ctx.quote {
            "Quote"
        } else {
            "BodyText"
        };
        // The book default is for top-level body paragraphs only, as in the editor.
        let default = if style == "BodyText" { self.book.para_default.as_ref() } else { None };
        let fmt = style::para_format(n, default);
        self.body.push_str(&para(PPr { style: Some(style), num, ..Default::default() }.with_fmt(&fmt), &content));
    }

    fn block(&mut self, n: &Value, ctx: Ctx) {
        match n.get("type").and_then(Value::as_str) {
            Some("paragraph") => self.text_para(n, ctx),
            Some("heading") => {
                // Chapter titles own Heading 1; in-chapter headings start at Heading 2.
                let level = n.pointer("/attrs/level").and_then(Value::as_u64).unwrap_or(2);
                let style = if level >= 3 { "Heading3" } else { "Heading2" };
                let content = self.inline(Self::children(n));
                let fmt = style::para_format(n, None);
                self.body.push_str(&para(PPr { style: Some(style), ..Default::default() }.with_fmt(&fmt), &content));
            }
            Some("blockquote") => self.blocks(Self::children(n), Ctx { quote: true, ..ctx }),
            // Custom blocks have no Word equivalent: styled, indented paragraph groups.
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
                    self.body.push_str(&para(PPr { style: Some("CodeBlock"), ..Default::default() }, &run(line, Marks::default())));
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
            let body = parts.get(1).map(|b| self.inline(Self::children(b))).unwrap_or_default();
            if sender.is_empty() && body.is_empty() {
                continue;
            }
            let style = if msg.pointer("/attrs/side").and_then(Value::as_str) == Some("right") { "TextThreadRight" } else { "TextThread" };
            let label = if sender.is_empty() { String::new() } else { run(&format!("{sender}: "), Marks { bold: true, ..Marks::default() }) };
            self.body.push_str(&para(PPr { style: Some(style), ..Default::default() }, &format!("{label}{body}")));
        }
    }

    fn list(&mut self, n: &Value, ctx: Ctx, ordered_start: Option<i64>) {
        self.used_lists = true;
        let depth = ctx.list_depth.min(8);
        let num_id = match ordered_start {
            None => 1,
            Some(start) => {
                self.next_num += 1;
                self.ordered.push((self.next_num, depth, start));
                self.next_num
            }
        };
        let inner = Ctx { list_depth: ctx.list_depth + 1, ..ctx };
        for item in Self::children(n) {
            self.pending_num = Some((num_id, depth));
            let kids = Self::children(item);
            if kids.is_empty() {
                self.body.push_str(&para(PPr { style: Some("ListParagraph"), num: self.pending_num.take(), ..Default::default() }, ""));
            } else {
                self.blocks(kids, inner);
            }
            self.pending_num = None;
        }
    }

    fn effective(&self, style: &str, asset: Option<&str>) -> (String, Option<String>) {
        effective_scene_break(self.book, style, asset)
    }

    fn scene_break(&mut self, style: &str, asset: Option<&str>, own_size: Option<&Value>) {
        let (s, a) = self.effective(style, asset);
        let choice = Choice { style: &s, asset_id: a.as_deref() };
        if choice.style == "asset" {
            if let Some(img) = choice.asset_id.and_then(|id| self.images.image(id)) {
                let alt = if img.alt.trim().is_empty() { "Scene break ornament".to_string() } else { img.alt.trim().to_string() };
                let drawing = self.drawing(choice.asset_id.unwrap(), &img, &alt, ornament_size(own_size, self.book.scene_break_size), (914_400.0, 365_760.0));
                self.body.push_str(&para(PPr { style: Some("SceneBreak"), jc: Some("center"), ..Default::default() }, &format!("<w:r>{drawing}</w:r>")));
                return;
            }
        }
        let custom = self.book.style.as_ref().map(|s| s.scene_break_glyph.as_str()).filter(|g| !g.is_empty());
        let glyph = if choice.style == "fleuron" { FLEURON } else { custom.unwrap_or(STARS) };
        self.body.push_str(&para(PPr { style: Some("SceneBreak"), jc: Some("center"), ..Default::default() }, &run(glyph, Marks::default())));
    }

    fn image(&mut self, n: &Value) {
        let id = n.pointer("/attrs/assetId").and_then(Value::as_str).unwrap_or("").to_string();
        let own_alt = n.pointer("/attrs/alt").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let caption = n.pointer("/attrs/caption").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let img = if id.is_empty() { None } else { self.images.image(&id) };
        match img {
            Some(img) => {
                let alt = if own_alt.is_empty() { img.alt.trim().to_string() } else { own_alt };
                let drawing = self.drawing(&id, &img, &alt, None, (self.max_img_w as f64, self.max_img_h as f64));
                self.body.push_str(&para(
                    PPr { style: Some("BodyText"), jc: Some("center"), keep_next: !caption.is_empty(), ..Default::default() },
                    &format!("<w:r>{drawing}</w:r>"),
                ));
            }
            None => {
                self.unreadable += 1;
                let text = if own_alt.is_empty() { "[Image unavailable]".to_string() } else { format!("[Image unavailable: {own_alt}]") };
                self.body.push_str(&para(PPr { style: Some("BodyText"), jc: Some("center"), ..Default::default() }, &run(&text, Marks { italic: true, ..Default::default() })));
            }
        }
        if !caption.is_empty() {
            self.body.push_str(&para(PPr { style: Some("Caption"), jc: Some("center"), ..Default::default() }, &run(&caption, Marks::default())));
        }
    }

    /// An inline picture scaled to fit `max_w` x `max_h` (EMU), never enlarged.
    /// `size` is only set for scene-break ornaments; `fit` is the box the picture is fitted into when there is no size.
    fn drawing(&mut self, asset_id: &str, img: &Rc<ImageData>, alt: &str, size: Option<u32>, fit: (f64, f64)) -> String {
        let (rid, file) = match self.media_rel.get(asset_id) {
            Some(r) => r.clone(),
            None => {
                let n = self.media.len() + 1;
                let name = format!("image{n}.{}", img.ext);
                if img.ext == "webp" {
                    self.webp += 1;
                }
                self.media.push(MediaFile { name: name.clone(), bytes: img.clone() });
                let entry = (image_rid(n), name);
                self.media_rel.insert(asset_id.to_string(), entry.clone());
                entry
            }
        };
        let (w, h) = match (img.width, img.height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => (w as i64 * EMU_PER_PX, h as i64 * EMU_PER_PX),
            _ => (4 * 914_400, 3 * 914_400),
        };
        let (ew, eh) = ornament_extent(size, w as f64, h as f64, self.max_img_w as f64, self.max_img_h as f64, fit);
        let (cx, cy) = ((ew as i64).max(1), (eh as i64).max(1));
        self.next_docpr += 1;
        let id = self.next_docpr;
        let descr = xml_escape(alt);
        format!(
            r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{id}" name="Picture {id}" descr="{descr}"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect="1"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="{file}" descr="{descr}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>"#
        )
    }

    fn title_page(&mut self) {
        let b = self.book;
        self.body.push_str(&para(PPr { style: Some("BookTitle"), ..Default::default() }, &run(&b.title, Marks::default())));
        if let Some(s) = b.subtitle.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            self.body.push_str(&para(PPr { style: Some("BookSubtitle"), ..Default::default() }, &run(s, Marks::default())));
        }
        if let Some(a) = b.author.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            self.body.push_str(&para(PPr { style: Some("BookAuthor"), ..Default::default() }, &run(a, Marks::default())));
        }
    }

    /// One front or back matter page. The first paragraph starts a new page; headed pages use a non-chapter style.
    fn matter_page(&mut self, m: &MatterPage) {
        let mut first = true;
        if let Some(h) = m.heading {
            self.body.push_str(&para(PPr { style: Some("MatterHeading"), ..Default::default() }, &run(h, Marks::default())));
            first = false;
        }
        for text in &m.paragraphs {
            let (style, before) = match m.kind {
                MatterKind::Copyright => ("MatterSmall", None),
                MatterKind::Dedication => ("MatterCentered", if first { Some(2880) } else { None }),
                MatterKind::Epigraph => ("MatterCentered", if first { Some(2400) } else { None }),
                _ => ("MatterBody", None),
            };
            self.body.push_str(&para(PPr { style: Some(style), page_break: first && m.heading.is_none(), before, ..Default::default() }, &run(text, Marks::default())));
            first = false;
        }
    }

    /// A TOC field whose cached result is only a placeholder: cached entries such as "Chapter 1. X"
    /// would be read back as chapter headings. Word fills the field in on open (see `updateFields`).
    fn toc(&mut self) {
        self.body.push_str(&para(PPr { style: Some("TOCHeading"), ..Default::default() }, &run("Contents", Marks::default())));
        self.body.push_str(
            r#"<w:p><w:pPr><w:pStyle w:val="TOC1"/></w:pPr><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> TOC \o "1-1" \h \z \u </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>Right-click here and choose Update Field to build the table of contents.</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        );
    }

    fn chapter(&mut self, c: &ExportChapter) {
        let text = match &self.book.style {
            Some(s) => style::chapter_heading(&c.kind, c.number_label.as_deref(), &c.title, s.number_format, s.show_chapter_title),
            None => chapter_heading(c),
        };
        let heading = run(&text, Marks::default());
        let notes_text = if self.opts.notes == "comments" { extract_plain_text(&c.notes) } else { String::new() };
        let paras: Vec<&str> = notes_text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if paras.is_empty() {
            self.body.push_str(&para(PPr { style: Some("Heading1"), ..Default::default() }, &heading));
        } else {
            let id = self.comments.len();
            let mut x = format!(r#"<w:comment w:id="{id}" w:author="Author notes" w:date="{}" w:initials="AN">"#, chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ"));
            for (i, p) in paras.iter().enumerate() {
                let anno = if i == 0 { r#"<w:r><w:rPr><w:rStyle w:val="CommentReference"/></w:rPr><w:annotationRef/></w:r>"# } else { "" };
                x.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="CommentText"/></w:pPr>{anno}{}</w:p>"#, run(p, Marks::default())));
            }
            x.push_str("</w:comment>");
            self.comments.push(x);
            self.body.push_str(&para(
                PPr { style: Some("Heading1"), ..Default::default() },
                &format!(
                    r#"<w:commentRangeStart w:id="{id}"/>{heading}<w:commentRangeEnd w:id="{id}"/><w:r><w:rPr><w:rStyle w:val="CommentReference"/></w:rPr><w:commentReference w:id="{id}"/></w:r>"#
                ),
            ));
        }
        let content = &c.content;
        self.blocks(Self::children(content), Ctx::default());
    }
}

/// 'default' resolves to the book's setting; an 'asset' ornament without a usable asset falls back to '* * *'.
/// Shared by the DOCX and ODT exporters.
pub(super) fn effective_scene_break(book: &ExportBook, style: &str, asset: Option<&str>) -> (String, Option<String>) {
    let own = style != "default" && !style.is_empty();
    let (s, a) = if own { (style, asset) } else { (book.scene_break_style.as_str(), book.scene_break_asset.as_deref()) };
    match s {
        "fleuron" => ("fleuron".into(), None),
        "asset" => match a.filter(|a| !a.is_empty()) {
            Some(a) => ("asset".into(), Some(a.to_string())),
            None => ("***".into(), None),
        },
        _ => ("***".into(), None),
    }
}

/// What `build` returns: the file plus anything worth telling the author.
pub struct Built {
    pub bytes: Vec<u8>,
    pub warnings: Vec<String>,
}

pub fn build(book: &ExportBook, chapters: &[ExportChapter], opts: &ExportOptions, images: &mut dyn ImageSource) -> DbResult<Built> {
    let resolved = book.style.as_ref();
    let layout: Layout = match resolved {
        Some(s) => styles::layout_from_style(s),
        None => styles::layout(&opts.layout)?,
    };
    let (pg_w, pg_h, mar_top, mar_bottom, mar_inner, mar_outer, mirror) = styles::page_geometry(resolved);
    let (max_img_w, max_img_h) = match resolved {
        Some(s) => (style::mm_to_emu(s.text_width_mm()), style::mm_to_emu(s.text_height_mm()) - 91_440),
        None => (styles::TEXT_WIDTH_EMU, styles::MAX_IMAGE_HEIGHT_EMU),
    };
    // With the book layout the style decides the title page; otherwise the export form does.
    let title_page = resolved.map(|s| s.title_page).unwrap_or(opts.title_page);
    let mut b = Builder {
        opts, book, images, body: String::new(), media: vec![], media_rel: HashMap::new(), next_docpr: 0,
        ordered: vec![], next_num: 1, used_lists: false, comments: vec![], pending_num: None, warnings: vec![], webp: 0, unreadable: 0,
        max_img_w, max_img_h,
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
        b.warnings.push(format!("{} WebP image(s) were embedded as WebP; older versions of Word may not display them.", b.webp));
    }
    if b.unreadable > 0 {
        b.warnings.push(format!("{} image(s) could not be read from the app folder and were replaced by a placeholder line.", b.unreadable));
    }

    let has_comments = !b.comments.is_empty();
    let title_pg = if title_page { "<w:titlePg/>" } else { "" };
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{w}" xmlns:r="{r}" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><w:body>{body}<w:sectPr><w:footerReference w:type="default" r:id="rId4"/><w:pgSz w:w="{pw}" w:h="{ph}"/><w:pgMar w:top="{mt}" w:right="{mo}" w:bottom="{mb}" w:left="{mi}" w:header="{hf}" w:footer="{hf}" w:gutter="0"/>{title_pg}</w:sectPr></w:body></w:document>"#,
        w = styles::NS_W, r = styles::NS_R, body = b.body, pw = pg_w, ph = pg_h, mt = mar_top, mb = mar_bottom, mi = mar_inner, mo = mar_outer, hf = 720.min(mar_top / 2).min(mar_bottom / 2),
    );

    let rels_ns = "http://schemas.openxmlformats.org/package/2006/relationships";
    let rt = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let mut doc_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{rels_ns}"><Relationship Id="rId1" Type="{rt}/styles" Target="styles.xml"/><Relationship Id="rId2" Type="{rt}/settings" Target="settings.xml"/><Relationship Id="rId4" Type="{rt}/footer" Target="footer1.xml"/>"#
    );
    if b.used_lists {
        doc_rels.push_str(&format!(r#"<Relationship Id="rId3" Type="{rt}/numbering" Target="numbering.xml"/>"#));
    }
    if has_comments {
        doc_rels.push_str(&format!(r#"<Relationship Id="rId5" Type="{rt}/comments" Target="comments.xml"/>"#));
    }
    for (i, m) in b.media.iter().enumerate() {
        doc_rels.push_str(&format!(r#"<Relationship Id="{}" Type="{rt}/image" Target="media/{}"/>"#, image_rid(i + 1), m.name));
    }
    doc_rels.push_str("</Relationships>");

    let wml = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let mut ct = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpg" ContentType="image/jpeg"/><Default Extension="gif" ContentType="image/gif"/><Default Extension="webp" ContentType="image/webp"/><Override PartName="/word/document.xml" ContentType="{wml}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="{wml}.styles+xml"/><Override PartName="/word/settings.xml" ContentType="{wml}.settings+xml"/><Override PartName="/word/footer1.xml" ContentType="{wml}.footer+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#
    );
    if b.used_lists {
        ct.push_str(&format!(r#"<Override PartName="/word/numbering.xml" ContentType="{wml}.numbering+xml"/>"#));
    }
    if has_comments {
        ct.push_str(&format!(r#"<Override PartName="/word/comments.xml" ContentType="{wml}.comments+xml"/>"#));
    }
    ct.push_str("</Types>");

    let root_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{rels_ns}"><Relationship Id="rId1" Type="{rt}/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
    );
    let core = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>{}</dc:title><dc:creator>{}</dc:creator><dcterms:created xsi:type="dcterms:W3CDTF">{}</dcterms:created></cp:coreProperties>"#,
        xml_escape(&book.title),
        xml_escape(book.author.as_deref().unwrap_or("")),
        chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ"),
    );

    let zerr = |e: zip::result::ZipError| DbError::Invalid(format!("Could not build the .docx: {e}"));
    let ioerr = |e: std::io::Error| DbError::Invalid(format!("Could not build the .docx: {e}"));
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let deflate = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let mut put = |name: &str, data: &[u8], o: zip::write::SimpleFileOptions| -> DbResult<()> {
            z.start_file(name, o).map_err(zerr)?;
            z.write_all(data).map_err(ioerr)
        };
        put("[Content_Types].xml", ct.as_bytes(), deflate)?;
        put("_rels/.rels", root_rels.as_bytes(), deflate)?;
        put("docProps/core.xml", core.as_bytes(), deflate)?;
        put("word/document.xml", document.as_bytes(), deflate)?;
        put("word/_rels/document.xml.rels", doc_rels.as_bytes(), deflate)?;
        put("word/styles.xml", styles::styles_xml(&layout, &book.language).as_bytes(), deflate)?;
        put("word/settings.xml", styles::settings_xml(opts.toc, mirror).as_bytes(), deflate)?;
        put("word/footer1.xml", styles::footer_xml().as_bytes(), deflate)?;
        if b.used_lists {
            put("word/numbering.xml", styles::numbering_xml(&b.ordered).as_bytes(), deflate)?;
        }
        if has_comments {
            let x = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:comments xmlns:w="{}">{}</w:comments>"#, styles::NS_W, b.comments.concat());
            put("word/comments.xml", x.as_bytes(), deflate)?;
        }
        for m in &b.media {
            put(&format!("word/media/{}", m.name), &m.bytes.bytes, stored)?;
        }
        z.finish().map_err(zerr)?;
    }
    Ok(Built { bytes: buf.into_inner(), warnings: b.warnings })
}
