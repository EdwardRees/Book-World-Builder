use super::*;
use crate::commands::chapters::{extract_plain_text, count_words};
use crate::db::{new_id, now};
use rusqlite::{params, Connection};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct ImportChapter {
    pub kind: String,
    pub number_label: Option<String>,
    pub title: String,
    pub confidence: Option<f64>,
    pub content: Value,
    /// Author notes (from imported comments), a TipTap `doc`.
    #[serde(default)]
    pub notes: Option<Value>,
}

/// True when a picture placeholder (`importKey`) was never turned into a stored asset.
fn unresolved_image(n: &Value) -> bool {
    n.pointer("/attrs/importKey").is_some()
        || n.get("content").and_then(Value::as_array).is_some_and(|c| c.iter().any(unresolved_image))
}

const KINDS: &[&str] = &["front_matter", "part", "prologue", "introduction", "chapter", "epilogue", "back_matter"];

/// Appends the reviewed chapters to the book in one transaction. A lone, empty
/// placeholder chapter (the one a new book starts with) is replaced.
/// Returns the number of chapters created.
pub fn commit_import(
    conn: &Connection,
    book_id: &str,
    source_name: &str,
    format: &str,
    tracked_changes_found: bool,
    chapters: Vec<ImportChapter>,
    para_default: Option<ParaFormat>,
) -> DbResult<usize> {
    if chapters.is_empty() {
        return Err(DbError::Invalid("Nothing to import.".into()));
    }
    if !matches!(format, "docx" | "odt") {
        return Err(DbError::Invalid(format!("unknown import format '{format}'")));
    }
    for c in &chapters {
        if !KINDS.contains(&c.kind.as_str()) {
            return Err(DbError::Invalid(format!("unknown chapter kind '{}'", c.kind)));
        }
        if c.content.get("type").and_then(Value::as_str) != Some("doc") {
            return Err(DbError::Invalid("chapter content must be a TipTap 'doc'".into()));
        }
        if let Some(n) = &c.notes {
            if !n.is_null() && n.get("type").and_then(Value::as_str) != Some("doc") {
                return Err(DbError::Invalid("chapter notes must be a TipTap 'doc'".into()));
            }
        }
        if unresolved_image(&c.content) {
            return Err(DbError::Invalid("an imported picture was not stored; run the preview again".into()));
        }
    }
    let tx = conn.unchecked_transaction()?;
    crate::mentions::world_of_book(&tx, book_id)?; // NotFound for an unknown book

    // Drop the untouched placeholder chapter, if that's all there is.
    let existing: Vec<(String, i64, String, String)> = {
        let mut st = tx.prepare("SELECT id, word_count, title, plain_text FROM chapters WHERE book_id=?1")?;
        let rows = st.query_map([book_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    let mut was_empty = existing.is_empty();
    if let [(id, 0, title, plain)] = existing.as_slice() {
        if title == "Untitled" && plain.is_empty() {
            tx.execute("DELETE FROM chapters WHERE id=?1", [id])?;
            was_empty = true;
        }
    }

    // The import's paragraph attrs are differences from the import's own default. A book with no chapters
    // takes that default; otherwise the book keeps its default (or lack of one, so its chapters are not
    // restyled) and the imported paragraphs are rebased onto it so they still look as they did.
    let incoming = para_default.map(ParaFormat::normalised).unwrap_or_default();
    let target = if was_empty && incoming != ParaFormat::default() {
        crate::commands::book_styles::set_para_defaults(&tx, book_id, incoming.clone())?;
        incoming.clone()
    } else {
        crate::commands::book_styles::get_style_settings(&tx, book_id)?.settings.body.para_defaults.unwrap_or_default()
    };
    let rebase = target != incoming;

    let import_id = new_id();
    let ts = now();
    tx.execute(
        "INSERT INTO imports (id, book_id, source_name, format, chapter_count, tracked_changes_found, imported_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![import_id, book_id, source_name, format, chapters.len() as i64, tracked_changes_found as i64, ts],
    )?;
    let mut pos: i64 = tx.query_row("SELECT COALESCE(MAX(position),0) FROM chapters WHERE book_id=?1", [book_id], |r| r.get(0))?;
    let n = chapters.len();
    let mut new_ids = Vec::with_capacity(n);
    for c in chapters {
        pos += 1;
        let cid = new_id();
        new_ids.push(cid.clone());
        let content = if rebase { rebase_doc(c.content, &incoming, &target) } else { c.content };
        let plain = extract_plain_text(&content);
        let notes = match &c.notes {
            Some(n) if !n.is_null() => n.to_string(),
            _ => "{}".to_string(),
        };
        tx.execute(
            "INSERT INTO chapters (id, book_id, position, kind, number_label, title, content, plain_text, word_count,
                                   import_id, import_confidence, created_at, updated_at, notes)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?12,?13)",
            params![cid, book_id, pos, c.kind, c.number_label, c.title, content.to_string(), plain,
                    count_words(&plain), import_id, c.confidence, ts, notes],
        )?;
    }
    let world_id = crate::mentions::world_of_book(&tx, book_id)?;
    crate::mentions::rescan_chapters(&tx, &world_id, &new_ids)?;
    tx.commit()?;
    Ok(n)
}

/// Re-expresses each top-level paragraph's format attrs, written against `from`, against `to`, so it
/// renders the same. Headings (never under the book default) and nested paragraphs are left alone.
fn rebase_doc(mut doc: Value, from: &ParaFormat, to: &ParaFormat) -> Value {
    let Some(blocks) = doc.get_mut("content").and_then(Value::as_array_mut) else { return doc };
    for node in blocks.iter_mut().filter(|n| n.get("type").and_then(Value::as_str) == Some("paragraph")) {
        let mut attrs = node.get("attrs").and_then(Value::as_object).cloned().unwrap_or_default();
        let own: serde_json::Map<String, Value> =
            PARA_FORMAT_KEYS.iter().filter_map(|k| attrs.get(*k).filter(|v| !v.is_null()).map(|v| (k.to_string(), v.clone()))).collect();
        let Ok(own) = serde_json::from_value::<ParaFormat>(Value::Object(own)) else { continue };
        let diff = super::doc::diff_against(&own.merged_over(from), to);
        for k in PARA_FORMAT_KEYS {
            attrs.remove(*k);
        }
        if let Ok(Value::Object(d)) = serde_json::to_value(diff) {
            attrs.extend(d);
        }
        match node.as_object_mut() {
            Some(n) if attrs.is_empty() => {
                n.remove("attrs");
            }
            Some(n) => {
                n.insert("attrs".into(), Value::Object(attrs));
            }
            None => {}
        }
    }
    doc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::{create_chapter, ensure_default_book, list_chapters};
    use crate::db::open_in_memory;
    use serde_json::json;

    fn ch(kind: &str, label: Option<&str>, title: &str, text: &str) -> ImportChapter {
        ImportChapter {
            kind: kind.into(), number_label: label.map(Into::into), title: title.into(), confidence: Some(0.9),
            content: json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":text}]}]}),
            notes: None,
        }
    }

    #[test]
    fn replaces_placeholder_and_records_import() {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        create_chapter(&conn, &b.book_id, "chapter", Some("1".into()), "Untitled", None).unwrap();
        let n = commit_import(&conn, &b.book_id, "m.docx", "docx", true,
            vec![ch("introduction", None, "Introduction", "a b c"), ch("chapter", Some("1"), "Start", "d e")], None).unwrap();
        assert_eq!(n, 2);
        let list = list_chapters(&conn, &b.book_id).unwrap();
        assert_eq!(list.iter().map(|c| (c.position, c.title.as_str(), c.word_count)).collect::<Vec<_>>(),
            [(1, "Introduction", 3), (2, "Start", 2)]);
        let tracked: i64 = conn.query_row("SELECT tracked_changes_found FROM imports", [], |r| r.get(0)).unwrap();
        assert_eq!(tracked, 1);
    }

    #[test]
    fn appends_after_existing_text_and_validates() {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        let first = create_chapter(&conn, &b.book_id, "chapter", Some("1".into()), "Real", None).unwrap();
        crate::commands::chapters::save_chapter_content(&conn, &first.id,
            r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"words"}]}]}"#, 300).unwrap();
        commit_import(&conn, &b.book_id, "m.odt", "odt", false, vec![ch("chapter", Some("2"), "More", "x")], None).unwrap();
        assert_eq!(list_chapters(&conn, &b.book_id).unwrap().len(), 2);
        assert!(commit_import(&conn, &b.book_id, "m.odt", "odt", false, vec![], None).is_err());
        assert!(commit_import(&conn, &b.book_id, "m.odt", "odt", false, vec![ch("bogus", None, "x", "y")], None).is_err());
        assert!(commit_import(&conn, &b.book_id, "m.pdf", "pdf", false, vec![ch("chapter", None, "x", "y")], None).is_err());
    }

    fn pd(first: f64) -> ParaFormat {
        ParaFormat { indent_first: Some(first), space_after: Some(0.0), ..Default::default() }
    }
    fn book_default(conn: &Connection, id: &str) -> Option<ParaFormat> {
        crate::commands::book_styles::get_style_settings(conn, id).unwrap().settings.body.para_defaults
    }

    /// A chapter whose body is the given blocks.
    fn ch_doc(title: &str, blocks: Value) -> ImportChapter {
        ImportChapter { content: json!({"type":"doc","content":blocks}), ..ch("chapter", None, title, "") }
    }
    fn para_attrs(attrs: Value) -> Value {
        let mut p = json!({"type":"paragraph","content":[{"type":"text","text":"x"}]});
        if !attrs.is_null() {
            p["attrs"] = attrs;
        }
        p
    }
    fn content_of(conn: &Connection, title: &str) -> Value {
        let s: String = conn.query_row("SELECT content FROM chapters WHERE title=?1", [title], |r| r.get(0)).unwrap();
        serde_json::from_str(&s).unwrap()
    }

    #[test]
    fn the_import_default_becomes_the_book_default_of_a_new_book_only() {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        create_chapter(&conn, &b.book_id, "chapter", Some("1".into()), "Untitled", None).unwrap();
        // no default and an empty default write nothing
        commit_import(&conn, &b.book_id, "m.docx", "docx", false, vec![ch("chapter", None, "A", "x")], None).unwrap();
        commit_import(&conn, &b.book_id, "m.docx", "docx", false, vec![ch("chapter", None, "B", "x")], Some(ParaFormat::default())).unwrap();
        let rows: i64 = conn.query_row("SELECT count(*) FROM book_style_settings", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 0);
        // a book with chapters but no default keeps having none (its chapters must not be restyled);
        // the imported paragraphs carry the import's layout themselves
        commit_import(&conn, &b.book_id, "m.docx", "docx", false, vec![ch("chapter", None, "C", "x")],
            Some(ParaFormat { indent_first: Some(18.2), line_height: Some(1.52), ..Default::default() })).unwrap();
        assert_eq!(book_default(&conn, &b.book_id), None);
        assert_eq!(content_of(&conn, "C")["content"][0]["attrs"], json!({"indentFirst": 18.0, "lineHeight": 1.5}));
        assert!(content_of(&conn, "A")["content"][0].get("attrs").is_none(), "existing chapters untouched");
    }

    #[test]
    fn an_import_does_not_overwrite_the_default_of_a_book_that_already_has_chapters() {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        create_chapter(&conn, &b.book_id, "chapter", Some("1".into()), "Untitled", None).unwrap();
        commit_import(&conn, &b.book_id, "one.docx", "docx", false, vec![ch("chapter", None, "One", "x")], Some(pd(36.0))).unwrap();
        assert_eq!(book_default(&conn, &b.book_id), Some(pd(36.0)));
        commit_import(&conn, &b.book_id, "two.docx", "docx", false, vec![ch("chapter", None, "Two", "x")], Some(pd(18.0))).unwrap();
        assert_eq!(book_default(&conn, &b.book_id), Some(pd(36.0)), "the existing default is kept");
        assert_eq!(content_of(&conn, "Two")["content"][0]["attrs"], json!({"indentFirst": 18.0}), "rebased onto the book default");
    }

    #[test]
    fn an_import_with_the_same_default_keeps_its_paragraph_attrs() {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        commit_import(&conn, &b.book_id, "one.docx", "docx", false, vec![ch("chapter", None, "One", "x")], Some(pd(36.0))).unwrap();
        let blocks = json!([para_attrs(Value::Null), para_attrs(json!({"indentFirst": 0.0})), para_attrs(json!({"lineHeight": 2.0, "align": "center"}))]);
        commit_import(&conn, &b.book_id, "two.docx", "docx", false, vec![ch_doc("Two", blocks.clone())], Some(pd(36.0))).unwrap();
        assert_eq!(content_of(&conn, "Two")["content"], blocks);
    }

    #[test]
    fn an_import_with_a_different_default_is_rebased_onto_the_book_default() {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        commit_import(&conn, &b.book_id, "one.docx", "docx", false, vec![ch("chapter", None, "One", "x")], Some(pd(36.0))).unwrap();
        // the second document's own default: 18pt first line, 12pt after, double spaced
        let incoming = ParaFormat { indent_first: Some(18.0), space_after: Some(12.0), line_height: Some(2.0), ..Default::default() };
        let heading = json!({"type":"heading","attrs":{"level":2,"indentFirst":5.0},"content":[{"type":"text","text":"H"}]});
        let list = json!({"type":"bulletList","content":[{"type":"listItem","content":[{"type":"paragraph","attrs":{"indentLeft":9.0},"content":[{"type":"text","text":"i"}]}]}]});
        let blocks = json!([
            para_attrs(Value::Null),                               // typical: the incoming default
            para_attrs(json!({"indentFirst": 36.0})),              // happens to match the book's first line
            para_attrs(json!({"spaceAfter": 0.0, "align": "right"})),
            heading.clone(),
            list.clone(),
        ]);
        commit_import(&conn, &b.book_id, "two.docx", "docx", false, vec![ch_doc("Two", blocks)], Some(incoming)).unwrap();
        assert_eq!(book_default(&conn, &b.book_id), Some(pd(36.0)));
        let c = content_of(&conn, "Two")["content"].clone();
        // book default is indentFirst 36, spaceAfter 0: each paragraph renders exactly as in its source
        assert_eq!(c[0]["attrs"], json!({"indentFirst": 18.0, "spaceAfter": 12.0, "lineHeight": 2.0}));
        assert_eq!(c[1]["attrs"], json!({"spaceAfter": 12.0, "lineHeight": 2.0}));
        assert_eq!(c[2]["attrs"], json!({"indentFirst": 18.0, "lineHeight": 2.0, "align": "right"}));
        assert_eq!(c[3], heading, "headings are not diffed against the book default");
        assert_eq!(c[4], list, "nested paragraphs are untouched");
    }

    #[test]
    fn an_import_into_a_book_with_chapters_but_no_default_leaves_them_alone() {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        let first = create_chapter(&conn, &b.book_id, "chapter", Some("1".into()), "Mine", None).unwrap();
        let mine = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"words"}]}]}"#;
        crate::commands::chapters::save_chapter_content(&conn, &first.id, mine, 300).unwrap();
        let blocks = json!([para_attrs(Value::Null), para_attrs(json!({"indentFirst": 0.0}))]);
        commit_import(&conn, &b.book_id, "m.docx", "docx", false, vec![ch_doc("New", blocks)],
            Some(ParaFormat { indent_first: Some(18.0), line_height: Some(1.5), ..Default::default() })).unwrap();
        assert_eq!(book_default(&conn, &b.book_id), None, "no default written");
        assert_eq!(content_of(&conn, "Mine"), serde_json::from_str::<Value>(mine).unwrap());
        let c = content_of(&conn, "New")["content"].clone();
        assert_eq!(c[0]["attrs"], json!({"indentFirst": 18.0, "lineHeight": 1.5}));
        assert_eq!(c[1]["attrs"], json!({"indentFirst": 0.0, "lineHeight": 1.5}));
    }

    #[test]
    fn an_import_into_a_book_without_chapters_replaces_its_default() {
        use crate::commands::book_styles::update_style_settings;
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        // Only the untouched placeholder chapter: the book counts as empty.
        create_chapter(&conn, &b.book_id, "chapter", Some("1".into()), "Untitled", None).unwrap();
        update_style_settings(&conn, &b.book_id, &json!({"scene_break_glyph": "~", "body": {"para_defaults": {"indentFirst": 36, "align": "justify"}}})).unwrap();
        commit_import(&conn, &b.book_id, "m.docx", "docx", false, vec![ch("chapter", None, "One", "x")], Some(pd(18.0))).unwrap();
        assert_eq!(book_default(&conn, &b.book_id), Some(pd(18.0)), "replaced whole: no align left over");
        let st = crate::commands::book_styles::get_style_settings(&conn, &b.book_id).unwrap().settings;
        assert_eq!(st.scene_break_glyph, "~", "the rest of the style is kept");
        // A book with no chapters at all, too.
        let b2 = crate::commands::books::create_book(&conn, &b.world_id, "Two", None, None).unwrap();
        conn.execute("DELETE FROM chapters WHERE book_id=?1", [&b2.book_id]).unwrap();
        update_style_settings(&conn, &b2.book_id, &json!({"body": {"para_defaults": {"indentFirst": 36}}})).unwrap();
        commit_import(&conn, &b2.book_id, "m.docx", "docx", false, vec![ch("chapter", None, "One", "x")], Some(pd(9.0))).unwrap();
        assert_eq!(book_default(&conn, &b2.book_id), Some(pd(9.0)));
        // an import with no default of its own keeps the book's, and its paragraphs are rebased onto it
        let b3 = crate::commands::books::create_book(&conn, &b.world_id, "Three", None, None).unwrap();
        conn.execute("DELETE FROM chapters WHERE book_id=?1", [&b3.book_id]).unwrap();
        update_style_settings(&conn, &b3.book_id, &json!({"body": {"para_defaults": {"indentFirst": 36}}})).unwrap();
        commit_import(&conn, &b3.book_id, "m.docx", "docx", false, vec![ch("chapter", None, "Plain", "x")], None).unwrap();
        assert_eq!(book_default(&conn, &b3.book_id), Some(ParaFormat { indent_first: Some(36.0), ..Default::default() }));
        assert_eq!(content_of(&conn, "Plain")["content"][0]["attrs"], json!({"indentFirst": 0.0}));
    }

    #[test]
    fn a_failed_import_writes_no_default() {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        let bad = ImportChapter { content: json!({"type":"doc","content":[{"type":"image","attrs":{"importKey":"k"}}]}), ..ch("chapter", None, "x", "y") };
        assert!(commit_import(&conn, &b.book_id, "m.docx", "docx", false, vec![bad], Some(pd(18.0))).is_err());
        assert_eq!(book_default(&conn, &b.book_id), None);
    }

    #[test]
    fn imports_into_the_chosen_book_only() {
        use crate::commands::books::create_book;
        let conn = open_in_memory().unwrap();
        let b1 = ensure_default_book(&conn).unwrap();
        let b2 = create_book(&conn, &b1.world_id, "Two", None, None).unwrap();
        create_chapter(&conn, &b1.book_id, "chapter", Some("1".into()), "Mine", None).unwrap();
        create_chapter(&conn, &b2.book_id, "chapter", Some("1".into()), "Untitled", None).unwrap();
        let e = crate::commands::entries::create_entry(&conn, &b1.world_id, "character", "Mira").unwrap().summary.id;
        commit_import(&conn, &b2.book_id, "two.docx", "docx", false, vec![ch("chapter", Some("1"), "Landfall", "Mira lands"), ch("chapter", Some("2"), "Camp", "x")], None).unwrap();
        let t = |id: &str| list_chapters(&conn, id).unwrap().into_iter().map(|c| c.title).collect::<Vec<_>>();
        assert_eq!(t(&b1.book_id), ["Mine"], "the other book is untouched");
        assert_eq!(t(&b2.book_id), ["Landfall", "Camp"], "the placeholder in the target book was replaced");
        let imports: Vec<String> = conn.prepare("SELECT book_id FROM imports").unwrap().query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap();
        assert_eq!(imports, [b2.book_id.clone()]);
        // mentions are indexed world-wide, so the entry now appears in book 2
        let ap = crate::commands::entries::entry_appearances(&conn, &e).unwrap();
        assert_eq!(ap.len(), 1);
        assert_eq!(ap[0].book_id, b2.book_id);
        assert!(matches!(commit_import(&conn, "nope", "x.docx", "docx", false, vec![ch("chapter", None, "x", "y")], None), Err(DbError::NotFound(_))));
    }
}
