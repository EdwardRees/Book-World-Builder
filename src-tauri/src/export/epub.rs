//! TipTap JSON -> EPUB 3 (reflowable), written by hand and zipped with the `zip` crate.
//!
//! One pure builder produces a `Package` (pages as XHTML fragments, a stylesheet, image files); `build` zips it
//! into an .epub and `preview` hands the same pages and stylesheet to the in-app e-reader. The book style is
//! honoured where it means something for reflowable text: font family, line height, paragraph style, scene-break
//! glyph, chapter heading format, title page and front/back matter order. Trim size and margins are ignored.

use super::docx::xml_escape;
use super::style::{self, MatterKind, MatterPage, ParagraphStyle, ResolvedStyle, INDENT_EM, PARAGRAPH_GAP_EM};
use super::{ornament_size, ExportBook, ExportChapter, ImageData, ImageSource};
use crate::commands::chapters::extract_plain_text;
use crate::db::{DbError, DbResult};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
use std::rc::Rc;

const FLEURON: &str = "❦";
const STARS: &str = "* * *";
const NS_XHTML: &str = "http://www.w3.org/1999/xhtml";
const NS_OPS: &str = "http://www.idpf.org/2007/ops";

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PageKind {
    /// The cover image page (EPUB and its preview only; the print document leaves it out).
    Cover,
    Title,
    Matter,
    Chapter,
}

#[derive(Debug, Clone)]
pub(super) struct Page {
    pub(super) id: String,
    pub(super) file: String,
    pub(super) kind: PageKind,
    pub(super) title: String,
    /// Listed in the table of contents.
    pub(super) toc: bool,
    /// The `<section>` markup; images point at `../images/<file>`.
    pub(super) body: String,
}

pub(super) struct ImageFile {
    name: String,
    data: Rc<ImageData>,
}

pub(super) struct Package {
    pub(super) pages: Vec<Page>,
    images: Vec<ImageFile>,
    /// File name (in `images`) of the cover image, when the book has a readable one.
    cover_image: Option<String>,
    pub(super) css: String,
    pub(super) warnings: Vec<String>,
}

impl Package {
    /// A page's markup with its `../images/<file>` references replaced by `data:` URLs, so it needs no other files.
    pub(super) fn inline_images(&self, body: &str) -> String {
        use base64::Engine;
        let mut html = body.to_string();
        for i in &self.images {
            let uri = format!("data:{};base64,{}", mime_of(i.data.ext), base64::engine::general_purpose::STANDARD.encode(&i.data.bytes));
            html = html.replace(&format!("src=\"../images/{}\"", i.name), &format!("src=\"{uri}\""));
        }
        html
    }
}

/// What the e-reader preview shows: the pages in reading order and the stylesheet they share.
#[derive(Debug, Serialize, Clone)]
pub struct Preview {
    pub css: String,
    pub pages: Vec<PreviewPage>,
}

#[derive(Debug, Serialize, Clone)]
pub struct PreviewPage {
    pub id: String,
    pub kind: PageKind,
    pub title: String,
    /// An HTML fragment. Images are `data:` URLs, so it needs no other files.
    pub html: String,
}

pub struct Built {
    pub bytes: Vec<u8>,
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------- inline and block rendering

#[derive(Default, Clone, Copy)]
struct Marks {
    bold: bool,
    italic: bool,
    underline: bool,
    small_caps: bool,
    strike: bool,
    code: bool,
}

fn marks_of(node: &Value) -> Marks {
    let mut m = Marks::default();
    for mark in node.get("marks").and_then(Value::as_array).into_iter().flatten() {
        match mark.get("type").and_then(Value::as_str) {
            Some("bold") => m.bold = true,
            Some("italic") => m.italic = true,
            Some("underline") => m.underline = true,
            Some("smallCaps") => m.small_caps = true,
            Some("strike") => m.strike = true,
            Some("code") => m.code = true,
            _ => {} // links, mentions, highlights: text only
        }
    }
    m
}

/// Escaped text with line feeds as `<br/>` (control characters XML cannot carry are dropped).
fn text_xml(t: &str) -> String {
    xml_escape(&t.replace("\r\n", "\n").replace('\r', "\n")).replace('\n', "<br/>")
}

fn styled(t: &str, m: Marks) -> String {
    let mut s = text_xml(t);
    if s.is_empty() {
        return s;
    }
    let wraps: [(bool, &str, &str); 6] = [
        (m.code, "<code>", "</code>"),
        (m.bold, "<strong>", "</strong>"),
        (m.italic, "<em>", "</em>"),
        (m.underline, "<span class=\"u\">", "</span>"),
        (m.small_caps, "<span class=\"sc\">", "</span>"),
        (m.strike, "<s>", "</s>"),
    ];
    for (on, open, close) in wraps {
        if on {
            s = format!("{open}{s}{close}");
        }
    }
    s
}

fn children(n: &Value) -> &[Value] {
    n.get("content").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn inline(nodes: &[Value]) -> String {
    let mut out = String::new();
    for n in nodes {
        match n.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(t) = n.get("text").and_then(Value::as_str) {
                    out.push_str(&styled(t, marks_of(n)));
                }
            }
            Some("hardBreak") => out.push_str("<br/>"),
            _ => out.push_str(&inline(children(n))),
        }
    }
    out
}

fn mime_of(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

struct Renderer<'a> {
    book: &'a ExportBook,
    style: &'a ResolvedStyle,
    images: &'a mut dyn ImageSource,
    media: Vec<ImageFile>,
    /// asset id -> file name
    media_name: HashMap<String, String>,
    webp: usize,
    unreadable: usize,
    /// How many containers (quote, letter, list) the current block sits in; 0 = top level of the chapter.
    depth: u32,
}

/// ` style="..."` for a paragraph format, or nothing when no field is set. The CSS is built from numbers and the
/// alignment whitelist only (`style::para_css`), so it needs no escaping.
fn style_attr(f: &crate::import::ParaFormat) -> String {
    let css = style::para_css(f);
    if css.is_empty() { css } else { format!(" style=\"{css}\"") }
}

impl Renderer<'_> {
    /// `blocks` one container deeper.
    fn nested(&mut self, nodes: &[Value], out: &mut String) {
        self.depth += 1;
        self.blocks(nodes, out);
        self.depth -= 1;
    }

    fn blocks(&mut self, nodes: &[Value], out: &mut String) {
        for n in nodes {
            self.block(n, out);
        }
    }

    fn para(&self, n: &Value, out: &mut String) {
        let c = inline(children(n));
        if !c.is_empty() {
            // The book default is for top-level body paragraphs only, as in the editor.
            let default = if self.depth == 0 { self.book.para_default.as_ref() } else { None };
            out.push_str(&format!("<p{}>{c}</p>", style_attr(&style::para_format(n, default))));
        }
    }

    fn block(&mut self, n: &Value, out: &mut String) {
        match n.get("type").and_then(Value::as_str) {
            Some("paragraph") => self.para(n, out),
            Some("heading") => {
                // The chapter title owns h1; headings inside a chapter start at h2.
                let tag = if n.pointer("/attrs/level").and_then(Value::as_u64).unwrap_or(2) >= 3 { "h3" } else { "h2" };
                let c = inline(children(n));
                if !c.is_empty() {
                    out.push_str(&format!("<{tag}{}>{c}</{tag}>", style_attr(&style::para_format(n, None))));
                }
            }
            Some("blockquote") => {
                out.push_str("<blockquote>");
                self.nested(children(n), out);
                out.push_str("</blockquote>");
            }
            Some("letter") => {
                out.push_str("<div class=\"letter\">");
                self.nested(children(n), out);
                out.push_str("</div>");
            }
            Some("textThread") => self.text_thread(n, out),
            Some("bulletList") => self.list(n, "ul", "", out),
            Some("orderedList") => {
                let start = n.pointer("/attrs/start").and_then(Value::as_i64).filter(|s| *s >= 0 && *s != 1);
                let attr = start.map(|s| format!(" start=\"{s}\"")).unwrap_or_default();
                self.list(n, "ol", &attr, out);
            }
            Some("codeBlock") => {
                let t: String = children(n).iter().filter_map(|c| c.get("text").and_then(Value::as_str)).collect();
                out.push_str(&format!("<pre><code>{}</code></pre>", xml_escape(&t.replace("\r\n", "\n").replace('\r', "\n"))));
            }
            Some("horizontalRule") => self.scene_break("default", None, None, out),
            Some("sceneBreak") => {
                let style = n.pointer("/attrs/style").and_then(Value::as_str).unwrap_or("default").to_string();
                let asset = n.pointer("/attrs/assetId").and_then(Value::as_str).map(str::to_string);
                let size = n.pointer("/attrs/size");
                self.scene_break(&style, asset.as_deref(), size, out);
            }
            Some("image") => self.image(n, out),
            Some(_) | None => {
                let kids = children(n);
                if kids.is_empty() {
                    return;
                }
                if kids.iter().all(|k| matches!(k.get("type").and_then(Value::as_str), Some("text") | Some("hardBreak"))) {
                    self.para(n, out);
                } else {
                    self.blocks(kids, out);
                }
            }
        }
    }

    /// One paragraph per message: the sender in a span, then the body. `msg-right` marks the other side.
    fn text_thread(&mut self, n: &Value, out: &mut String) {
        let mut msgs = String::new();
        for msg in children(n) {
            let parts = children(msg);
            let sender = parts.first().map(extract_plain_text).unwrap_or_default().trim().to_string();
            let body = parts.get(1).map(|b| inline(children(b))).unwrap_or_default();
            if sender.is_empty() && body.is_empty() {
                continue;
            }
            let side = if msg.pointer("/attrs/side").and_then(Value::as_str) == Some("right") { "msg msg-right" } else { "msg msg-left" };
            let who = if sender.is_empty() { String::new() } else { format!("<span class=\"sender\">{}</span> ", xml_escape(&sender)) };
            msgs.push_str(&format!("<p class=\"{side}\">{who}{body}</p>"));
        }
        if !msgs.is_empty() {
            out.push_str(&format!("<div class=\"thread\">{msgs}</div>"));
        }
    }

    fn list(&mut self, n: &Value, tag: &str, attr: &str, out: &mut String) {
        out.push_str(&format!("<{tag}{attr}>"));
        for item in children(n) {
            out.push_str("<li>");
            let kids = children(item);
            if kids.iter().any(|k| k.get("type").is_some()) {
                self.nested(kids, out);
            }
            out.push_str("</li>");
        }
        out.push_str(&format!("</{tag}>"));
    }

    /// 'default' resolves to the book's setting; an 'asset' ornament without a usable asset falls back to the glyph.
    fn effective(&self, style: &str, asset: Option<&str>) -> (&'static str, Option<String>) {
        let own = style != "default" && !style.is_empty();
        let (s, a) = if own { (style, asset) } else { (self.book.scene_break_style.as_str(), self.book.scene_break_asset.as_deref()) };
        match s {
            "fleuron" => ("fleuron", None),
            "asset" => match a.filter(|a| !a.is_empty()) {
                Some(a) => ("asset", Some(a.to_string())),
                None => ("***", None),
            },
            _ => ("***", None),
        }
    }

    fn scene_break(&mut self, style: &str, asset: Option<&str>, own_size: Option<&Value>, out: &mut String) {
        let (s, a) = self.effective(style, asset);
        if s == "asset" {
            if let Some(id) = a {
                if let Some(img) = self.images.image(&id) {
                    let alt = if img.alt.trim().is_empty() { "Scene break ornament".to_string() } else { img.alt.trim().to_string() };
                    let file = self.register(&id, &img);
                    // With a size the width is that percent of the text column. The cap on the height is a third of the
                    // screen/page (33.3vh: an EPUB has no fixed text height), expressed as a max-width of 33.3vh times the
                    // picture's proportions so the picture never distorts; `max-height: none` lifts the 2.5em default.
                    // An `em` declaration comes first for readers that do not understand `vh` (12em tall, by the same
                    // proportions); readers that do use the later one. (`max-width: 100%` would not cap the height.)
                    let style_attr = match ornament_size(own_size, self.book.scene_break_size) {
                        Some(p) => {
                            let aspect = match (img.width, img.height) {
                                (Some(w), Some(h)) if w > 0 && h > 0 => w as f64 / h as f64,
                                _ => 1.0,
                            };
                            format!(" style=\"width:{p}%;max-width:{:.1}em;max-width:{:.1}vh;max-height:none\"", 12.0 * aspect, 100.0 / 3.0 * aspect)
                        }
                        None => String::new(),
                    };
                    out.push_str(&format!("<p class=\"break\"><img class=\"ornament\" src=\"../images/{file}\" alt=\"{}\"{style_attr}/></p>", xml_escape(&alt)));
                    return;
                }
            }
        }
        let glyph = if s == "fleuron" {
            FLEURON
        } else if self.style.scene_break_glyph.is_empty() {
            STARS
        } else {
            self.style.scene_break_glyph.as_str()
        };
        out.push_str(&format!("<p class=\"break\">{}</p>", xml_escape(glyph)));
    }

    fn register(&mut self, asset_id: &str, img: &Rc<ImageData>) -> String {
        if let Some(n) = self.media_name.get(asset_id) {
            return n.clone();
        }
        let name = format!("image{}.{}", self.media.len() + 1, img.ext);
        if img.ext == "webp" {
            self.webp += 1;
        }
        self.media.push(ImageFile { name: name.clone(), data: img.clone() });
        self.media_name.insert(asset_id.to_string(), name.clone());
        name
    }

    fn image(&mut self, n: &Value, out: &mut String) {
        let id = n.pointer("/attrs/assetId").and_then(Value::as_str).unwrap_or("").to_string();
        let own_alt = n.pointer("/attrs/alt").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let caption = n.pointer("/attrs/caption").and_then(Value::as_str).unwrap_or("").trim().to_string();
        match if id.is_empty() { None } else { self.images.image(&id) } {
            Some(img) => {
                let alt = if own_alt.is_empty() { img.alt.trim().to_string() } else { own_alt };
                let file = self.register(&id, &img);
                let cap = if caption.is_empty() { String::new() } else { format!("<figcaption>{}</figcaption>", text_xml(&caption)) };
                out.push_str(&format!("<figure class=\"image\"><img src=\"../images/{file}\" alt=\"{}\"/>{cap}</figure>", xml_escape(&alt)));
            }
            None => {
                self.unreadable += 1;
                let t = if own_alt.is_empty() { "[Image unavailable]".to_string() } else { format!("[Image unavailable: {own_alt}]") };
                out.push_str(&format!("<p class=\"missing\"><em>{}</em></p>", xml_escape(&t)));
            }
        }
    }

    fn chapter(&mut self, c: &ExportChapter) -> (String, String) {
        let title = style::chapter_heading(&c.kind, c.number_label.as_deref(), &c.title, self.style.number_format, self.style.show_chapter_title);
        let mut body = String::new();
        self.blocks(children(&c.content), &mut body);
        let section = format!("<section epub:type=\"chapter\" class=\"chapter\"><h1>{}</h1>{body}</section>", xml_escape(&title));
        (title, section)
    }
}

fn matter_section(m: &MatterPage) -> (String, String, &'static str) {
    let (class, etype) = match m.kind {
        MatterKind::Copyright => ("copyright", "copyright-page"),
        MatterKind::Dedication => ("dedication", "dedication"),
        MatterKind::Epigraph => ("epigraph", "epigraph"),
        MatterKind::Acknowledgements => ("acknowledgements", "acknowledgments"),
        MatterKind::AboutAuthor => ("about-author", "backmatter"),
    };
    let title = m.heading.map(str::to_string).unwrap_or_else(|| {
        match m.kind {
            MatterKind::Copyright => "Copyright",
            MatterKind::Dedication => "Dedication",
            _ => "Epigraph",
        }
        .to_string()
    });
    let mut s = format!("<section epub:type=\"{etype}\" class=\"matter {class}\">");
    if let Some(h) = m.heading {
        s.push_str(&format!("<h1 class=\"matter-title\">{}</h1>", xml_escape(h)));
    }
    for p in &m.paragraphs {
        s.push_str(&format!("<p>{}</p>", text_xml(p)));
    }
    s.push_str("</section>");
    (title, s, class)
}

fn title_section(book: &ExportBook) -> String {
    let mut s = format!("<section epub:type=\"titlepage\" class=\"titlepage\"><h1 class=\"book-title\">{}</h1>", xml_escape(&book_title(book)));
    if let Some(t) = book.subtitle.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        s.push_str(&format!("<p class=\"book-subtitle\">{}</p>", xml_escape(t)));
    }
    if let Some(a) = book.author.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        s.push_str(&format!("<p class=\"book-author\">{}</p>", xml_escape(a)));
    }
    s.push_str("</section>");
    s
}

// ---------------------------------------------------------------- stylesheet

pub(super) fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The stylesheet from the resolved style: em units, no page geometry beyond a small side margin. The font stack
/// comes from the whitelist in `book_styles::FONTS`, so it is safe to embed.
pub fn stylesheet(s: &ResolvedStyle) -> String {
    let (indent, gap) = match s.paragraph {
        ParagraphStyle::Indent => (INDENT_EM, 0.0),
        ParagraphStyle::Spaced => (0.0, PARAGRAPH_GAP_EM),
    };
    // 1 em is the font size in points, so millimetres become ems through points (1 mm = 2.8346 pt).
    let drop_em = if s.font_size_pt > 0.0 { s.chapter_drop_mm * 2.8346 / s.font_size_pt } else { 0.0 };
    let mut c = String::new();
    c.push_str(&format!("body {{ font-family: {}; line-height: {}; margin: 0 5%; }}\n", s.font_css, num(s.line_height)));
    c.push_str(&format!("p {{ margin: 0 0 {}em; text-indent: {}em; }}\n", num(gap), num(indent)));
    if indent > 0.0 {
        c.push_str("h1 + p, h2 + p, h3 + p, p.break + p, blockquote > p:first-child { text-indent: 0; }\n");
    }
    c.push_str(&format!("h1 {{ font-size: 1.6em; line-height: 1.2; text-align: center; margin: {}em 0 1.5em; page-break-after: avoid; break-after: avoid; }}\n", num(drop_em.max(0.0) + 1.0)));
    c.push_str("h2 { font-size: 1.3em; line-height: 1.2; margin: 1.5em 0 0.8em; page-break-after: avoid; break-after: avoid; }\n");
    c.push_str("h3 { font-size: 1.1em; line-height: 1.2; margin: 1.2em 0 0.6em; page-break-after: avoid; break-after: avoid; }\n");
    c.push_str("p.break { text-align: center; text-indent: 0; margin: 1.2em 0; }\n");
    c.push_str("img { max-width: 100%; height: auto; }\n");
    c.push_str("img.ornament { max-height: 2.5em; }\n");
    c.push_str("figure.image { margin: 1em 0; text-align: center; }\n");
    c.push_str("figcaption { font-size: 0.85em; margin-top: 0.3em; text-indent: 0; }\n");
    c.push_str("blockquote { margin: 1em 1.5em; }\n");
    c.push_str("ul, ol { margin: 0.8em 0; padding-left: 2em; }\n");
    c.push_str("li > p { text-indent: 0; margin-bottom: 0.3em; }\n");
    c.push_str("pre { font-size: 0.85em; white-space: pre-wrap; margin: 1em 0; }\n");
    c.push_str("code { font-family: 'Courier New', Courier, monospace; }\n");
    c.push_str("span.u { text-decoration: underline; }\n");
    c.push_str("span.sc { font-variant: small-caps; }\n");
    c.push_str("div.letter { margin: 1.2em 1.5em; padding-left: 1em; border-left: 2px solid #999; font-style: italic; }\n");
    c.push_str("div.letter p { text-indent: 0; margin-bottom: 0.6em; }\n");
    c.push_str("div.thread { margin: 1.2em 0; font-family: sans-serif; font-size: 0.95em; }\n");
    c.push_str("div.thread p.msg { text-indent: 0; margin: 0 0 0.4em; padding: 0.3em 0.7em; border-radius: 0.8em; background: #e6e6e6; color: #111; max-width: 80%; }\n");
    c.push_str("div.thread p.msg-left { margin-right: auto; }\n");
    c.push_str("div.thread p.msg-right { margin-left: auto; text-align: right; background: #cfe3ff; }\n");
    c.push_str("span.sender { font-weight: bold; }\n");
    c.push_str("section.cover { text-align: center; margin: 0; }\n");
    c.push_str("section.cover img { max-width: 100%; max-height: 95vh; height: auto; }\n");
    c.push_str("section.titlepage { text-align: center; margin-top: 25%; }\n");
    c.push_str("h1.book-title { font-size: 2.2em; margin: 0 0 0.5em; }\n");
    c.push_str("p.book-subtitle { font-size: 1.2em; font-style: italic; text-indent: 0; margin-bottom: 2em; }\n");
    c.push_str("p.book-author { font-size: 1.3em; text-indent: 0; }\n");
    c.push_str("section.matter p { text-indent: 0; }\n");
    c.push_str("section.copyright { font-size: 0.8em; margin-top: 3em; }\n");
    c.push_str("section.dedication, section.epigraph { text-align: center; font-style: italic; margin-top: 25%; }\n");
    c.push_str("h1.matter-title { margin-top: 1em; }\n");
    c
}

// ---------------------------------------------------------------- package assembly

/// A BCP 47-ish tag, or "en".
pub(super) fn language(l: &str) -> String {
    let l = l.trim();
    let ok = !l.is_empty() && l.len() <= 35 && l.split('-').all(|p| !p.is_empty() && p.len() <= 8 && p.chars().all(|c| c.is_ascii_alphanumeric())) && l.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
    if ok { l.to_string() } else { "en".to_string() }
}

/// The book title for metadata; an empty `dc:title` is invalid.
pub(super) fn book_title(book: &ExportBook) -> String {
    let t = book.title.trim();
    if t.is_empty() { "Untitled".to_string() } else { t.to_string() }
}

pub(super) fn assemble(book: &ExportBook, chapters: &[ExportChapter], images: &mut dyn ImageSource) -> DbResult<Package> {
    let fallback = style::resolve(&Default::default());
    let rs: &ResolvedStyle = book.style.as_ref().unwrap_or(&fallback);
    let mut r = Renderer { book, style: rs, images, media: vec![], media_name: HashMap::new(), webp: 0, unreadable: 0, depth: 0 };
    let mut pages: Vec<Page> = vec![];
    let push = |pages: &mut Vec<Page>, prefix: &str, kind: PageKind, title: String, toc: bool, body: String| {
        let n = pages.len() + 1;
        pages.push(Page { id: format!("{prefix}{n:03}"), file: format!("text/{prefix}{n:03}.xhtml"), kind, title, toc, body });
    };
    if rs.title_page {
        push(&mut pages, "title", PageKind::Title, "Title Page".into(), false, title_section(book));
    }
    for m in &rs.front {
        let (title, body, _) = matter_section(m);
        push(&mut pages, "front", PageKind::Matter, title, false, body);
    }
    for c in chapters {
        let (title, body) = r.chapter(c);
        push(&mut pages, "chapter", PageKind::Chapter, title, true, body);
    }
    for m in &rs.back {
        let (title, body, _) = matter_section(m);
        push(&mut pages, "back", PageKind::Matter, title, true, body);
    }
    if pages.is_empty() {
        // An EPUB needs at least one content document.
        push(&mut pages, "title", PageKind::Title, "Title Page".into(), true, title_section(book));
    }
    if !pages.iter().any(|p| p.toc) {
        pages[0].toc = true; // the table of contents list may not be empty
    }
    let mut warnings = vec![];
    let mut cover_image = None;
    if let Some(id) = book.cover_asset.as_deref() {
        match r.images.image(id) {
            Some(img) => {
                let mut alt = img.alt.trim().to_string();
                if alt.is_empty() {
                    alt = format!("Cover of {}", book_title(book));
                    warnings.push("The cover image has no alt text, so its description is \"Cover of <title>\". Add alt text to the cover on the Home page.".to_string());
                }
                let file = r.register(id, &img);
                let body = format!("<section epub:type=\"cover\" class=\"cover\"><img src=\"../images/{file}\" alt=\"{}\"/></section>", xml_escape(&alt));
                pages.insert(0, Page { id: "cover".into(), file: "text/cover.xhtml".into(), kind: PageKind::Cover, title: "Cover".into(), toc: false, body });
                cover_image = Some(file);
            }
            None => warnings.push("The cover image could not be read from the app folder, so the book has no cover.".to_string()),
        }
    }
    if r.webp > 0 {
        warnings.push(format!("{} WebP image(s) were included; some older e-readers cannot display WebP.", r.webp));
    }
    if r.unreadable > 0 {
        warnings.push(format!("{} image(s) could not be read from the app folder and were replaced by a placeholder line.", r.unreadable));
    }
    Ok(Package { pages, images: r.media, cover_image, css: stylesheet(rs), warnings })
}

fn xhtml_doc(lang: &str, title: &str, body: &str) -> String {
    let title = if title.trim().is_empty() { "Untitled" } else { title };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"{NS_XHTML}\" xmlns:epub=\"{NS_OPS}\" lang=\"{l}\" xml:lang=\"{l}\">\n<head><meta charset=\"utf-8\"/><title>{t}</title><link rel=\"stylesheet\" type=\"text/css\" href=\"../styles/style.css\"/></head>\n<body>{body}</body>\n</html>\n",
        l = xml_escape(lang),
        t = xml_escape(title)
    )
}

fn nav_xhtml(lang: &str, book_title: &str, pkg: &Package) -> String {
    let mut items = String::new();
    for p in pkg.pages.iter().filter(|p| p.toc) {
        items.push_str(&format!("<li><a href=\"{}\">{}</a></li>", p.file, xml_escape(&p.title)));
    }
    // Landmarks may only point at spine documents (nav.xhtml is not one) and the list may not be empty.
    let mut marks = String::new();
    if let Some(c) = pkg.pages.iter().find(|p| p.kind == PageKind::Cover) {
        marks.push_str(&format!("<li><a epub:type=\"cover\" href=\"{}\">Cover</a></li>", c.file));
    }
    if let Some(c) = pkg.pages.iter().find(|p| p.kind == PageKind::Chapter) {
        marks.push_str(&format!("<li><a epub:type=\"bodymatter\" href=\"{}\">Start of the book</a></li>", c.file));
    }
    let land = if marks.is_empty() {
        String::new()
    } else {
        format!("<nav epub:type=\"landmarks\" id=\"landmarks\" hidden=\"hidden\"><h2>Guide</h2><ol>{marks}</ol></nav>")
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"{NS_XHTML}\" xmlns:epub=\"{NS_OPS}\" lang=\"{l}\" xml:lang=\"{l}\">\n<head><meta charset=\"utf-8\"/><title>{t}</title><link rel=\"stylesheet\" type=\"text/css\" href=\"styles/style.css\"/></head>\n<body><nav epub:type=\"toc\" id=\"toc\"><h1>Contents</h1><ol>{items}</ol></nav>{land}</body>\n</html>\n",
        l = xml_escape(lang),
        t = xml_escape(book_title)
    )
}

fn toc_ncx(identifier: &str, book_title: &str, pkg: &Package) -> String {
    let mut points = String::new();
    for (i, p) in pkg.pages.iter().filter(|p| p.toc).enumerate() {
        points.push_str(&format!(
            "<navPoint id=\"np{n}\" playOrder=\"{n}\"><navLabel><text>{}</text></navLabel><content src=\"{}\"/></navPoint>",
            xml_escape(&p.title),
            p.file,
            n = i + 1
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\"><head><meta name=\"dtb:uid\" content=\"{}\"/><meta name=\"dtb:depth\" content=\"1\"/><meta name=\"dtb:totalPageCount\" content=\"0\"/><meta name=\"dtb:maxPageNumber\" content=\"0\"/></head><docTitle><text>{}</text></docTitle><navMap>{points}</navMap></ncx>\n",
        xml_escape(identifier),
        xml_escape(book_title)
    )
}

fn opf(book: &ExportBook, identifier: &str, modified: &str, lang: &str, pkg: &Package) -> String {
    let mut meta = format!("<dc:identifier id=\"bookid\">{}</dc:identifier><dc:title id=\"title\">{}</dc:title>", xml_escape(identifier), xml_escape(&book_title(book)));
    if let Some(s) = book.subtitle.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        meta.push_str(&format!(
            "<dc:title id=\"subtitle\">{}</dc:title><meta refines=\"#title\" property=\"title-type\">main</meta><meta refines=\"#subtitle\" property=\"title-type\">subtitle</meta>",
            xml_escape(s)
        ));
    }
    meta.push_str(&format!("<dc:language>{}</dc:language>", xml_escape(lang)));
    if let Some(a) = book.author.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        meta.push_str(&format!("<dc:creator>{}</dc:creator>", xml_escape(a)));
    }
    meta.push_str(&format!("<meta property=\"dcterms:modified\">{}</meta>", xml_escape(modified)));
    // The cover image's manifest item carries `properties="cover-image"` (EPUB 3); the `cover` meta is the EPUB 2
    // convention that older readers still look for.
    let cover_id = pkg.cover_image.as_ref().and_then(|f| pkg.images.iter().position(|i| &i.name == f)).map(|i| format!("img{}", i + 1));
    if let Some(id) = &cover_id {
        meta.push_str(&format!("<meta name=\"cover\" content=\"{id}\"/>"));
    }

    let mut manifest = String::from(
        "<item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/><item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/><item id=\"css\" href=\"styles/style.css\" media-type=\"text/css\"/>",
    );
    let mut spine = String::new();
    for p in &pkg.pages {
        manifest.push_str(&format!("<item id=\"{}\" href=\"{}\" media-type=\"application/xhtml+xml\"/>", p.id, p.file));
        spine.push_str(&format!("<itemref idref=\"{}\"/>", p.id));
    }
    for (i, img) in pkg.images.iter().enumerate() {
        let props = if cover_id.as_deref() == Some(format!("img{}", i + 1).as_str()) { " properties=\"cover-image\"" } else { "" };
        manifest.push_str(&format!("<item id=\"img{}\" href=\"images/{}\" media-type=\"{}\"{props}/>", i + 1, img.name, mime_of(img.data.ext)));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"bookid\" xml:lang=\"{}\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">{meta}</metadata><manifest>{manifest}</manifest><spine toc=\"ncx\">{spine}</spine></package>\n",
        xml_escape(lang)
    )
}

/// A stable `urn:uuid:` for the book: its own id when that is a UUID, otherwise a hash of it.
pub fn identifier_for(book_id: &str) -> String {
    use sha2::{Digest, Sha256};
    let u = uuid::Uuid::parse_str(book_id).unwrap_or_else(|_| {
        let h = Sha256::digest(book_id.as_bytes());
        let mut b = [0u8; 16];
        b.copy_from_slice(&h[..16]);
        uuid::Builder::from_custom_bytes(b).into_uuid()
    });
    format!("urn:uuid:{u}")
}

/// Builds the .epub. `identifier` is the `urn:uuid:` string, `modified` is `CCYY-MM-DDThh:mm:ssZ` (both passed in
/// so the function stays pure and testable).
pub fn build(book: &ExportBook, chapters: &[ExportChapter], identifier: &str, modified: &str, images: &mut dyn ImageSource) -> DbResult<Built> {
    let pkg = assemble(book, chapters, images)?;
    let lang = language(&book.language);
    let zerr = |e: zip::result::ZipError| DbError::Invalid(format!("Could not build the .epub: {e}"));
    let ioerr = |e: std::io::Error| DbError::Invalid(format!("Could not build the .epub: {e}"));
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let deflate = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let mut put = |name: &str, data: &[u8], o: zip::write::SimpleFileOptions| -> DbResult<()> {
            z.start_file(name, o).map_err(zerr)?;
            z.write_all(data).map_err(ioerr)
        };
        put("mimetype", b"application/epub+zip", stored)?;
        let container = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\"><rootfiles><rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles></container>\n";
        put("META-INF/container.xml", container.as_bytes(), deflate)?;
        put("OEBPS/content.opf", opf(book, identifier, modified, &lang, &pkg).as_bytes(), deflate)?;
        put("OEBPS/nav.xhtml", nav_xhtml(&lang, &book_title(book), &pkg).as_bytes(), deflate)?;
        put("OEBPS/toc.ncx", toc_ncx(identifier, &book_title(book), &pkg).as_bytes(), deflate)?;
        put("OEBPS/styles/style.css", pkg.css.as_bytes(), deflate)?;
        for p in &pkg.pages {
            put(&format!("OEBPS/{}", p.file), xhtml_doc(&lang, &p.title, &p.body).as_bytes(), deflate)?;
        }
        for i in &pkg.images {
            put(&format!("OEBPS/images/{}", i.name), &i.data.bytes, stored)?;
        }
        z.finish().map_err(zerr)?;
    }
    Ok(Built { bytes: buf.into_inner(), warnings: pkg.warnings })
}

/// The same pages and stylesheet as `build`, for the in-app e-reader. Images become `data:` URLs.
pub fn preview(book: &ExportBook, chapters: &[ExportChapter], images: &mut dyn ImageSource) -> DbResult<Preview> {
    let pkg = assemble(book, chapters, images)?;
    let pages = pkg.pages.iter().map(|p| PreviewPage { id: p.id.clone(), kind: p.kind, title: p.title.clone(), html: pkg.inline_images(&p.body) }).collect();
    Ok(Preview { css: pkg.css, pages })
}

#[cfg(test)]
mod tests;
