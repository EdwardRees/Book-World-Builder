//! One-way import of DOCX/ODT into the manuscript.
//! Pipeline: unzip + parse -> intermediate paragraphs -> chapter detection -> TipTap JSON.

pub mod chapters;
pub mod commit;
pub mod docx;
pub mod odt;

use crate::commands::chapters::{count_words, extract_plain_text};
use crate::db::{DbError, DbResult};
use serde::Serialize;
use serde_json::{json, Value};

/// A run of text with uniform formatting.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub small_caps: bool,
}

impl Run {
    fn same_format(&self, o: &Run) -> bool {
        (self.bold, self.italic, self.underline, self.small_caps) == (o.bold, o.italic, o.underline, o.small_caps)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParaKind {
    Normal,
    /// Word "Heading N" / ODT outline level N.
    Heading(u8),
    ListItem,
}

#[derive(Debug, Clone)]
pub struct Para {
    pub runs: Vec<Run>,
    pub kind: ParaKind,
}

impl Para {
    pub fn new(kind: ParaKind) -> Self {
        Para { runs: vec![], kind }
    }
    pub fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect::<String>().trim().to_string()
    }
    /// Appends text, merging into the previous run when formatting matches.
    pub fn push(&mut self, run: Run) {
        if run.text.is_empty() {
            return;
        }
        match self.runs.last_mut() {
            Some(last) if last.same_format(&run) => last.text.push_str(&run.text),
            _ => self.runs.push(run),
        }
    }
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub paras: Vec<Para>,
    /// The file contained tracked changes; all were accepted into the text.
    pub tracked_changes_found: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Docx,
    Odt,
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
}

#[derive(Debug, Serialize)]
pub struct ImportPreview {
    pub source_name: String,
    pub format: Format,
    pub tracked_changes_found: bool,
    pub chapters: Vec<ProposedChapter>,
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
    let parsed = match format {
        Format::Docx => docx::parse(std::io::Cursor::new(bytes))?,
        Format::Odt => odt::parse(std::io::Cursor::new(bytes))?,
    };
    let chapters = chapters::detect(&parsed.paras);
    Ok(ImportPreview {
        source_name: source_name.to_string(),
        format,
        tracked_changes_found: parsed.tracked_changes_found,
        chapters,
    })
}

// ---------------------------------------------------------------
// Paragraphs -> TipTap JSON
// ---------------------------------------------------------------

/// True for lines like `***`, `* * *`, `#`, `---`: scene breaks, not headings.
pub fn is_scene_break(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && t.chars().count() <= 9 && t.chars().all(|c| matches!(c, '*' | '#' | '~' | '-' | '–' | '—' | '•' | '·' | '⁂' | '❦' | ' '))
        && t.chars().any(|c| c != ' ')
}

fn run_nodes(runs: &[Run]) -> Vec<Value> {
    let mut out = vec![];
    for r in runs {
        let mut marks = vec![];
        if r.bold { marks.push(json!({"type":"bold"})); }
        if r.italic { marks.push(json!({"type":"italic"})); }
        if r.underline { marks.push(json!({"type":"underline"})); }
        if r.small_caps { marks.push(json!({"type":"smallCaps"})); }
        for (i, piece) in r.text.split('\n').enumerate() {
            if i > 0 {
                out.push(json!({"type":"hardBreak"}));
            }
            if !piece.is_empty() {
                let mut n = json!({"type":"text","text":piece});
                if !marks.is_empty() {
                    n["marks"] = Value::Array(marks.clone());
                }
                out.push(n);
            }
        }
    }
    out
}

/// Builds a TipTap doc. Empty spacing paragraphs collapse; consecutive list
/// items group into one bullet list.
pub fn paras_to_doc(paras: &[Para]) -> Value {
    let mut blocks: Vec<Value> = vec![];
    let mut list: Vec<Value> = vec![];
    let flush = |blocks: &mut Vec<Value>, list: &mut Vec<Value>| {
        if !list.is_empty() {
            blocks.push(json!({"type":"bulletList","content":std::mem::take(list)}));
        }
    };
    for p in paras {
        let text = p.text();
        if text.is_empty() {
            continue; // collapse empty spacing paragraphs
        }
        if is_scene_break(&text) && !matches!(p.kind, ParaKind::ListItem) {
            flush(&mut blocks, &mut list);
            blocks.push(json!({"type":"sceneBreak","attrs":{"style":"default"}}));
            continue;
        }
        let nodes = run_nodes(&p.runs);
        match p.kind {
            ParaKind::ListItem => list.push(json!({"type":"listItem","content":[{"type":"paragraph","content":nodes}]})),
            ParaKind::Heading(n) => {
                flush(&mut blocks, &mut list);
                let level = (n.max(1) + 1).min(3); // chapter titles use level 1 elsewhere
                blocks.push(json!({"type":"heading","attrs":{"level":level},"content":nodes}));
            }
            ParaKind::Normal => {
                flush(&mut blocks, &mut list);
                blocks.push(json!({"type":"paragraph","content":nodes}));
            }
        }
    }
    flush(&mut blocks, &mut list);
    if blocks.is_empty() {
        blocks.push(json!({"type":"paragraph"}));
    }
    json!({"type":"doc","content":blocks})
}

pub fn doc_word_count(doc: &Value) -> i64 {
    count_words(&extract_plain_text(doc))
}

// ---------------------------------------------------------------
// Shared XML helpers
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

pub(crate) fn read_zip_entry<R: std::io::Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, name: &str) -> DbResult<Option<String>> {
    use std::io::Read;
    match zip.by_name(name) {
        Ok(mut f) => {
            let mut s = String::new();
            f.read_to_string(&mut s).map_err(|e| DbError::Invalid(format!("Could not read {name}: {e}")))?;
            Ok(Some(s))
        }
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(e) => Err(DbError::Invalid(format!("Could not read {name}: {e}"))),
    }
}

pub(crate) fn open_zip<R: std::io::Read + std::io::Seek>(r: R) -> DbResult<zip::ZipArchive<R>> {
    zip::ZipArchive::new(r).map_err(|_| DbError::Invalid("This file isn't a valid .docx/.odt (not a zip archive).".into()))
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
}
