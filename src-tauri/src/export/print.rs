//! Print document for "Print / Save as PDF": one standalone HTML page styled with CSS paged media, printed from a
//! webview. There is no layout engine here. The chapter markup, images and base stylesheet come from the EPUB
//! assembler (`epub::assemble`); this module adds the page geometry (`@page`, mirrored margins), page breaks,
//! a table of contents without page numbers, and optional running page numbers through `@page` margin boxes.
//!
//! What the webview does with it (page size, `:left`/`:right`, margin boxes, `break-before: right`) differs
//! between WebKit, WebView2 and WebKitGTK; the README lists what was and was not verified.

use super::docx::xml_escape;
use super::epub::{self, num, PageKind};
use super::style::ResolvedStyle;
use super::{ExportBook, ExportChapter, ImageSource};
use crate::db::DbResult;
use serde::{Deserialize, Serialize};

/// Options chosen on the Export page.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct PrintOptions {
    /// `None` prints the whole book; otherwise only these chapters, in book order.
    pub chapter_ids: Option<Vec<String>>,
    /// A table of contents (titles only, with links; page numbers are not possible without a layout engine).
    pub toc: bool,
    /// Running page numbers in the bottom outer corner, through `@page` margin boxes (ignored by engines without them).
    pub page_numbers: bool,
}

impl Default for PrintOptions {
    fn default() -> Self {
        PrintOptions { chapter_ids: None, toc: true, page_numbers: true }
    }
}

/// The print document and the page geometry the preview needs. `html` is complete and standalone (images are
/// `data:` URLs, a CSP forbids scripts and remote loads).
#[derive(Debug, Clone, Serialize)]
pub struct PrintDocument {
    pub title: String,
    pub html: String,
    pub page_w_mm: f64,
    pub page_h_mm: f64,
    pub margin_inner_mm: f64,
    pub margin_outer_mm: f64,
    pub margin_top_mm: f64,
    pub margin_bottom_mm: f64,
    pub chapters: usize,
    pub warnings: Vec<String>,
}

/// `@page` rules. The first page of a book is a right-hand (recto) page; `:left` pages have the outer margin on
/// their left. Margin-box rules are separate so engines that drop them lose nothing else.
pub fn page_css(s: &ResolvedStyle, page_numbers: bool) -> String {
    let mm = |v: f64| format!("{}mm", num(v));
    let mut c = String::new();
    c.push_str(&format!(
        "@page {{ size: {} {}; margin: {} {} {} {}; }}\n",
        mm(s.page_w_mm),
        mm(s.page_h_mm),
        mm(s.margin_top_mm),
        mm(s.margin_outer_mm),
        mm(s.margin_bottom_mm),
        mm(s.margin_inner_mm)
    ));
    c.push_str(&format!("@page :left {{ margin-left: {}; margin-right: {}; }}\n", mm(s.margin_outer_mm), mm(s.margin_inner_mm)));
    c.push_str(&format!("@page :right {{ margin-left: {}; margin-right: {}; }}\n", mm(s.margin_inner_mm), mm(s.margin_outer_mm)));
    if page_numbers {
        let font = "font: 9pt serif;";
        c.push_str(&format!("@page :left {{ @bottom-left {{ content: counter(page); {font} }} }}\n"));
        c.push_str(&format!("@page :right {{ @bottom-right {{ content: counter(page); {font} }} }}\n"));
        // The title page carries no number.
        c.push_str("@page nonumber { @bottom-left { content: none; } @bottom-right { content: none; } }\n");
    }
    c
}

/// The whole print stylesheet: the EPUB stylesheet as a base (same block styles), then page geometry and overrides.
pub fn stylesheet(s: &ResolvedStyle, page_numbers: bool) -> String {
    let mut c = epub::stylesheet(s);
    c.push_str(&page_css(s, page_numbers));
    // Declared twice so an engine without `right` keeps `page`.
    let right = "break-before: page; break-before: right;";
    let top = num(s.text_height_mm() * 0.22);
    c.push_str(&format!("html {{ font-size: {}pt; }}\n", num(s.font_size_pt)));
    c.push_str("body { margin: 0; orphans: 2; widows: 2; }\n");
    c.push_str("a { color: inherit; text-decoration: none; }\n");
    c.push_str("p { orphans: 2; widows: 2; }\n");
    c.push_str("figure, img, p.break { break-inside: avoid; }\n");
    c.push_str("div.pb-title { page: nonumber; }\n");
    c.push_str(&format!("div.pb-title, div.pb-dedication, div.pb-epigraph, div.pb-toc {{ {right} }}\n"));
    c.push_str("div.pb-copyright, div.pb-back { break-before: page; }\n");
    if s.chapter_new_page {
        c.push_str(&format!("div.pb-chapter {{ {right} }}\n"));
    }
    // Percentage margins are relative to the page width in print; use a share of the text height instead.
    c.push_str(&format!(
        "section.titlepage, section.dedication, section.epigraph {{ margin-top: {top}mm; }}\n"
    ));
    c.push_str("section.toc h1 { margin-top: 1em; }\n");
    c.push_str("ol.toc-list { list-style: none; margin: 0; padding: 0; }\n");
    c.push_str("ol.toc-list li { margin: 0 0 0.45em; text-indent: 0; }\n");
    c
}

/// The wrapper class that decides how a page starts, from its id prefix and body.
fn break_class(id: &str, kind: PageKind, body: &str) -> &'static str {
    match kind {
        PageKind::Cover => "pb pb-cover",
        PageKind::Title => "pb pb-title",
        PageKind::Chapter => "pb pb-chapter",
        PageKind::Matter if id.starts_with("back") => "pb pb-back",
        PageKind::Matter if body.contains("class=\"matter copyright\"") => "pb pb-copyright",
        PageKind::Matter if body.contains("class=\"matter dedication\"") => "pb pb-dedication",
        PageKind::Matter => "pb pb-epigraph",
    }
}

fn toc_html(entries: &[(String, String)]) -> String {
    let items: String = entries.iter().map(|(id, t)| format!("<li><a href=\"#{id}\">{}</a></li>", xml_escape(t))).collect();
    format!("<div class=\"pb pb-toc\" id=\"toc\"><section class=\"toc\"><h1>Contents</h1><ol class=\"toc-list\">{items}</ol></section></div>")
}

/// Builds the print document. Pure: the image source is passed in.
pub fn build(book: &ExportBook, chapters: &[ExportChapter], opts: &PrintOptions, images: &mut dyn ImageSource) -> DbResult<PrintDocument> {
    let fallback = super::style::resolve(&Default::default());
    let rs: &ResolvedStyle = book.style.as_ref().unwrap_or(&fallback);
    let mut pkg = epub::assemble(book, chapters, images)?;
    // The cover image is an EPUB and e-reader page; the print document has no cover page.
    pkg.pages.retain(|p| p.kind != PageKind::Cover);
    pkg.warnings.retain(|w| !w.contains("cover image"));
    let toc_entries: Vec<(String, String)> = pkg.pages.iter().filter(|p| p.toc && p.kind != PageKind::Title).map(|p| (p.id.clone(), p.title.clone())).collect();
    let toc_at = pkg.pages.iter().position(|p| p.kind == PageKind::Chapter || p.id.starts_with("back"));
    let mut body = String::new();
    for (i, p) in pkg.pages.iter().enumerate() {
        if opts.toc && !toc_entries.is_empty() && toc_at == Some(i) {
            body.push_str(&toc_html(&toc_entries));
        }
        body.push_str(&format!("<div class=\"{}\" id=\"{}\">{}</div>", break_class(&p.id, p.kind, &p.body), p.id, pkg.inline_images(&p.body)));
    }
    let n_chapters = pkg.pages.iter().filter(|p| p.kind == PageKind::Chapter).count();
    let mut warnings: Vec<String> = pkg.warnings.iter().filter(|w| !w.contains("WebP")).cloned().collect();
    if n_chapters == 0 {
        warnings.push("There are no chapters to print.".to_string());
    }
    let title = epub::book_title(book);
    let css = stylesheet(rs, opts.page_numbers).replace("</style", "<\\/style");
    let html = format!(
        "<!doctype html>\n<html lang=\"{l}\"><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\"><title>{t}</title><style>{css}</style></head><body>{body}</body></html>\n",
        l = xml_escape(&epub::language(&book.language)),
        t = xml_escape(&title)
    );
    Ok(PrintDocument {
        title,
        html,
        page_w_mm: rs.page_w_mm,
        page_h_mm: rs.page_h_mm,
        margin_inner_mm: rs.margin_inner_mm,
        margin_outer_mm: rs.margin_outer_mm,
        margin_top_mm: rs.margin_top_mm,
        margin_bottom_mm: rs.margin_bottom_mm,
        chapters: n_chapters,
        warnings,
    })
}

#[cfg(test)]
mod tests;
