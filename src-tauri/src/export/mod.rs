//! Export (IDEA.md 4.11). One converter per format lives in its own module (`docx`, `odt`, `epub`, `print`) so adding one does not touch the others. This module owns selection, validation and the
//! atomic file write.

pub mod docx;
pub mod epub;
pub mod odt;
pub mod print;
pub mod style;
pub mod styles;
pub mod wiki_site;

use crate::commands::assets::{images_missing_alt, read_asset_bytes, sniff_mime, MissingAlt};
use crate::commands::book_styles::get_style_settings;
use crate::commands::books::get_book_style;
use crate::db::{new_id, DbError, DbResult};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

/// Options chosen in the export form.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ExportOptions {
    /// `None` exports the whole book; otherwise only these chapters, in book order.
    pub chapter_ids: Option<Vec<String>>,
    pub title_page: bool,
    /// Insert a Word table-of-contents field (filled in when the file is opened in Word).
    pub toc: bool,
    /// 'manuscript' | 'clean' | 'book' (the book's own style settings: page size, margins, fonts, front/back matter)
    pub layout: String,
    /// 'drop' | 'comments'
    pub notes: String,
    /// Export even though some images have no alt text.
    pub allow_missing_alt: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions { chapter_ids: None, title_page: true, toc: false, layout: "manuscript".into(), notes: "drop".into(), allow_missing_alt: false }
    }
}

#[derive(Debug, Clone)]
pub struct ExportBook {
    pub title: String,
    pub subtitle: Option<String>,
    pub author: Option<String>,
    pub language: String,
    /// The book default for scene breaks: '***' | 'fleuron' | 'asset'.
    pub scene_break_style: String,
    pub scene_break_asset: Option<String>,
    /// The book default image-ornament size, percent of the text width (10 to 100); None when unset or invalid.
    pub scene_break_size: Option<u32>,
    /// The cover image (an asset id). Used by the EPUB export and its preview only.
    pub cover_asset: Option<String>,
    /// The book's resolved style settings; set only for the 'book' layout.
    pub style: Option<style::ResolvedStyle>,
    /// The book's paragraph layout default (`body.para_defaults`), for every layout: paragraph node attrs are stored
    /// relative to it, so it applies wherever they do (unset top-level body paragraphs only).
    pub para_default: Option<crate::import::ParaFormat>,
}

#[derive(Debug, Clone)]
pub struct ExportChapter {
    pub id: String,
    pub kind: String,
    pub number_label: Option<String>,
    pub title: String,
    pub content: Value,
    pub notes: Value,
}

#[derive(Debug)]
pub struct ImageData {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    /// The asset's own alt text (an image node's own alt wins over it).
    pub alt: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// Where the converter gets image files from.
pub trait ImageSource {
    fn image(&mut self, asset_id: &str) -> Option<Rc<ImageData>>;
}

/// Reads assets through the database and the app's safe path logic (`resolve_asset_path`).
pub struct DbImages<'a> {
    pub conn: &'a Connection,
    pub data_dir: &'a Path,
    cache: HashMap<String, Option<Rc<ImageData>>>,
}

impl<'a> DbImages<'a> {
    pub fn new(conn: &'a Connection, data_dir: &'a Path) -> Self {
        DbImages { conn, data_dir, cache: HashMap::new() }
    }

    fn load(&self, id: &str) -> Option<Rc<ImageData>> {
        let (rel, alt, w, h): (String, String, Option<i64>, Option<i64>) = self
            .conn
            .query_row("SELECT rel_path, alt_text, width, height FROM assets WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()
            .ok()??;
        let bytes = read_asset_bytes(self.conn, self.data_dir, id, &rel).ok()?;
        let (_, ext) = sniff_mime(&bytes)?;
        let size = imagesize::blob_size(&bytes).ok();
        let dim = |stored: Option<i64>, sniffed: Option<usize>| stored.filter(|v| *v > 0).map(|v| v as u32).or(sniffed.map(|v| v as u32));
        Some(Rc::new(ImageData { bytes, ext, alt, width: dim(w, size.as_ref().map(|s| s.width)), height: dim(h, size.as_ref().map(|s| s.height)) }))
    }
}

impl ImageSource for DbImages<'_> {
    fn image(&mut self, asset_id: &str) -> Option<Rc<ImageData>> {
        if let Some(c) = self.cache.get(asset_id) {
            return c.clone();
        }
        let v = self.load(asset_id);
        self.cache.insert(asset_id.to_string(), v.clone());
        v
    }
}

#[derive(Debug, Serialize, Clone, Default)]
pub struct ExportResult {
    /// False when nothing was written because images lack alt text (see `missing_alt`).
    pub saved: bool,
    pub path: Option<String>,
    pub bytes: u64,
    pub chapters: usize,
    /// Images in the exported chapters without alt text; export is refused while this is non-empty
    /// unless `allow_missing_alt` was set (it is still reported then).
    pub missing_alt: Vec<MissingAlt>,
    pub warnings: Vec<String>,
}

fn parse_doc(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Null)
}

/// The size of an image scene break, a whole percent (10 to 100) of the text width: the break's own `size` attribute when
/// valid, else the book default, else None (the fixed ornament box). Corrupt own values ("big", 500, 12.5) are ignored.
pub(super) fn ornament_size(own: Option<&Value>, book_default: Option<u32>) -> Option<u32> {
    own.and_then(Value::as_u64).filter(|n| (10..=100).contains(n)).map(|n| n as u32).or(book_default)
}

/// The width and height of an image scene break, in the caller's units (EMU for Word, inches for ODT).
/// `img_w`/`img_h` are the picture's natural size in those units (only the proportions matter with a size).
/// No size: the picture fitted into the `fallback` box, never enlarged (the fixed rendering). A size: that percent of
/// `text_w`, proportions kept, with the height capped at a third of `text_h`. Callers pass their maximum image height
/// as `text_h`: the text height minus 0.1 in with a book layout, a fixed 8 in otherwise (so not exactly a third of
/// the text height). The editor and Read page use CSS with the same idea but their own base (see the changelog).
pub(super) fn ornament_extent(size: Option<u32>, img_w: f64, img_h: f64, text_w: f64, text_h: f64, fallback: (f64, f64)) -> (f64, f64) {
    match size {
        None => {
            let scale = (fallback.0 / img_w).min(fallback.1 / img_h).min(1.0);
            (img_w * scale, img_h * scale)
        }
        Some(p) => {
            let aspect = if img_w > 0.0 && img_h > 0.0 && (img_w / img_h).is_finite() { img_w / img_h } else { 1.0 };
            let mut w = text_w * p as f64 / 100.0;
            let mut h = w / aspect;
            if h > text_h / 3.0 {
                h = text_h / 3.0;
                w = h * aspect;
            }
            (w, h)
        }
    }
}

/// `scene_break.size` from the book style config, when it is a whole number from 10 to 100.
fn scene_break_size(sb: Option<&Value>) -> Option<u32> {
    let n = sb?.get("size")?.as_u64()?;
    (10..=100).contains(&n).then_some(n as u32)
}

fn load_book(conn: &Connection, book_id: &str, use_style: bool) -> DbResult<ExportBook> {
    let (title, subtitle, author, language, cover_asset): (String, Option<String>, Option<String>, String, Option<String>) = conn
        .query_row("SELECT title, subtitle, author, language, cover_asset_id FROM books WHERE id=?1", [book_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("book {book_id}")))?;
    let style = get_book_style(conn, book_id)?;
    let sb = style.get("scene_break");
    let settings = get_style_settings(conn, book_id)?.settings;
    let para_default = settings.body.para_defaults.clone().map(crate::import::ParaFormat::normalised).filter(|d| *d != Default::default());
    Ok(ExportBook {
        title,
        subtitle,
        author,
        language,
        scene_break_style: sb.and_then(|s| s.get("style")).and_then(Value::as_str).unwrap_or("***").to_string(),
        scene_break_asset: sb.and_then(|s| s.get("asset_id")).and_then(Value::as_str).map(str::to_string),
        scene_break_size: scene_break_size(sb),
        cover_asset,
        style: if use_style { Some(style::resolve(&settings)) } else { None },
        para_default,
    })
}

fn load_chapters(conn: &Connection, book_id: &str, ids: Option<&[String]>) -> DbResult<Vec<ExportChapter>> {
    let mut st = conn.prepare("SELECT id, kind, number_label, title, content, notes FROM chapters WHERE book_id=?1 ORDER BY position")?;
    let all = st
        .query_map([book_id], |r| {
            Ok(ExportChapter {
                id: r.get(0)?,
                kind: r.get(1)?,
                number_label: r.get(2)?,
                title: r.get(3)?,
                content: parse_doc(&r.get::<_, String>(4)?),
                notes: parse_doc(&r.get::<_, String>(5)?),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let out: Vec<ExportChapter> = match ids {
        None => all,
        Some(ids) => {
            if let Some(bad) = ids.iter().find(|i| !all.iter().any(|c| &c.id == *i)) {
                return Err(DbError::NotFound(format!("chapter {bad}")));
            }
            all.into_iter().filter(|c| ids.contains(&c.id)).collect()
        }
    };
    if out.is_empty() {
        return Err(DbError::Invalid("Choose at least one chapter to export.".into()));
    }
    Ok(out)
}

/// Builds the .docx in memory. Does not check alt text; `export_docx_to_file` does.
pub fn export_docx_bytes(conn: &Connection, data_dir: &Path, book_id: &str, opts: &ExportOptions) -> DbResult<docx::Built> {
    if !matches!(opts.notes.as_str(), "drop" | "comments") {
        return Err(DbError::Invalid("Notes must be 'drop' or 'comments'.".into()));
    }
    let book = load_book(conn, book_id, opts.layout == "book")?;
    let chapters = load_chapters(conn, book_id, opts.chapter_ids.as_deref())?;
    let mut images = DbImages::new(conn, data_dir);
    docx::build(&book, &chapters, opts, &mut images)
}

/// Accepts an absolute path to a new or existing regular file with the given extension (without the dot) in an
/// existing folder; refuses directories, links and `..`.
pub fn check_dest_ext(dest: &Path, ext: &str) -> DbResult<()> {
    let bad = |m: &str| Err(DbError::Invalid(m.to_string()));
    if !dest.is_absolute() || dest.components().any(|c| matches!(c, Component::ParentDir)) {
        return bad("Choose a full file path for the export.");
    }
    let Some(name) = dest.file_name().and_then(|n| n.to_str()) else { return bad("Choose a file name for the export.") };
    let suffix = format!(".{ext}");
    if !name.to_lowercase().ends_with(&suffix) || name.len() <= suffix.len() {
        return bad(&format!("The export file name must end in {suffix}."));
    }
    match dest.parent() {
        Some(p) if p.is_dir() => {}
        _ => return bad("The folder for the export does not exist."),
    }
    if let Ok(m) = std::fs::symlink_metadata(dest) {
        if !m.is_file() {
            return bad("That path is a folder or link, not a file. Choose a file name.");
        }
    }
    Ok(())
}

/// Writes `bytes` next to `dest` under a unique temporary name, then renames it into place.
/// An existing regular file is replaced (the save dialog has already asked about that).
pub fn write_atomic(dest: &Path, bytes: &[u8]) -> DbResult<()> {
    let dir = dest.parent().ok_or_else(|| DbError::Invalid("The folder for the file does not exist.".into()))?;
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp: PathBuf = dir.join(format!(".{name}.{}.tmp", new_id()));
    let werr = |e: std::io::Error| DbError::Invalid(format!("Could not write {name}: {e}"));
    let result = (|| -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, dest)
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(werr(e));
    }
    Ok(())
}

/// The shared tail of every file export: validate the path, apply the alt-text gate to the chosen chapters, build in
/// memory (`build` returns the bytes and warnings) and write atomically. `saved: false` means alt text blocked it.
fn export_file(
    conn: &Connection,
    book_id: &str,
    dest: &Path,
    ext: &str,
    chapter_ids: Option<&[String]>,
    allow_missing_alt: bool,
    build: impl FnOnce() -> DbResult<(Vec<u8>, Vec<String>)>,
) -> DbResult<ExportResult> {
    check_dest_ext(dest, ext)?;
    let (mut result, bytes) = export_gate(conn, book_id, chapter_ids, allow_missing_alt, build)?;
    if let Some(bytes) = bytes {
        write_atomic(dest, &bytes)?;
        result.path = Some(dest.to_string_lossy().into_owned());
    }
    Ok(result)
}

/// The alt-text gate and the build, with no file involved: the result (`saved: false` and no bytes when alt text blocks
/// the export) and the built file. The path-based exports write the bytes; the browser build hands them to a download.
fn export_gate(
    conn: &Connection,
    book_id: &str,
    chapter_ids: Option<&[String]>,
    allow_missing_alt: bool,
    build: impl FnOnce() -> DbResult<(Vec<u8>, Vec<String>)>,
) -> DbResult<(ExportResult, Option<Vec<u8>>)> {
    let chapters = load_chapters(conn, book_id, chapter_ids)?;
    let missing: Vec<MissingAlt> = images_missing_alt(conn, book_id)?
        .into_iter()
        .filter(|m| chapters.iter().any(|c| c.id == m.chapter_id))
        .collect();
    if !missing.is_empty() && !allow_missing_alt {
        return Ok((ExportResult { saved: false, chapters: chapters.len(), missing_alt: missing, ..Default::default() }, None));
    }
    let (bytes, mut warnings) = build()?;
    if !missing.is_empty() {
        warnings.push(format!("{} image group(s) were exported without alt text.", missing.len()));
    }
    let result = ExportResult { saved: true, path: None, bytes: bytes.len() as u64, chapters: chapters.len(), missing_alt: missing, warnings };
    Ok((result, Some(bytes)))
}

/// `export_docx_to_file` without the file: the result (its `path` is empty) and the .docx bytes (None when alt text blocks).
pub fn export_docx_to_memory(conn: &Connection, data_dir: &Path, book_id: &str, opts: &ExportOptions) -> DbResult<(ExportResult, Option<Vec<u8>>)> {
    export_gate(conn, book_id, opts.chapter_ids.as_deref(), opts.allow_missing_alt, || export_docx_bytes(conn, data_dir, book_id, opts).map(|b| (b.bytes, b.warnings)))
}

/// `export_odt_to_file` without the file; see `export_docx_to_memory`.
pub fn export_odt_to_memory(conn: &Connection, data_dir: &Path, book_id: &str, opts: &ExportOptions) -> DbResult<(ExportResult, Option<Vec<u8>>)> {
    export_gate(conn, book_id, opts.chapter_ids.as_deref(), opts.allow_missing_alt, || export_odt_bytes(conn, data_dir, book_id, opts).map(|b| (b.bytes, b.warnings)))
}

/// `export_epub_to_file` without the file; see `export_docx_to_memory`.
pub fn export_epub_to_memory(conn: &Connection, data_dir: &Path, book_id: &str, opts: &EpubOptions) -> DbResult<(ExportResult, Option<Vec<u8>>)> {
    export_gate(conn, book_id, opts.chapter_ids.as_deref(), opts.allow_missing_alt, || export_epub_bytes(conn, data_dir, book_id, opts).map(|b| (b.bytes, b.warnings)))
}

/// The whole DOCX export: validate, check alt text for the chosen chapters, build, write atomically.
pub fn export_docx_to_file(conn: &Connection, data_dir: &Path, book_id: &str, dest: &Path, opts: &ExportOptions) -> DbResult<ExportResult> {
    export_file(conn, book_id, dest, "docx", opts.chapter_ids.as_deref(), opts.allow_missing_alt, || export_docx_bytes(conn, data_dir, book_id, opts).map(|b| (b.bytes, b.warnings)))
}

/// Builds the .odt in memory (same options as the DOCX export). Does not check alt text; `export_odt_to_file` does.
pub fn export_odt_bytes(conn: &Connection, data_dir: &Path, book_id: &str, opts: &ExportOptions) -> DbResult<odt::Built> {
    if !matches!(opts.notes.as_str(), "drop" | "comments") {
        return Err(DbError::Invalid("Notes must be 'drop' or 'comments'.".into()));
    }
    let book = load_book(conn, book_id, opts.layout == "book")?;
    let chapters = load_chapters(conn, book_id, opts.chapter_ids.as_deref())?;
    let mut images = DbImages::new(conn, data_dir);
    odt::build(&book, &chapters, opts, &mut images)
}

/// Like `export_docx_to_file` for OpenDocument Text: the path must end in `.odt`; same alt-text gate and atomic write.
pub fn export_odt_to_file(conn: &Connection, data_dir: &Path, book_id: &str, dest: &Path, opts: &ExportOptions) -> DbResult<ExportResult> {
    export_file(conn, book_id, dest, "odt", opts.chapter_ids.as_deref(), opts.allow_missing_alt, || export_odt_bytes(conn, data_dir, book_id, opts).map(|b| (b.bytes, b.warnings)))
}

/// Options for the EPUB export. The book style always applies (its defaults when none was saved).
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct EpubOptions {
    /// `None` exports the whole book; otherwise only these chapters, in book order.
    pub chapter_ids: Option<Vec<String>>,
    pub allow_missing_alt: bool,
}

pub fn export_epub_bytes(conn: &Connection, data_dir: &Path, book_id: &str, opts: &EpubOptions) -> DbResult<epub::Built> {
    let book = load_book(conn, book_id, true)?;
    let chapters = load_chapters(conn, book_id, opts.chapter_ids.as_deref())?;
    let mut images = DbImages::new(conn, data_dir);
    let modified = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    epub::build(&book, &chapters, &epub::identifier_for(book_id), &modified, &mut images)
}

/// Like `export_docx_to_file`: validates the path (absolute, `.epub`, existing folder, no `..`), applies the alt-text
/// gate, builds in memory and writes atomically.
pub fn export_epub_to_file(conn: &Connection, data_dir: &Path, book_id: &str, dest: &Path, opts: &EpubOptions) -> DbResult<ExportResult> {
    export_file(conn, book_id, dest, "epub", opts.chapter_ids.as_deref(), opts.allow_missing_alt, || export_epub_bytes(conn, data_dir, book_id, opts).map(|b| (b.bytes, b.warnings)))
}

/// The pages and stylesheet the e-reader preview shows (the same ones `export_epub_bytes` packs).
pub fn epub_preview(conn: &Connection, data_dir: &Path, book_id: &str, chapter_ids: Option<&[String]>) -> DbResult<epub::Preview> {
    let book = load_book(conn, book_id, true)?;
    let chapters = load_chapters(conn, book_id, chapter_ids)?;
    let mut images = DbImages::new(conn, data_dir);
    epub::preview(&book, &chapters, &mut images)
}

/// The print document (standalone HTML plus page geometry) for the print preview and the print window. Writes
/// nothing. The book style always applies (defaults when none was saved). The alt-text gate is not applied: it
/// exists for accessible formats, and paper has no alt text.
pub fn print_document(conn: &Connection, data_dir: &Path, book_id: &str, opts: &print::PrintOptions) -> DbResult<print::PrintDocument> {
    let book = load_book(conn, book_id, true)?;
    let chapters = load_chapters(conn, book_id, opts.chapter_ids.as_deref())?;
    let mut images = DbImages::new(conn, data_dir);
    print::build(&book, &chapters, opts, &mut images)
}

#[cfg(test)]
mod tests;
