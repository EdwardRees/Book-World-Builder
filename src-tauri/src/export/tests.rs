//! Export tests: the DOCX -> import round trip (IDEA.md 4.11), package validity, options, alt-text gate.

use super::*;
use crate::commands::assets::{import_asset, update_asset_alt};
use crate::commands::books::update_book_style;
use crate::commands::chapters::{create_chapter, ensure_default_book, extract_plain_text, save_chapter_content, update_chapter_breakdown, BreakdownUpdate};
use crate::db::open_in_memory;
use crate::import::preview_from_bytes;
use serde_json::json;
use std::io::Read;

/// A real 40x40 PNG (valid CRCs and zlib data), so converters such as LibreOffice can open it too.
pub(super) const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x28, 0x00, 0x00, 0x00, 0x28, 0x08, 0x02, 0x00, 0x00, 0x00, 0x03, 0x9c, 0x2f, 0x3a, 0x00, 0x00, 0x00, 0x2e, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0xed, 0xcd, 0xb1, 0x09, 0x00, 0x00, 0x08, 0x03, 0xb0, 0x1e, 0xd6, 0xff, 0xf1, 0x2c, 0x9f, 0x10, 0x5c, 0x02, 0xd9, 0x93, 0x69, 0x5f, 0x44, 0x2c, 0x16, 0x8b, 0xc5, 0x62, 0xb1, 0x58, 0x2c, 0x16, 0x8b, 0xc5, 0x62, 0xb1, 0x58, 0x2c, 0xbe, 0xb3, 0x12, 0x26, 0xd0, 0x6a, 0x84, 0x63, 0x84, 0x6f, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82];

pub(super) struct Tmp(pub(super) PathBuf);
impl Tmp {
    pub(super) fn new() -> Tmp {
        let p = std::env::temp_dir().join(format!("wf-export-test-{}", new_id()));
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) struct Fx {
    pub(super) c: Connection,
    pub(super) book_id: String,
    pub(super) world_id: String,
    pub(super) t: Tmp,
    pub(super) data: PathBuf,
}

pub(super) fn fx() -> Fx {
    let c = open_in_memory().unwrap();
    let b = ensure_default_book(&c).unwrap();
    let t = Tmp::new();
    let data = t.0.join("data");
    std::fs::create_dir_all(data.join("assets")).unwrap();
    Fx { c, book_id: b.book_id, world_id: b.world_id, t, data }
}

pub(super) fn text(s: &str) -> Value {
    json!({"type":"text","text":s})
}
pub(super) fn marked(s: &str, marks: &[&str]) -> Value {
    json!({"type":"text","text":s,"marks":marks.iter().map(|m| json!({"type":m})).collect::<Vec<_>>()})
}
pub(super) fn p(nodes: Vec<Value>) -> Value {
    json!({"type":"paragraph","content":nodes})
}
pub(super) fn doc(blocks: Vec<Value>) -> Value {
    json!({"type":"doc","content":blocks})
}

impl Fx {
    pub(super) fn add(&self, kind: &str, label: Option<&str>, title: &str, content: Value) -> String {
        let ch = create_chapter(&self.c, &self.book_id, kind, label.map(Into::into), title, None).unwrap();
        save_chapter_content(&self.c, &ch.id, &content.to_string(), 300).unwrap();
        ch.id
    }
    fn export(&self, opts: &ExportOptions) -> Vec<u8> {
        export_docx_bytes(&self.c, &self.data, &self.book_id, opts).unwrap().bytes
    }
    pub(super) fn image(&self, name: &str, alt: &str) -> String {
        let src = self.t.0.join(name);
        std::fs::write(&src, [PNG, name.as_bytes()].concat()).unwrap(); // trailing bytes keep each file distinct
        let a = import_asset(&self.c, &self.data, &self.world_id, &src).unwrap();
        if !alt.is_empty() {
            update_asset_alt(&self.c, &a.id, alt).unwrap();
        }
        a.id
    }
}

pub(super) fn bare() -> ExportOptions {
    ExportOptions { title_page: false, toc: false, ..Default::default() }
}

pub(super) fn part(bytes: &[u8], name: &str) -> Option<String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut f = z.by_name(name).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    Some(s)
}

pub(super) fn sample_book(f: &Fx) -> Vec<String> {
    vec![
        f.add("introduction", None, "Introduction", doc(vec![
            p(vec![text("Welcome, "), marked("dear", &["bold"]), text(" reader & friend <3.")]),
            p(vec![text("Line one"), json!({"type":"hardBreak"}), text("line two")]),
        ])),
        f.add("chapter", Some("1"), "The Beginning", doc(vec![
            p(vec![marked("It was", &["italic", "underline"]), text(" a dark night.")]),
            json!({"type":"heading","attrs":{"level":2},"content":[text("A section")]}),
            json!({"type":"bulletList","content":[
                {"type":"listItem","content":[p(vec![text("first")])]},
                {"type":"listItem","content":[p(vec![text("second")]),
                    {"type":"bulletList","content":[{"type":"listItem","content":[p(vec![text("nested")])]}]}]}]}),
            json!({"type":"sceneBreak","attrs":{"style":"default"}}),
            json!({"type":"orderedList","attrs":{"start":1},"content":[
                {"type":"listItem","content":[p(vec![text("one")])]},
                {"type":"listItem","content":[p(vec![text("two")])]}]}),
            json!({"type":"blockquote","content":[p(vec![marked("Quoted words.", &["smallCaps"])])]}),
            p(vec![text("Morning came.")]),
        ])),
        f.add("chapter", Some("2"), "The Road", doc(vec![p(vec![text("Onward.")]), json!({"type":"sceneBreak","attrs":{"style":"fleuron"}}), p(vec![text("Further.")])])),
        f.add("chapter", Some("12"), "Rain: a study", doc(vec![p(vec![text("It rained.")])])),
        f.add("epilogue", None, "Epilogue", doc(vec![p(vec![text("The end.")])])),
    ]
}

pub(super) fn parse_all_xml(bytes: &[u8]) {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        if !(name.ends_with(".xml") || name.ends_with(".rels")) {
            continue;
        }
        let mut s = String::new();
        f.read_to_string(&mut s).unwrap();
        let mut r = quick_xml::Reader::from_str(&s);
        let mut depth = 0i32;
        loop {
            match r.read_event().unwrap_or_else(|e| panic!("{name} is not well-formed: {e}")) {
                quick_xml::events::Event::Start(_) => depth += 1,
                quick_xml::events::Event::End(_) => depth -= 1,
                quick_xml::events::Event::Eof => break,
                _ => {}
            }
        }
        assert_eq!(depth, 0, "{name} unbalanced");
    }
}

#[test]
fn heading_text_follows_the_book_convention() {
    let c = |kind: &str, label: Option<&str>, title: &str| docx::chapter_heading(&ExportChapter {
        id: String::new(), kind: kind.into(), number_label: label.map(Into::into), title: title.into(), content: Value::Null, notes: Value::Null,
    });
    assert_eq!(c("chapter", Some("3"), "The Road"), "Chapter 3. The Road");
    assert_eq!(c("chapter", Some("7"), ""), "Chapter 7");
    assert_eq!(c("chapter", None, "Orphan"), "Orphan");
    assert_eq!(c("chapter", Some(" "), "Orphan"), "Orphan");
    assert_eq!(c("introduction", None, "Introduction"), "Introduction");
    assert_eq!(c("epilogue", Some("9"), "Epilogue"), "Epilogue");
    assert_eq!(c("prologue", None, ""), "Prologue");
}

/// IDEA.md 4.11: export, then import the result. Chapter list and text must match.
#[test]
fn round_trip_through_the_importer() {
    let f = fx();
    let ids = sample_book(&f);
    let bytes = f.export(&bare());
    let prev = preview_from_bytes("Book.docx", &bytes).unwrap();

    let got: Vec<_> = prev.chapters.iter().map(|c| (c.kind.as_str(), c.number_label.as_deref(), c.title.as_str())).collect();
    assert_eq!(got, [
        ("introduction", None, "Introduction"),
        ("chapter", Some("1"), "The Beginning"),
        ("chapter", Some("2"), "The Road"),
        ("chapter", Some("12"), "Rain: a study"),
        ("epilogue", None, "Epilogue"),
    ]);
    // Heading 1 plus a clean "Chapter N. Title" pattern: detected with full confidence, nothing to review.
    for c in &prev.chapters {
        assert!(!c.needs_review, "{} needs review (confidence {})", c.title, c.confidence);
    }
    for (id, imported) in ids.iter().zip(&prev.chapters) {
        let original = crate::commands::chapters::get_chapter(&f.c, id).unwrap();
        let orig_doc: Value = serde_json::from_str(&original.content).unwrap();
        assert_eq!(extract_plain_text(&imported.content), extract_plain_text(&orig_doc), "text of {}", imported.title);
    }
    // Lists, quotes and scene breaks survive in the forms the importer knows.
    let ch1 = serde_json::to_string(&prev.chapters[1].content).unwrap();
    assert!(ch1.contains("bulletList") && ch1.contains("sceneBreak"));
    // Round-trip normalisations (documented): ordered lists come back as bullet lists, in-chapter
    // headings shift one level (Heading N -> level N+1, max 3), scene-break styles become 'default'.
}

/// The title page and the TOC placeholder are not chapters: only the title page comes back, as front matter.
#[test]
fn title_page_and_toc_do_not_disturb_chapter_detection() {
    let f = fx();
    sample_book(&f);
    update_book_style_title(&f);
    let plain = preview_from_bytes("a.docx", &f.export(&bare())).unwrap();
    let full = preview_from_bytes("b.docx", &f.export(&ExportOptions { title_page: true, toc: true, ..Default::default() })).unwrap();
    assert_eq!(full.chapters.len(), plain.chapters.len() + 1);
    assert_eq!(full.chapters[0].kind, "front_matter");
    let front = extract_plain_text(&full.chapters[0].content);
    assert!(front.contains("The Tide") && front.contains("A. Writer") && front.contains("A tale of water"), "{front}");
    assert!(!front.contains("Update Field"), "TOC placeholder leaked into the text: {front}");
    let rest: Vec<_> = full.chapters[1..].iter().map(|c| (c.kind.clone(), c.number_label.clone(), c.title.clone())).collect();
    let base: Vec<_> = plain.chapters.iter().map(|c| (c.kind.clone(), c.number_label.clone(), c.title.clone())).collect();
    assert_eq!(rest, base);
    // TOC only: no extra chapter at all.
    let toc_only = preview_from_bytes("c.docx", &f.export(&ExportOptions { title_page: false, toc: true, ..Default::default() })).unwrap();
    assert_eq!(toc_only.chapters.len(), plain.chapters.len());
}

pub(super) fn update_book_style_title(f: &Fx) {
    crate::commands::books::update_book(&f.c, &f.book_id, crate::commands::books::BookUpdate {
        title: Some("The Tide".into()), author: Some(Some("A. Writer".into())), ..Default::default()
    }).unwrap();
    f.c.execute("UPDATE books SET subtitle='A tale of water' WHERE id=?1", [&f.book_id]).unwrap();
}

#[test]
fn package_has_required_parts_and_consistent_references() {
    let f = fx();
    sample_book(&f);
    let asset = f.image("pic.png", "A red square");
    let orn = f.image("orn.png", "");
    update_book_style(&f.c, &f.book_id, &json!({"scene_break":{"style":"asset","asset_id":orn}})).unwrap();
    f.add("chapter", Some("13"), "Pictures", doc(vec![
        json!({"type":"image","attrs":{"assetId":asset,"alt":"","caption":"A caption"}}),
        json!({"type":"sceneBreak","attrs":{"style":"default"}}),
    ]));
    let ch = crate::commands::chapters::list_chapters(&f.c, &f.book_id).unwrap();
    update_chapter_breakdown(&f.c, &ch[1].id, BreakdownUpdate { notes: Some(doc(vec![p(vec![text("Check the timeline.")])]).to_string()), ..Default::default() }).unwrap();
    let bytes = f.export(&ExportOptions { toc: true, notes: "comments".into(), ..Default::default() });

    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
    let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().to_string()).collect();
    for required in ["[Content_Types].xml", "_rels/.rels", "word/document.xml", "word/styles.xml", "word/numbering.xml", "word/settings.xml", "word/_rels/document.xml.rels", "word/comments.xml", "word/footer1.xml", "docProps/core.xml"] {
        assert!(names.iter().any(|n| n == required), "missing {required}; have {names:?}");
    }
    // one media file per distinct asset (ornament + picture), no duplicates
    let media: Vec<_> = names.iter().filter(|n| n.starts_with("word/media/")).collect();
    assert_eq!(media.len(), 2, "{names:?}");
    drop(z);
    parse_all_xml(&bytes);

    // Every relationship target exists; every r:id / r:embed used in the document is declared.
    let rels = part(&bytes, "word/_rels/document.xml.rels").unwrap();
    let docxml = part(&bytes, "word/document.xml").unwrap();
    let mut declared = vec![];
    for chunk in rels.split("<Relationship ").skip(1) {
        let attr = |k: &str| chunk.split(&format!("{k}=\"")).nth(1).unwrap().split('"').next().unwrap().to_string();
        declared.push(attr("Id"));
        assert!(names.contains(&format!("word/{}", attr("Target"))), "dangling target {}", attr("Target"));
    }
    for key in ["r:embed=\"", "r:id=\""] {
        for used in docxml.split(key).skip(1).map(|s| s.split('"').next().unwrap()) {
            assert!(declared.iter().any(|d| d == used), "{used} not declared");
        }
    }
    // Every part has a content type (Default by extension, or an Override).
    let ct = part(&bytes, "[Content_Types].xml").unwrap();
    for n in names.iter().filter(|n| *n != "[Content_Types].xml") {
        let ext = n.rsplit('.').next().unwrap();
        assert!(ct.contains(&format!("Extension=\"{ext}\"")) || ct.contains(&format!("PartName=\"/{n}\"")), "no content type for {n}");
    }
    // docPr ids are unique and alt text is carried.
    let ids: Vec<&str> = docxml.split("<wp:docPr id=\"").skip(1).map(|s| s.split('"').next().unwrap()).collect();
    let mut uniq = ids.clone();
    uniq.sort();
    uniq.dedup();
    assert_eq!(ids.len(), uniq.len());
    assert!(docxml.contains("descr=\"A red square\""), "asset alt text becomes the picture description");
    assert!(docxml.contains("A caption"));
    // TOC field + updateFields, real Heading 1 with page break before, comment anchored on the heading.
    assert!(docxml.contains("TOC \\o \"1-1\""));
    assert!(part(&bytes, "word/settings.xml").unwrap().contains("updateFields"));
    let styles = part(&bytes, "word/styles.xml").unwrap();
    assert!(styles.contains(r#"w:styleId="Heading1""#) && styles.contains("<w:pageBreakBefore/>"));
    assert!(docxml.contains("<w:commentReference") && part(&bytes, "word/comments.xml").unwrap().contains("Check the timeline."));
    // numbering: every ordered list owns a num with a start override; numPr is on the paragraphs themselves.
    assert!(part(&bytes, "word/numbering.xml").unwrap().contains("startOverride"));
    assert!(docxml.contains("<w:numPr>"));
}

#[test]
fn no_numbering_comments_or_media_parts_when_unused() {
    let f = fx();
    f.add("chapter", Some("1"), "Plain", doc(vec![p(vec![text("Hi")])]));
    let b = f.export(&bare());
    for gone in ["word/numbering.xml", "word/comments.xml"] {
        assert!(part(&b, gone).is_none(), "{gone} should be absent");
    }
    parse_all_xml(&b);
    assert!(!part(&b, "word/settings.xml").unwrap().contains("updateFields"));
}

#[test]
fn ordered_lists_restart_and_honour_start() {
    let f = fx();
    let ol = |start: i64| json!({"type":"orderedList","attrs":{"start":start},"content":[{"type":"listItem","content":[p(vec![text("x")])]}]});
    f.add("chapter", Some("1"), "Lists", doc(vec![ol(1), p(vec![text("between")]), ol(5)]));
    let n = part(&f.export(&bare()), "word/numbering.xml").unwrap();
    assert!(n.contains(r#"<w:num w:numId="2"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/>"#), "{n}");
    assert!(n.contains(r#"w:numId="3""#) && n.contains(r#"<w:startOverride w:val="5"/>"#));
}

#[test]
fn scene_break_styles_resolve_like_the_editor() {
    let f = fx();
    let orn = f.image("orn.png", "");
    f.add("chapter", Some("1"), "Breaks", doc(vec![
        json!({"type":"sceneBreak","attrs":{"style":"***"}}),
        json!({"type":"sceneBreak","attrs":{"style":"fleuron"}}),
        json!({"type":"sceneBreak","attrs":{"style":"asset","assetId":"deleted"}}),
        json!({"type":"sceneBreak","attrs":{"style":"default"}}),
    ]));
    let d = part(&f.export(&bare()), "word/document.xml").unwrap();
    assert_eq!(d.matches("* * *").count(), 3, "***, dangling asset and default(***) all give '* * *'");
    assert_eq!(d.matches("❦").count(), 1);
    // the book default flips 'default' to an embedded ornament, with fallback alt text
    update_book_style(&f.c, &f.book_id, &json!({"scene_break":{"style":"asset","asset_id":orn}})).unwrap();
    let b = f.export(&bare());
    let d = part(&b, "word/document.xml").unwrap();
    assert!(d.contains("<w:drawing>") && d.contains("descr=\"Scene break ornament\""));
    assert!(d.contains("w:val=\"center\""));
    update_book_style(&f.c, &f.book_id, &json!({"scene_break":{"style":"fleuron"}})).unwrap();
    assert_eq!(part(&f.export(&bare()), "word/document.xml").unwrap().matches("❦").count(), 2);
}

#[test]
fn letters_and_text_threads_export_as_styled_paragraph_groups() {
    let f = fx();
    let msg = |side: &str, who: &str, body: Vec<Value>| json!({"type":"textMessage","attrs":{"side":side},"content":[
        {"type":"textSender","content":if who.is_empty() { vec![] } else { vec![text(who)] }},
        {"type":"textBody","content":body}]});
    f.add("chapter", Some("1"), "Customs", doc(vec![
        p(vec![text("Plain.")]),
        json!({"type":"letter","content":[p(vec![text("Dear Mara,")]), p(vec![marked("Come ", &["italic"]), text("home & rest.")])]}),
        json!({"type":"textThread","content":[
            msg("left", "Mara", vec![text("On my way")]),
            msg("right", "Jonas", vec![text("See you <soon>")]),
            msg("left", "", vec![]),
            msg("left", "", vec![text("no sender")])]}),
    ]));
    let bytes = f.export(&bare());
    parse_all_xml(&bytes);
    let d = part(&bytes, "word/document.xml").unwrap();
    assert_eq!(d.matches(r#"<w:pStyle w:val="Letter"/>"#).count(), 2);
    assert!(d.contains("Dear Mara,") && d.contains("home &amp; rest."));
    assert_eq!(d.matches(r#"<w:pStyle w:val="TextThread"/>"#).count(), 2, "empty message dropped; left messages");
    assert_eq!(d.matches(r#"<w:pStyle w:val="TextThreadRight"/>"#).count(), 1);
    assert!(d.contains("Mara: ") && d.contains("Jonas: ") && d.contains("See you &lt;soon&gt;"));
    assert!(d.contains("no sender") && !d.contains(": no sender"));
    let st = part(&bytes, "word/styles.xml").unwrap();
    for id in ["Letter", "TextThread", "TextThreadRight"] {
        assert!(st.contains(&format!(r#"w:styleId="{id}""#)), "{id} style defined");
    }
}

#[test]
fn alt_text_gate_refuses_then_allows_with_override() {
    let f = fx();
    let bare_img = f.image("bare.png", "");
    let c1 = f.add("chapter", Some("1"), "One", doc(vec![json!({"type":"image","attrs":{"assetId":bare_img,"alt":"","caption":""}})]));
    f.add("chapter", Some("2"), "Two", doc(vec![p(vec![text("no images here")])]));
    let dest = f.t.0.join("out.docx");

    let r = export_docx_to_file(&f.c, &f.data, &f.book_id, &dest, &ExportOptions::default()).unwrap();
    assert!(!r.saved && r.path.is_none());
    assert_eq!(r.missing_alt.len(), 1);
    assert_eq!(r.missing_alt[0].chapter_id, c1);
    assert!(!dest.exists(), "nothing may be written when refused");

    // Only the selected chapters matter.
    let ch = crate::commands::chapters::list_chapters(&f.c, &f.book_id).unwrap();
    let only2 = ExportOptions { chapter_ids: Some(vec![ch[1].id.clone()]), ..Default::default() };
    assert!(export_docx_to_file(&f.c, &f.data, &f.book_id, &dest, &only2).unwrap().saved);
    std::fs::remove_file(&dest).unwrap();

    let r = export_docx_to_file(&f.c, &f.data, &f.book_id, &dest, &ExportOptions { allow_missing_alt: true, ..Default::default() }).unwrap();
    assert!(r.saved && r.missing_alt.len() == 1 && !r.warnings.is_empty());
    let bytes = std::fs::read(&dest).unwrap();
    assert!(part(&bytes, "word/document.xml").unwrap().contains(r#"descr="""#));

    // An image's own alt text is used in preference to the asset's, and satisfies the gate.
    let d2 = f.t.0.join("out2.docx");
    let fixed = f.add("chapter", Some("3"), "Three", doc(vec![json!({"type":"image","attrs":{"assetId":bare_img,"alt":"Own alt","caption":""}})]));
    let only3 = ExportOptions { chapter_ids: Some(vec![fixed]), ..Default::default() };
    assert!(export_docx_to_file(&f.c, &f.data, &f.book_id, &d2, &only3).unwrap().saved);
    assert!(part(&std::fs::read(&d2).unwrap(), "word/document.xml").unwrap().contains(r#"descr="Own alt""#));
}

#[test]
fn chapter_selection_validated_and_ordered_by_book_position() {
    let f = fx();
    let ids = sample_book(&f);
    let opts = ExportOptions { chapter_ids: Some(vec![ids[4].clone(), ids[1].clone()]), title_page: false, ..Default::default() };
    let prev = preview_from_bytes("x.docx", &f.export(&opts)).unwrap();
    let titles: Vec<_> = prev.chapters.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["The Beginning", "Epilogue"]);
    let bad = ExportOptions { chapter_ids: Some(vec!["nope".into()]), ..Default::default() };
    assert!(matches!(export_docx_bytes(&f.c, &f.data, &f.book_id, &bad), Err(DbError::NotFound(_))));
    let none = ExportOptions { chapter_ids: Some(vec![]), ..Default::default() };
    assert!(export_docx_bytes(&f.c, &f.data, &f.book_id, &none).is_err());
    let bad = ExportOptions { layout: "weird".into(), ..Default::default() };
    assert!(export_docx_bytes(&f.c, &f.data, &f.book_id, &bad).is_err());
    let bad = ExportOptions { notes: "inline".into(), ..Default::default() };
    assert!(export_docx_bytes(&f.c, &f.data, &f.book_id, &bad).is_err());
}

#[test]
fn layout_presets_change_the_styles() {
    let f = fx();
    f.add("chapter", Some("1"), "One", doc(vec![p(vec![text("Hi")])]));
    let m = part(&f.export(&ExportOptions { layout: "manuscript".into(), ..bare() }), "word/styles.xml").unwrap();
    assert!(m.contains("Times New Roman") && m.contains(r#"w:line="480""#) && m.contains(r#"w:firstLine="720""#));
    let c = part(&f.export(&ExportOptions { layout: "clean".into(), ..bare() }), "word/styles.xml").unwrap();
    assert!(c.contains("Georgia") && c.contains(r#"w:line="276""#) && !c.contains("firstLine"));
}

#[test]
fn text_is_escaped_and_invalid_characters_dropped() {
    let f = fx();
    f.add("chapter", Some("1"), "A & B <C>", doc(vec![p(vec![text("a < b && \"c\" \u{0} \u{8} d\te")])]));
    let b = f.export(&bare());
    parse_all_xml(&b);
    let prev = preview_from_bytes("x.docx", &b).unwrap();
    assert_eq!(prev.chapters[0].title, "A & B <C>");
    assert_eq!(extract_plain_text(&prev.chapters[0].content), "a < b && \"c\"   d e");
}

#[test]
fn destination_checks_and_atomic_write() {
    let t = Tmp::new();
    let ok = t.0.join("book.DOCX");
    assert!(check_dest_ext(&ok, "docx").is_ok());
    assert!(check_dest_ext(Path::new("relative.docx"), "docx").is_err());
    assert!(check_dest_ext(&t.0.join("book.txt"), "docx").is_err());
    assert!(check_dest_ext(&t.0.join(".docx"), "docx").is_err());
    assert!(check_dest_ext(&t.0.join("missing-dir").join("a.docx"), "docx").is_err());
    assert!(check_dest_ext(&t.0.join("x").join("..").join("a.docx"), "docx").is_err());
    let dir_named = t.0.join("folder.docx");
    std::fs::create_dir(&dir_named).unwrap();
    assert!(check_dest_ext(&dir_named, "docx").is_err());

    std::fs::write(&ok, b"old").unwrap();
    write_atomic(&ok, b"new").unwrap();
    assert_eq!(std::fs::read(&ok).unwrap(), b"new");
    // an unrelated file with a .tmp name is untouched and no temp files are left behind
    std::fs::write(t.0.join("Book.tmp"), b"mine").unwrap();
    write_atomic(&ok, b"newer").unwrap();
    assert_eq!(std::fs::read(t.0.join("Book.tmp")).unwrap(), b"mine");
    let leftovers: Vec<_> = std::fs::read_dir(&t.0).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".tmp") && n != "Book.tmp").collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn a_missing_image_file_becomes_a_placeholder_not_a_failure() {
    let f = fx();
    let id = f.image("gone.png", "Gone");
    f.add("chapter", Some("1"), "One", doc(vec![json!({"type":"image","attrs":{"assetId":id,"alt":"","caption":""}})]));
    for e in std::fs::read_dir(f.data.join("assets")).unwrap().flatten() {
        std::fs::remove_file(e.path()).unwrap();
    }
    let built = export_docx_bytes(&f.c, &f.data, &f.book_id, &bare()).unwrap();
    assert!(part(&built.bytes, "word/document.xml").unwrap().contains("Image unavailable"));
    assert!(built.warnings.iter().any(|w| w.contains("could not be read")));
}

/// Manual aid, not part of the normal run: `WF_SAMPLE_OUT=/path/sample.docx cargo test write_sample -- --ignored`.
#[test]
#[ignore]
fn write_sample_docx_for_manual_checks() {
    let Ok(out) = std::env::var("WF_SAMPLE_OUT") else { return };
    let f = fx();
    sample_book(&f);
    update_book_style_title(&f);
    let pic = f.image("pic.png", "A red square");
    f.add("chapter", Some("13"), "Pictures", doc(vec![p(vec![text("Before the picture.")]), json!({"type":"image","attrs":{"assetId":pic,"alt":"","caption":"A red square"}}), p(vec![text("After.")])]));
    let ch = crate::commands::chapters::list_chapters(&f.c, &f.book_id).unwrap();
    update_chapter_breakdown(&f.c, &ch[1].id, BreakdownUpdate { notes: Some(doc(vec![p(vec![text("Author note on chapter one.")])]).to_string()), ..Default::default() }).unwrap();
    let opts = ExportOptions { toc: true, notes: "comments".into(), layout: std::env::var("WF_LAYOUT").unwrap_or("manuscript".into()), ..Default::default() };
    std::fs::write(out, export_docx_bytes(&f.c, &f.data, &f.book_id, &opts).unwrap().bytes).unwrap();
}

#[test]
fn export_covers_only_the_chosen_book() {
    let f = fx();
    let b2 = crate::commands::books::create_book(&f.c, &f.world_id, "Book Two", Some("The sequel".into()), Some("A. Writer".into())).unwrap();
    for (book, title) in [(&f.book_id, "First book chapter"), (&b2.book_id, "Second book chapter")] {
        let ch = create_chapter(&f.c, book, "chapter", Some("1".into()), title, None).unwrap();
        save_chapter_content(&f.c, &ch.id, &json!({"type":"doc","content":[{"type":"paragraph","content":[text(title)]}]}).to_string(), 300).unwrap();
    }
    let titles = |id: &str| load_chapters(&f.c, id, None).unwrap().into_iter().map(|c| c.title).collect::<Vec<_>>();
    assert_eq!(titles(&f.book_id), ["First book chapter"]);
    assert_eq!(titles(&b2.book_id), ["Second book chapter"]);
    let book = load_book(&f.c, &b2.book_id, false).unwrap();
    assert_eq!((book.title.as_str(), book.author.as_deref()), ("Book Two", Some("A. Writer")));
    let built = export_docx_bytes(&f.c, &f.data, &b2.book_id, &ExportOptions::default()).unwrap();
    let prev = preview_from_bytes("Two.docx", &built.bytes).unwrap();
    let all = serde_json::to_string(&prev.chapters.iter().map(|c| &c.content).collect::<Vec<_>>()).unwrap();
    assert!(all.contains("Second book chapter") && !all.contains("First book chapter"), "the other book's text must not leak in");
}

// ---- book layout (per-book style settings) ----

pub(super) fn book_opts() -> ExportOptions {
    ExportOptions { layout: "book".into(), title_page: false, toc: false, ..Default::default() }
}
pub(super) fn set_style(f: &Fx, patch: Value) {
    crate::commands::book_styles::update_style_settings(&f.c, &f.book_id, &patch).unwrap();
}
pub(super) fn chapter_list(p: &crate::import::ImportPreview) -> Vec<(String, Option<String>, String)> {
    p.chapters.iter().filter(|c| c.kind != "front_matter").map(|c| (c.kind.clone(), c.number_label.clone(), c.title.clone())).collect()
}

#[test]
fn book_layout_uses_the_default_style_when_nothing_is_saved() {
    let f = fx();
    sample_book(&f);
    let bytes = f.export(&book_opts());
    parse_all_xml(&bytes);
    let d = part(&bytes, "word/document.xml").unwrap();
    // trade 152 x 229 mm, margins 20 / 15 / 20 / 20 mm (inner = left, outer = right)
    assert!(d.contains(r#"<w:pgSz w:w="8617" w:h="12983"/>"#), "{d}");
    assert!(d.contains(r#"w:top="1134" w:right="850" w:bottom="1134" w:left="1134""#));
    let s = part(&bytes, "word/styles.xml").unwrap();
    assert!(s.contains(r#"w:ascii="Georgia""#) && s.contains(r#"<w:sz w:val="22"/>"#) && s.contains(r#"w:line="336""#));
    assert!(s.contains(r#"<w:ind w:firstLine="330"/>"#), "indent paragraphs");
    assert!(s.contains("<w:pageBreakBefore/>"));
    assert!(part(&bytes, "word/settings.xml").unwrap().contains("<w:mirrorMargins/>"));
    assert!(d.contains("Chapter 1. The Beginning") && d.contains("Chapter 12. Rain: a study"));
}

#[test]
fn manuscript_and_clean_layouts_ignore_the_style_settings() {
    let f = fx();
    sample_book(&f);
    let strip = |b: Vec<u8>| ["word/document.xml", "word/styles.xml", "word/settings.xml"].map(|n| part(&b, n).unwrap());
    let before = strip(f.export(&ExportOptions { layout: "manuscript".into(), ..bare() }));
    set_style(&f, json!({"trim": {"preset": "a5"}, "body": {"font_family": "Verdana", "paragraph_style": "spaced"}, "scene_break_glyph": "~",
        "matter": {"dedication": {"include": true, "text": "For Mira"}}}));
    let after = strip(f.export(&ExportOptions { layout: "manuscript".into(), ..bare() }));
    assert_eq!(before, after);
    let d = &after[0];
    assert!(d.contains(r#"w:w="12240" w:h="15840""#) && !d.contains("For Mira") && !d.contains("~"));
    assert!(!after[2].contains("mirrorMargins"));
}

#[test]
fn book_layout_honours_fonts_spacing_glyph_and_chapter_headings() {
    let f = fx();
    f.add("chapter", Some("5"), "The Road", doc(vec![p(vec![text("Onward.")]),
        json!({"type":"sceneBreak","attrs":{"style":"default"}}), json!({"type":"sceneBreak","attrs":{"style":"fleuron"}}), p(vec![text("More.")])]));
    f.add("epilogue", None, "Epilogue", doc(vec![p(vec![text("End.")])]));
    set_style(&f, json!({
        "trim": {"preset": "custom", "width_mm": 120, "height_mm": 190},
        "margins": {"inner_mm": 18, "outer_mm": 10, "top_mm": 15, "bottom_mm": 25},
        "body": {"font_family": "serif", "font_size_pt": 12, "line_height": 1.5, "paragraph_style": "spaced"},
        "scene_break_glyph": "~ & <>",
        "chapter": {"number_format": "roman", "show_title": false, "new_page": false, "drop_mm": 0}
    }));
    let bytes = f.export(&book_opts());
    parse_all_xml(&bytes);
    let d = part(&bytes, "word/document.xml").unwrap();
    assert!(d.contains(r#"w:w="6803" w:h="10772""#), "custom page size");
    assert!(d.contains(r#"w:top="850" w:right="567" w:bottom="1417" w:left="1020""#));
    assert!(d.contains("Chapter V<") && !d.contains("The Road</w:t>") && d.contains(">Epilogue<"), "{d}");
    assert!(d.contains("~ &amp; &lt;&gt;") && d.contains("❦"), "glyph replaces '* * *' only; fleuron stays");
    assert!(!d.contains("* * *"));
    let s = part(&bytes, "word/styles.xml").unwrap();
    assert!(s.contains(r#"w:ascii="Times New Roman""#), "generic serif becomes a concrete family");
    assert!(s.contains(r#"<w:sz w:val="24"/>"#) && s.contains(r#"w:line="360""#));
    assert!(!s.contains("firstLine"), "spaced paragraphs have no indent");
    assert!(s.contains(r#"w:after="192""#), "paragraph gap = 0.8 em of 12 pt");
    let h1 = &s[s.find(r#"w:styleId="Heading1""#).unwrap()..];
    let h1 = &h1[..h1.find("</w:style>").unwrap()];
    assert!(!h1.contains("pageBreakBefore") && h1.contains(r#"w:before="0""#), "{h1}");
}

#[test]
fn chapter_number_formats_read_digits_words_and_roman_labels() {
    let f = fx();
    f.add("chapter", Some("2"), "Two", doc(vec![p(vec![text("a")])]));
    f.add("chapter", Some("Three"), "Three", doc(vec![p(vec![text("b")])]));
    f.add("chapter", Some("IV"), "Four", doc(vec![p(vec![text("c")])]));
    f.add("chapter", Some("5B"), "Odd", doc(vec![p(vec![text("d")])]));
    for (fmt, want) in [("word", ["Chapter Two. Two", "Chapter Three. Three", "Chapter Four. Four", "Chapter 5B. Odd"]),
                        ("roman", ["Chapter II. Two", "Chapter III. Three", "Chapter IV. Four", "Chapter 5B. Odd"]),
                        ("number", ["Chapter 2. Two", "Chapter 3. Three", "Chapter 4. Four", "Chapter 5B. Odd"]),
                        ("none", ["Two", "Three", "Four", "Odd"])] {
        set_style(&f, json!({"chapter": {"number_format": fmt}}));
        let d = part(&f.export(&book_opts()), "word/document.xml").unwrap();
        for w in want {
            assert!(d.contains(&format!(">{w}<")), "{fmt}: {w}");
        }
    }
    // Word, roman and digit headings are still read back as numbered chapters by the importer.
    set_style(&f, json!({"chapter": {"number_format": "word"}, "matter": {"title_page": false}}));
    let prev = preview_from_bytes("a.docx", &f.export(&book_opts())).unwrap();
    // The odd "5B" label is not a number pattern the importer knows. It is still a Heading 1, the same level
    // as the three numbered chapters, so it is split off as an un-numbered chapter and its reason says why.
    assert_eq!(prev.chapters.len(), 4);
    assert!(prev.chapters.iter().take(3).all(|c| c.kind == "chapter" && c.number_label.is_some()), "{:?}", prev.chapters.iter().map(|c| (&c.kind, &c.number_label)).collect::<Vec<_>>());
    assert_eq!((prev.chapters[3].number_label.as_deref(), prev.chapters[3].title.as_str(), prev.chapters[3].reason.as_str()), (None, "Chapter 5B. Odd", "Heading 1"));
}

#[test]
fn front_and_back_matter_follow_the_fixed_order_and_are_not_chapters() {
    let f = fx();
    sample_book(&f);
    update_book_style_title(&f);
    let on = |t: &str| json!({"include": true, "text": t});
    set_style(&f, json!({"matter": {
        "title_page": true,
        "epigraph": on("\"All rivers run.\"\n- Anon"),
        "about_author": on("A. Writer lives by the sea."),
        "copyright": on("(c) 2026 A. Writer\n\nAll rights reserved."),
        "acknowledgements": on("Thanks to <everyone> & more."),
        "dedication": on("For Mira"),
    }}));
    let base = preview_from_bytes("a.docx", &f.export(&book_opts())).unwrap();
    let bytes = f.export(&ExportOptions { toc: true, ..book_opts() });
    parse_all_xml(&bytes);
    let d = part(&bytes, "word/document.xml").unwrap();
    let pos = |needle: &str| d.find(needle).unwrap_or_else(|| panic!("missing {needle}"));
    let order = ["The Tide", "(c) 2026 A. Writer", "All rights reserved.", "For Mira", "All rivers run.", "Contents", "Chapter 1. The Beginning", "Epilogue<", "Acknowledgements<", "Thanks to &lt;everyone&gt; &amp; more.", "About the Author<", "lives by the sea"];
    let at: Vec<usize> = order.iter().map(|n| pos(n)).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{order:?} -> {at:?}");
    assert!(d.contains(r#"<w:br/>"#), "single line breaks inside a paragraph are kept");
    // Matter is never Heading 1, so the table of contents and the importer do not see chapters.
    assert!(!d.contains(r#"<w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t xml:space="preserve">Acknowledgements"#));
    assert_eq!(d.matches(r#"w:val="Heading1""#).count(), 5, "one per chapter only");
    assert!(d.contains(r#"<w:pStyle w:val="MatterHeading"/>"#));
    let prev = preview_from_bytes("b.docx", &bytes).unwrap();
    assert_eq!(chapter_list(&prev), chapter_list(&base));
    // title page off in the style wins over the export form's checkbox
    set_style(&f, json!({"matter": {"title_page": false}}));
    let d = part(&f.export(&ExportOptions { title_page: true, ..book_opts() }), "word/document.xml").unwrap();
    assert!(!d.contains("BookTitle") && !d.contains("<w:titlePg/>"));
    // excluded or blank pages are skipped
    set_style(&f, json!({"matter": {"dedication": {"include": false}, "epigraph": {"text": "  "}}}));
    let d = part(&f.export(&book_opts()), "word/document.xml").unwrap();
    assert!(!d.contains("For Mira") && !d.contains("All rivers"));
}

/// A two-chapter book with every construct the importer is expected to recognise on the way back:
/// an ordered list starting at 3, a nested bullet list, all three scene-break styles, an image with alt
/// text and a chapter note. Shared by the DOCX and ODT round-trip tests.
pub(super) fn rich_round_trip_book(f: &Fx) {
    let pic = f.image("pic.png", "");
    let orn = f.image("orn.png", "");
    let li = |t: &str| json!({"type":"listItem","content":[p(vec![text(t)])]});
    f.add("chapter", Some("1"), "Lists and breaks", doc(vec![
        p(vec![text("Before the lists.")]),
        json!({"type":"orderedList","attrs":{"start":3},"content":[li("third"), li("fourth")]}),
        json!({"type":"bulletList","content":[li("a bullet"), json!({"type":"listItem","content":[p(vec![text("parent")]), json!({"type":"bulletList","content":[li("nested")]})]})]}),
        p(vec![text("Between.")]),
        json!({"type":"orderedList","attrs":{"start":1},"content":[li("restart one")]}),
        json!({"type":"sceneBreak","attrs":{"style":"fleuron"}}),
        p(vec![text("After the fleuron.")]),
        json!({"type":"sceneBreak","attrs":{"style":"asset","assetId":orn}}),
        p(vec![text("After the ornament.")]),
        json!({"type":"sceneBreak","attrs":{"style":"default"}}),
        p(vec![text("After the default break.")]),
    ]));
    f.add("chapter", Some("2"), "Pictures", doc(vec![
        json!({"type":"image","attrs":{"assetId":pic,"alt":"A red square","caption":""}}),
        p(vec![text("After the picture.")]),
    ]));
    let ch = crate::commands::chapters::list_chapters(&f.c, &f.book_id).unwrap();
    let first = ch.iter().find(|c| c.title == "Lists and breaks").unwrap();
    update_chapter_breakdown(&f.c, &first.id, BreakdownUpdate { notes: Some(doc(vec![p(vec![text("Check the timeline.")])]).to_string()), ..Default::default() }).unwrap();
}

pub(super) fn assert_rich_round_trip(prev: &crate::import::ImportPreview) {
    let titles: Vec<_> = prev.chapters.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Lists and breaks", "Pictures"]);
    let c1 = &prev.chapters[0];
    let blocks = c1.content["content"].as_array().unwrap();
    let ordered: Vec<_> = blocks.iter().filter(|n| n["type"] == "orderedList").collect();
    assert_eq!(ordered.len(), 2, "two separate numbered lists: {}", c1.content);
    assert_eq!(ordered[0]["attrs"]["start"], 3, "a list that starts at 3 still starts at 3");
    assert_eq!(ordered[0]["content"].as_array().unwrap().len(), 2);
    assert_eq!(ordered[1]["attrs"]["start"], 1);
    let bullets = blocks.iter().find(|n| n["type"] == "bulletList").expect("bullet list");
    let nested = &bullets["content"][1]["content"];
    assert!(nested.as_array().unwrap().iter().any(|n| n["type"] == "bulletList"), "nested bullets stay nested: {bullets}");
    let styles: Vec<_> = blocks.iter().filter(|n| n["type"] == "sceneBreak").map(|n| n["attrs"]["style"].as_str().unwrap()).collect();
    assert_eq!(styles, ["fleuron", "asset", "default"], "scene-break styles survive");
    let asset_break = blocks.iter().find(|n| n["attrs"]["style"] == "asset").unwrap();
    assert!(asset_break["attrs"]["importKey"].is_string(), "the ornament image comes back as the break's asset");
    assert!(!extract_plain_text(&c1.content).contains("❦"), "the glyph is not left in the text");
    let notes = c1.notes.as_ref().expect("author notes come back").to_string();
    assert!(notes.contains("Check the timeline."), "{notes}");
    assert!(!extract_plain_text(&c1.content).contains("Check the timeline"));
    let c2 = &prev.chapters[1];
    assert_eq!(c2.counts.images, 1);
    assert_eq!(c2.counts.images_missing_alt, 0);
    let img = c2.content["content"].as_array().unwrap().iter().find(|n| n["type"] == "image").unwrap();
    assert_eq!(img["attrs"]["alt"], "A red square");
}

/// A sized image ornament comes back from an export as an image break at the standard size (no size attr).
pub(super) fn assert_sized_ornament_imports_unsized(prev: &crate::import::ImportPreview) {
    let blocks = prev.chapters[0].content["content"].as_array().unwrap();
    let br: Vec<_> = blocks.iter().filter(|n| n["type"] == "sceneBreak").collect();
    assert_eq!(br.len(), 1, "{blocks:?}");
    assert_eq!(br[0]["attrs"]["style"], "asset");
    assert!(br[0]["attrs"]["importKey"].is_string());
    assert!(br[0]["attrs"].get("size").map_or(true, |v| v.is_null()), "{}", br[0]);
}

pub(super) fn sized_ornament_book(f: &Fx) {
    let orn = f.image("orn.png", "");
    f.add("chapter", Some("1"), "Sized", doc(vec![
        p(vec![text("Before.")]),
        json!({"type":"sceneBreak","attrs":{"style":"asset","assetId":orn,"size":60}}),
        p(vec![text("After.")]),
    ]));
}

#[test]
fn docx_with_a_sized_ornament_re_imports_at_the_standard_size() {
    let f = fx();
    sized_ornament_book(&f);
    let prev = preview_from_bytes("sized.docx", &f.export(&bare())).unwrap();
    assert_sized_ornament_imports_unsized(&prev);
}

#[test]
fn round_trip_keeps_numbered_lists_scene_breaks_images_and_notes() {
    let f = fx();
    rich_round_trip_book(&f);
    let bytes = f.export(&ExportOptions { notes: "comments".into(), ..bare() });
    let prev = preview_from_bytes("rt.docx", &bytes).unwrap();
    assert_rich_round_trip(&prev);
}

// ---- golden output: exports of books without paragraph formats must not change ----

/// A book touching every block the exporters write, with no paragraph-format attrs (one paragraph carries all-null
/// format keys, as older editor builds saved them) and no `para_defaults`, plus matter pages for the book layout.
fn golden_book(f: &Fx) {
    sample_book(f);
    let msg = |side: &str, who: &str, body: Vec<Value>| json!({"type":"textMessage","attrs":{"side":side},"content":[
        {"type":"textSender","content":[text(who)]}, {"type":"textBody","content":body}]});
    let nulls = json!({"indentFirst":null,"indentLeft":null,"indentRight":null,"spaceBefore":null,"spaceAfter":null,"lineHeight":null,"align":null});
    f.add("chapter", Some("3"), "Customs", doc(vec![
        p(vec![text("Plain.")]),
        json!({"type":"paragraph","attrs":nulls,"content":[text("Null attrs.")]}),
        json!({"type":"heading","attrs":{"level":3,"indentFirst":null,"align":null},"content":[text("Small heading")]}),
        json!({"type":"letter","content":[p(vec![text("Dear Mara,")]), p(vec![text("Come home.")])]}),
        json!({"type":"textThread","content":[msg("left", "Mara", vec![text("On my way")]), msg("right", "Jonas", vec![text("Soon")])]}),
        json!({"type":"codeBlock","content":[text("let x = 1;\nx")]}),
        json!({"type":"paragraph"}),
        p(vec![text("The end of customs.")]),
    ]));
    set_style(f, json!({"matter": {"dedication": {"include": true, "text": "For Mira"}, "epigraph": {"include": true, "text": "Words."},
        "acknowledgements": {"include": true, "text": "Thanks."}}}));
}

/// The export parts compared by the golden test (no parts with timestamps).
fn golden_parts(f: &Fx) -> Vec<(String, String)> {
    let mut out = vec![];
    let full = ExportOptions { title_page: true, toc: true, ..Default::default() };
    for (tag, opts) in [("bare", bare()), ("book", ExportOptions { title_page: true, toc: true, ..book_opts() }), ("full", full)] {
        let d = export_docx_bytes(&f.c, &f.data, &f.book_id, &opts).unwrap().bytes;
        for n in ["word/document.xml", "word/styles.xml"] {
            out.push((format!("docx-{tag}-{}", n.replace('/', "-")), part(&d, n).unwrap()));
        }
        let o = export_odt_bytes(&f.c, &f.data, &f.book_id, &opts).unwrap().bytes;
        for n in ["content.xml", "styles.xml"] {
            out.push((format!("odt-{tag}-{n}"), part(&o, n).unwrap()));
        }
    }
    let e = export_epub_bytes(&f.c, &f.data, &f.book_id, &EpubOptions::default()).unwrap().bytes;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&e)).unwrap();
    let mut names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().to_string()).collect();
    names.retain(|n| n.ends_with(".xhtml") || n.ends_with(".css"));
    names.sort();
    for n in names {
        out.push((format!("epub-{}", n.replace('/', "-")), part(&e, &n).unwrap()));
    }
    out.push(("print.html".into(), print_document(&f.c, &f.data, &f.book_id, &print::PrintOptions::default()).unwrap().html));
    out
}

/// Byte-for-byte comparison with the output captured before paragraph formats were exported. Set
/// `UPDATE_EXPORT_GOLDEN=1` to rewrite the files (only when an intended change to the output is made).
#[test]
fn exports_without_paragraph_formats_match_the_golden_output() {
    let f = fx();
    golden_book(&f);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/export/testdata/golden");
    let update = std::env::var("UPDATE_EXPORT_GOLDEN").is_ok();
    if update {
        std::fs::create_dir_all(&dir).unwrap();
    }
    for (name, got) in golden_parts(&f) {
        let path = dir.join(&name);
        if update {
            std::fs::write(&path, &got).unwrap();
            continue;
        }
        let want = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("missing golden file {name}"));
        assert!(got == want, "{name} differs from the golden output");
    }
}

// ---- paragraph formats (indent, spacing, line height, alignment) ----

fn fmt_p(t: &str, attrs: Value) -> Value {
    json!({"type":"paragraph","attrs":attrs,"content":[text(t)]})
}
/// The `<w:pPr>` of the paragraph holding `needle`.
fn ppr_of(d: &str, needle: &str) -> String {
    let at = d.find(needle).unwrap_or_else(|| panic!("{needle} not in document"));
    let start = d[..at].rfind("<w:p>").unwrap();
    let p = &d[start..at];
    match (p.find("<w:pPr>"), p.find("</w:pPr>")) {
        (Some(a), Some(b)) => p[a + 7..b].to_string(),
        _ => String::new(),
    }
}

#[test]
fn docx_writes_paragraph_formats_from_node_attrs() {
    let f = fx();
    f.add("chapter", Some("1"), "Formats", doc(vec![
        fmt_p("Justified.", json!({"indentFirst":36,"spaceAfter":12,"lineHeight":1.5,"align":"justify"})),
        fmt_p("Hanging.", json!({"indentFirst":-18,"indentLeft":36,"indentRight":9,"spaceBefore":6})),
        fmt_p("Flush.", json!({"indentFirst":0})),
        fmt_p("Nulls.", json!({"indentFirst":null,"align":null,"lineHeight":"2","spaceAfter":"12pt"})),
        json!({"type":"heading","attrs":{"level":2,"align":"right","spaceBefore":3},"content":[text("Heading.")]}),
        json!({"type":"blockquote","content":[fmt_p("Quoted.", json!({"align":"center"}))]}),
    ]));
    for opts in [bare(), book_opts()] {
        let bytes = f.export(&opts);
        parse_all_xml(&bytes);
        let d = part(&bytes, "word/document.xml").unwrap();
        assert_eq!(ppr_of(&d, "Justified."), r#"<w:pStyle w:val="BodyText"/><w:spacing w:after="240" w:line="360" w:lineRule="auto"/><w:ind w:firstLine="720"/><w:jc w:val="both"/>"#);
        assert_eq!(ppr_of(&d, "Hanging."), r#"<w:pStyle w:val="BodyText"/><w:spacing w:before="120"/><w:ind w:left="720" w:right="180" w:hanging="360"/>"#);
        assert_eq!(ppr_of(&d, "Flush."), r#"<w:pStyle w:val="BodyText"/><w:ind w:firstLine="0"/>"#, "an explicit 0 beats the style's indent");
        assert_eq!(ppr_of(&d, "Nulls."), r#"<w:pStyle w:val="BodyText"/>"#, "null and non-numeric values are absent");
        assert_eq!(ppr_of(&d, "Heading."), r#"<w:pStyle w:val="Heading2"/><w:spacing w:before="60"/><w:jc w:val="right"/>"#);
        assert_eq!(ppr_of(&d, "Quoted."), r#"<w:pStyle w:val="Quote"/><w:jc w:val="center"/>"#);
    }
}

#[test]
fn docx_book_default_applies_to_unset_top_level_body_paragraphs_only() {
    let f = fx();
    f.add("chapter", Some("1"), "Defaults", doc(vec![
        p(vec![text("Plain.")]),
        fmt_p("Own align.", json!({"align":"left","indentFirst":null})),
        json!({"type":"heading","attrs":{"level":2},"content":[text("Heading.")]}),
        json!({"type":"blockquote","content":[p(vec![text("Quoted.")])]}),
        json!({"type":"bulletList","content":[{"type":"listItem","content":[p(vec![text("Item.")])]}]}),
        json!({"type":"letter","content":[p(vec![text("Dear.")])]}),
    ]));
    set_style(&f, json!({"body": {"para_defaults": {"indentFirst": 18, "lineHeight": 1.2, "align": "justify"}}}));
    for opts in [bare(), book_opts()] {
        let d = part(&f.export(&opts), "word/document.xml").unwrap();
        assert_eq!(ppr_of(&d, "Plain."), r#"<w:pStyle w:val="BodyText"/><w:spacing w:line="288" w:lineRule="auto"/><w:ind w:firstLine="360"/><w:jc w:val="both"/>"#);
        assert_eq!(ppr_of(&d, "Own align."), r#"<w:pStyle w:val="BodyText"/><w:spacing w:line="288" w:lineRule="auto"/><w:ind w:firstLine="360"/><w:jc w:val="left"/>"#);
        assert_eq!(ppr_of(&d, "Heading."), r#"<w:pStyle w:val="Heading2"/>"#, "headings keep their own look");
        assert_eq!(ppr_of(&d, "Quoted."), r#"<w:pStyle w:val="Quote"/>"#);
        assert!(ppr_of(&d, "Item.").starts_with(r#"<w:pStyle w:val="ListParagraph"/><w:numPr>"#) && !ppr_of(&d, "Item.").contains("w:ind"));
        assert_eq!(ppr_of(&d, "Dear."), r#"<w:pStyle w:val="Letter"/>"#);
    }
}

struct NoImages;
impl ImageSource for NoImages {
    fn image(&mut self, _: &str) -> Option<Rc<ImageData>> {
        None
    }
}

/// Import a .docx with indents and spacing, export it again, re-import: every paragraph's format survives.
#[test]
fn paragraph_formats_round_trip_through_docx() {
    use crate::import::{doc, docx as import_docx, ParaFormat};
    // Every field is set directly, so nothing falls back to the exported paragraph style on the way back.
    let para = |t: &str, ind: &str, spacing: &str, jc: &str| {
        format!(r#"<w:p><w:pPr><w:spacing {spacing}/><w:ind {ind}/><w:jc w:val="{jc}"/></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"#)
    };
    let usual = (r#"w:left="0" w:right="0" w:firstLine="360""#, r#"w:before="0" w:after="0" w:line="276" w:lineRule="auto""#, "both");
    let mut body = String::new();
    for t in ["One body.", "Two body.", "Three body."] {
        body.push_str(&para(t, usual.0, usual.1, usual.2));
    }
    body.push_str(&para("Hanging list-like.", r#"w:left="720" w:right="180" w:hanging="360""#, r#"w:before="120" w:after="240" w:line="360" w:lineRule="auto""#, "left"));
    body.push_str(&para("Centred.", r#"w:left="0" w:right="0" w:firstLine="0""#, r#"w:before="240" w:after="240" w:line="240" w:lineRule="auto""#, "center"));
    let src = import_docx::parse(std::io::Cursor::new(import_docx::tests::build_docx(&body, None))).unwrap();
    let default = doc::body_default(&src.paras);
    assert_eq!(default.indent_first, Some(18.0), "the common format becomes the book default");
    let built = doc::build(&src.paras, &doc::BuildCtx { images: &[], notes: &[], comments: &[], heading_base: 1, blank_breaks: false, default: &default }, vec![]);
    let book = ExportBook {
        title: "T".into(), subtitle: None, author: None, language: "en".into(), scene_break_style: "***".into(), scene_break_asset: None, scene_break_size: None,
        cover_asset: None, style: None, para_default: Some(default.clone()),
    };
    let chapter = ExportChapter { id: "c".into(), kind: "chapter".into(), number_label: Some("1".into()), title: "One".into(), content: built.doc, notes: Value::Null };
    let out = docx::build(&book, &[chapter], &bare(), &mut NoImages).unwrap().bytes;
    let back = import_docx::parse(std::io::Cursor::new(out)).unwrap();
    let fmt_of = |paras: &[crate::import::Para], t: &str| -> ParaFormat {
        paras.iter().find(|p| p.text() == t).unwrap_or_else(|| panic!("{t} missing")).fmt.clone().normalised()
    };
    for t in ["One body.", "Two body.", "Three body.", "Hanging list-like.", "Centred."] {
        assert_eq!(fmt_of(&back.paras, t), fmt_of(&src.paras, t), "{t}");
    }
    assert_eq!(fmt_of(&back.paras, "Hanging list-like.").indent_first, Some(-18.0));
}

#[test]
fn scene_break_size_comes_from_config_when_valid() {
    let size = |v: serde_json::Value| super::scene_break_size(Some(&json!({"style": "asset", "size": v})));
    assert_eq!(size(json!(40)), Some(40));
    assert_eq!(size(json!(500)), None);
    assert_eq!(size(json!("x")), None);
    assert_eq!(size(json!(12.5)), None);
    assert_eq!(size(json!(9)), None);
    assert_eq!(super::scene_break_size(Some(&json!({"style": "***"}))), None);
    assert_eq!(super::scene_break_size(None), None);
}

#[test]
fn load_book_reads_scene_break_size() {
    let f = fx();
    update_book_style(&f.c, &f.book_id, &json!({"scene_break":{"style":"fleuron","size":40}})).unwrap();
    assert_eq!(super::load_book(&f.c, &f.book_id, false).unwrap().scene_break_size, Some(40));
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn ornament_extent_without_a_size_fits_the_fallback_box_like_before() {
    // 400 x 400 picture into a 914400 x 365760 box: scaled down to the height, never enlarged
    let (w, h) = ornament_extent(None, 1_000_000.0, 1_000_000.0, 5_943_600.0, 7_315_200.0, (914_400.0, 365_760.0));
    assert!(near(w, 365_760.0) && near(h, 365_760.0), "{w} {h}");
    // a small picture is not enlarged
    let (w, h) = ornament_extent(None, 100.0, 50.0, 5_943_600.0, 7_315_200.0, (914_400.0, 365_760.0));
    assert!(near(w, 100.0) && near(h, 50.0));
}

#[test]
fn ornament_extent_with_a_size_mirrors_the_editor_box() {
    let ext = |s: u32, aw: f64, ah: f64| ornament_extent(Some(s), aw, ah, 400.0, 600.0, (1.0, 1.0));
    let (w, h) = ext(50, 1.0, 1.0);
    assert!(near(w, 200.0) && near(h, 200.0));
    let (w, h) = ext(100, 7.0, 7.0); // 400 wide would be 400 tall: capped at a third of 600
    assert!(near(w, 200.0) && near(h, 200.0));
    let (w, h) = ext(10, 1.0, 5.0); // tall 1:5
    assert!(near(w, 40.0) && near(h, 200.0));
    let (w, h) = ext(50, 1.0, 5.0);
    assert!(near(w, 40.0) && near(h, 200.0));
    let (w, h) = ext(100, 5.0, 1.0); // wide 5:1
    assert!(near(w, 400.0) && near(h, 80.0));
    let (w, h) = ext(50, 0.0, 0.0); // unknown proportions count as square
    assert!(near(w, 200.0) && near(h, 200.0));
    // enlarging is allowed: the size is a share of the text width, not of the picture
    let (w, _) = ornament_extent(Some(50), 10.0, 10.0, 400.0, 600.0, (1.0, 1.0));
    assert!(near(w, 200.0));
}

#[test]
fn ornament_size_prefers_a_valid_own_size_then_the_book_default() {
    assert_eq!(ornament_size(Some(&json!(60)), Some(30)), Some(60));
    assert_eq!(ornament_size(None, Some(30)), Some(30));
    assert_eq!(ornament_size(Some(&json!(null)), Some(30)), Some(30));
    for bad in [json!("big"), json!(500), json!(12.5), json!(0), json!(9), json!(-20)] {
        assert_eq!(ornament_size(Some(&bad), Some(30)), Some(30), "{bad}");
        assert_eq!(ornament_size(Some(&bad), None), None, "{bad}");
    }
    assert_eq!(ornament_size(Some(&json!(10)), None), Some(10));
    assert_eq!(ornament_size(Some(&json!(100)), None), Some(100));
}

/// The first `cx` of a `wp:extent` in word/document.xml.
fn docx_cx(d: &str) -> i64 {
    let at = d.find("<wp:extent cx=\"").expect("a drawing") + "<wp:extent cx=\"".len();
    d[at..].split('"').next().unwrap().parse().unwrap()
}

/// A book whose only content is one scene break with the given node attrs, exported with an optional book default.
fn docx_break(node: Value, default_size: Option<u32>) -> String {
    let f = fx();
    let orn = f.image("orn.png", "");
    let mut sb = json!({"style":"asset","asset_id":orn});
    if let Some(s) = default_size {
        sb["size"] = json!(s);
    }
    update_book_style(&f.c, &f.book_id, &json!({"scene_break": sb})).unwrap();
    let mut attrs = json!({"style":"default"});
    for (k, v) in node.as_object().unwrap() {
        attrs[k] = v.clone();
    }
    f.add("chapter", Some("1"), "B", doc(vec![json!({"type":"sceneBreak","attrs":attrs})]));
    part(&f.export(&bare()), "word/document.xml").unwrap()
}

// The fixture picture is 40 x 40 px; the bare layout's text box is 5 943 600 x 7 315 200 EMU (its image height limit is 7 315 200, so the cap is a third of that: 2 438 400).
#[test]
fn docx_ornament_without_a_size_keeps_the_fixed_box() {
    let d = docx_break(json!({}), None);
    assert!(d.contains(r#"<wp:extent cx="365760" cy="365760"/>"#), "{d}");
    // a corrupt own size and no default behave the same
    for bad in [json!("big"), json!(500), json!(12.5)] {
        assert!(docx_break(json!({"size": bad}), None).contains(r#"<wp:extent cx="365760" cy="365760"/>"#));
    }
}

#[test]
fn docx_ornament_size_comes_from_the_node_then_the_book_default() {
    let w = |pct: i64| 5_943_600 * pct / 100;
    assert_eq!(docx_cx(&docx_break(json!({"size": 20}), None)), w(20));
    assert_eq!(docx_cx(&docx_break(json!({}), Some(30))), w(30), "default applies");
    assert_eq!(docx_cx(&docx_break(json!({"size": 20}), Some(30))), w(20), "own beats default");
    for bad in [json!("big"), json!(500), json!(12.5)] {
        assert_eq!(docx_cx(&docx_break(json!({"size": bad}), Some(30))), w(30), "corrupt own falls to the default: {bad}");
    }
    // a big size is capped at a third of the maximum image height (max_img_h, 8 in here), aspect kept
    let d = docx_break(json!({"size": 60}), Some(30));
    assert!(d.contains(r#"<wp:extent cx="2438400" cy="2438400"/>"#), "{d}");
}

#[test]
fn docx_glyph_and_fleuron_breaks_ignore_the_size() {
    let f = fx();
    f.add("chapter", Some("1"), "B", doc(vec![
        json!({"type":"sceneBreak","attrs":{"style":"fleuron","size":50}}),
        json!({"type":"sceneBreak","attrs":{"style":"***","size":50}}),
    ]));
    update_book_style(&f.c, &f.book_id, &json!({"scene_break":{"style":"fleuron","size":50}})).unwrap();
    let d = part(&f.export(&bare()), "word/document.xml").unwrap();
    assert!(!d.contains("<w:drawing>"));
    assert_eq!(d.matches("❦").count(), 1);
    assert_eq!(d.matches("* * *").count(), 1, "an own *** style is not flipped by the book default");
}
