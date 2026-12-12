//! ODT export tests: package structure, XML validity, escaping, styles per layout, headings, matter, images,
//! and the round trip through the existing ODT importer.

use super::super::tests::{bare, book_opts, chapter_list, doc, fx, marked, p, parse_all_xml, part, sample_book, set_style, text, update_book_style_title, Fx, Tmp};
use super::super::*;
use super::*;
use crate::commands::chapters::{extract_plain_text, update_chapter_breakdown, BreakdownUpdate};
use crate::import::{preview_from_bytes, ImportPreview};
use quick_xml::events::Event;
use serde_json::json;
use std::collections::BTreeSet;

impl Fx {
    fn odt(&self, opts: &ExportOptions) -> Vec<u8> {
        export_odt_bytes(&self.c, &self.data, &self.book_id, opts).unwrap().bytes
    }
}

fn names(bytes: &[u8]) -> Vec<String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().to_string()).collect()
}

fn content(b: &[u8]) -> String {
    part(b, "content.xml").unwrap()
}

/// Every element and attribute prefix must be declared on the root, and every part must be well-formed.
fn check_xml(bytes: &[u8]) {
    parse_all_xml(bytes);
    for name in ["content.xml", "styles.xml", "meta.xml"] {
        let xml = part(bytes, name).unwrap();
        let mut r = quick_xml::Reader::from_str(&xml);
        let mut declared: BTreeSet<String> = BTreeSet::new();
        let mut first = true;
        loop {
            let ev = r.read_event().unwrap();
            let e = match &ev {
                Event::Start(e) | Event::Empty(e) => e,
                Event::Eof => break,
                _ => continue,
            };
            if first {
                for a in e.attributes().flatten() {
                    if let Some(p) = a.key.as_ref().strip_prefix("xmlns:") {
                        declared.insert(p.to_string());
                    }
                }
                first = false;
            }
            let check = |q: &str| {
                if let Some((pre, _)) = q.split_once(':') {
                    assert!(pre == "xmlns" || pre == "xml" || declared.contains(pre), "{name}: undeclared prefix in {q}");
                }
            };
            check(e.name().as_ref());
            for a in e.attributes().flatten() {
                check(a.key.as_ref());
            }
        }
    }
}

fn manifest_paths(bytes: &[u8]) -> Vec<String> {
    let xml = part(bytes, "META-INF/manifest.xml").unwrap();
    let mut r = quick_xml::Reader::from_str(&xml);
    let mut out = vec![];
    loop {
        match r.read_event().unwrap() {
            Event::Empty(e) | Event::Start(e) if e.local_name().as_ref() == "file-entry" => out.push(crate::import::attr(&e, "full-path").unwrap()),
            Event::Eof => break,
            _ => {}
        }
    }
    out
}

fn imported(bytes: &[u8]) -> ImportPreview {
    preview_from_bytes("Book.odt", bytes).unwrap()
}

// ---- package ----

#[test]
fn package_starts_with_a_stored_mimetype_and_the_manifest_lists_every_part() {
    let f = fx();
    sample_book(&f);
    let pic = f.image("pic.png", "A red square");
    f.add("chapter", Some("13"), "Pictures", doc(vec![json!({"type":"image","attrs":{"assetId":pic,"alt":"","caption":""}})]));
    let b = f.odt(&ExportOptions { toc: true, ..Default::default() });

    // First local file header: stored, no extra field, name "mimetype", content directly after it (offset 38).
    assert_eq!(&b[0..4], b"PK\x03\x04");
    assert_eq!(u16::from_le_bytes([b[8], b[9]]), 0, "mimetype must be stored, not deflated");
    assert_eq!(u16::from_le_bytes([b[26], b[27]]), 8);
    assert_eq!(u16::from_le_bytes([b[28], b[29]]), 0, "no extra field before the mimetype");
    assert_eq!(&b[30..38], b"mimetype");
    assert_eq!(&b[38..38 + MIMETYPE.len()], MIMETYPE.as_bytes());
    assert_eq!(names(&b)[0], "mimetype");
    assert_eq!(part(&b, "mimetype").unwrap(), "application/vnd.oasis.opendocument.text");

    let n = names(&b);
    for need in ["META-INF/manifest.xml", "content.xml", "styles.xml", "meta.xml", "Pictures/image1.png"] {
        assert!(n.iter().any(|x| x == need), "missing {need}: {n:?}");
    }
    // Manifest = "/" + every zip entry except mimetype and the manifest itself, and nothing else.
    let listed: BTreeSet<String> = manifest_paths(&b).into_iter().collect();
    let mut want: BTreeSet<String> = n.iter().filter(|x| *x != "mimetype" && *x != "META-INF/manifest.xml").cloned().collect();
    want.insert("/".into());
    assert_eq!(listed, want);
    let man = part(&b, "META-INF/manifest.xml").unwrap();
    assert!(man.contains(r#"manifest:full-path="Pictures/image1.png" manifest:media-type="image/png""#));
    assert!(man.contains(r#"manifest:full-path="/" manifest:version="1.2" manifest:media-type="application/vnd.oasis.opendocument.text""#));
    // Pictures are stored, XML parts deflated.
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&b[..])).unwrap();
    assert_eq!(z.by_name("Pictures/image1.png").unwrap().compression(), zip::CompressionMethod::Stored);
    assert_eq!(z.by_name("content.xml").unwrap().compression(), zip::CompressionMethod::Deflated);
    drop(z);
    check_xml(&b);
}

#[test]
fn every_part_is_well_formed_and_prefixes_are_declared_in_every_layout() {
    let f = fx();
    sample_book(&f);
    update_book_style_title(&f);
    let on = |t: &str| json!({"include": true, "text": t});
    set_style(&f, json!({"matter": {"title_page": true, "dedication": on("For <Mira> & \"Bram\""), "about_author": on("A. Writer."), "epigraph": on("All rivers run.\n- Anon")}}));
    for opts in [
        ExportOptions { layout: "manuscript".into(), ..Default::default() },
        ExportOptions { layout: "clean".into(), toc: true, ..Default::default() },
        ExportOptions { toc: true, ..book_opts() },
    ] {
        check_xml(&f.odt(&opts));
    }
}

// ---- escaping ----

#[test]
fn text_is_escaped_whitespace_preserved_and_invalid_characters_dropped() {
    assert_eq!(text_xml("a < b & c > d \"e\" 'f'"), "a &lt; b &amp; c &gt; d &quot;e&quot; &apos;f&apos;");
    assert_eq!(text_xml("a  b"), r#"a <text:s text:c="1"/>b"#);
    assert_eq!(text_xml("  lead"), r#"<text:s text:c="2"/>lead"#);
    assert_eq!(text_xml("a\tb\nc\r"), "a<text:tab/>b<text:line-break/>c");
    assert_eq!(text_xml("x\u{0}\u{8}\u{b}\u{c}\u{1f}y\u{fffe}\u{ffff}z"), "xyz");
    assert_eq!(text_xml("héllo — 日本語 😀"), "héllo — 日本語 😀");

    let f = fx();
    f.add("chapter", Some("1"), "A & B <C> \"q\"", doc(vec![
        p(vec![text("a < b && \"c\" \u{0} \u{8} d\te  f")]),
        p(vec![text("Ünïcödé — 日本語 😀 ’quoted’")]),
    ]));
    update_book_style_title_with(&f, "Tom & Jerry <3 \"x\"", Some("O'Neil & Co"));
    let b = f.odt(&ExportOptions::default());
    check_xml(&b);
    let c = content(&b);
    assert!(c.contains("A &amp; B &lt;C&gt; &quot;q&quot;") && c.contains("a &lt; b &amp;&amp; &quot;c&quot;"));
    assert!(part(&b, "meta.xml").unwrap().contains("<dc:title>Tom &amp; Jerry &lt;3 &quot;x&quot;</dc:title>"));
    assert!(part(&b, "meta.xml").unwrap().contains("O&apos;Neil &amp; Co"));
    let prev = imported(&b);
    let ch = prev.chapters.iter().find(|c| c.kind == "chapter").unwrap();
    assert_eq!(ch.title, "A & B <C> \"q\"");
    assert_eq!(extract_plain_text(&ch.content), "a < b && \"c\"   d e  f\nÜnïcödé — 日本語 😀 ’quoted’");
}

fn update_book_style_title_with(f: &Fx, title: &str, author: Option<&str>) {
    crate::commands::books::update_book(&f.c, &f.book_id, crate::commands::books::BookUpdate {
        title: Some(title.into()), author: Some(author.map(Into::into)), ..Default::default()
    }).unwrap();
}

#[test]
fn alt_text_with_markup_is_escaped_in_the_description() {
    let f = fx();
    let id = f.image("tricky.png", "");
    f.add("chapter", Some("1"), "One", doc(vec![json!({"type":"image","attrs":{"assetId":id,"alt":"A <b>\"bold\"</b> & more","caption":""}})]));
    let b = f.odt(&bare());
    check_xml(&b);
    assert!(content(&b).contains("<svg:desc>A &lt;b&gt;&quot;bold&quot;&lt;/b&gt; &amp; more</svg:desc>"));
}

// ---- styles per layout ----

#[test]
fn layout_presets_change_the_styles_and_page() {
    let f = fx();
    f.add("chapter", Some("1"), "One", doc(vec![p(vec![text("Hi")])]));
    let m = f.odt(&ExportOptions { layout: "manuscript".into(), ..bare() });
    let s = part(&m, "styles.xml").unwrap();
    assert!(s.contains(r#"style:font-name="Times New Roman" fo:font-size="12pt""#), "{s}");
    assert!(s.contains(r#"fo:line-height="200%""#) && s.contains(r#"fo:text-indent="0.5000in""#));
    assert!(s.contains(r#"fo:page-width="8.5000in" fo:page-height="11.0000in" fo:margin-top="0.5000in" fo:margin-bottom="0.5000in" fo:margin-left="1.0000in" fo:margin-right="1.0000in""#) || s.contains(r#"fo:page-width="8.5000in" fo:page-height="11.0000in""#));
    assert!(s.contains(r#"style:page-usage="all""#));
    // Heading 1: outline level 1, centred, new page.
    let h1 = &s[s.find(r#"style:name="Heading_20_1""#).unwrap()..];
    let h1 = &h1[..h1.find("</style:style>").unwrap()];
    assert!(h1.contains(r#"style:default-outline-level="1""#) && h1.contains(r#"fo:break-before="page""#) && h1.contains(r#"fo:text-align="center""#), "{h1}");

    let c = f.odt(&ExportOptions { layout: "clean".into(), ..bare() });
    let s = part(&c, "styles.xml").unwrap();
    assert!(s.contains(r#"style:font-name="Georgia""#) && s.contains(r#"fo:line-height="115%""#));
    let body = &s[s.find(r#"style:name="Text_20_body""#).unwrap()..];
    let body = &body[..body.find("</style:style>").unwrap()];
    assert!(body.contains(r#"fo:text-indent="0.0000in""#), "clean has no first-line indent: {body}");
    assert!(s.contains(r#"fo:margin-bottom="0.1111in""#), "paragraph spacing after: {s}");
    check_xml(&m);
    check_xml(&c);
}

#[test]
fn book_layout_takes_page_margins_fonts_and_spacing_from_the_book_style() {
    let f = fx();
    f.add("chapter", Some("5"), "The Road", doc(vec![p(vec![text("Onward.")]), json!({"type":"sceneBreak","attrs":{"style":"default"}}), json!({"type":"sceneBreak","attrs":{"style":"fleuron"}})]));
    f.add("epilogue", None, "Epilogue", doc(vec![p(vec![text("End.")])]));
    // Unsaved style: the defaults (trade 152 x 229 mm, Georgia 11 pt, mirrored margins 20/15/20/20).
    let d = f.odt(&book_opts());
    let s = part(&d, "styles.xml").unwrap();
    assert!(s.contains(r#"fo:page-width="5.9840in" fo:page-height="9.0160in""#), "{s}");
    assert!(s.contains(r#"fo:margin-left="0.7875in" fo:margin-right="0.5903in""#), "inner = left, outer = right: {s}");
    assert!(s.contains(r#"style:page-usage="mirrored""#));
    assert!(s.contains(r#"style:font-name="Georgia" fo:font-size="11pt""#));

    set_style(&f, json!({
        "trim": {"preset": "custom", "width_mm": 120, "height_mm": 190},
        "margins": {"inner_mm": 18, "outer_mm": 10, "top_mm": 15, "bottom_mm": 25},
        "body": {"font_family": "serif", "font_size_pt": 12, "line_height": 1.5, "paragraph_style": "spaced"},
        "scene_break_glyph": "~ & <>",
        "chapter": {"number_format": "roman", "show_title": false, "new_page": false, "drop_mm": 0}
    }));
    let b = f.odt(&book_opts());
    check_xml(&b);
    let s = part(&b, "styles.xml").unwrap();
    assert!(s.contains(r#"fo:page-width="4.7243in" fo:page-height="7.4806in""#), "{s}");
    assert!(s.contains(r#"style:font-name="Times New Roman" fo:font-size="12pt""#), "generic serif becomes a concrete family");
    assert!(s.contains(r#"fo:line-height="150%""#));
    let body = &s[s.find(r#"style:name="Text_20_body""#).unwrap()..];
    assert!(body[..body.find("</style:style>").unwrap()].contains(r#"fo:text-indent="0.0000in""#), "spaced paragraphs have no indent");
    assert!(s.contains(r#"fo:margin-bottom="0.1333in""#), "0.8 em of 12 pt below each paragraph: {s}");
    let h1 = &s[s.find(r#"style:name="Heading_20_1""#).unwrap()..];
    assert!(!h1[..h1.find("</style:style>").unwrap()].contains("break-before"), "new_page off");
    let c = content(&b);
    assert!(c.contains(">Chapter V<") && !c.contains("The Road</text:h>") && c.contains(">Epilogue<"), "{c}");
    assert!(c.contains("~ &amp; &lt;&gt;") && c.contains("❦") && !c.contains("* * *"));
}

#[test]
fn manuscript_and_clean_layouts_ignore_the_style_settings() {
    let f = fx();
    sample_book(&f);
    let strip = |b: Vec<u8>| ["content.xml", "styles.xml"].map(|n| part(&b, n).unwrap());
    let before = strip(f.odt(&ExportOptions { layout: "manuscript".into(), ..bare() }));
    set_style(&f, json!({"trim": {"preset": "a5"}, "body": {"font_family": "Verdana", "paragraph_style": "spaced"}, "scene_break_glyph": "~",
        "matter": {"dedication": {"include": true, "text": "For Mira"}}}));
    let after = strip(f.odt(&ExportOptions { layout: "manuscript".into(), ..bare() }));
    assert_eq!(before, after);
    assert!(!after[0].contains("For Mira") && !after[0].contains('~'));
}

#[test]
fn named_styles_used_by_the_body_are_all_defined() {
    let f = fx();
    sample_book(&f);
    let b = f.odt(&ExportOptions { toc: true, ..Default::default() });
    let c = content(&b);
    let s = part(&b, "styles.xml").unwrap();
    let mut used = BTreeSet::new();
    for chunk in c.split("text:style-name=\"").skip(1) {
        used.insert(chunk.split('"').next().unwrap().to_string());
    }
    for u in used {
        let defined = s.contains(&format!(r#"style:name="{u}""#)) || c.contains(&format!(r#"style:name="{u}""#));
        assert!(defined, "style {u} is used but not defined");
    }
}

// ---- body ----

#[test]
fn chapters_are_outline_headings_and_matter_is_not() {
    let f = fx();
    sample_book(&f);
    update_book_style_title(&f);
    let on = |t: &str| json!({"include": true, "text": t});
    set_style(&f, json!({"matter": {"title_page": true, "dedication": on("For Mira"), "acknowledgements": on("Thanks."), "about_author": on("A. Writer."),
        "copyright": on("(c) 2026\n\nAll rights reserved."), "epigraph": on("All rivers run.")}}));
    let b = f.odt(&ExportOptions { toc: true, ..book_opts() });
    let c = content(&b);
    assert_eq!(c.matches(r#"text:outline-level="1""#).count(), 5 + 2, "5 chapters + 2 in the contents placeholder/template: {c}");
    assert_eq!(c.matches(r#"<text:h text:style-name="Heading_20_1" text:outline-level="1">"#).count(), 5);
    assert!(c.contains(r#"<text:h text:style-name="Heading_20_2" text:outline-level="2">A section</text:h>"#), "in-chapter headings start at level 2");
    assert!(c.contains(r#"<text:h text:style-name="Heading_20_1" text:outline-level="1">Chapter 1. The Beginning</text:h>"#));
    assert!(c.contains(r#"<text:h text:style-name="Heading_20_1" text:outline-level="1">Chapter 12. Rain: a study</text:h>"#));
    let pos = |needle: &str| c.find(needle).unwrap_or_else(|| panic!("missing {needle}"));
    let order = ["The Tide", "(c) 2026", "All rights reserved.", "For Mira", "All rivers run.", "Contents", "Chapter 1. The Beginning", "Epilogue</text:h>", "Acknowledgements<", "Thanks.", "About the Author<", "A. Writer."];
    let at: Vec<usize> = order.iter().map(|n| pos(n)).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{order:?} -> {at:?}");
    assert!(c.contains(r#"text:style-name="MatterHeading">Acknowledgements</text:p>"#), "matter headings are paragraphs, not outline headings");
    // Title page: first paragraph switches to the unnumbered master page; both master pages exist.
    assert!(c.contains(r#"style:master-page-name="Title_Page""#));
    let s = part(&b, "styles.xml").unwrap();
    assert!(s.contains(r#"style:name="Title_Page""#) && s.contains(r#"style:name="Standard" style:page-layout-name"#) && s.contains("<text:page-number"));
    assert!(s.contains(r#"style:next-style-name="Standard"/>"#));
    // The matter pages and the contents index do not become chapters when read back.
    let prev = imported(&b);
    let base = imported(&f.odt(&book_opts()));
    assert_eq!(chapter_list(&prev), chapter_list(&base));
    assert_eq!(prev.chapters.iter().filter(|c| c.kind == "chapter").count(), 3);
    // Title page off in the style wins over the form; excluded and blank pages are skipped.
    set_style(&f, json!({"matter": {"title_page": false, "dedication": {"include": false}, "epigraph": {"text": "  "}}}));
    let b = f.odt(&ExportOptions { title_page: true, ..book_opts() });
    let c = content(&b);
    assert!(!c.contains("BookTitle") && !c.contains("Title_Page") && !c.contains("For Mira") && !c.contains("All rivers"));
    assert!(!part(&b, "styles.xml").unwrap().contains(r#"style:name="Title_Page""#));
}

#[test]
fn title_page_is_driven_by_the_form_for_the_presets() {
    let f = fx();
    f.add("chapter", Some("1"), "One", doc(vec![p(vec![text("Hi")])]));
    update_book_style_title(&f);
    let on = f.odt(&ExportOptions { title_page: true, ..Default::default() });
    let c = content(&on);
    assert!(c.contains("The Tide") && c.contains("A tale of water") && c.contains("A. Writer"));
    assert!(c.contains(r#"text:style-name="BookSubtitle""#) && c.contains(r#"text:style-name="BookAuthor""#));
    let off = content(&f.odt(&bare()));
    assert!(!off.contains("A tale of water") && !off.contains("BookTitle"));
}

#[test]
fn marks_lists_quotes_letters_and_threads_become_styled_paragraphs() {
    let f = fx();
    let msg = |side: &str, who: &str, body: Vec<Value>| json!({"type":"textMessage","attrs":{"side":side},"content":[
        {"type":"textSender","content":if who.is_empty() { vec![] } else { vec![text(who)] }},
        {"type":"textBody","content":body}]});
    f.add("chapter", Some("1"), "Mix", doc(vec![
        p(vec![marked("b", &["bold"]), marked("i", &["italic"]), marked("u", &["underline"]), marked("s", &["smallCaps"]), marked("x", &["strike"]), marked("c", &["code"]), marked("bi", &["bold", "italic"])]),
        json!({"type":"bulletList","content":[
            {"type":"listItem","content":[p(vec![text("first")])]},
            {"type":"listItem","content":[p(vec![text("second")]), {"type":"bulletList","content":[{"type":"listItem","content":[p(vec![text("nested")])]}]}]}]}),
        json!({"type":"orderedList","attrs":{"start":1},"content":[{"type":"listItem","content":[p(vec![text("one")])]}]}),
        json!({"type":"orderedList","attrs":{"start":5},"content":[{"type":"listItem","content":[p(vec![text("five")])]}]}),
        json!({"type":"blockquote","content":[p(vec![text("Quoted.")])]}),
        json!({"type":"codeBlock","content":[text("let a = 1;\nlet b = 2;")]}),
        json!({"type":"letter","content":[p(vec![text("Dear Mara,")])]}),
        json!({"type":"textThread","content":[
            msg("left", "Mara", vec![text("On my way")]), msg("right", "Jonas", vec![text("See you <soon>")]), msg("left", "", vec![]), msg("left", "", vec![text("no sender")])]}),
    ]));
    let b = f.odt(&bare());
    check_xml(&b);
    let c = content(&b);
    for (mask, attr) in [(1, r#"fo:font-weight="bold""#), (2, r#"fo:font-style="italic""#), (4, "style:text-underline-style=\"solid\""), (8, r#"fo:font-variant="small-caps""#), (16, "style:text-line-through-style"), (32, r#"style:font-name="Courier New""#), (3, "")] {
        let def = &c[c.find(&format!(r#"style:name="T{mask}""#)).unwrap_or_else(|| panic!("T{mask} undefined"))..];
        assert!(def[..def.find("</style:style>").unwrap()].contains(attr), "T{mask}");
        assert!(c.contains(&format!(r#"<text:span text:style-name="T{mask}">"#)));
    }
    assert!(c.contains(r#"style:name="T3" style:family="text"><style:text-properties fo:font-weight="bold" fo:font-style="italic"/>"#));
    // nested list stays inside the parent item; ordered lists restart and honour their start value
    assert!(c.contains("<text:list-item><text:p text:style-name=\"ListParagraph\">second</text:p><text:list text:style-name=\"L1\"><text:list-item><text:p text:style-name=\"ListParagraph\">nested</text:p>") || c.contains(r#">second</text:p><text:list text:style-name="L"#), "{c}");
    assert_eq!(c.matches("<text:list ").count(), 4);
    assert_eq!(c.matches("<text:list-level-style-bullet").count(), 2 * 9, "two bullet list styles, nine levels each");
    assert!(c.contains(r#"style:num-format="1" text:start-value="1""#) && c.contains(r#"style:num-format="1" text:start-value="5""#));
    assert!(c.contains(r#"text:style-name="Quote">Quoted.</text:p>"#));
    assert_eq!(c.matches(r#"text:style-name="Preformatted_20_Text""#).count(), 2);
    assert!(c.contains(r#"text:style-name="Letter">Dear Mara,</text:p>"#));
    assert_eq!(c.matches(r#"<text:p text:style-name="TextThread">"#).count(), 2, "empty message dropped");
    assert_eq!(c.matches(r#"<text:p text:style-name="TextThreadRight">"#).count(), 1);
    assert!(c.contains(r#"<text:span text:style-name="T1">Mara: </text:span>On my way"#) && c.contains("See you &lt;soon&gt;"));
    assert!(c.contains(">no sender<") && !c.contains(": no sender"));
    let s = part(&b, "styles.xml").unwrap();
    for id in ["Quote", "Letter", "TextThread", "TextThreadRight", "Preformatted_20_Text", "ListParagraph", "SceneBreak", "Caption"] {
        assert!(s.contains(&format!(r#"style:name="{id}""#)), "{id} defined");
    }
    // Read back: marks survive as marks.
    let prev = imported(&b);
    let json = serde_json::to_string(&prev.chapters[0].content).unwrap();
    for m in ["bold", "italic", "underline", "smallCaps", "bulletList"] {
        assert!(json.contains(m), "{m} lost: {json}");
    }
}

#[test]
fn scene_breaks_resolve_like_the_editor() {
    let f = fx();
    let orn = f.image("orn.png", "");
    f.add("chapter", Some("1"), "Breaks", doc(vec![
        json!({"type":"sceneBreak","attrs":{"style":"***"}}),
        json!({"type":"sceneBreak","attrs":{"style":"fleuron"}}),
        json!({"type":"sceneBreak","attrs":{"style":"asset","assetId":"deleted"}}),
        json!({"type":"sceneBreak","attrs":{"style":"default"}}),
        json!({"type":"horizontalRule"}),
    ]));
    let c = content(&f.odt(&bare()));
    assert_eq!(c.matches("* * *").count(), 4);
    assert_eq!(c.matches("❦").count(), 1);
    assert_eq!(c.matches(r#"text:style-name="SceneBreak""#).count(), 5);
    crate::commands::books::update_book_style(&f.c, &f.book_id, &json!({"scene_break":{"style":"asset","asset_id":orn}})).unwrap();
    let b = f.odt(&bare());
    let c = content(&b);
    assert!(c.contains("<draw:frame") && c.contains("<svg:desc>Scene break ornament</svg:desc>"));
    assert!(names(&b).iter().any(|n| n == "Pictures/image1.png"));
    check_xml(&b);
}

#[test]
fn images_are_embedded_once_with_alt_text_captions_and_fitted_size() {
    let f = fx();
    let pic = f.image("pic.png", "A red square");
    f.add("chapter", Some("1"), "Pictures", doc(vec![
        json!({"type":"image","attrs":{"assetId":pic,"alt":"","caption":"A caption"}}),
        json!({"type":"image","attrs":{"assetId":pic,"alt":"Own alt","caption":""}}),
    ]));
    let b = f.odt(&bare());
    check_xml(&b);
    let c = content(&b);
    assert_eq!(names(&b).iter().filter(|n| n.starts_with("Pictures/")).count(), 1, "the same asset is stored once");
    assert_eq!(c.matches("<draw:frame").count(), 2);
    assert!(c.contains("<svg:desc>A red square</svg:desc>") && c.contains("<svg:desc>Own alt</svg:desc>"), "asset alt, and own alt wins");
    assert!(c.contains(r#"xlink:href="Pictures/image1.png""#));
    assert!(c.contains(r#"text:style-name="Caption">A caption</text:p>"#) && c.contains(r#"text:style-name="ImageParaCaptioned""#));
    // 40 x 40 px at 96 dpi = 0.417 in, never enlarged
    assert!(c.contains(r#"svg:width="0.417in" svg:height="0.417in""#), "{c}");
    assert!(c.contains(r#"style:name="fr1" style:family="graphic""#));
    // Alt text is not leaked into the imported text.
    let prev = imported(&b);
    let t = extract_plain_text(&prev.chapters[0].content);
    assert!(!t.contains("A red square") && !t.contains("Own alt"), "{t:?}");
}

#[test]
fn a_missing_image_file_becomes_a_placeholder_not_a_failure() {
    let f = fx();
    let id = f.image("gone.png", "Gone");
    f.add("chapter", Some("1"), "One", doc(vec![json!({"type":"image","attrs":{"assetId":id,"alt":"","caption":""}})]));
    for e in std::fs::read_dir(f.data.join("assets")).unwrap().flatten() {
        std::fs::remove_file(e.path()).unwrap();
    }
    let built = export_odt_bytes(&f.c, &f.data, &f.book_id, &bare()).unwrap();
    assert!(content(&built.bytes).contains("Image unavailable"));
    assert!(built.warnings.iter().any(|w| w.contains("could not be read")));
    assert!(!names(&built.bytes).iter().any(|n| n.starts_with("Pictures/")));
    check_xml(&built.bytes);
}

#[test]
fn alt_text_gate_refuses_then_allows_with_override() {
    let f = fx();
    let bare_img = f.image("bare.png", "");
    let c1 = f.add("chapter", Some("1"), "One", doc(vec![json!({"type":"image","attrs":{"assetId":bare_img,"alt":"","caption":""}})]));
    f.add("chapter", Some("2"), "Two", doc(vec![p(vec![text("no images here")])]));
    let dest = f.t.0.join("out.odt");

    let r = export_odt_to_file(&f.c, &f.data, &f.book_id, &dest, &ExportOptions::default()).unwrap();
    assert!(!r.saved && r.path.is_none());
    assert_eq!(r.missing_alt.len(), 1);
    assert_eq!(r.missing_alt[0].chapter_id, c1);
    assert!(!dest.exists(), "nothing may be written when refused");

    let ch = crate::commands::chapters::list_chapters(&f.c, &f.book_id).unwrap();
    let only2 = ExportOptions { chapter_ids: Some(vec![ch[1].id.clone()]), ..Default::default() };
    assert!(export_odt_to_file(&f.c, &f.data, &f.book_id, &dest, &only2).unwrap().saved);
    std::fs::remove_file(&dest).unwrap();

    let r = export_odt_to_file(&f.c, &f.data, &f.book_id, &dest, &ExportOptions { allow_missing_alt: true, ..Default::default() }).unwrap();
    assert!(r.saved && r.missing_alt.len() == 1 && !r.warnings.is_empty());
    assert_eq!(r.bytes, std::fs::metadata(&dest).unwrap().len());
    let bytes = std::fs::read(&dest).unwrap();
    assert!(!content(&bytes).contains("<svg:desc>"), "no alt text is written when there is none");
    check_xml(&bytes);
}

#[test]
fn destination_must_be_an_odt_path_and_the_write_is_atomic() {
    let f = fx();
    f.add("chapter", Some("1"), "One", doc(vec![p(vec![text("Hi")])]));
    let t = Tmp::new();
    let o = ExportOptions::default();
    let go = |p: &std::path::Path| export_odt_to_file(&f.c, &f.data, &f.book_id, p, &o);
    assert!(go(&t.0.join("book.docx")).is_err(), "wrong extension");
    assert!(go(&t.0.join("book.txt")).is_err());
    assert!(go(&t.0.join(".odt")).is_err(), "no file name");
    assert!(go(std::path::Path::new("relative.odt")).is_err());
    assert!(go(&t.0.join("missing").join("a.odt")).is_err());
    assert!(go(&t.0.join("x").join("..").join("a.odt")).is_err());
    let dir_named = t.0.join("folder.odt");
    std::fs::create_dir(&dir_named).unwrap();
    assert!(go(&dir_named).is_err());
    assert!(std::fs::read_dir(&t.0).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")));

    let dest = t.0.join("Book.ODT");
    std::fs::write(&dest, b"old").unwrap();
    let r = go(&dest).unwrap();
    assert!(r.saved && r.chapters == 1);
    let bytes = std::fs::read(&dest).unwrap();
    assert_eq!(&bytes[..2], b"PK", "an existing file is replaced");
    assert!(std::fs::read_dir(&t.0).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")), "no temp file left behind");
}

#[test]
fn option_and_chapter_selection_validation() {
    let f = fx();
    let ids = sample_book(&f);
    let opts = ExportOptions { chapter_ids: Some(vec![ids[4].clone(), ids[1].clone()]), title_page: false, ..Default::default() };
    let titles: Vec<String> = imported(&f.odt(&opts)).chapters.iter().map(|c| c.title.clone()).collect();
    assert_eq!(titles, ["The Beginning", "Epilogue"], "book order, not selection order");
    let go = |o: ExportOptions| export_odt_bytes(&f.c, &f.data, &f.book_id, &o);
    assert!(matches!(go(ExportOptions { chapter_ids: Some(vec!["nope".into()]), ..Default::default() }), Err(DbError::NotFound(_))));
    assert!(go(ExportOptions { chapter_ids: Some(vec![]), ..Default::default() }).is_err());
    assert!(go(ExportOptions { layout: "weird".into(), ..Default::default() }).is_err());
    assert!(go(ExportOptions { notes: "inline".into(), ..Default::default() }).is_err());
}

#[test]
fn empty_chapters_and_an_empty_book() {
    let f = fx();
    // No chapters at all: the shared validation refuses, like the other formats.
    assert!(export_odt_bytes(&f.c, &f.data, &f.book_id, &ExportOptions::default()).is_err());
    f.add("chapter", Some("1"), "Empty", doc(vec![]));
    f.add("chapter", Some("2"), "Blank paragraph", doc(vec![json!({"type":"paragraph"})]));
    let odd = f.add("chapter", Some("3"), "Odd", doc(vec![]));
    f.c.execute("UPDATE chapters SET content='not json' WHERE id=?1", [&odd]).unwrap();
    f.add("chapter", Some("4"), "Empty list", doc(vec![json!({"type":"bulletList","content":[]}), json!({"type":"bulletList","content":[{"type":"listItem","content":[]}]})]));
    let b = f.odt(&bare());
    check_xml(&b);
    let c = content(&b);
    assert_eq!(c.matches("<text:h ").count(), 4);
    assert!(c.contains(r#"<text:p text:style-name="Text_20_body"/>"#));
    assert_eq!(c.matches("<text:list ").count(), 1, "a list without items is dropped");
    let prev = imported(&b);
    assert_eq!(prev.chapters.len(), 4);
}

#[test]
fn notes_become_annotations_on_the_heading_and_toc_does_not_become_a_chapter() {
    let f = fx();
    sample_book(&f);
    let ch = crate::commands::chapters::list_chapters(&f.c, &f.book_id).unwrap();
    update_chapter_breakdown(&f.c, &ch[1].id, BreakdownUpdate { notes: Some(doc(vec![p(vec![text("Check the <timeline> & dates.")])]).to_string()), ..Default::default() }).unwrap();
    let plain = imported(&f.odt(&bare()));
    let b = f.odt(&ExportOptions { toc: true, notes: "comments".into(), ..bare() });
    check_xml(&b);
    let c = content(&b);
    assert!(c.contains("<office:annotation") && c.contains("Check the &lt;timeline&gt; &amp; dates.") && c.contains("<dc:creator>Author notes</dc:creator>"));
    assert!(c.contains("<text:table-of-content ") && c.contains("Update Index"));
    let drop = f.odt(&ExportOptions { notes: "drop".into(), ..bare() });
    assert!(!content(&drop).contains("office:annotation") && !content(&drop).contains("Check the"));
    // The importer ignores annotations and the contents index: same chapters, same text.
    let prev = imported(&b);
    let list = |p: &ImportPreview| p.chapters.iter().map(|c| (c.kind.clone(), c.number_label.clone(), c.title.clone(), extract_plain_text(&c.content))).collect::<Vec<_>>();
    assert_eq!(list(&prev), list(&plain));
}

// ---- round trip ----

#[test]
fn round_trip_through_the_importer() {
    let f = fx();
    let ids = sample_book(&f);
    let bytes = f.odt(&bare());
    let prev = imported(&bytes);
    assert_eq!(prev.format, crate::import::Format::Odt);
    let got: Vec<_> = prev.chapters.iter().map(|c| (c.kind.as_str(), c.number_label.as_deref(), c.title.as_str())).collect();
    assert_eq!(got, [
        ("introduction", None, "Introduction"),
        ("chapter", Some("1"), "The Beginning"),
        ("chapter", Some("2"), "The Road"),
        ("chapter", Some("12"), "Rain: a study"),
        ("epilogue", None, "Epilogue"),
    ]);
    for c in &prev.chapters {
        assert!(!c.needs_review, "{} needs review (confidence {})", c.title, c.confidence);
    }
    for (id, imp) in ids.iter().zip(&prev.chapters) {
        let original = crate::commands::chapters::get_chapter(&f.c, id).unwrap();
        let orig_doc: Value = serde_json::from_str(&original.content).unwrap();
        assert_eq!(extract_plain_text(&imp.content), extract_plain_text(&orig_doc), "text of {}", imp.title);
    }
    let ch1 = serde_json::to_string(&prev.chapters[1].content).unwrap();
    assert!(ch1.contains("bulletList") && ch1.contains("sceneBreak") && ch1.contains("bold") == false);
    let intro = serde_json::to_string(&prev.chapters[0].content).unwrap();
    assert!(intro.contains(r#""marks":[{"type":"bold"}]"#) && intro.contains("hardBreak"));
    // Normalisations match the DOCX round trip: ordered lists come back as bullets, headings shift one level.
}

#[test]
fn round_trip_with_everything_switched_on() {
    let f = fx();
    sample_book(&f);
    update_book_style_title(&f);
    let pic = f.image("pic.png", "A red square");
    f.add("chapter", Some("13"), "Pictures", doc(vec![json!({"type":"image","attrs":{"assetId":pic,"alt":"","caption":"Fig. 1"}}), p(vec![text("After the picture.")])]));
    let on = |t: &str| json!({"include": true, "text": t});
    set_style(&f, json!({"matter": {"title_page": true, "dedication": on("For Mira"), "about_author": on("A. Writer.")}}));
    let base = imported(&f.odt(&bare()));
    for opts in [ExportOptions { toc: true, ..Default::default() }, ExportOptions { toc: true, ..book_opts() }, ExportOptions { layout: "clean".into(), title_page: true, ..Default::default() }] {
        let prev = imported(&f.odt(&opts));
        // "About the author" matter now comes back as its own back-matter item, so it is set aside here too
        let chapters = |p: &ImportPreview| chapter_list(p).into_iter().filter(|c| c.0 != "front_matter" && c.0 != "back_matter").collect::<Vec<_>>();
        assert_eq!(chapters(&prev), chapters(&base), "{}", opts.layout);
        let last = prev.chapters.iter().find(|c| c.title == "Pictures").unwrap();
        assert!(extract_plain_text(&last.content).contains("After the picture."));
        assert!(!extract_plain_text(&last.content).contains("A red square"));
    }
}

#[test]
fn export_covers_only_the_chosen_book() {
    let f = fx();
    f.add("chapter", Some("1"), "First", doc(vec![p(vec![text("First book chapter")])]));
    let other = crate::commands::books::create_book(&f.c, &f.world_id, "Second", None, None).unwrap();
    let ch = crate::commands::chapters::create_chapter(&f.c, &other.book_id, "chapter", Some("1".into()), "Second", None).unwrap();
    crate::commands::chapters::save_chapter_content(&f.c, &ch.id, &doc(vec![p(vec![text("Second book chapter")])]).to_string(), 300).unwrap();
    let b = export_odt_bytes(&f.c, &f.data, &other.book_id, &bare()).unwrap().bytes;
    let c = content(&b);
    assert!(c.contains("Second book chapter") && !c.contains("First book chapter"));
}

/// Smoke check with LibreOffice when it is installed (skipped silently otherwise): convert the export to PDF.
#[test]
fn libreoffice_can_open_the_export_when_installed() {
    let soffice = ["soffice", "libreoffice"].into_iter().find(|b| std::process::Command::new(b).arg("--version").output().is_ok());
    let Some(soffice) = soffice else {
        eprintln!("soffice not installed: LibreOffice smoke check skipped");
        return;
    };
    let f = fx();
    sample_book(&f);
    update_book_style_title(&f);
    let pic = f.image("pic.png", "A red square");
    f.add("chapter", Some("13"), "Pictures", doc(vec![json!({"type":"image","attrs":{"assetId":pic,"alt":"","caption":"Fig. 1"}})]));
    let dir = Tmp::new();
    let odt = dir.0.join("smoke.odt");
    std::fs::write(&odt, f.odt(&ExportOptions { toc: true, ..Default::default() })).unwrap();
    let out = std::process::Command::new(soffice)
        .args(["--headless", "--norestore", &format!("-env:UserInstallation=file://{}", dir.0.join("profile").display()), "--convert-to", "pdf", "--outdir"])
        .arg(&dir.0)
        .arg(&odt)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let pdf = std::fs::read(dir.0.join("smoke.pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
}

/// Manual aid: `WF_SAMPLE_OUT=/path/sample.odt cargo test write_sample_odt -- --ignored`.
#[test]
#[ignore]
fn write_sample_odt_for_manual_checks() {
    let Ok(out) = std::env::var("WF_SAMPLE_OUT") else { return };
    let f = fx();
    sample_book(&f);
    update_book_style_title(&f);
    std::fs::write(out, f.odt(&ExportOptions { toc: true, ..Default::default() })).unwrap();
}

#[test]
fn odt_round_trip_keeps_numbered_lists_scene_breaks_images_and_notes() {
    let f = fx();
    super::super::tests::rich_round_trip_book(&f);
    let bytes = f.odt(&ExportOptions { notes: "comments".into(), ..bare() });
    let prev = preview_from_bytes("rt.odt", &bytes).unwrap();
    super::super::tests::assert_rich_round_trip(&prev);
}

#[test]
fn odt_with_a_sized_ornament_re_imports_at_the_standard_size() {
    let f = fx();
    super::super::tests::sized_ornament_book(&f);
    let prev = preview_from_bytes("sized.odt", &f.odt(&bare())).unwrap();
    super::super::tests::assert_sized_ornament_imports_unsized(&prev);
}

fn fmt_p(t: &str, attrs: serde_json::Value) -> serde_json::Value {
    json!({"type":"paragraph","attrs":attrs,"content":[text(t)]})
}
/// The style name on the `<text:p>`/`<text:h>` holding `needle`.
fn style_of(c: &str, needle: &str) -> String {
    let at = c.find(needle).unwrap_or_else(|| panic!("{needle} missing"));
    let start = c[..at].rfind("text:style-name=\"").unwrap() + 17;
    c[start..start + c[start..].find('"').unwrap()].to_string()
}
/// The automatic paragraph style called `name`.
fn auto_style(c: &str, name: &str) -> String {
    let at = c.find(&format!(r#"<style:style style:name="{name}""#)).unwrap_or_else(|| panic!("no style {name}"));
    c[at..at + c[at..].find("</style:style>").unwrap() + 14].to_string()
}

#[test]
fn paragraph_formats_become_shared_automatic_styles() {
    let f = fx();
    let fmt = json!({"indentFirst":36,"spaceAfter":12,"lineHeight":1.5,"align":"justify"});
    f.add("chapter", Some("1"), "Formats", doc(vec![
        fmt_p("Justified one.", fmt.clone()),
        fmt_p("Justified two.", fmt),
        fmt_p("Hanging.", json!({"indentFirst":-18,"indentLeft":36,"indentRight":9,"spaceBefore":6})),
        fmt_p("Nulls.", json!({"indentFirst":null,"align":null,"lineHeight":"2"})),
        json!({"type":"heading","attrs":{"level":3,"align":"right"},"content":[text("Heading.")]}),
        json!({"type":"blockquote","content":[fmt_p("Quoted.", json!({"align":"center"}))]}),
    ]));
    for opts in [bare(), book_opts()] {
        let bytes = f.odt(&opts);
        check_xml(&bytes);
        let c = content(&bytes);
        let j = style_of(&c, "Justified one.");
        assert_eq!(style_of(&c, "Justified two."), j, "identical formats share one style");
        assert_eq!(auto_style(&c, &j), format!(r#"<style:style style:name="{j}" style:family="paragraph" style:parent-style-name="Text_20_body"><style:paragraph-properties fo:text-indent="36pt" fo:margin-bottom="12pt" fo:line-height="150%" fo:text-align="justify"/></style:style>"#));
        let h = style_of(&c, "Hanging.");
        assert!(auto_style(&c, &h).contains(r#"<style:paragraph-properties fo:text-indent="-18pt" fo:margin-left="36pt" fo:margin-right="9pt" fo:margin-top="6pt"/>"#), "{}", auto_style(&c, &h));
        assert_eq!(style_of(&c, "Nulls."), "Text_20_body");
        let hd = style_of(&c, "Heading.");
        assert!(auto_style(&c, &hd).contains(r#"style:parent-style-name="Heading_20_3"><style:paragraph-properties fo:text-align="right"/>"#));
        assert!(c.contains(&format!(r#"<text:h text:style-name="{hd}" text:outline-level="3">Heading.</text:h>"#)), "headings keep their outline level");
        assert!(auto_style(&c, &style_of(&c, "Quoted.")).contains(r#"style:parent-style-name="Quote""#));
    }
}

#[test]
fn odt_book_default_applies_to_unset_top_level_body_paragraphs_only() {
    let f = fx();
    f.add("chapter", Some("1"), "Defaults", doc(vec![
        p(vec![text("Plain.")]),
        fmt_p("Own.", json!({"indentFirst":0})),
        json!({"type":"heading","attrs":{"level":2},"content":[text("Heading.")]}),
        json!({"type":"blockquote","content":[p(vec![text("Quoted.")])]}),
        json!({"type":"bulletList","content":[{"type":"listItem","content":[p(vec![text("Item.")])]}]}),
    ]));
    set_style(&f, json!({"body": {"para_defaults": {"indentFirst": 18, "align": "justify"}}}));
    let c = content(&f.odt(&bare()));
    assert!(auto_style(&c, &style_of(&c, "Plain.")).contains(r#"<style:paragraph-properties fo:text-indent="18pt" fo:text-align="justify"/>"#));
    assert!(auto_style(&c, &style_of(&c, "Own.")).contains(r#"<style:paragraph-properties fo:text-indent="0pt" fo:text-align="justify"/>"#));
    assert_eq!(style_of(&c, "Heading."), "Heading_20_2");
    assert_eq!(style_of(&c, "Quoted."), "Quote");
    assert_eq!(style_of(&c, "Item."), "ListParagraph");
}

#[test]
fn formatted_headings_and_quotes_survive_an_odt_round_trip() {
    let f = fx();
    f.add("chapter", Some("1"), "Formats", doc(vec![
        p(vec![text("Before.")]),
        json!({"type":"heading","attrs":{"level":2,"indentFirst":0},"content":[text("Sub heading")]}),
        json!({"type":"blockquote","content":[fmt_p("Quoted words.", json!({"align":"center"}))]}),
        fmt_p("Justified body.", json!({"indentFirst":36,"align":"justify"})),
    ]));
    let prev = imported(&f.odt(&bare()));
    let c = prev.chapters.iter().find(|c| c.title == "Formats").expect("chapter").content.to_string();
    let blocks = prev.chapters.iter().find(|c| c.title == "Formats").unwrap().content["content"].as_array().unwrap().clone();
    let find = |t: &str| blocks.iter().find(|b| b.to_string().contains(t)).unwrap_or_else(|| panic!("{t} missing: {c}")).clone();
    let h = find("Sub heading");
    assert_eq!(h["type"], "heading", "a heading with its own automatic style is still a heading");
    assert_eq!(h["attrs"]["indentFirst"], 0.0);
    // The importers have no blockquote node: a quote comes back as a paragraph (as before), keeping its alignment.
    assert_eq!(find("Quoted words.")["attrs"]["align"], "center");
    assert_eq!(find("Justified body.")["attrs"]["align"], "justify");
}

fn odt_break(node: serde_json::Value, default_size: Option<u32>) -> String {
    let f = fx();
    let orn = f.image("orn.png", "");
    let mut sb = json!({"style":"asset","asset_id":orn});
    if let Some(s) = default_size {
        sb["size"] = json!(s);
    }
    crate::commands::books::update_book_style(&f.c, &f.book_id, &json!({"scene_break": sb})).unwrap();
    let mut attrs = json!({"style":"default"});
    for (k, v) in node.as_object().unwrap() {
        attrs[k] = v.clone();
    }
    f.add("chapter", Some("1"), "B", doc(vec![json!({"type":"sceneBreak","attrs":attrs})]));
    content(&f.odt(&bare()))
}

// The fixture picture is 40 x 40 px; the bare layout's text box is 6.5 x 8 in (the image height limit is 8 in, so the cap is a third of that: 2.667 in).
#[test]
fn odt_ornament_without_a_size_keeps_the_fixed_box() {
    let want = r#"svg:width="0.400in" svg:height="0.400in""#;
    assert!(odt_break(json!({}), None).contains(want));
    for bad in [json!("big"), json!(500), json!(12.5)] {
        assert!(odt_break(json!({"size": bad}), None).contains(want), "{bad}");
    }
}

#[test]
fn odt_ornament_size_comes_from_the_node_then_the_book_default() {
    let sq = |inches: &str| format!(r#"svg:width="{inches}in" svg:height="{inches}in""#);
    assert!(odt_break(json!({"size": 20}), None).contains(&sq("1.300")));
    assert!(odt_break(json!({}), Some(30)).contains(&sq("1.950")), "default applies");
    assert!(odt_break(json!({"size": 20}), Some(30)).contains(&sq("1.300")), "own beats default");
    for bad in [json!("big"), json!(500), json!(12.5)] {
        assert!(odt_break(json!({"size": bad}), Some(30)).contains(&sq("1.950")), "{bad}");
    }
    assert!(odt_break(json!({"size": 60}), Some(30)).contains(&sq("2.667")), "capped at a third of the maximum image height");
}

#[test]
fn odt_glyph_and_fleuron_breaks_ignore_the_size() {
    let f = fx();
    f.add("chapter", Some("1"), "B", doc(vec![
        json!({"type":"sceneBreak","attrs":{"style":"fleuron","size":50}}),
        json!({"type":"sceneBreak","attrs":{"style":"***","size":50}}),
    ]));
    crate::commands::books::update_book_style(&f.c, &f.book_id, &json!({"scene_break":{"style":"fleuron","size":50}})).unwrap();
    let c = content(&f.odt(&bare()));
    assert!(!c.contains("<draw:frame"));
}
