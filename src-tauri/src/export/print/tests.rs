//! Print document tests: page geometry from the style, mirrored margins, chapter breaks, matter order, table of
//! contents, escaping, empty book, images, and the command-level function against an in-memory database.

use super::*;
use crate::commands::book_styles::{MatterText, StyleSettings};
use crate::commands::chapters::{create_chapter, ensure_default_book, save_chapter_content};
use crate::db::open_in_memory;
use crate::export::{print_document, style, ImageData};
use serde_json::{json, Value};
use std::rc::Rc;

const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0];

struct Imgs;
impl ImageSource for Imgs {
    fn image(&mut self, id: &str) -> Option<Rc<ImageData>> {
        (id == "img1").then(|| Rc::new(ImageData { bytes: PNG.to_vec(), ext: "png", alt: "A map".into(), width: Some(10), height: Some(10) }))
    }
}

fn text(s: &str) -> Value {
    json!({"type":"text","text":s})
}
fn p(s: &str) -> Value {
    json!({"type":"paragraph","content":[text(s)]})
}
fn doc(b: Vec<Value>) -> Value {
    json!({"type":"doc","content":b})
}
fn book(st: StyleSettings) -> ExportBook {
    ExportBook {
        title: "The Tide".into(),
        subtitle: Some("A Novel".into()),
        author: Some("A. Writer".into()),
        language: "en".into(),
        scene_break_style: "***".into(),
        scene_break_asset: None, scene_break_size: None,
        cover_asset: None,
        para_default: st.body.para_defaults.clone(),
        style: Some(style::resolve(&st)),
    }
}
fn ch(title: &str, content: Value) -> ExportChapter {
    ExportChapter { id: title.into(), kind: "chapter".into(), number_label: None, title: title.into(), content, notes: Value::Null }
}
fn two() -> Vec<ExportChapter> {
    vec![ch("One", doc(vec![p("Hello.")])), ch("Two", doc(vec![p("Onward.")]))]
}
fn make(st: StyleSettings, c: &[ExportChapter], o: &PrintOptions) -> PrintDocument {
    build(&book(st), c, o, &mut Imgs).unwrap()
}
fn matter(text: &str) -> MatterText {
    MatterText { include: true, text: text.into() }
}
fn pos(html: &str, needle: &str) -> usize {
    html.find(needle).unwrap_or_else(|| panic!("missing {needle}"))
}

#[test]
fn page_size_and_mirrored_margins_come_from_the_style() {
    let mut st = StyleSettings::default();
    st.trim.width_mm = 127.0;
    st.trim.height_mm = 203.5;
    st.margins.inner_mm = 20.0;
    st.margins.outer_mm = 14.0;
    st.margins.top_mm = 18.0;
    st.margins.bottom_mm = 22.5;
    let d = make(st, &two(), &PrintOptions::default());
    assert!(d.html.contains("@page { size: 127mm 203.5mm; margin: 18mm 14mm 22.5mm 20mm; }"), "{}", d.html);
    assert!(d.html.contains("@page :left { margin-left: 14mm; margin-right: 20mm; }"));
    assert!(d.html.contains("@page :right { margin-left: 20mm; margin-right: 14mm; }"));
    assert_eq!((d.page_w_mm, d.page_h_mm, d.margin_inner_mm, d.margin_outer_mm), (127.0, 203.5, 20.0, 14.0));
    assert_eq!((d.margin_top_mm, d.margin_bottom_mm), (18.0, 22.5));
}

#[test]
fn font_size_and_family_follow_the_style_and_page_css_is_pure() {
    let mut st = StyleSettings::default();
    st.body.font_size_pt = 10.5;
    let rs = style::resolve(&st);
    let css = stylesheet(&rs, true);
    assert!(css.contains("html { font-size: 10.5pt; }"));
    assert!(css.contains(&format!("font-family: {}", rs.font_css)));
    assert_eq!(page_css(&rs, false), page_css(&rs, false));
}

#[test]
fn chapters_start_on_a_right_hand_page_only_when_the_style_says_so() {
    let mut st = StyleSettings::default();
    st.chapter.new_page = true;
    let on = make(st.clone(), &two(), &PrintOptions::default());
    assert!(on.html.contains("div.pb-chapter { break-before: page; break-before: right; }"));
    st.chapter.new_page = false;
    let off = make(st, &two(), &PrintOptions::default());
    assert!(!off.html.contains("div.pb-chapter {"));
    // Each chapter is still its own wrapper with an id.
    assert_eq!(off.html.matches("class=\"pb pb-chapter\"").count(), 2);
}

#[test]
fn page_numbers_are_margin_boxes_and_optional() {
    let with = make(StyleSettings::default(), &two(), &PrintOptions::default());
    assert!(with.html.contains("@bottom-right { content: counter(page);"));
    assert!(with.html.contains("@bottom-left { content: counter(page);"));
    let without = make(StyleSettings::default(), &two(), &PrintOptions { page_numbers: false, ..Default::default() });
    assert!(!without.html.contains("counter(page)"));
    assert!(!without.html.contains("@bottom"));
}

#[test]
fn matter_comes_in_order_around_the_chapters() {
    let mut st = StyleSettings::default();
    st.matter.title_page = true;
    st.matter.copyright = matter("(c) 2026");
    st.matter.dedication = matter("For you");
    st.matter.epigraph = matter("A line");
    st.matter.acknowledgements = matter("Thanks");
    st.matter.about_author = matter("Born somewhere");
    let h = make(st, &two(), &PrintOptions::default()).html;
    let order = ["pb pb-title", "pb pb-copyright", "pb pb-dedication", "pb pb-epigraph", "id=\"toc\"", "class=\"pb pb-chapter\"", "class=\"pb pb-back\"", "<h1 class=\"matter-title\">About the Author"];
    let at: Vec<usize> = order.iter().map(|n| pos(&h, n)).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}");
    assert!(h.contains("div.pb-copyright, div.pb-back { break-before: page; }"));
}

#[test]
fn toc_lists_titles_with_links_and_no_page_numbers() {
    let mut st = StyleSettings::default();
    st.matter.acknowledgements = matter("Thanks");
    let d = make(st, &two(), &PrintOptions::default());
    let h = &d.html;
    assert!(h.contains("<h1>Contents</h1>"));
    assert!(h.contains("<li><a href=\"#chapter002\">One</a></li>"));
    assert!(h.contains("<li><a href=\"#chapter003\">Two</a></li>"));
    assert!(h.contains("<a href=\"#back004\">Acknowledgements</a>"));
    assert!(h.contains("id=\"chapter002\""));
    assert!(!h.contains("target-counter"), "page numbers in the TOC would be faked");
    let off = make(StyleSettings::default(), &two(), &PrintOptions { toc: false, ..Default::default() });
    assert!(!off.html.contains("Contents"));
}

#[test]
fn text_and_titles_are_escaped_and_the_document_is_locked_down() {
    let mut b = book(StyleSettings::default());
    b.title = "A <b>&\"book\"".into();
    let c = vec![ch("Ch <script>alert(1)</script>", doc(vec![p("x < y & </style><script>z</script>")]))];
    let d = build(&b, &c, &PrintOptions::default(), &mut Imgs).unwrap();
    assert!(!d.html.contains("<script"));
    assert!(d.html.contains("<title>A &lt;b&gt;&amp;&quot;book&quot;</title>"));
    assert!(d.html.contains("x &lt; y &amp; &lt;/style&gt;"));
    assert!(d.html.contains("default-src 'none'; img-src data:; style-src 'unsafe-inline'"));
    assert_eq!(d.html.matches("</style>").count(), 1, "only the stylesheet closes a style element");
    assert_eq!(d.title, "A <b>&\"book\"");
}

#[test]
fn empty_book_still_prints_a_title_page_and_warns() {
    let d = make(StyleSettings::default(), &[], &PrintOptions::default());
    assert_eq!(d.chapters, 0);
    assert!(d.html.contains("pb pb-title"));
    assert!(d.html.contains("The Tide"));
    assert!(!d.html.contains("Contents"), "no table of contents without entries");
    assert!(d.warnings.iter().any(|w| w.contains("no chapters")));
    let blank = ExportBook { title: " ".into(), ..book(StyleSettings::default()) };
    assert_eq!(build(&blank, &[], &PrintOptions::default(), &mut Imgs).unwrap().title, "Untitled");
}

#[test]
fn images_are_inlined_as_data_urls_and_missing_ones_become_a_line() {
    let c = vec![ch(
        "Pics",
        doc(vec![json!({"type":"image","attrs":{"assetId":"img1","alt":"Own alt"}}), json!({"type":"image","attrs":{"assetId":"gone","alt":"Lost"}})]),
    )];
    let d = make(StyleSettings::default(), &c, &PrintOptions::default());
    assert!(d.html.contains("src=\"data:image/png;base64,"));
    assert!(!d.html.contains("../images/"));
    assert!(d.html.contains("alt=\"Own alt\""));
    assert!(d.html.contains("[Image unavailable: Lost]"));
    assert!(d.warnings.iter().any(|w| w.contains("could not be read")));
}

#[test]
fn scene_break_glyph_and_headings_follow_the_book_style() {
    let mut st = StyleSettings::default();
    st.scene_break_glyph = "~".into();
    st.chapter.number_format = "roman".into();
    let c = vec![ExportChapter { number_label: Some("3".into()), ..ch("Storm", doc(vec![p("a"), json!({"type":"horizontalRule"}), p("b")])) }];
    let h = make(st, &c, &PrintOptions::default()).html;
    assert!(h.contains("<p class=\"break\">~</p>"));
    assert!(h.contains("<h1>Chapter III. Storm</h1>"));
}

#[test]
fn print_document_reads_the_saved_book_from_the_database() {
    let conn = open_in_memory().unwrap();
    let book_id = ensure_default_book(&conn).unwrap().book_id;
    let c1 = create_chapter(&conn, &book_id, "chapter", Some("1".into()), "First", None).unwrap();
    save_chapter_content(&conn, &c1.id, &doc(vec![p("Saved text.")]).to_string(), 2).unwrap();
    create_chapter(&conn, &book_id, "chapter", Some("2".into()), "Second", None).unwrap();
    let all = print_document(&conn, std::path::Path::new("/nonexistent"), &book_id, &PrintOptions::default()).unwrap();
    assert_eq!(all.chapters, 2);
    assert!(all.html.contains("Saved text."));
    let one = print_document(&conn, std::path::Path::new("/nonexistent"), &book_id, &PrintOptions { chapter_ids: Some(vec![c1.id.clone()]), ..Default::default() }).unwrap();
    assert_eq!(one.chapters, 1);
    assert!(print_document(&conn, std::path::Path::new("/nonexistent"), "nope", &PrintOptions::default()).is_err());
}

/// Writes a sample document for a browser check (`PRINT_SAMPLE_DIR=<dir> cargo test write_print_samples -- --ignored`).
#[test]
#[ignore]
fn write_print_samples() {
    let Ok(dir) = std::env::var("PRINT_SAMPLE_DIR") else { return };
    let mut st = StyleSettings::default();
    st.trim.width_mm = 127.0;
    st.trim.height_mm = 203.2;
    st.margins.inner_mm = 20.0;
    st.margins.outer_mm = 12.0;
    st.matter.title_page = true;
    st.matter.copyright = matter("Copyright 2026");
    st.matter.dedication = matter("For you");
    st.chapter.new_page = true;
    let long: Vec<Value> = (0..40).map(|i| p(&format!("Paragraph {i}. The quick brown fox jumps over the lazy dog, again and again until the line wraps around the measure and the page fills with text."))).collect();
    let c = vec![ch("One", doc(long.clone())), ch("Two", doc(long)), ch("Three", doc(vec![p("Short.")]))];
    for (name, o) in [("numbers", PrintOptions::default()), ("plain", PrintOptions { page_numbers: false, ..Default::default() })] {
        let d = make(st.clone(), &c, &o);
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.html")), d.html).unwrap();
    }
}

#[test]
fn paragraph_formats_and_the_book_default_print_as_inline_css() {
    let fp = |t: &str, a: Value| json!({"type":"paragraph","attrs":a,"content":[text(t)]});
    let c = vec![ch("One", doc(vec![
        fp("Justified.", json!({"indentFirst":36,"spaceAfter":12,"lineHeight":1.5,"align":"justify"})),
        fp("Hanging.", json!({"indentFirst":-18,"indentLeft":36})),
        json!({"type":"heading","attrs":{"level":2,"spaceBefore":24},"content":[text("Sec")]}),
        p("Plain."),
    ]))];
    let h = make(StyleSettings::default(), &c, &PrintOptions::default()).html;
    assert!(h.contains("<p style=\"text-indent: 36pt; margin-bottom: 12pt; line-height: 1.5; text-align: justify\">Justified.</p>"), "{h}");
    assert!(h.contains("<p style=\"text-indent: -18pt; margin-left: 36pt\">Hanging.</p>"));
    assert!(h.contains("<h2 style=\"margin-top: 24pt\">Sec</h2><p>Plain.</p>"));
    let mut st = StyleSettings::default();
    st.body.para_defaults = Some(crate::import::ParaFormat { line_height: Some(1.25), ..Default::default() });
    let h = make(st, &c, &PrintOptions::default()).html;
    assert!(h.contains("<p style=\"text-indent: -18pt; margin-left: 36pt; line-height: 1.25\">Hanging.</p>"));
    assert!(h.contains("<h2 style=\"margin-top: 24pt\">Sec</h2><p style=\"line-height: 1.25\">Plain.</p>"), "the default skips headings");
}
