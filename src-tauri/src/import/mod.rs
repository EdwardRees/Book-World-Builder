//! One-way import of DOCX/ODT into the manuscript.
//! Pipeline: bounded unzip + parse -> intermediate paragraphs -> chapter detection -> TipTap JSON.
//!
//! Everything in the file is untrusted: zip entries are read through a size budget, relationship
//! targets are normalised before they are looked up, nothing is ever written to disk by a path
//! from the file, and malformed XML is an error, never a panic.

pub mod chapters;
pub mod commit;
pub mod doc;
pub mod docx;
pub mod odt;
pub mod store;
#[cfg(test)]
mod fixtures;

use crate::db::{DbError, DbResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;


// ---------------------------------------------------------------
// Limits
// ---------------------------------------------------------------

/// Largest input file we will read at all.
pub const MAX_INPUT_BYTES: u64 = 200 * 1024 * 1024;
/// Most entries a package may hold.
pub const MAX_ENTRIES: usize = 4000;
/// Most uncompressed bytes we will read from one package (a zip-bomb guard; counted as bytes are read).
pub const MAX_TOTAL_BYTES: u64 = 200 * 1024 * 1024;
/// Largest single XML part.
pub const MAX_XML_BYTES: u64 = 64 * 1024 * 1024;
/// Most distinct pictures we keep from one file.
pub const MAX_IMAGES: usize = 400;
/// Most picture uses we follow in one file; further uses are reported as not imported.
pub const MAX_IMAGE_USES: usize = 3000;

// ---------------------------------------------------------------
// Intermediate representation
// ---------------------------------------------------------------

/// A run of text with uniform formatting, or an inline marker (image / footnote reference).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub small_caps: bool,
    /// Index into `Parsed::images`.
    pub image: Option<usize>,
    /// Index into `Parsed::notes`.
    pub note: Option<usize>,
    /// Alt text for this use of the picture (one picture can appear many times with different descriptions).
    pub alt: Option<String>,
    /// Font size in half points, when the run sets one.
    pub size_hp: Option<u32>,
}

impl Run {
    fn same_format(&self, o: &Run) -> bool {
        self.image.is_none() && o.image.is_none() && self.note.is_none() && o.note.is_none()
            && (self.bold, self.italic, self.underline, self.small_caps, self.size_hp)
                == (o.bold, o.italic, o.underline, o.small_caps, o.size_hp)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParaKind {
    Normal,
    /// Word "Heading N" / ODT outline level N. Level 0 is the "Title" style.
    Heading(u8),
    ListItem,
    /// One table row, flattened to a paragraph of cells joined with " | ".
    TableRow,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListInfo {
    pub ordered: bool,
    /// 0-based nesting level.
    pub level: u8,
    /// Identity of the list (Word numId / ODT list style plus list element), to tell two lists apart.
    pub id: String,
    pub start: i64,
}

#[derive(Debug, Clone)]
pub struct Para {
    pub runs: Vec<Run>,
    pub kind: ParaKind,
    /// The paragraph style's id or name, as written in the file.
    pub style: Option<String>,
    /// The style (or a parent) is the app's own scene-break style.
    pub scene_break_style: bool,
    pub centered: bool,
    pub page_break_before: bool,
    pub list: Option<ListInfo>,
    /// First row of a table.
    pub table_start: bool,
    /// Indexes into `Parsed::comments` anchored here.
    pub comments: Vec<usize>,
    /// Set by the parsers for generated contents lists.
    pub toc: bool,
    /// The paragraph style makes the text bold / sets a size (direct formatting is on the runs).
    pub style_bold: bool,
    pub style_size_hp: Option<u32>,
    /// Resolved indent / spacing / alignment (points; `line_height` is a multiplier).
    pub fmt: ParaFormat,
}

/// Limits for paragraph layout values (points, except the line-height multiplier).
pub const MAX_PARA_PT: f64 = 720.0;
pub const MIN_INDENT_FIRST_PT: f64 = -360.0;
pub const MIN_PARA_LINE_HEIGHT: f64 = 0.5;
pub const MAX_PARA_LINE_HEIGHT: f64 = 10.0;
pub const PARA_ALIGNS: &[&str] = &["left", "center", "right", "justify"];
/// The node attr names `ParaFormat` serialises to.
pub const PARA_FORMAT_KEYS: &[&str] = &["indentFirst", "indentLeft", "indentRight", "spaceBefore", "spaceAfter", "lineHeight", "align"];

/// Paragraph layout read from the source file. `None` means "not specified".
/// Serialises with the editor's node attr names (`indentFirst`, …), leaving out unset fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct ParaFormat {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_first: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_left: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_right: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_before: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_after: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
}

impl ParaFormat {
    /// `self`'s specified values win; anything unspecified comes from `base`.
    pub fn merged_over(&self, base: &ParaFormat) -> ParaFormat {
        ParaFormat {
            indent_first: self.indent_first.or(base.indent_first),
            indent_left: self.indent_left.or(base.indent_left),
            indent_right: self.indent_right.or(base.indent_right),
            space_before: self.space_before.or(base.space_before),
            space_after: self.space_after.or(base.space_after),
            line_height: self.line_height.or(base.line_height),
            align: self.align.clone().or_else(|| base.align.clone()),
        }
    }

    /// Rounds (0.5pt, line height 0.05) and clamps; drops non-finite values and unknown alignments.
    pub fn normalised(self) -> ParaFormat {
        fn pt(v: Option<f64>, lo: f64, hi: f64) -> Option<f64> {
            v.filter(|x| x.is_finite()).map(|x| ((x * 2.0).round() / 2.0).clamp(lo, hi))
        }
        ParaFormat {
            indent_first: pt(self.indent_first, MIN_INDENT_FIRST_PT, MAX_PARA_PT),
            indent_left: pt(self.indent_left, 0.0, MAX_PARA_PT),
            indent_right: pt(self.indent_right, 0.0, MAX_PARA_PT),
            space_before: pt(self.space_before, 0.0, MAX_PARA_PT),
            space_after: pt(self.space_after, 0.0, MAX_PARA_PT),
            line_height: self.line_height.filter(|x| x.is_finite()).map(|x| ((x * 20.0).round() / 20.0).clamp(MIN_PARA_LINE_HEIGHT, MAX_PARA_LINE_HEIGHT)),
            align: self.align.filter(|a| PARA_ALIGNS.contains(&a.as_str())),
        }
    }
}

impl Para {
    pub fn new(kind: ParaKind) -> Self {
        Para {
            runs: vec![], kind, style: None, scene_break_style: false, centered: false, page_break_before: false,
            list: None, table_start: false, comments: vec![], toc: false, style_bold: false, style_size_hp: None, fmt: ParaFormat::default(),
        }
    }
    pub fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect::<String>().trim().to_string()
    }
    /// Appends text, merging into the previous run when formatting matches.
    pub fn push(&mut self, run: Run) {
        if run.text.is_empty() && run.image.is_none() && run.note.is_none() {
            return;
        }
        match self.runs.last_mut() {
            Some(last) if last.same_format(&run) => last.text.push_str(&run.text),
            _ => self.runs.push(run),
        }
    }
    pub fn has_image(&self) -> bool {
        self.runs.iter().any(|r| r.image.is_some())
    }
    /// No text, image or note marker.
    pub fn is_blank(&self) -> bool {
        self.text().is_empty() && !self.has_image() && !self.runs.iter().any(|r| r.note.is_some())
    }
    /// Every non-space character is bold.
    pub fn all_bold(&self) -> bool {
        if self.style_bold && !self.text().is_empty() {
            return true;
        }
        let mut any = false;
        for r in &self.runs {
            if r.text.trim().is_empty() {
                continue;
            }
            if !r.bold {
                return false;
            }
            any = true;
        }
        any
    }
    pub fn size_hp(&self) -> Option<u32> {
        self.runs.iter().filter(|r| !r.text.trim().is_empty()).filter_map(|r| r.size_hp).max().or(self.style_size_hp)
    }
    /// A scene break by style, by its symbols, or a centred ornament.
    pub fn is_break(&self) -> bool {
        if self.scene_break_style && !matches!(self.kind, ParaKind::ListItem | ParaKind::TableRow) {
            return true;
        }
        if matches!(self.kind, ParaKind::ListItem | ParaKind::TableRow) {
            return false;
        }
        let t = self.text();
        if is_scene_break(&t) {
            return true;
        }
        self.centered && !t.is_empty() && t.chars().count() <= 4 && !t.chars().any(|c| c.is_alphanumeric()) && !self.has_image()
    }
}

/// An embedded picture found in the file.
#[derive(Debug, Clone)]
pub struct ParsedImage {
    pub bytes: Vec<u8>,
    pub name: String,
    /// Alt text from the file's description (or title).
    pub alt: String,
    /// Hex SHA-256 of the bytes; the placeholder key until the image is stored.
    pub sha: String,
    /// Why the image could not be imported (format, size, external link).
    pub skipped: Option<String>,
}

impl ParsedImage {
    /// A picture that is listed on the review screen but not imported.
    pub fn skipped(name: &str, alt: String, why: &str) -> Self {
        ParsedImage { bytes: vec![], name: name.to_string(), alt, sha: String::new(), skipped: Some(why.to_string()) }
    }
}

/// A footnote or endnote, in document form.
#[derive(Debug, Clone)]
pub struct Note {
    pub runs: Vec<Run>,
}

/// A comment/annotation.
#[derive(Debug, Clone)]
pub struct Comment {
    pub author: String,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub paras: Vec<Para>,
    /// The file contained tracked changes; all were accepted into the text.
    pub tracked_changes_found: bool,
    pub images: Vec<ParsedImage>,
    pub notes: Vec<Note>,
    pub comments: Vec<Comment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Docx,
    Odt,
}

#[derive(Debug, Serialize, Clone, Default, PartialEq)]
pub struct Counts {
    pub tables: usize,
    pub notes: usize,
    pub images: usize,
    pub images_missing_alt: usize,
    /// Images that could not be imported (unsupported format, too large, external).
    pub images_skipped: usize,
    pub comments: usize,
    /// Blank-line-only scene breaks that were converted.
    pub blank_breaks: usize,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Flag {
    /// `short`, `long`, `empty`, `skip`, `uncertain`.
    pub code: String,
    pub message: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct ProposedChapter {
    pub kind: String,
    pub number_label: Option<String>,
    pub title: String,
    /// 0..1 from chapter detection.
    pub confidence: f64,
    /// Detection was unsure; the review screen highlights these.
    pub needs_review: bool,
    pub word_count: i64,
    /// TipTap `doc` JSON.
    pub content: Value,
    /// Why this item starts here, e.g. `Heading 1` or `text pattern "Chapter 3"`.
    pub reason: String,
    pub flags: Vec<Flag>,
    /// Front-matter pieces that normally are not manuscript text (contents, copyright, title page).
    pub suggest_skip: bool,
    pub counts: Counts,
    /// Author notes (from comments), a TipTap `doc`, or null.
    pub notes: Option<Value>,
}

#[derive(Debug, Serialize)]
pub struct ImportPreview {
    pub source_name: String,
    pub format: Format,
    pub tracked_changes_found: bool,
    /// What the splitter keyed on, e.g. `Heading 1` or `text patterns only`.
    pub split_note: String,
    pub chapters: Vec<ProposedChapter>,
    /// One line per image that could not be imported.
    pub skipped_images: Vec<String>,
    /// The book's paragraph default chosen from the body text (camelCase attr names, unset fields left
    /// out), or null when no value holds a majority. Node attrs equal to it were left unset.
    pub para_default: Option<ParaFormat>,
    /// Embedded images found, kept in memory until `store::store_images` runs.
    #[serde(skip)]
    pub images: Vec<ParsedImage>,
}

/// Reads an input file, refusing anything not a regular file or larger than `MAX_INPUT_BYTES`
/// (the read itself is capped, so a file that grows or lies about its size cannot exhaust memory).
pub fn read_input_file(p: &std::path::Path) -> DbResult<Vec<u8>> {
    use std::io::Read;
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("the file").to_string();
    let f = std::fs::File::open(p).map_err(|e| DbError::Invalid(format!("Could not read {name}: {e}")))?;
    let meta = f.metadata().map_err(|e| DbError::Invalid(format!("Could not read {name}: {e}")))?;
    if !meta.is_file() {
        return Err(DbError::Invalid(format!("{name} is not a file")));
    }
    let too_big = || DbError::Invalid(format!("{name} is too large to import (over {} MB).", MAX_INPUT_BYTES / 1024 / 1024));
    if meta.len() > MAX_INPUT_BYTES {
        return Err(too_big());
    }
    let mut bytes = Vec::new();
    f.take(MAX_INPUT_BYTES + 1).read_to_end(&mut bytes).map_err(|e| DbError::Invalid(format!("Could not read {name}: {e}")))?;
    if bytes.len() as u64 > MAX_INPUT_BYTES {
        return Err(too_big());
    }
    Ok(bytes)
}

/// Parses a file's bytes and proposes chapters.
pub fn preview_from_bytes(source_name: &str, bytes: &[u8]) -> DbResult<ImportPreview> {
    let lower = source_name.to_lowercase();
    let format = if lower.ends_with(".docx") {
        Format::Docx
    } else if lower.ends_with(".odt") {
        Format::Odt
    } else {
        return Err(DbError::Invalid("Only .docx and .odt files can be imported.".into()));
    };
    if bytes.len() as u64 > MAX_INPUT_BYTES {
        return Err(DbError::Invalid("This file is too large to import.".into()));
    }
    let parsed = match format {
        Format::Docx => docx::parse(std::io::Cursor::new(bytes))?,
        Format::Odt => odt::parse(std::io::Cursor::new(bytes))?,
    };
    let detected = chapters::detect(&parsed);
    let skipped_images = parsed
        .images
        .iter()
        .filter_map(|i| i.skipped.as_ref().map(|why| format!("{}: {why}", i.name)))
        .collect();
    Ok(ImportPreview {
        source_name: source_name.to_string(),
        format,
        tracked_changes_found: parsed.tracked_changes_found,
        split_note: detected.split_note,
        chapters: detected.chapters,
        skipped_images,
        para_default: detected.para_default,
        images: parsed.images,
    })
}

// ---------------------------------------------------------------
// Scene breaks
// ---------------------------------------------------------------

/// True for lines like `***`, `* * *`, `#`, `---`, `❦`: scene breaks, not headings.
pub fn is_scene_break(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty()
        && t.chars().count() <= 15
        && t.chars().all(|c| matches!(c, '*' | '#' | '~' | '-' | '–' | '—' | '•' | '·' | '⁂' | '❦' | '§' | '◆' | '◇' | '✦' | '✧' | '❧' | '☙' | '※' | '=' | '_' | '+' | '†' | '‡' | '❖' | '✽' | '❋' | ' '))
        && t.chars().any(|c| c != ' ')
}

// ---------------------------------------------------------------
// Shared XML and zip helpers
// ---------------------------------------------------------------

pub(crate) fn xml_err(e: impl std::fmt::Display) -> DbError {
    DbError::Invalid(format!("Could not read the file's XML: {e}"))
}

/// Resolves an entity reference such as `amp` or `#8212` to text.
pub(crate) fn resolve_ref(r: &quick_xml::events::BytesRef) -> String {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return c.to_string();
    }
    match &**r {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        _ => "",
    }
    .to_string()
}

pub(crate) fn attr(e: &quick_xml::events::BytesStart, local: &str) -> Option<String> {
    e.attributes().flatten().find(|a| a.key.local_name().as_ref() == local).map(|a| a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|v| v.into_owned()).unwrap_or_default())
}

/// A zip package read through a byte budget. Header sizes are never trusted: every read is capped
/// and its real length is subtracted from the budget.
pub(crate) struct Package<R: std::io::Read + std::io::Seek> {
    zip: zip::ZipArchive<R>,
    budget: u64,
}

pub(crate) fn open_package<R: std::io::Read + std::io::Seek>(r: R) -> DbResult<Package<R>> {
    let zip = zip::ZipArchive::new(r).map_err(|_| DbError::Invalid("This file isn't a valid .docx/.odt (not a zip archive).".into()))?;
    if zip.len() > MAX_ENTRIES {
        return Err(DbError::Invalid(format!("This file has too many parts ({}); it was not imported.", zip.len())));
    }
    Ok(Package { zip, budget: MAX_TOTAL_BYTES })
}

impl<R: std::io::Read + std::io::Seek> Package<R> {
    /// Raw bytes of one entry, at most `cap`. `Ok(None)` when absent. Over the cap or the package
    /// budget is an error.
    pub(crate) fn read_bytes(&mut self, name: &str, cap: u64) -> DbResult<Option<Vec<u8>>> {
        use std::io::Read;
        let mut f = match self.zip.by_name(name) {
            Ok(f) => f,
            Err(zip::result::ZipError::FileNotFound) => return Ok(None),
            Err(e) => return Err(DbError::Invalid(format!("Could not read {name}: {e}"))),
        };
        if f.is_dir() {
            return Ok(None);
        }
        let limit = cap.min(self.budget);
        let mut buf = Vec::new();
        (&mut f).take(limit + 1).read_to_end(&mut buf).map_err(|e| DbError::Invalid(format!("Could not read {name}: {e}")))?;
        if buf.len() as u64 > limit {
            return Err(DbError::Invalid(format!("{name} is too large to import (the file may be a zip bomb).")));
        }
        self.budget -= buf.len() as u64;
        Ok(Some(buf))
    }

    pub(crate) fn read_xml(&mut self, name: &str) -> DbResult<Option<String>> {
        match self.read_bytes(name, MAX_XML_BYTES)? {
            None => Ok(None),
            Some(b) => String::from_utf8(b).map(Some).map_err(|_| DbError::Invalid(format!("{name} is not valid UTF-8 text."))),
        }
    }
}

/// Resolves a relationship `Target` against the part's folder into a package-internal name, or
/// `None` for anything outside the package (absolute URLs, drive letters, `..` past the root).
pub(crate) fn resolve_target(base_dir: &str, target: &str) -> Option<String> {
    let t = target.trim();
    if t.is_empty() || t.contains('\\') || t.contains(':') || t.contains('\0') {
        return None;
    }
    let mut parts: Vec<&str> = if let Some(abs) = t.strip_prefix('/') { abs.split('/').collect() } else { base_dir.split('/').filter(|s| !s.is_empty()).chain(t.split('/')).collect() };
    let mut out: Vec<&str> = vec![];
    for p in parts.drain(..) {
        match p {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            other => out.push(other),
        }
    }
    if out.is_empty() { None } else { Some(out.join("/")) }
}

/// Reads one embedded image through the package, sniffing its real type.
pub(crate) fn load_image<R: std::io::Read + std::io::Seek>(pkg: &mut Package<R>, name: &str, alt: String, images: &mut Vec<ParsedImage>) -> usize {
    use crate::commands::assets::{sniff_mime, MAX_ASSET_BYTES};
    use sha2::{Digest, Sha256};
    let display: String = name.rsplit('/').next().unwrap_or("image").chars().filter(|c| !c.is_control()).take(80).collect();
    let skip = |why: String, images: &mut Vec<ParsedImage>| {
        images.push(ParsedImage::skipped(&display, alt.clone(), &why));
        images.len() - 1
    };
    if images.len() >= MAX_IMAGES {
        return skip(format!("more than {MAX_IMAGES} images in the file"), images);
    }
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let bytes = match pkg.read_bytes(name, MAX_ASSET_BYTES) {
        Ok(Some(b)) => b,
        Ok(None) => return skip("the picture is missing from the file".into(), images),
        Err(_) => return skip(format!("larger than {} MB or unreadable", MAX_ASSET_BYTES / 1024 / 1024), images),
    };
    if sniff_mime(&bytes).is_none() {
        let kind = if ext.is_empty() { "unknown".to_string() } else { ext.to_uppercase() };
        return skip(format!("{kind} pictures are not supported (use PNG, JPEG, GIF or WebP)"), images);
    }
    let mut h = Sha256::new();
    h.update(&bytes);
    let sha: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    images.push(ParsedImage { bytes, name: display, alt, sha, skipped: None });
    images.len() - 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::docx::tests::{build_docx, p};

    #[test]
    fn docx_end_to_end_preview() {
        let body = [
            p(None, "Title Page"),
            p(Some("Heading1"), "Introduction"),
            p(None, "Welcome to the book."),
            p(Some("Heading1"), "Chapter 1. The Beginning"),
            p(None, "It was a dark night."),
            p(None, "***"),
            p(None, "Morning came."),
            p(Some("Heading1"), "Chapter 2. The Road"),
            p(None, "Onward."),
            p(Some("Heading1"), "Epilogue"),
            p(None, "The end."),
        ]
        .concat();
        let bytes = build_docx(&body, None);
        let prev = preview_from_bytes("My Book.DOCX", &bytes).unwrap();
        assert_eq!(prev.format, Format::Docx);
        let got: Vec<_> = prev.chapters.iter().map(|c| (c.kind.as_str(), c.number_label.as_deref(), c.title.as_str())).collect();
        assert_eq!(got, [
            ("front_matter", None, "Front matter"),
            ("introduction", None, "Introduction"),
            ("chapter", Some("1"), "The Beginning"),
            ("chapter", Some("2"), "The Road"),
            ("epilogue", None, "Epilogue"),
        ]);
        // the whole preview must serialize for the frontend
        serde_json::to_string(&prev).unwrap();
    }

    #[test]
    fn rejects_unsupported_extension() {
        assert!(preview_from_bytes("notes.pdf", b"x").is_err());
    }

    #[test]
    fn relationship_targets_are_normalised_and_confined() {
        assert_eq!(resolve_target("word", "media/image1.png").as_deref(), Some("word/media/image1.png"));
        assert_eq!(resolve_target("word", "./media/a.png").as_deref(), Some("word/media/a.png"));
        assert_eq!(resolve_target("word", "../customXml/a.png").as_deref(), Some("customXml/a.png"));
        assert_eq!(resolve_target("word", "/word/media/a.png").as_deref(), Some("word/media/a.png"));
        assert_eq!(resolve_target("word", "../../etc/passwd"), None);
        assert_eq!(resolve_target("word", "https://example.com/a.png"), None);
        assert_eq!(resolve_target("word", "C:\\x\\a.png"), None);
        assert_eq!(resolve_target("word", "media\\a.png"), None);
        assert_eq!(resolve_target("word", ""), None);
    }

    #[test]
    fn the_read_budget_is_shared_across_parts_and_caps_each_part() {
        use std::io::Write;
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            for name in ["a", "b", "c"] {
                z.start_file(name, o).unwrap();
                z.write_all(&[7u8; 600]).unwrap();
            }
            z.finish().unwrap();
        }
        let mut pkg = open_package(std::io::Cursor::new(buf.into_inner())).unwrap();
        pkg.budget = 1000;
        assert_eq!(pkg.read_bytes("a", 700).unwrap().unwrap().len(), 600);
        assert!(pkg.read_bytes("b", 700).is_err(), "only 400 bytes of budget remain");
        assert!(pkg.read_bytes("c", 100).is_err(), "over the per-part cap");
        assert!(pkg.read_bytes("missing", 100).unwrap().is_none());
    }

    #[test]
    fn scene_break_symbols() {
        for s in ["***", "* * *", "#", "---", "❦", "⁂", "~ ~ ~", "§", "◆ ◆ ◆"] {
            assert!(is_scene_break(s), "{s}");
        }
        for s in ["", "Hello", "Chapter 1", "1", "a * b"] {
            assert!(!is_scene_break(s), "{s}");
        }
    }
}
