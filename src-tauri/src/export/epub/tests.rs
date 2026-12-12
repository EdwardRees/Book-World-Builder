//! EPUB tests: package structure, escaping, style, matter order, empty input, zip + XML round trip, file export.

use super::*;
use crate::commands::book_styles::{MatterText, StyleSettings};
use crate::commands::chapters::{create_chapter, ensure_default_book, save_chapter_content};
use crate::db::open_in_memory;
use crate::export::{export_epub_bytes, export_epub_to_file, epub_preview, EpubOptions};
use serde_json::json;
use std::io::Read;

const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0];
const ID: &str = "urn:uuid:11111111-2222-3333-4444-555555555555";
const MOD: &str = "2026-01-02T03:04:05Z";

struct Imgs;
impl ImageSource for Imgs {
    fn image(&mut self, id: &str) -> Option<Rc<ImageData>> {
        (id == "img1").then(|| Rc::new(ImageData { bytes: PNG.to_vec(), ext: "png", alt: "A map".into(), width: Some(10), height: Some(10) }))
    }
}

fn text(s: &str) -> Value {
    json!({"type":"text","text":s})
}
fn marked(s: &str, m: &[&str]) -> Value {
    json!({"type":"text","text":s,"marks":m.iter().map(|x| json!({"type":x})).collect::<Vec<_>>()})
}
fn p(n: Vec<Value>) -> Value {
    json!({"type":"paragraph","content":n})
}
fn doc(b: Vec<Value>) -> Value {
    json!({"type":"doc","content":b})
}
fn book(style: Option<StyleSettings>) -> ExportBook {
    ExportBook {
        title: "The Tide".into(),
        subtitle: Some("A Novel".into()),
        author: Some("A. Writer".into()),
        language: "en".into(),
        scene_break_style: "***".into(),
        scene_break_asset: None, scene_break_size: None,
        cover_asset: None,
        para_default: style.as_ref().and_then(|s| s.body.para_defaults.clone()),
        style: Some(style::resolve(&style.unwrap_or_default())),
    }
}
fn ch(kind: &str, label: Option<&str>, title: &str, content: Value) -> ExportChapter {
    ExportChapter { id: title.into(), kind: kind.into(), number_label: label.map(Into::into), title: title.into(), content, notes: Value::Null }
}
fn make(b: &ExportBook, c: &[ExportChapter]) -> Vec<u8> {
    build(b, c, ID, MOD, &mut Imgs).unwrap().bytes
}
fn names(bytes: &[u8]) -> Vec<String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().into_owned()).collect()
}
fn part(bytes: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap_or_else(|_| panic!("missing {name}")).read_to_string(&mut s).unwrap();
    s
}
/// Every start tag name and the attribute pairs of `tag` elements, failing on any XML error.
fn parse(xml: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut r = quick_xml::Reader::from_str(xml);
    let mut out = vec![];
    loop {
        match r.read_event().unwrap_or_else(|e| panic!("bad XML: {e}\n{xml}")) {
            quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e) => {
                let attrs = e.attributes().map(|a| a.unwrap()).map(|a| (a.key.as_ref().to_string(), a.normalized_value(quick_xml::XmlVersion::Implicit1_0).unwrap().into_owned())).collect();
                out.push((e.name().as_ref().to_string(), attrs));
            }
            // Entity references arrive as separate events in quick-xml 0.42: only the five predefined ones and
            // numeric character references are legal in XML without a DTD.
            quick_xml::events::Event::GeneralRef(r) => {
                if r.is_char_ref() {
                    assert!(r.resolve_char_ref().unwrap().is_some(), "bad character reference &{};", &*r);
                } else {
                    assert!(matches!(&*r, "amp" | "lt" | "gt" | "quot" | "apos"), "undefined entity &{};", &*r);
                }
            }
            quick_xml::events::Event::Eof => break,
            _ => {}
        }
    }
    out
}
fn attr(a: &[(String, String)], k: &str) -> Option<String> {
    a.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
}
fn sample() -> Vec<ExportChapter> {
    vec![
        ch("chapter", Some("1"), "The Beginning", doc(vec![p(vec![text("Hello.")]), json!({"type":"sceneBreak","attrs":{"style":"default"}}), p(vec![text("After.")])])),
        ch("chapter", Some("2"), "The Road", doc(vec![p(vec![text("Onward.")])])),
    ]
}

#[test]
fn mimetype_is_first_and_stored_with_no_extra_field() {
    let b = make(&book(None), &sample());
    assert_eq!(names(&b)[0], "mimetype");
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&b)).unwrap();
    assert_eq!(z.by_index(0).unwrap().compression(), zip::CompressionMethod::Stored);
    // Local header: 30 fixed bytes + 8 name bytes, then the content directly (no extra field).
    assert_eq!(&b[0..4], b"PK\x03\x04");
    assert_eq!(&b[38..58], b"application/epub+zip");
    assert_eq!(u16::from_le_bytes([b[28], b[29]]), 0, "extra field length");
    assert_eq!(part(&b, "mimetype"), "application/epub+zip");
}

#[test]
fn container_opf_manifest_spine_and_nav_are_consistent() {
    let b = make(&book(None), &sample());
    let all = names(&b);
    let container = parse(&part(&b, "META-INF/container.xml"));
    let root = container.iter().find(|(n, _)| n == "rootfile").unwrap();
    assert_eq!(attr(&root.1, "full-path").unwrap(), "OEBPS/content.opf");
    let opf_xml = part(&b, "OEBPS/content.opf");
    assert!(opf_xml.contains(&format!("<dc:identifier id=\"bookid\">{ID}</dc:identifier>")));
    assert!(opf_xml.contains("<dc:title id=\"title\">The Tide</dc:title>"));
    assert!(opf_xml.contains("<dc:language>en</dc:language>"));
    assert!(opf_xml.contains("<dc:creator>A. Writer</dc:creator>"));
    assert!(opf_xml.contains(&format!("<meta property=\"dcterms:modified\">{MOD}</meta>")));
    let items = parse(&opf_xml);
    let manifest: Vec<(String, String)> = items.iter().filter(|(n, _)| n == "item").map(|(_, a)| (attr(a, "id").unwrap(), attr(a, "href").unwrap())).collect();
    for (_, href) in &manifest {
        assert!(all.contains(&format!("OEBPS/{href}")), "manifest entry {href} is not in the zip");
    }
    let ids: std::collections::HashSet<_> = manifest.iter().map(|m| &m.0).collect();
    assert_eq!(ids.len(), manifest.len(), "manifest ids are unique");
    // Every content file in the zip is in the manifest.
    for n in all.iter().filter(|n| n.starts_with("OEBPS/") && *n != "OEBPS/content.opf") {
        assert!(manifest.iter().any(|(_, h)| format!("OEBPS/{h}") == *n), "{n} missing from the manifest");
    }
    assert!(items.iter().any(|(n, a)| n == "item" && attr(a, "properties").as_deref() == Some("nav") && attr(a, "href").as_deref() == Some("nav.xhtml")));
    let spine: Vec<String> = items.iter().filter(|(n, _)| n == "itemref").map(|(_, a)| attr(a, "idref").unwrap()).collect();
    assert!(spine.iter().all(|s| ids.contains(s)));
    let spine_files: Vec<&String> = spine.iter().map(|s| &manifest.iter().find(|m| &m.0 == s).unwrap().1).collect();
    assert_eq!(spine_files, ["text/title001.xhtml", "text/chapter002.xhtml", "text/chapter003.xhtml"]);

    // nav and ncx links resolve
    let nav = part(&b, "OEBPS/nav.xhtml");
    let links: Vec<String> = parse(&nav).iter().filter(|(n, _)| n == "a").map(|(_, a)| attr(a, "href").unwrap()).collect();
    assert!(links.len() >= 3);
    for l in &links {
        let file = l.split('#').next().unwrap();
        assert!(all.contains(&format!("OEBPS/{file}")), "nav link {l} does not resolve");
        assert!(spine_files.iter().any(|s| s.as_str() == file), "nav link {l} is not a spine document");
    }
    let toc_links: Vec<&String> = links.iter().filter(|l| l.starts_with("text/")).collect();
    assert_eq!(toc_links.len(), 3, "start-of-book landmark plus two chapters");
    let ncx = part(&b, "OEBPS/toc.ncx");
    let srcs: Vec<String> = parse(&ncx).iter().filter(|(n, _)| n == "content").map(|(_, a)| attr(a, "src").unwrap()).collect();
    assert_eq!(srcs, ["text/chapter002.xhtml", "text/chapter003.xhtml"]);
    assert!(ncx.contains(&format!("content=\"{ID}\"")));
}

#[test]
fn every_part_parses_and_is_declared_xhtml() {
    let mut c = sample();
    c.push(ch("epilogue", None, "Epilogue", doc(vec![p(vec![marked("bold & italic", &["bold", "italic", "underline", "smallCaps", "strike", "code"])])])));
    let b = make(&book(None), &c);
    for n in names(&b) {
        if n.ends_with(".xhtml") || n.ends_with(".opf") || n.ends_with(".ncx") || n.ends_with(".xml") {
            let x = part(&b, &n);
            parse(&x);
            if n.ends_with(".xhtml") {
                assert!(x.contains("xmlns=\"http://www.w3.org/1999/xhtml\"") && x.contains("<title>"), "{n}");
            }
        }
    }
}

#[test]
fn escapes_markup_quotes_dashes_and_unicode() {
    let b = book(None);
    let tricky = "Tom & Jerry <b>\"quoted\"</b> 'single' — dash … 日本語 🌊 ]]> &amp;";
    let mut bk = b.clone();
    bk.title = "Fish & Chips <1> \"x\"".into();
    bk.author = Some("O'Brien & Sons".into());
    let c = vec![ch("chapter", Some("1"), "A < B & \"C\"", doc(vec![p(vec![text(tricky), text("\u{1}ctl")]), json!({"type":"codeBlock","content":[text("if a < b && c { }")]})]))];
    let z = make(&bk, &c);
    let x = part(&z, "OEBPS/text/chapter002.xhtml");
    parse(&x);
    assert!(x.contains("Tom &amp; Jerry &lt;b&gt;&quot;quoted&quot;&lt;/b&gt; &apos;single&apos; — dash … 日本語 🌊 ]]&gt; &amp;amp;"), "{x}");
    assert!(!x.contains('\u{1}'));
    assert!(x.contains("A &lt; B &amp; &quot;C&quot;"));
    assert!(x.contains("if a &lt; b &amp;&amp; c { }"));
    let opf = part(&z, "OEBPS/content.opf");
    parse(&opf);
    assert!(opf.contains("Fish &amp; Chips &lt;1&gt; &quot;x&quot;") && opf.contains("O&apos;Brien &amp; Sons"));
    parse(&part(&z, "OEBPS/nav.xhtml"));
    parse(&part(&z, "OEBPS/toc.ncx"));
}

#[test]
fn marks_lists_quotes_headings_and_line_breaks_render() {
    let c = vec![ch("chapter", Some("1"), "T", doc(vec![
        p(vec![marked("b", &["bold"]), marked("i", &["italic"]), marked("u", &["underline"]), marked("s", &["smallCaps"]), marked("x", &["strike"]), marked("c", &["code"])]),
        p(vec![text("one"), json!({"type":"hardBreak"}), text("two\nthree")]),
        json!({"type":"heading","attrs":{"level":2},"content":[text("Sec")]}),
        json!({"type":"heading","attrs":{"level":3},"content":[text("Sub")]}),
        json!({"type":"blockquote","content":[p(vec![text("quoted")])]}),
        json!({"type":"bulletList","content":[{"type":"listItem","content":[p(vec![text("a")]),{"type":"bulletList","content":[{"type":"listItem","content":[p(vec![text("nested")])]}]}]}]}),
        json!({"type":"orderedList","attrs":{"start":3},"content":[{"type":"listItem","content":[p(vec![text("three")])]}]}),
        p(vec![]),
    ]))];
    let z = make(&book(None), &c);
    let x = part(&z, "OEBPS/text/chapter002.xhtml");
    parse(&x);
    for needle in ["<strong>b</strong>", "<em>i</em>", "<span class=\"u\">u</span>", "<span class=\"sc\">s</span>", "<s>x</s>", "<code>c</code>", "one<br/>two<br/>three", "<h2>Sec</h2>", "<h3>Sub</h3>", "<blockquote><p>quoted</p></blockquote>", "<ul><li><p>a</p><ul><li><p>nested</p></li></ul></li></ul>", "<ol start=\"3\">"] {
        assert!(x.contains(needle), "missing {needle} in {x}");
    }
    assert!(!x.contains("<p></p>"), "empty paragraphs are dropped");
}

#[test]
fn letters_and_text_threads_get_classes() {
    let msg = |side: &str, who: &str, body: &str| json!({"type":"textMessage","attrs":{"side":side},"content":[{"type":"textSender","content":[text(who)]},{"type":"textBody","content":[text(body)]}]});
    let c = vec![ch("chapter", Some("1"), "T", doc(vec![
        json!({"type":"letter","content":[p(vec![text("Dear Mara,")]), p(vec![text("Yours.")])]}),
        json!({"type":"textThread","content":[msg("left", "Mara & Co", "On my way"), msg("right", "Jonas", "Ok <3"), msg("left", "", "")]}),
    ]))];
    let x = part(&make(&book(None), &c), "OEBPS/text/chapter002.xhtml");
    parse(&x);
    assert!(x.contains("<div class=\"letter\"><p>Dear Mara,</p><p>Yours.</p></div>"));
    assert!(x.contains("<p class=\"msg msg-left\"><span class=\"sender\">Mara &amp; Co</span> On my way</p>"));
    assert!(x.contains("<p class=\"msg msg-right\"><span class=\"sender\">Jonas</span> Ok &lt;3</p>"));
    assert_eq!(x.matches("class=\"msg ").count(), 2, "an empty message is skipped");
    let css = part(&make(&book(None), &c), "OEBPS/styles/style.css");
    for sel in ["div.letter", "div.thread", "p.msg-right", "span.sender"] {
        assert!(css.contains(sel), "{sel}");
    }
}

#[test]
fn images_are_packaged_with_alt_text_and_missing_ones_are_flagged() {
    let c = vec![ch("chapter", Some("1"), "T", doc(vec![
        json!({"type":"image","attrs":{"assetId":"img1","alt":"","caption":"Fig & 1"}}),
        json!({"type":"image","attrs":{"assetId":"gone","alt":"Lost"}}),
        json!({"type":"sceneBreak","attrs":{"style":"asset","assetId":"img1"}}),
    ]))];
    let r = build(&book(None), &c, ID, MOD, &mut Imgs).unwrap();
    let x = part(&r.bytes, "OEBPS/text/chapter002.xhtml");
    parse(&x);
    assert!(x.contains("<figure class=\"image\"><img src=\"../images/image1.png\" alt=\"A map\"/><figcaption>Fig &amp; 1</figcaption></figure>"));
    assert!(x.contains("[Image unavailable: Lost]"));
    assert!(x.contains("class=\"ornament\" src=\"../images/image1.png\""));
    assert_eq!(names(&r.bytes).iter().filter(|n| n.starts_with("OEBPS/images/")).count(), 1, "one file per asset");
    assert!(part(&r.bytes, "OEBPS/content.opf").contains("href=\"images/image1.png\" media-type=\"image/png\""));
    assert!(r.warnings.iter().any(|w| w.contains("could not be read")));
}

#[test]
fn style_font_paragraph_style_and_scene_break_glyph_are_honoured() {
    let mut s = StyleSettings::default();
    s.body.font_family = "Garamond".into();
    s.body.line_height = 1.6;
    s.body.paragraph_style = "indent".into();
    s.scene_break_glyph = "~ ~ ~".into();
    let z = make(&book(Some(s.clone())), &sample());
    let css = part(&z, "OEBPS/styles/style.css");
    assert!(css.contains("font-family: Garamond, 'EB Garamond', 'Times New Roman', serif;"), "{css}");
    assert!(css.contains("line-height: 1.6;"));
    assert!(css.contains("p { margin: 0 0 0em; text-indent: 1.5em; }"));
    assert!(css.contains("p.break + p"), "no indent after a break");
    assert!(!css.contains("mm") && !css.contains("pt;"), "em units only");
    assert!(part(&z, "OEBPS/text/chapter002.xhtml").contains("<p class=\"break\">~ ~ ~</p>"));

    s.body.paragraph_style = "spaced".into();
    let css = part(&make(&book(Some(s)), &sample()), "OEBPS/styles/style.css");
    assert!(css.contains("p { margin: 0 0 0.8em; text-indent: 0em; }"), "{css}");
    assert!(!css.contains("p.break + p"));
    // default glyph, and a fleuron chosen per break
    let c = vec![ch("chapter", Some("1"), "T", doc(vec![json!({"type":"sceneBreak","attrs":{"style":"fleuron"}}), json!({"type":"horizontalRule"})]))];
    let mut bk = book(None);
    bk.style.as_mut().unwrap().scene_break_glyph = String::new();
    let x = part(&make(&bk, &c), "OEBPS/text/chapter002.xhtml");
    assert!(x.contains("<p class=\"break\">❦</p>") && x.contains("<p class=\"break\">* * *</p>"), "{x}");
}

#[test]
fn hostile_font_names_never_reach_the_css() {
    // The resolver only knows whitelisted fonts; anything else falls back to serif.
    let mut s = StyleSettings::default();
    s.body.font_family = "x; } body { background: url(http://evil)".into();
    let css = part(&make(&book(Some(s)), &sample()), "OEBPS/styles/style.css");
    assert!(css.contains("font-family: serif;") && !css.contains("evil"));
}

#[test]
fn chapter_heading_format_follows_the_style() {
    let mut s = StyleSettings::default();
    s.chapter.number_format = "roman".into();
    s.chapter.show_title = false;
    let z = make(&book(Some(s)), &sample());
    let x = part(&z, "OEBPS/text/chapter002.xhtml");
    assert!(x.contains("<h1>Chapter I</h1>"), "{x}");
    assert!(part(&z, "OEBPS/nav.xhtml").contains(">Chapter II</a>"));
    let x = part(&make(&book(None), &sample()), "OEBPS/text/chapter002.xhtml");
    assert!(x.contains("<h1>Chapter 1. The Beginning</h1>"), "{x}");
}

#[test]
fn title_page_and_matter_follow_the_fixed_order() {
    let on = |t: &str| MatterText { include: true, text: t.into() };
    let mut s = StyleSettings::default();
    s.matter.title_page = true;
    s.matter.epigraph = on("An epigraph");
    s.matter.copyright = on("(c) 2026\nAll rights");
    s.matter.dedication = on("For Mira");
    s.matter.about_author = on("Writes & reads.");
    s.matter.acknowledgements = on("Thanks");
    let z = make(&book(Some(s)), &sample());
    let opf = part(&z, "OEBPS/content.opf");
    let spine: Vec<String> = parse(&opf).iter().filter(|(n, _)| n == "itemref").map(|(_, a)| attr(a, "idref").unwrap()).collect();
    assert_eq!(spine, ["title001", "front002", "front003", "front004", "chapter005", "chapter006", "back007", "back008"]);
    let bodies: Vec<String> = ["title001", "front002", "front003", "front004", "back007", "back008"].iter().map(|i| part(&z, &format!("OEBPS/text/{i}.xhtml"))).collect();
    assert!(bodies[0].contains("class=\"book-title\">The Tide<") && bodies[0].contains("A Novel") && bodies[0].contains("A. Writer"));
    assert!(bodies[1].contains("epub:type=\"copyright-page\"") && bodies[1].contains("(c) 2026<br/>All rights"));
    assert!(bodies[2].contains("epub:type=\"dedication\"") && bodies[3].contains("epub:type=\"epigraph\""));
    assert!(bodies[4].contains("<h1 class=\"matter-title\">Acknowledgements</h1>"));
    assert!(bodies[5].contains("About the Author") && bodies[5].contains("Writes &amp; reads."));
    let nav_links: Vec<String> = parse(&part(&z, "OEBPS/nav.xhtml")).iter().filter(|(n, _)| n == "a").map(|(_, a)| attr(a, "href").unwrap()).collect();
    assert!(nav_links.contains(&"text/back007.xhtml".to_string()) && !nav_links.contains(&"text/front002.xhtml".to_string()));
    for b in &bodies {
        assert!(b.contains("<title>"));
    }
    // title page off, no matter
    let mut s = StyleSettings::default();
    s.matter.title_page = false;
    let z = make(&book(Some(s)), &sample());
    assert!(!names(&z).iter().any(|n| n.contains("title001")));
}

#[test]
fn empty_book_and_empty_chapter_still_produce_a_valid_package() {
    let mut s = StyleSettings::default();
    s.matter.title_page = false;
    let z = make(&book(Some(s)), &[]);
    let nav = part(&z, "OEBPS/nav.xhtml");
    parse(&nav);
    assert!(nav.contains("<ol><li>"), "toc list is never empty");
    assert!(!nav.contains("landmarks"), "no landmarks nav without a chapter (its list may not be empty)");
    let spine = parse(&part(&z, "OEBPS/content.opf")).iter().filter(|(n, _)| n == "itemref").count();
    assert_eq!(spine, 1);
    parse(&part(&z, "OEBPS/toc.ncx"));

    let mut untitled = book(None);
    untitled.title = "  ".into();
    let z = make(&untitled, &[]);
    assert!(part(&z, "OEBPS/content.opf").contains("<dc:title id=\"title\">Untitled</dc:title>"));
    assert!(part(&z, "OEBPS/nav.xhtml").contains("<title>Untitled</title>"));
    assert!(part(&z, "OEBPS/toc.ncx").contains("<text>Untitled</text>"));
    let z = make(&book(None), &[ch("chapter", None, "", Value::Null)]);
    let x = part(&z, "OEBPS/text/chapter002.xhtml");
    parse(&x);
    assert!(x.contains("<h1>Chapter</h1>"));
    let z = make(&book(None), &[ch("chapter", Some("1"), "Empty", doc(vec![]))]);
    parse(&part(&z, "OEBPS/text/chapter002.xhtml"));
}

#[test]
fn language_and_identifier_are_sanitised() {
    assert_eq!(language("en-GB"), "en-GB");
    assert_eq!(language(" fr "), "fr");
    assert_eq!(language("en\"><x"), "en");
    assert_eq!(language(""), "en");
    let a = identifier_for("0192f0a0-7b3c-7000-8000-000000000001");
    assert_eq!(a, "urn:uuid:0192f0a0-7b3c-7000-8000-000000000001");
    let h = identifier_for("not-a-uuid");
    assert!(h.starts_with("urn:uuid:") && h.len() == 9 + 36);
    assert_eq!(h, identifier_for("not-a-uuid"), "stable");
    let mut bk = book(None);
    bk.language = "x\"y".into();
    let z = make(&bk, &sample());
    assert!(part(&z, "OEBPS/content.opf").contains("<dc:language>en</dc:language>"));
}

#[test]
fn preview_shares_pages_and_css_and_inlines_images() {
    let c = vec![ch("chapter", Some("1"), "T", doc(vec![json!({"type":"image","attrs":{"assetId":"img1","alt":"m"}})]))];
    let pv = preview(&book(None), &c, &mut Imgs).unwrap();
    assert_eq!(pv.pages.len(), 2);
    assert_eq!(pv.pages[0].kind, PageKind::Title);
    assert!(pv.pages[1].html.contains("src=\"data:image/png;base64,"));
    assert!(!pv.pages[1].html.contains("../images/"));
    let z = make(&book(None), &c);
    assert_eq!(pv.css, part(&z, "OEBPS/styles/style.css"));
}

// ---- database-backed: export command pipeline and path handling

struct Tmp(std::path::PathBuf);
impl Tmp {
    fn new() -> Tmp {
        let p = std::env::temp_dir().join(format!("wf-epub-test-{}", crate::db::new_id()));
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn exports_a_real_book_to_a_file_and_reads_back() {
    let c = open_in_memory().unwrap();
    let b = ensure_default_book(&c).unwrap();
    let ch1 = create_chapter(&c, &b.book_id, "chapter", Some("1".into()), "First & Last", None).unwrap();
    save_chapter_content(&c, &ch1.id, &doc(vec![p(vec![text("Hi <there>.")])]).to_string(), 2).unwrap();
    let t = Tmp::new();
    let dest = t.0.join("book.epub");
    let r = export_epub_to_file(&c, &t.0, &b.book_id, &dest, &EpubOptions::default()).unwrap();
    assert!(r.saved && r.bytes > 0);
    let bytes = std::fs::read(&dest).unwrap();
    assert_eq!(names(&bytes)[0], "mimetype");
    assert!(part(&bytes, "OEBPS/content.opf").contains(&identifier_for(&b.book_id)));
    let all = names(&bytes).join(" ");
    assert!(all.contains("OEBPS/text/chapter"));
    let hit = names(&bytes).into_iter().filter(|n| n.starts_with("OEBPS/text/chapter")).any(|n| part(&bytes, &n).contains("Hi &lt;there&gt;."));
    assert!(hit);
    // a chosen subset
    let only = export_epub_bytes(&c, &t.0, &b.book_id, &EpubOptions { chapter_ids: Some(vec![ch1.id.clone()]), allow_missing_alt: false }).unwrap();
    assert_eq!(names(&only.bytes).iter().filter(|n| n.starts_with("OEBPS/text/chapter")).count(), 1);
    assert!(export_epub_bytes(&c, &t.0, &b.book_id, &EpubOptions { chapter_ids: Some(vec!["nope".into()]), allow_missing_alt: false }).is_err());
    let pv = epub_preview(&c, &t.0, &b.book_id, None).unwrap();
    assert!(pv.pages.iter().any(|p| p.html.contains("Hi &lt;there&gt;.")));
}

// ---- cover image

fn with_cover(id: &str) -> ExportBook {
    ExportBook { cover_asset: Some(id.into()), ..book(None) }
}

#[test]
fn a_cover_adds_a_cover_page_a_cover_image_item_and_the_cover_meta_without_breaking_the_package() {
    let b = make(&with_cover("img1"), &sample());
    let all = names(&b);
    assert_eq!(all[0], "mimetype", "mimetype is still first");
    assert_eq!(part(&b, "mimetype"), "application/epub+zip");
    for n in &all {
        if n.ends_with(".xhtml") || n.ends_with(".opf") || n.ends_with(".ncx") || n.ends_with(".xml") {
            parse(&part(&b, n)); // every part is well-formed
        }
    }
    let opf_xml = part(&b, "OEBPS/content.opf");
    let items = parse(&opf_xml);
    let manifest: Vec<(String, String, Vec<(String, String)>)> =
        items.iter().filter(|(n, _)| n == "item").map(|(_, a)| (attr(a, "id").unwrap(), attr(a, "href").unwrap(), a.clone())).collect();
    for (_, href, _) in &manifest {
        assert!(all.contains(&format!("OEBPS/{href}")), "manifest entry {href} is not in the zip");
    }
    let ids: std::collections::HashSet<_> = manifest.iter().map(|m| &m.0).collect();
    assert_eq!(ids.len(), manifest.len(), "manifest ids are unique");
    for n in all.iter().filter(|n| n.starts_with("OEBPS/") && *n != "OEBPS/content.opf") {
        assert!(manifest.iter().any(|(_, h, _)| format!("OEBPS/{h}") == *n), "{n} missing from the manifest");
    }
    // exactly one cover-image item, and the legacy meta points at its id
    let covers: Vec<_> = manifest.iter().filter(|(_, _, a)| attr(a, "properties").as_deref() == Some("cover-image")).collect();
    assert_eq!(covers.len(), 1);
    assert_eq!(covers[0].1, "images/image1.png");
    assert!(attr(&covers[0].2, "media-type").as_deref() == Some("image/png"));
    let meta = items.iter().find(|(n, a)| n == "meta" && attr(a, "name").as_deref() == Some("cover")).expect("cover meta");
    assert_eq!(attr(&meta.1, "content").unwrap(), covers[0].0);
    // the cover page is the first spine item, then the title page and chapters
    let spine: Vec<String> = items.iter().filter(|(n, _)| n == "itemref").map(|(_, a)| attr(a, "idref").unwrap()).collect();
    assert!(spine.iter().all(|s| ids.contains(s)));
    let spine_files: Vec<&String> = spine.iter().map(|s| &manifest.iter().find(|m| &m.0 == s).unwrap().1).collect();
    assert_eq!(spine_files, ["text/cover.xhtml", "text/title001.xhtml", "text/chapter002.xhtml", "text/chapter003.xhtml"]);
    let page = part(&b, "OEBPS/text/cover.xhtml");
    assert!(page.contains("epub:type=\"cover\"") && page.contains("<img src=\"../images/image1.png\" alt=\"A map\"/>"), "{page}");
    // the cover is not a contents entry; nav and landmarks only point at spine documents
    let nav = part(&b, "OEBPS/nav.xhtml");
    parse(&nav);
    assert!(nav.contains("epub:type=\"cover\" href=\"text/cover.xhtml\""));
    let ncx = part(&b, "OEBPS/toc.ncx");
    assert!(!ncx.contains("cover.xhtml"));
    for l in parse(&nav).iter().filter(|(n, _)| n == "a").map(|(_, a)| attr(a, "href").unwrap()) {
        assert!(spine_files.iter().any(|s| s.as_str() == l.split('#').next().unwrap()), "nav link {l} is not a spine document");
    }
    assert!(part(&b, "OEBPS/styles/style.css").contains("section.cover"));
}

#[test]
fn a_book_without_a_cover_has_no_cover_parts() {
    let b = make(&book(None), &sample());
    let opf_xml = part(&b, "OEBPS/content.opf");
    assert!(!opf_xml.contains("cover-image") && !opf_xml.contains("name=\"cover\"") && !opf_xml.contains("cover.xhtml"));
    assert!(!names(&b).iter().any(|n| n.contains("cover")));
}

#[test]
fn the_cover_image_is_packaged_once_even_when_a_chapter_uses_the_same_asset() {
    let c = vec![ch("chapter", Some("1"), "T", doc(vec![json!({"type":"image","attrs":{"assetId":"img1","alt":"A map"}})]))];
    let r = build(&with_cover("img1"), &c, ID, MOD, &mut Imgs).unwrap();
    assert_eq!(names(&r.bytes).iter().filter(|n| n.starts_with("OEBPS/images/")).count(), 1);
    let opf_xml = part(&r.bytes, "OEBPS/content.opf");
    assert_eq!(opf_xml.matches("href=\"images/image1.png\"").count(), 1);
    assert_eq!(opf_xml.matches("cover-image").count(), 1);
    parse(&opf_xml);
}

#[test]
fn a_cover_without_alt_text_gets_a_title_based_description_and_a_warning() {
    struct NoAlt;
    impl ImageSource for NoAlt {
        fn image(&mut self, _: &str) -> Option<Rc<ImageData>> {
            Some(Rc::new(ImageData { bytes: PNG.to_vec(), ext: "png", alt: "  ".into(), width: None, height: None }))
        }
    }
    let r = build(&with_cover("x"), &sample(), ID, MOD, &mut NoAlt).unwrap();
    let page = part(&r.bytes, "OEBPS/text/cover.xhtml");
    assert!(page.contains("alt=\"Cover of The Tide\""), "{page}");
    assert!(r.warnings.iter().any(|w| w.contains("cover image has no alt text")));
}

#[test]
fn an_unreadable_cover_is_left_out_with_a_warning() {
    let r = build(&with_cover("missing"), &sample(), ID, MOD, &mut Imgs).unwrap();
    assert!(r.warnings.iter().any(|w| w.contains("cover image could not be read")));
    let opf_xml = part(&r.bytes, "OEBPS/content.opf");
    assert!(!opf_xml.contains("cover-image") && !opf_xml.contains("name=\"cover\""));
    assert!(!names(&r.bytes).iter().any(|n| n.contains("cover.xhtml")));
}

#[test]
fn the_preview_starts_with_the_cover_and_inlines_it() {
    let pv = preview(&with_cover("img1"), &sample(), &mut Imgs).unwrap();
    assert_eq!(pv.pages[0].kind, PageKind::Cover);
    assert!(pv.pages[0].html.contains("src=\"data:image/png;base64,") && !pv.pages[0].html.contains("../images/"));
    assert_eq!(pv.pages[1].kind, PageKind::Title);
}

#[test]
fn a_cover_set_in_the_database_reaches_the_exported_file_and_deleting_it_removes_the_cover() {
    let c = open_in_memory().unwrap();
    let b = ensure_default_book(&c).unwrap();
    create_chapter(&c, &b.book_id, "chapter", Some("1".into()), "One", None).unwrap();
    let t = Tmp::new();
    std::fs::create_dir_all(t.0.join("assets")).unwrap();
    std::fs::write(t.0.join("assets/cov.png"), PNG).unwrap();
    c.execute(
        "INSERT INTO assets (id, world_id, rel_path, file_name, mime_type, byte_size, sha256, alt_text, created_at) VALUES ('cov',?1,'assets/cov.png','cov.png','image/png',12,'h','A tall ship','t')",
        [&b.world_id],
    )
    .unwrap();
    crate::commands::books::set_book_cover(&c, &b.book_id, Some("cov"), None).unwrap();
    let out = export_epub_bytes(&c, &t.0, &b.book_id, &EpubOptions::default()).unwrap();
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    assert!(part(&out.bytes, "OEBPS/text/cover.xhtml").contains("alt=\"A tall ship\""));
    assert!(part(&out.bytes, "OEBPS/content.opf").contains("properties=\"cover-image\""));
    assert!(epub_preview(&c, &t.0, &b.book_id, None).unwrap().pages[0].kind == PageKind::Cover);
    // print has no cover page
    let doc = crate::export::print_document(&c, &t.0, &b.book_id, &crate::export::print::PrintOptions::default()).unwrap();
    assert!(!doc.html.contains("pb-cover") && !doc.html.contains("A tall ship"));
    // forced asset delete clears the cover; the next export has none
    crate::commands::assets::delete_asset(&c, &t.0, "cov", true).unwrap();
    let after = export_epub_bytes(&c, &t.0, &b.book_id, &EpubOptions::default()).unwrap();
    assert!(!part(&after.bytes, "OEBPS/content.opf").contains("cover-image"));
}

#[test]
fn destination_path_is_validated() {
    let c = open_in_memory().unwrap();
    let b = ensure_default_book(&c).unwrap();
    create_chapter(&c, &b.book_id, "chapter", Some("1".into()), "One", None).unwrap();
    let t = Tmp::new();
    let o = EpubOptions::default();
    let try_ = |d: std::path::PathBuf| export_epub_to_file(&c, &t.0, &b.book_id, &d, &o);
    assert!(try_("relative.epub".into()).is_err());
    assert!(try_(t.0.join("..").join("x.epub")).is_err());
    assert!(try_(t.0.join("book.docx")).is_err());
    assert!(try_(t.0.join(".epub")).is_err());
    assert!(try_(t.0.join("missing-dir").join("b.epub")).is_err());
    std::fs::create_dir(t.0.join("dir.epub")).unwrap();
    assert!(try_(t.0.join("dir.epub")).is_err(), "a folder is not a file");
    assert_eq!(std::fs::read_dir(&t.0).unwrap().count(), 1, "nothing was written");
    assert!(try_(t.0.join("ok.EPUB")).unwrap().saved);
}

#[test]
#[should_panic(expected = "undefined entity")]
fn the_xml_check_rejects_html_entities() {
    parse("<a>x&nbsp;y</a>");
}

#[test]
#[should_panic]
fn the_xml_check_rejects_a_bare_ampersand() {
    parse("<a>Tom & Jerry</a>");
}

fn fmt_p(t: &str, attrs: Value) -> Value {
    json!({"type":"paragraph","attrs":attrs,"content":[text(t)]})
}

#[test]
fn paragraph_formats_become_inline_css() {
    let c = vec![ch("chapter", Some("1"), "T", doc(vec![
        json!({"type":"heading","attrs":{"level":2},"content":[text("Sec")]}),
        fmt_p("Justified.", json!({"indentFirst":36,"spaceAfter":12,"lineHeight":1.5,"align":"justify"})),
        fmt_p("Hanging.", json!({"indentFirst":-18,"indentLeft":36,"indentRight":9.5,"spaceBefore":6})),
        fmt_p("Nulls.", json!({"indentFirst":null,"align":"middle","lineHeight":"2","spaceAfter":"1;color:red"})),
        json!({"type":"heading","attrs":{"level":3,"align":"right","indentFirst":null},"content":[text("Sub")]}),
        json!({"type":"blockquote","content":[fmt_p("Quoted.", json!({"align":"center"}))]}),
    ]))];
    let x = part(&make(&book(None), &c), "OEBPS/text/chapter002.xhtml");
    parse(&x);
    for needle in [
        "<h2>Sec</h2><p style=\"text-indent: 36pt; margin-bottom: 12pt; line-height: 1.5; text-align: justify\">Justified.</p>",
        "<p style=\"text-indent: -18pt; margin-left: 36pt; margin-right: 9.5pt; margin-top: 6pt\">Hanging.</p>",
        "<p>Nulls.</p>",
        "<h3 style=\"text-align: right\">Sub</h3>",
        "<blockquote><p style=\"text-align: center\">Quoted.</p></blockquote>",
    ] {
        assert!(x.contains(needle), "missing {needle} in {x}");
    }
}

#[test]
fn book_default_applies_inline_to_unset_top_level_body_paragraphs_only() {
    let mut st = StyleSettings::default();
    st.body.para_defaults = Some(crate::import::ParaFormat { indent_first: Some(18.0), align: Some("justify".into()), ..Default::default() });
    let c = vec![ch("chapter", Some("1"), "T", doc(vec![
        p(vec![text("Plain.")]),
        fmt_p("Flush.", json!({"indentFirst":0})),
        json!({"type":"heading","attrs":{"level":2},"content":[text("Sec")]}),
        json!({"type":"blockquote","content":[p(vec![text("Quoted.")])]}),
        json!({"type":"bulletList","content":[{"type":"listItem","content":[p(vec![text("Item.")])]}]}),
        json!({"type":"letter","content":[p(vec![text("Dear.")])]}),
    ]))];
    let x = part(&make(&book(Some(st)), &c), "OEBPS/text/chapter002.xhtml");
    for needle in [
        "<p style=\"text-indent: 18pt; text-align: justify\">Plain.</p>",
        "<p style=\"text-indent: 0pt; text-align: justify\">Flush.</p>",
        "<h2>Sec</h2>",
        "<blockquote><p>Quoted.</p></blockquote>",
        "<li><p>Item.</p></li>",
        "<div class=\"letter\"><p>Dear.</p></div>",
    ] {
        assert!(x.contains(needle), "missing {needle} in {x}");
    }
}

fn epub_break(node: Value, default_size: Option<u32>) -> String {
    let mut attrs = json!({"style":"asset","assetId":"img1"});
    for (k, v) in node.as_object().unwrap() {
        attrs[k] = v.clone();
    }
    let c = vec![ch("chapter", Some("1"), "T", doc(vec![json!({"type":"sceneBreak","attrs":attrs})]))];
    let mut b = book(None);
    b.scene_break_size = default_size;
    part(&make(&b, &c), "OEBPS/text/chapter002.xhtml")
}

#[test]
fn epub_ornament_without_a_size_is_unchanged() {
    let want = "<p class=\"break\"><img class=\"ornament\" src=\"../images/image1.png\" alt=\"A map\"/></p>";
    assert!(epub_break(json!({}), None).contains(want));
    for bad in [json!("big"), json!(500), json!(12.5)] {
        assert!(epub_break(json!({"size": bad}), None).contains(want), "{bad}");
    }
    assert!(part(&make(&book(None), &[]), "OEBPS/styles/style.css").contains("img.ornament { max-height: 2.5em; }\n"));
}

#[test]
fn epub_ornament_size_is_a_percent_width_with_a_proportional_height_cap() {
    // the fixture picture is square, so the cap (a third of the screen height) is 33.3vh wide; an em rule comes first
    // for readers without vh
    let st = |w: u32| format!("style=\"width:{w}%;max-width:12.0em;max-width:33.3vh;max-height:none\"");
    assert!(epub_break(json!({"size": 20}), None).contains(&st(20)));
    assert!(epub_break(json!({}), Some(30)).contains(&st(30)), "default applies");
    assert!(epub_break(json!({"size": 60}), Some(30)).contains(&st(60)), "own beats default");
    for bad in [json!("big"), json!(500), json!(12.5)] {
        assert!(epub_break(json!({"size": bad}), Some(30)).contains(&st(30)), "{bad}");
    }
}

#[test]
fn epub_glyph_and_fleuron_breaks_ignore_the_size() {
    let c = vec![ch("chapter", Some("1"), "T", doc(vec![json!({"type":"sceneBreak","attrs":{"style":"fleuron","size":50}})]))];
    let mut b = book(None);
    b.scene_break_size = Some(50);
    let x = part(&make(&b, &c), "OEBPS/text/chapter002.xhtml");
    assert!(x.contains("<p class=\"break\">") && !x.contains("<img") && !x.contains("width:"));
}
