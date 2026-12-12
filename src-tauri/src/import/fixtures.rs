//! Synthetic manuscripts: about a dozen realistic shapes, built in memory as DOCX/ODT, run through the
//! whole preview pipeline. Each test names the shape it stands for and asserts both what was split and why.

use super::docx::tests::{build_docx, build_docx_parts, p, pb, pf};
use super::odt::tests::build_odt;
use super::*;
use serde_json::Value;

fn words(n: usize) -> String {
    const W: [&str; 8] = ["river", "lantern", "quiet", "walked", "morning", "slowly", "harbour", "light"];
    (0..n).map(|i| W[i % W.len()]).collect::<Vec<_>>().join(" ")
}

fn body(n: usize) -> String {
    p(None, &format!("{}.", words(n)))
}

fn docx(body: &str, styles: Option<&str>) -> ImportPreview {
    preview_from_bytes("fixture.docx", &build_docx(body, styles)).unwrap()
}

type Row = (String, Option<String>, String);
fn rows(p: &ImportPreview) -> Vec<Row> {
    p.chapters.iter().map(|c| (c.kind.clone(), c.number_label.clone(), c.title.clone())).collect()
}
fn r(kind: &str, label: Option<&str>, title: &str) -> Row {
    (kind.into(), label.map(Into::into), title.into())
}
fn block_types(c: &ProposedChapter) -> Vec<String> {
    c.content["content"].as_array().unwrap().iter().map(|n| n["type"].as_str().unwrap().to_string()).collect()
}
fn count_type(c: &ProposedChapter, t: &str) -> usize {
    block_types(c).iter().filter(|x| *x == t).count()
}

/// 1. The tidy manuscript: Heading 1 "Chapter N: Title", a few hundred words each.
#[test]
fn shape_01_heading1_chapters_with_patterns() {
    let mut b = String::new();
    for (i, t) in ["Arrival", "The Road", "Rain", "Harbour"].iter().enumerate() {
        b.push_str(&p(Some("Heading1"), &format!("Chapter {}: {t}", i + 1)));
        b.push_str(&body(300));
    }
    let prev = docx(&b, None);
    assert_eq!(rows(&prev), [r("chapter", Some("1"), "Arrival"), r("chapter", Some("2"), "The Road"), r("chapter", Some("3"), "Rain"), r("chapter", Some("4"), "Harbour")]);
    assert!(prev.chapters.iter().all(|c| c.reason == "Heading 1 + text pattern \"Chapter 1: Arrival\"".replace("1: Arrival", &format!("{}: {}", c.number_label.clone().unwrap(), c.title)) && c.confidence > 0.9 && c.flags.is_empty()));
}

/// 2. A book title in Heading 1 once, chapters in Heading 2 with plain titles (no "Chapter" word).
#[test]
fn shape_02_book_title_h1_chapters_h2() {
    let mut b = p(Some("Heading1"), "The Salt Road");
    for t in ["The Storm", "A Letter", "Low Tide", "The Gate"] {
        b.push_str(&p(Some("Heading2"), t));
        b.push_str(&body(250));
        b.push_str(&p(Some("Heading3"), "A smaller heading"));
        b.push_str(&body(60));
    }
    let prev = docx(&b, None);
    assert_eq!(rows(&prev), [
        r("front_matter", None, "Front matter"), r("chapter", None, "The Storm"), r("chapter", None, "A Letter"), r("chapter", None, "Low Tide"), r("chapter", None, "The Gate"),
    ]);
    assert!(prev.split_note.contains("Heading 2"), "{}", prev.split_note);
    assert_eq!(prev.chapters[1].reason, "Heading 2");
    // Heading 3 sits one level under the chapter level, so it becomes a level 2 heading inside the chapter
    let h: Vec<_> = prev.chapters[1].content["content"].as_array().unwrap().iter().filter(|n| n["type"] == "heading").map(|n| n["attrs"]["level"].as_i64().unwrap()).collect();
    assert_eq!(h, [2]);
}

/// 3. The Title style used once for the book, Heading 1 for chapters.
#[test]
fn shape_03_title_style_once_then_heading1() {
    let mut b = p(Some("Title"), "The Salt Road");
    b.push_str(&p(Some("Subtitle"), "A novel"));
    for t in ["One Beginning", "Two Middles", "Three Ends"] {
        b.push_str(&p(Some("Heading1"), t));
        b.push_str(&body(200));
    }
    let styles = r#"<w:style w:styleId="Title"><w:name w:val="Title"/></w:style><w:style w:styleId="Subtitle"><w:name w:val="Subtitle"/></w:style>"#;
    let prev = docx(&b, Some(styles));
    assert_eq!(rows(&prev), [r("front_matter", None, "Front matter"), r("chapter", None, "One Beginning"), r("chapter", None, "Two Middles"), r("chapter", None, "Three Ends")]);
    assert!(prev.split_note.contains("Heading 1"));
    assert!(extract(&prev.chapters[0]).contains("The Salt Road"));
}

fn extract(c: &ProposedChapter) -> String {
    crate::commands::chapters::extract_plain_text(&c.content)
}

/// 4. No styles at all: centred, bold, large "CHAPTER ONE" lines.
#[test]
fn shape_04_unstyled_formatted_chapter_lines() {
    let mut b = String::new();
    for w in ["ONE", "TWO", "THREE", "FOUR"] {
        b.push_str(&pf(&format!("CHAPTER {w}"), true, true, Some(36)));
        b.push_str(&body(220));
    }
    let prev = docx(&b, None);
    assert_eq!(rows(&prev), [r("chapter", Some("ONE"), ""), r("chapter", Some("TWO"), ""), r("chapter", Some("THREE"), ""), r("chapter", Some("FOUR"), "")]);
    assert!(prev.chapters[0].reason.starts_with("formatted line, text pattern"));
    assert!(prev.split_note.contains("unstyled"));
}

/// 5. Parts and chapters: "PART ONE" above numbered chapters, with roman numerals.
#[test]
fn shape_05_parts_and_roman_chapters() {
    let mut b = String::new();
    for (pi, part) in ["PART ONE", "PART TWO"].iter().enumerate() {
        b.push_str(&pf(part, true, true, Some(40)));
        for k in 1..=2 {
            let n = pi * 2 + k;
            let roman = ["I", "II", "III", "IV"][n - 1];
            b.push_str(&p(Some("Heading2"), &format!("Chapter {roman}. Title {n}")));
            b.push_str(&body(200));
        }
    }
    let prev = docx(&b, None);
    assert_eq!(rows(&prev), [
        r("part", None, "PART ONE"), r("chapter", Some("I"), "Title 1"), r("chapter", Some("II"), "Title 2"),
        r("part", None, "PART TWO"), r("chapter", Some("III"), "Title 3"), r("chapter", Some("IV"), "Title 4"),
    ]);
    // a part has no text of its own, and is not flagged empty
    assert!(prev.chapters[0].flags.is_empty());
}

/// 6. Numbered-only headings with a title line underneath; a lone "1" in the body does not split.
#[test]
fn shape_06_numbered_only_headings() {
    let mut b = String::new();
    for (i, t) in ["The Road", "The Inn", "The Fire"].iter().enumerate() {
        b.push_str(&pf(&format!("{}", i + 1), true, true, None));
        b.push_str(&pf(t, true, false, None));
        b.push_str(&body(200));
        b.push_str(&p(None, "1"));
        b.push_str(&body(30));
    }
    let prev = docx(&b, None);
    assert_eq!(rows(&prev), [r("chapter", Some("1"), "The Road"), r("chapter", Some("2"), "The Inn"), r("chapter", Some("3"), "The Fire")]);
    assert!(prev.chapters[0].reason.contains("number") && prev.chapters[0].reason.ends_with("+ title line"), "{}", prev.chapters[0].reason);
    assert!(extract(&prev.chapters[0]).contains("\n1\n") || extract(&prev.chapters[0]).contains(" 1 ") || extract(&prev.chapters[0]).lines().any(|l| l.trim() == "1"));
}

/// 7. Scene breaks of every kind stay inside their chapter.
#[test]
fn shape_07_scene_breaks_never_split() {
    let mut b = p(Some("Heading1"), "Chapter 1. Gulls");
    for s in ["***", "* * *", "#", "—"] {
        b.push_str(&body(80));
        b.push_str(&p(None, s));
    }
    b.push_str(&body(80));
    b.push_str(&pf("❦", true, false, None));
    b.push_str(&body(80));
    b.push_str(&pf("◆", true, false, None));
    b.push_str(&body(80));
    b.push_str(&p(Some("Heading1"), "Chapter 2. Kites"));
    b.push_str(&body(120));
    let prev = docx(&b, None);
    assert_eq!(prev.chapters.len(), 2);
    let c = &prev.chapters[0];
    assert_eq!(count_type(c, "sceneBreak"), 6);
    let styles: Vec<_> = c.content["content"].as_array().unwrap().iter().filter(|n| n["type"] == "sceneBreak").map(|n| n["attrs"]["style"].as_str().unwrap()).collect();
    assert_eq!(styles.iter().filter(|s| **s == "fleuron").count(), 1);
    assert!(!c.content.to_string().contains("\"text\":\"***\""));
}

/// 7b. Blank lines as the only scene break, in a document where blank lines are otherwise rare.
#[test]
fn shape_07b_blank_line_breaks_only_when_rare() {
    let mut b = p(Some("Heading1"), "Chapter 1. Gulls");
    for _ in 0..12 {
        b.push_str(&body(40));
    }
    b.push_str("<w:p/>");
    b.push_str(&body(40));
    b.push_str(&p(Some("Heading1"), "Chapter 2. Kites"));
    b.push_str(&body(40));
    let prev = docx(&b, None);
    assert_eq!(count_type(&prev.chapters[0], "sceneBreak"), 1);
    assert_eq!(prev.chapters[0].counts.blank_breaks, 1);

    // a document double-spaced with blank paragraphs everywhere must not turn them all into breaks
    let mut d = p(Some("Heading1"), "Chapter 1. Gulls");
    for _ in 0..10 {
        d.push_str(&body(30));
        d.push_str("<w:p/>");
    }
    let prev = docx(&d, None);
    assert_eq!(count_type(&prev.chapters[0], "sceneBreak"), 0);
}

/// 8. A typed contents list, with and without a "Contents" label.
#[test]
fn shape_08_typed_contents_pages() {
    let mut b = p(None, "Contents");
    for i in 1..=4 {
        b.push_str(&p(None, &format!("Chapter {i} ........ {}", i * 12)));
    }
    b.push_str(&pb());
    for i in 1..=4 {
        b.push_str(&p(Some("Heading1"), &format!("Chapter {i}. Title {i}")));
        b.push_str(&body(200));
    }
    let prev = docx(&b, None);
    assert_eq!(prev.chapters.len(), 5, "{:?}", rows(&prev));
    assert_eq!(prev.chapters[0].title, "Contents");
    assert!(prev.chapters[0].suggest_skip);
    assert_eq!(rows(&prev)[1], r("chapter", Some("1"), "Title 1"));

    // no label: three or more headings with nothing between them are a contents list
    let mut b = String::new();
    for i in 1..=4 {
        b.push_str(&p(None, &format!("Chapter {i}. Title {i}")));
    }
    for i in 1..=4 {
        b.push_str(&p(Some("Heading1"), &format!("Chapter {i}. Title {i}")));
        b.push_str(&body(200));
    }
    let prev = docx(&b, None);
    assert_eq!(prev.chapters.len(), 5, "{:?}", rows(&prev));
    assert_eq!(prev.chapters[0].title, "Contents");
    assert!(prev.chapters[0].suggest_skip && prev.chapters[0].reason.contains("Contents"));
}

/// 9. Front matter pages separated by page breaks: title, copyright, dedication.
#[test]
fn shape_09_front_matter_pages() {
    let mut b = pf("THE SALT ROAD", true, true, Some(48));
    b.push_str(&pf("A novel by A. Writer", true, false, None));
    b.push_str(&pb());
    b.push_str(&p(None, "Copyright © 2024 A. Writer. All rights reserved."));
    b.push_str(&p(None, "ISBN 000-0-00-000000-0"));
    b.push_str(&pb());
    b.push_str(&p(None, "For Mira, who waited"));
    b.push_str(&pb());
    for i in 1..=3 {
        b.push_str(&p(Some("Heading1"), &format!("Chapter {i}")));
        b.push_str(&body(200));
    }
    let prev = docx(&b, None);
    let items: Vec<_> = prev.chapters.iter().map(|c| (c.title.as_str(), c.suggest_skip)).collect();
    assert_eq!(items, [("Title page", true), ("Copyright page", true), ("Dedication", false), ("", false), ("", false), ("", false)]);
    assert!(prev.chapters[0].flags.iter().any(|f| f.code == "skip"));
}

/// 10. Named sections: Prologue, Interlude, Epilogue, Afterword, Acknowledgements.
#[test]
fn shape_10_named_sections() {
    let mut b = String::new();
    for (h, t) in [("Prologue", 150), ("Chapter 1", 200), ("Chapter 2", 200), ("INTERLUDE", 120), ("Chapter 3", 200), ("Epilogue", 150), ("Afterword", 100), ("Acknowledgements", 80)] {
        b.push_str(&p(Some("Heading1"), h));
        b.push_str(&body(t));
    }
    let prev = docx(&b, None);
    assert_eq!(rows(&prev), [
        r("prologue", None, "Prologue"), r("chapter", Some("1"), ""), r("chapter", Some("2"), ""), r("chapter", None, "Interlude"),
        r("chapter", Some("3"), ""), r("epilogue", None, "Epilogue"), r("back_matter", None, "Afterword"), r("back_matter", None, "Acknowledgements"),
    ]);
}

/// 11. Length flags: one tiny chapter, one enormous one, and an empty one.
#[test]
fn shape_11_short_and_long_chapters_flagged() {
    let mut b = String::new();
    for (i, n) in [400usize, 12, 500, 16_000, 450].iter().enumerate() {
        b.push_str(&p(Some("Heading1"), &format!("Chapter {}", i + 1)));
        b.push_str(&body(*n));
    }
    b.push_str(&p(Some("Heading1"), "Chapter 6"));
    let prev = docx(&b, None);
    let codes: Vec<Vec<&str>> = prev.chapters.iter().map(|c| c.flags.iter().map(|f| f.code.as_str()).collect()).collect();
    assert_eq!(codes, [vec![], vec!["short"], vec![], vec!["long"], vec![], vec!["empty"]]);
    assert!(prev.chapters[3].flags[0].message.contains("16000"));
}

/// 12. A file with no structure at all.
#[test]
fn shape_12_no_headings() {
    let mut b = String::new();
    for _ in 0..5 {
        b.push_str(&body(50));
    }
    let prev = docx(&b, None);
    assert_eq!(rows(&prev), [r("chapter", None, "Untitled")]);
    assert!(prev.chapters[0].reason.contains("No chapter headings"));
    assert!(prev.split_note.contains("No chapter headings"));
}

/// 13. The same tidy structure as an ODT, with a Title style, a page break from a master page, and numbered chapters.
#[test]
fn shape_13_odt_manuscript() {
    let styles = r#"<style:style style:name="Pbreak" style:family="paragraph"><style:paragraph-properties fo:break-before="page"/></style:style><style:style style:name="Ctr" style:family="paragraph"><style:paragraph-properties fo:text-align="center"/></style:style>"#;
    let mut b = String::from(r#"<text:p text:style-name="Ctr">THE SALT ROAD</text:p><text:p text:style-name="Pbreak">Copyright © 2024. All rights reserved.</text:p>"#);
    for (i, t) in ["First", "Second", "Third"].iter().enumerate() {
        b.push_str(&format!(r#"<text:h text:outline-level="1" text:style-name="Heading_20_1">Chapter {}. {t}</text:h><text:p>{}.</text:p><text:p text:style-name="Ctr">* * *</text:p><text:p>{}.</text:p>"#, i + 1, words(200), words(100)));
    }
    let prev = preview_from_bytes("fixture.odt", &build_odt(styles, &b)).unwrap();
    assert_eq!(prev.format, Format::Odt);
    let titles: Vec<_> = prev.chapters.iter().map(|c| (c.kind.as_str(), c.title.as_str(), c.suggest_skip)).collect();
    assert_eq!(titles, [("front_matter", "Title page", true), ("front_matter", "Copyright page", true), ("chapter", "First", false), ("chapter", "Second", false), ("chapter", "Third", false)]);
    assert_eq!(count_type(&prev.chapters[2], "sceneBreak"), 1);
    assert!(prev.chapters[2].reason.starts_with("Heading 1"));
}

/// 14. ODT with unstyled bold centred "Chapter" lines (character styles in content.xml).
#[test]
fn shape_14_odt_unstyled_chapter_lines() {
    let styles = r#"<style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold" fo:font-size="18pt"/></style:style><style:style style:name="Ctr" style:family="paragraph"><style:paragraph-properties fo:text-align="center"/></style:style>"#;
    let mut b = String::new();
    for i in 1..=3 {
        b.push_str(&format!(r#"<text:p text:style-name="Ctr"><text:span text:style-name="T1">Chapter {i}</text:span></text:p><text:p>{}.</text:p>"#, words(200)));
    }
    let prev = preview_from_bytes("x.odt", &build_odt(styles, &b)).unwrap();
    assert_eq!(rows(&prev), [r("chapter", Some("1"), ""), r("chapter", Some("2"), ""), r("chapter", Some("3"), "")]);
    assert!(prev.chapters[0].reason.starts_with("formatted line"));
}

/// 15. Heading 1 is used for several unrelated things; Heading 2 holds the chapters.
#[test]
fn shape_15_part_titles_above_chapter_level() {
    let mut b = p(Some("Heading1"), "The Salt Road");
    for (pi, part) in ["Going Out", "Coming Home"].iter().enumerate() {
        b.push_str(&p(Some("Heading1"), part));
        for k in 1..=3 {
            b.push_str(&p(Some("Heading2"), &format!("Scene Title {}", pi * 3 + k)));
            b.push_str(&body(200));
        }
    }
    let prev = docx(&b, None);
    let kinds: Vec<_> = prev.chapters.iter().map(|c| c.kind.as_str()).collect();
    assert!(kinds.iter().filter(|k| **k == "chapter").count() == 6, "{kinds:?}");
    assert_eq!(prev.chapters.iter().filter(|c| c.kind == "part").count(), 3, "all H1 are above the chapter level: {kinds:?}");
}

// ---------------------------------------------------------------
// Other content: tables, notes, comments, images
// ---------------------------------------------------------------

fn chapter_json(prev: &ImportPreview, i: usize) -> String {
    prev.chapters[i].content.to_string()
}

#[test]
fn tables_become_ordered_paragraphs_with_a_count() {
    let tbl = r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Name</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Age</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p><w:r><w:t>Mira</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>31</w:t></w:r></w:p><w:p><w:r><w:t>(ish)</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p/></w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl>"#;
    let b = format!("{}{}{}{}", p(Some("Heading1"), "Chapter 1. Facts"), body(10), tbl, p(None, "After the table."));
    let prev = docx(&b, None);
    let c = &prev.chapters[0];
    assert_eq!(c.counts.tables, 1);
    let text = extract(c);
    let lines: Vec<_> = text.lines().filter(|l| l.contains('|')).collect();
    assert_eq!(lines, ["Name | Age", "Mira | 31 (ish)"], "row order kept, empty rows dropped, cell paragraphs joined: {text}");
    // a heading-looking or scene-break-looking table row must not split or become a break
    let tbl2 = r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Chapter 9</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>***</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;
    let prev = docx(&format!("{}{}{}", p(Some("Heading1"), "Chapter 1. A"), tbl2, body(5)), None);
    assert_eq!(prev.chapters.len(), 1);
    assert_eq!(count_type(&prev.chapters[0], "sceneBreak"), 0);
    assert!(extract(&prev.chapters[0]).contains("Chapter 9 | ***"));
}

#[test]
fn odt_tables_keep_row_order() {
    let b = r#"<text:h text:outline-level="1">Chapter 1. T</text:h><table:table><table:table-row><table:table-cell><text:p>a</text:p></table:table-cell><table:table-cell><text:p>b</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell><text:p>c</text:p></table:table-cell><table:covered-table-cell/><table:table-cell><text:p>d</text:p></table:table-cell></table:table-row></table:table>"#;
    let prev = preview_from_bytes("t.odt", &build_odt("", b)).unwrap();
    assert_eq!(prev.chapters[0].counts.tables, 1);
    let t = extract(&prev.chapters[0]);
    assert!(t.contains("a | b") && t.contains("c | d"), "{t}");
    assert!(t.find("a | b") < t.find("c | d"));
}

fn foot_xml(items: &[(&str, &str)]) -> Vec<u8> {
    let mut s = String::from(r#"<?xml version="1.0"?><w:footnotes xmlns:w="w"><w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>"#);
    for (id, t) in items {
        s.push_str(&format!(r#"<w:footnote w:id="{id}"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> {t}</w:t></w:r></w:p></w:footnote>"#));
    }
    s.push_str("</w:footnotes>");
    s.into_bytes()
}

#[test]
fn docx_footnotes_and_endnotes_become_numbered_notes_per_chapter() {
    let fr = |id: &str| format!(r#"<w:r><w:footnoteReference w:id="{id}"/></w:r>"#);
    let er = |id: &str| format!(r#"<w:r><w:endnoteReference w:id="{id}"/></w:r>"#);
    let b = format!(
        r#"{}<w:p><w:r><w:t>First claim.</w:t></w:r>{}</w:p>{}<w:p><w:r><w:t>Second claim.</w:t></w:r>{}{}</w:p>{}<w:p><w:r><w:t>Another chapter.</w:t></w:r>{}</w:p>"#,
        p(Some("Heading1"), "Chapter 1. A"), fr("2"), body(40), fr("3"), er("1"), p(Some("Heading1"), "Chapter 2. B"), fr("4")
    );
    let end = br#"<?xml version="1.0"?><w:endnotes xmlns:w="w"><w:endnote w:id="1"><w:p><w:r><w:t>An endnote.</w:t></w:r></w:p></w:endnote></w:endnotes>"#.to_vec();
    let bytes = build_docx_parts(&b, &[("word/footnotes.xml", foot_xml(&[("2", "Alpha."), ("3", "Beta."), ("4", "Gamma.")])), ("word/endnotes.xml", end)]);
    let prev = preview_from_bytes("n.docx", &bytes).unwrap();
    assert_eq!(prev.chapters.len(), 2);
    assert_eq!(prev.chapters[0].counts.notes, 3);
    assert_eq!(prev.chapters[1].counts.notes, 1);
    let t0 = extract(&prev.chapters[0]);
    assert!(t0.contains("First claim.[1]") && t0.contains("Second claim.[2][3]"), "{t0}");
    assert!(t0.contains("Notes") && t0.contains("Alpha.") && t0.contains("An endnote."), "{t0}");
    assert!(!t0.contains("Gamma."), "notes stay with their own chapter");
    // numbering restarts in the next chapter
    assert!(extract(&prev.chapters[1]).contains("Another chapter.[1]"));
    // the notes list is a real ordered list under a small heading
    let types = block_types(&prev.chapters[0]);
    assert_eq!(&types[types.len() - 2..], ["heading", "orderedList"]);
}

#[test]
fn odt_footnotes_become_notes_and_citations_do_not_leak() {
    let b = r#"<text:h text:outline-level="1">Chapter 1. A</text:h><text:p>Claim<text:note text:id="ftn1" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>The <text:span text:style-name="T1">source</text:span>.</text:p></text:note-body></text:note> here.</text:p>"#;
    let prev = preview_from_bytes("n.odt", &build_odt("", b)).unwrap();
    let t = extract(&prev.chapters[0]);
    assert!(t.contains("Claim[1] here."), "{t}");
    assert!(t.contains("The source."));
    assert_eq!(prev.chapters[0].counts.notes, 1);
}

#[test]
fn docx_comments_become_author_notes_not_body_text() {
    let comments = br#"<?xml version="1.0"?><w:comments xmlns:w="w"><w:comment w:id="0" w:author="Ed"><w:p><w:r><w:t>Tighten this.</w:t></w:r></w:p></w:comment><w:comment w:id="1" w:author="Sam"><w:p><w:r><w:t>Chapter title?</w:t></w:r></w:p></w:comment><w:comment w:id="2" w:author="Orphan"><w:p><w:r><w:t>Never anchored.</w:t></w:r></w:p></w:comment></w:comments>"#.to_vec();
    let b = format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:commentRangeStart w:id="1"/><w:r><w:t>Chapter 1. A</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r></w:p><w:p><w:commentRangeStart w:id="0"/><w:r><w:t>A wordy sentence about harbours.</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>{}"#,
        p(Some("Heading1"), "Chapter 2. B")
    );
    let prev = preview_from_bytes("c.docx", &build_docx_parts(&b, &[("word/comments.xml", comments)])).unwrap();
    let notes = prev.chapters[0].notes.as_ref().unwrap().to_string();
    assert!(notes.contains("Tighten this.") && notes.contains("(Ed)") && notes.contains("A wordy sentence"), "{notes}");
    assert!(notes.contains("Chapter title?") && notes.contains("(Sam)"), "a comment on the chapter heading goes to that chapter: {notes}");
    assert_eq!(prev.chapters[0].counts.comments, 3, "the unanchored comment is kept on the first chapter, not lost");
    assert!(notes.contains("Never anchored."));
    let body = extract(&prev.chapters[0]);
    assert!(!body.contains("Tighten") && !body.contains("Never"), "{body}");
    assert!(prev.chapters[1].notes.is_none());
}

#[test]
fn odt_annotations_become_author_notes() {
    let b = r#"<text:h text:outline-level="1">Chapter 1. A</text:h><text:p>Some <office:annotation><dc:creator>Ed</dc:creator><dc:date>2024-01-01T00:00:00</dc:date><text:p>Check the tide.</text:p></office:annotation>text.</text:p>"#;
    let prev = preview_from_bytes("c.odt", &build_odt("", b)).unwrap();
    let n = prev.chapters[0].notes.as_ref().unwrap().to_string();
    assert!(n.contains("Check the tide.") && n.contains("(Ed)") && !n.contains("2024"), "{n}");
    assert_eq!(extract(&prev.chapters[0]).trim(), "Some text.");
}

pub(crate) const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x28, 0x00, 0x00, 0x00, 0x28, 0x08, 0x02, 0x00, 0x00, 0x00, 0x03, 0x9c, 0x2f, 0x3a, 0x00, 0x00, 0x00, 0x2e, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0xed, 0xcd, 0xb1, 0x09, 0x00, 0x00, 0x08, 0x03, 0xb0, 0x1e, 0xd6, 0xff, 0xf1, 0x2c, 0x9f, 0x10, 0x5c, 0x02, 0xd9, 0x93, 0x69, 0x5f, 0x44, 0x2c, 0x16, 0x8b, 0xc5, 0x62, 0xb1, 0x58, 0x2c, 0x16, 0x8b, 0xc5, 0x62, 0xb1, 0x58, 0x2c, 0xbe, 0xb3, 0x12, 0x26, 0xd0, 0x6a, 0x84, 0x63, 0x84, 0x6f, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82];

fn drawing(rid: &str, descr: &str, title: &str) -> String {
    format!(r#"<w:r><w:drawing><wp:inline><wp:docPr id="1" name="Picture 1" descr="{descr}" title="{title}"/><a:graphic><a:graphicData><pic:pic><pic:blipFill><a:blip r:embed="{rid}"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#)
}

fn rels(items: &[(&str, &str, bool)]) -> Vec<u8> {
    let mut s = String::from(r#"<?xml version="1.0"?><Relationships xmlns="r">"#);
    for (id, target, ext) in items {
        let mode = if *ext { r#" TargetMode="External""# } else { "" };
        s.push_str(&format!(r#"<Relationship Id="{id}" Type="image" Target="{target}"{mode}/>"#));
    }
    s.push_str("</Relationships>");
    s.into_bytes()
}

#[test]
fn docx_images_are_extracted_with_alt_text_and_flagged_when_missing() {
    let b = format!(
        r#"{}<w:p><w:r><w:t>Before</w:t></w:r>{}<w:r><w:t>after</w:t></w:r></w:p><w:p>{}</w:p><w:p>{}</w:p><w:p>{}</w:p><w:p>{}</w:p>"#,
        p(Some("Heading1"), "Chapter 1. Pictures"),
        drawing("rId5", "A red square", ""),
        drawing("rId6", "", "Title as alt"),
        drawing("rId7", "", ""),
        drawing("rId8", "x", ""),
        drawing("rId9", "linked", "")
    );
    let r = rels(&[("rId5", "media/a.png", false), ("rId6", "media/a.png", false), ("rId7", "media/b.emf", false), ("rId8", "../../outside.png", false), ("rId9", "http://example.com/x.png", true)]);
    let bytes = build_docx_parts(&b, &[("word/_rels/document.xml.rels", r), ("word/media/a.png", PNG.to_vec()), ("word/media/b.emf", b"EMF....".to_vec())]);
    let prev = preview_from_bytes("i.docx", &bytes).unwrap();
    let c = &prev.chapters[0];
    // the text is split around the first picture; images are block nodes in this editor
    assert_eq!(block_types(c), ["paragraph", "image", "paragraph", "image"]);
    assert_eq!(c.counts.images, 2);
    assert_eq!(c.counts.images_missing_alt, 0, "descr and title both count as alt text");
    assert_eq!(c.counts.images_skipped, 3);
    let imgs: Vec<_> = c.content["content"].as_array().unwrap().iter().filter(|n| n["type"] == "image").map(|n| n["attrs"]["alt"].as_str().unwrap().to_string()).collect();
    assert_eq!(imgs, ["A red square", "Title as alt"]);
    assert_eq!(prev.skipped_images.len(), 3, "{:?}", prev.skipped_images);
    assert!(prev.skipped_images.iter().any(|s| s.contains("EMF")));
    assert!(prev.skipped_images.iter().any(|s| s.contains("linked from outside")));
    assert!(prev.skipped_images.iter().any(|s| s.contains("not usable")), "path traversal is refused: {:?}", prev.skipped_images);
    // the same picture twice shares one extracted copy
    assert_eq!(prev.images.iter().filter(|i| i.skipped.is_none()).count(), 1, "one extracted copy, however many uses");
    assert!(chapter_json(&prev, 0).contains("importKey"));
}

#[test]
fn docx_image_with_no_alt_is_counted_missing_and_alternate_content_is_not_doubled() {
    let alt_content = format!(r#"<mc:AlternateContent><mc:Choice>{}</mc:Choice><mc:Fallback><w:r><w:pict><v:imagedata r:id="rId5"/></w:pict></w:r></mc:Fallback></mc:AlternateContent>"#, drawing("rId5", "", ""));
    let b = format!("{}<w:p>{}</w:p>", p(Some("Heading1"), "Chapter 1. X"), alt_content);
    let bytes = build_docx_parts(&b, &[("word/_rels/document.xml.rels", rels(&[("rId5", "media/a.png", false)])), ("word/media/a.png", PNG.to_vec())]);
    let prev = preview_from_bytes("i.docx", &bytes).unwrap();
    assert_eq!(prev.chapters[0].counts.images, 1);
    assert_eq!(prev.chapters[0].counts.images_missing_alt, 1);
}

fn odt_with_picture(href: &str, extra: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let b = format!(r#"<text:h text:outline-level="1">Chapter 1. P</text:h><text:p>Look: <draw:frame draw:name="i"><draw:image xlink:href="{href}"/><svg:title>Short</svg:title><svg:desc>A red square</svg:desc></draw:frame> done.</text:p>"#);
    super::odt::tests::build_odt_parts("", &b, extra)
}

#[test]
fn odt_images_use_desc_for_alt_and_reject_bad_paths() {
    let prev = preview_from_bytes("i.odt", &odt_with_picture("Pictures/a.png", &[("Pictures/a.png", PNG.to_vec())])).unwrap();
    let c = &prev.chapters[0];
    assert_eq!(c.counts.images, 1);
    let img = c.content["content"].as_array().unwrap().iter().find(|n| n["type"] == "image").unwrap();
    assert_eq!(img["attrs"]["alt"], "A red square");
    assert!(extract(c).contains("Look:") && extract(c).contains("done."));
    assert!(!extract(c).contains("Short") && !extract(c).contains("A red square"), "alt text must not leak into the body");
    for bad in ["../secret.png", "/etc/passwd", "file:///etc/passwd", "http://x/y.png", "Pictures/../../x.png"] {
        let prev = preview_from_bytes("i.odt", &odt_with_picture(bad, &[("Pictures/a.png", PNG.to_vec())])).unwrap();
        assert_eq!(prev.chapters[0].counts.images, 0, "{bad}");
        assert_eq!(prev.chapters[0].counts.images_skipped, 1, "{bad}");
    }
    let svg = preview_from_bytes("i.odt", &odt_with_picture("Pictures/a.svg", &[("Pictures/a.svg", b"<svg onload=alert(1)></svg>".to_vec())])).unwrap();
    assert_eq!(svg.chapters[0].counts.images, 0);
    assert!(svg.skipped_images[0].contains("SVG"));
}

// ---------------------------------------------------------------
// Safety
// ---------------------------------------------------------------

#[test]
fn a_zip_bomb_is_refused() {
    use std::io::Write;
    // a single part that expands far past the per-part cap
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        z.start_file("word/document.xml", zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
        let chunk = vec![b'a'; 1024 * 1024];
        for _ in 0..(MAX_XML_BYTES / 1024 / 1024 + 2) {
            z.write_all(&chunk).unwrap();
        }
        z.finish().unwrap();
    }
    let bytes = buf.into_inner();
    assert!(bytes.len() < 1024 * 1024, "the fixture really is tiny when compressed: {}", bytes.len());
    let err = preview_from_bytes("bomb.docx", &bytes).unwrap_err().to_string();
    assert!(err.contains("too large"), "{err}");
}

#[test]
fn too_many_entries_are_refused() {
    use std::io::Write;
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("word/document.xml", o).unwrap();
        z.write_all(b"<w:document xmlns:w=\"w\"><w:body/></w:document>").unwrap();
        for i in 0..(MAX_ENTRIES + 5) {
            z.start_file(format!("junk/{i}"), o).unwrap();
        }
        z.finish().unwrap();
    }
    let err = preview_from_bytes("many.docx", &buf.into_inner()).unwrap_err().to_string();
    assert!(err.contains("too many parts"), "{err}");
}

#[test]
fn malformed_and_hostile_xml_never_panics() {
    for body in [
        "", "<", "<w:p><w:r><w:t>", "<w:p></w:p></w:p>", "<w:p><w:r><w:t>&#xFFFFFFFF;</w:t></w:r></w:p>", "<!DOCTYPE x [<!ENTITY a \"aaaa\">]><w:p><w:r><w:t>&a;</w:t></w:r></w:p>",
        "<w:tbl><w:tr><w:tc></w:tr></w:tbl>", "<w:p><w:r><w:drawing><a:blip r:embed=\"nope\"/></w:drawing></w:r></w:p>", "<w:p><w:pPr><w:numPr><w:numId w:val=\"x\"/></w:numPr></w:pPr></w:p>",
        "\u{0}\u{1}\u{2}",
    ] {
        let _ = preview_from_bytes("x.docx", &build_docx(body, None));
    }
    let deep = format!("{}{}", "<w:tbl><w:tr><w:tc>".repeat(2000), "</w:tc></w:tr></w:tbl>".repeat(2000));
    let _ = preview_from_bytes("deep.docx", &build_docx(&deep, None));
    for body in ["<text:p>", "<text:note><text:note-body><text:p>x</text:note-body>", "<draw:frame><draw:image/></draw:frame>", "<table:table><table:table-row>", "</text:p></text:p>", "<office:annotation><text:p>x"] {
        let _ = preview_from_bytes("x.odt", &build_odt("", body));
    }
    // not utf-8 inside the zip entry
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(&mut buf);
        z.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&[0xff, 0xfe, 0xfd]).unwrap();
        z.finish().unwrap();
    }
    assert!(preview_from_bytes("x.docx", &buf.into_inner()).is_err());
}

#[test]
fn every_preview_serializes_and_is_valid_for_commit() {
    let prev = docx(&format!("{}{}{}{}", p(Some("Heading1"), "Chapter 1"), body(10), p(Some("Heading1"), "Chapter 2"), body(10)), None);
    let v: Value = serde_json::to_value(&prev).unwrap();
    for c in v["chapters"].as_array().unwrap() {
        for k in ["kind", "number_label", "title", "confidence", "needs_review", "word_count", "content", "reason", "flags", "suggest_skip", "counts", "notes"] {
            assert!(c.get(k).is_some(), "missing {k}");
        }
    }
    assert!(v.get("split_note").is_some() && v.get("skipped_images").is_some());
    assert!(v.get("images").is_none(), "image bytes never travel to the webview");
}

// ---------------------------------------------------------------
// Storing pictures and committing
// ---------------------------------------------------------------

struct TmpDir(std::path::PathBuf);
impl TmpDir {
    fn new() -> TmpDir {
        let p = std::env::temp_dir().join(format!("wf-import-test-{}", crate::db::new_id()));
        std::fs::create_dir_all(p.join("assets")).unwrap();
        TmpDir(p)
    }
}
impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn commit_input(c: &ProposedChapter) -> commit::ImportChapter {
    commit::ImportChapter {
        kind: c.kind.clone(), number_label: c.number_label.clone(), title: c.title.clone(), confidence: Some(c.confidence),
        content: c.content.clone(), notes: c.notes.clone(),
    }
}

#[test]
fn pictures_are_stored_then_committed_with_asset_ids_alt_text_and_notes() {
    use crate::commands::assets::{get_asset, images_missing_alt};
    use crate::commands::chapters::{ensure_default_book, get_chapter, list_chapters};
    let conn = crate::db::open_in_memory().unwrap();
    let book = ensure_default_book(&conn).unwrap();
    let dir = TmpDir::new();

    let comments = br#"<?xml version="1.0"?><w:comments xmlns:w="w"><w:comment w:id="0" w:author="Ed"><w:p><w:r><w:t>Nice picture.</w:t></w:r></w:p></w:comment></w:comments>"#.to_vec();
    let b = format!(
        r#"{}<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Look.</w:t></w:r></w:p><w:p>{}</w:p><w:p>{}</w:p>{}{}"#,
        p(Some("Heading1"), "Chapter 1. Pictures"), drawing("rId1", "A red square", ""), drawing("rId2", "", ""),
        p(Some("Heading1"), "Chapter 2. Next"), body(30)
    );
    let mut other = PNG.to_vec();
    other.push(9); // a different picture, so it is stored separately
    let bytes = build_docx_parts(&b, &[
        ("word/_rels/document.xml.rels", rels(&[("rId1", "media/a.png", false), ("rId2", "media/b.png", false)])),
        ("word/media/a.png", PNG.to_vec()), ("word/media/b.png", other), ("word/comments.xml", comments),
    ]);
    let mut prev = preview_from_bytes("p.docx", &bytes).unwrap();
    assert_eq!(prev.chapters[0].counts.images, 2);
    assert_eq!(prev.chapters[0].counts.images_missing_alt, 1);
    assert_eq!(store::store_images(&conn, &dir.0, &book.world_id, &mut prev).unwrap(), 2);
    assert!(prev.images.is_empty(), "the bytes are released once stored");
    assert!(!prev.chapters[0].content.to_string().contains("importKey"));

    let imgs: Vec<_> = prev.chapters[0].content["content"].as_array().unwrap().iter().filter(|n| n["type"] == "image").collect();
    let a = get_asset(&conn, imgs[0]["attrs"]["assetId"].as_str().unwrap()).unwrap();
    assert_eq!((a.mime_type.as_str(), a.alt_text.as_str()), ("image/png", "A red square"), "alt text from the file lands on the asset too");
    assert!(dir.0.join(format!("assets/{}.png", a.id)).exists());

    // committing writes the chapters, the asset references and the author notes
    commit::commit_import(&conn, &book.book_id, "p.docx", "docx", false, prev.chapters.iter().map(commit_input).collect(), prev.para_default.clone()).unwrap();
    let ch = list_chapters(&conn, &book.book_id).unwrap();
    assert_eq!(ch.len(), 2);
    let saved = get_chapter(&conn, &ch[0].id).unwrap();
    assert!(saved.content.contains(&a.id));
    assert!(saved.notes.contains("Nice picture."), "{}", saved.notes);
    // the export alt-text gate sees exactly what the review screen counted
    let missing = images_missing_alt(&conn, &book.book_id).unwrap();
    assert_eq!(missing.iter().map(|m| m.count).sum::<i64>() as usize, prev.chapters[0].counts.images_missing_alt);

    // importing the same file again de-duplicates the stored pictures
    let mut again = preview_from_bytes("p.docx", &bytes).unwrap();
    store::store_images(&conn, &dir.0, &book.world_id, &mut again).unwrap();
    assert_eq!(crate::commands::assets::list_assets(&conn, &book.world_id).unwrap().len(), 2);

    // a placeholder that was never stored is refused at commit
    let unstored = preview_from_bytes("p.docx", &bytes).unwrap();
    assert!(commit::commit_import(&conn, &book.book_id, "p.docx", "docx", false, unstored.chapters.iter().map(commit_input).collect(), None).is_err());
}

#[test]
fn an_unknown_world_stops_the_picture_store_without_writing_files() {
    let conn = crate::db::open_in_memory().unwrap();
    let dir = TmpDir::new();
    let b = format!("{}<w:p>{}</w:p>", p(Some("Heading1"), "Chapter 1"), drawing("rId1", "x", ""));
    let bytes = build_docx_parts(&b, &[("word/_rels/document.xml.rels", rels(&[("rId1", "media/a.png", false)])), ("word/media/a.png", PNG.to_vec())]);
    let mut prev = preview_from_bytes("p.docx", &bytes).unwrap();
    assert!(store::store_images(&conn, &dir.0, "no-such-world", &mut prev).is_err());
    assert_eq!(std::fs::read_dir(dir.0.join("assets")).unwrap().count(), 0);
}

#[test]
fn commit_validates_notes() {
    let conn = crate::db::open_in_memory().unwrap();
    let book = crate::commands::chapters::ensure_default_book(&conn).unwrap();
    let bad = commit::ImportChapter {
        kind: "chapter".into(), number_label: None, title: "x".into(), confidence: None,
        content: serde_json::json!({"type":"doc","content":[{"type":"paragraph"}]}), notes: Some(serde_json::json!({"type":"paragraph"})),
    };
    assert!(commit::commit_import(&conn, &book.book_id, "x.docx", "docx", false, vec![bad], None).is_err());
}

#[test]
fn absurd_numbers_in_the_file_do_not_overflow() {
    let b = format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:rPr><w:sz w:val="4294967295"/></w:rPr><w:t>Chapter 4294967295</w:t></w:r></w:p>{}<w:p><w:r><w:rPr><w:sz w:val="4294967295"/></w:rPr><w:t>Chapter 4294967296</w:t></w:r></w:p>{}<w:p><w:r><w:rPr><w:sz w:val="4294967295"/></w:rPr><w:t>4294967295</w:t></w:r></w:p><w:p><w:r><w:t>4294967296</w:t></w:r></w:p>{}"#,
        body(5), p(Some("Heading1"), "Chapter 99999999999999999999"), body(5)
    );
    let prev = docx(&b, None);
    assert!(!prev.chapters.is_empty());
    let list = format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="255"/><w:numId w:val="7"/></w:numPr></w:pPr><w:r><w:t>deep</w:t></w:r></w:p>"#);
    let prev = docx(&format!("{}{}", p(Some("Heading1"), "Chapter 1"), list), None);
    assert!(prev.chapters[0].content.to_string().contains("deep"));
}

#[test]
fn one_picture_used_thousands_of_times_is_stored_once_in_memory() {
    // 3,200 uses of one 1 MB picture, each with its own description: the bytes must not be copied per use
    let mut big = PNG.to_vec();
    big.extend(std::iter::repeat_n(1u8, 1024 * 1024));
    let mut b = p(Some("Heading1"), "Chapter 1. Many");
    for i in 0..3200 {
        b.push_str(&format!("<w:p>{}</w:p>", drawing("rId1", &format!("alt {i}"), "")));
    }
    let bytes = build_docx_parts(&b, &[("word/_rels/document.xml.rels", rels(&[("rId1", "media/a.png", false)])), ("word/media/a.png", big)]);
    let prev = preview_from_bytes("many.docx", &bytes).unwrap();
    assert_eq!(prev.images.len(), 2, "one real picture plus one shared 'too many uses' entry");
    assert_eq!(prev.images.iter().filter(|i| !i.bytes.is_empty()).count(), 1);
    let c = &prev.chapters[0];
    assert_eq!(c.counts.images, MAX_IMAGE_USES);
    assert_eq!(c.counts.images_skipped, 3200 - MAX_IMAGE_USES);
    let alts: Vec<_> = c.content["content"].as_array().unwrap().iter().filter(|n| n["type"] == "image").take(3).map(|n| n["attrs"]["alt"].as_str().unwrap().to_string()).collect();
    assert_eq!(alts, ["alt 0", "alt 1", "alt 2"], "each use keeps its own alt text");
    assert!(prev.skipped_images.iter().any(|s| s.contains("picture uses")));
}

#[test]
fn comments_in_table_cells_and_contents_lines_are_not_lost() {
    let comments = br#"<?xml version="1.0"?><w:comments xmlns:w="w"><w:comment w:id="0" w:author="A"><w:p><w:r><w:t>In a cell.</w:t></w:r></w:p></w:comment><w:comment w:id="1" w:author="B"><w:p><w:r><w:t>On a contents line.</w:t></w:r></w:p></w:comment></w:comments>"#.to_vec();
    let tbl = r#"<w:tbl><w:tr><w:tc><w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Cell text</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;
    let toc = r#"<w:p><w:pPr><w:pStyle w:val="TOC1"/></w:pPr><w:commentRangeStart w:id="1"/><w:r><w:t>Chapter 1 ... 3</w:t></w:r></w:p>"#;
    let b = format!("{}{}{}{}{}", toc, p(Some("Heading1"), "Chapter 1. A"), tbl, body(5), p(Some("Heading1"), "Chapter 2. B"));
    let prev = preview_from_bytes("c.docx", &build_docx_parts(&b, &[("word/comments.xml", comments)])).unwrap();
    let all: String = prev.chapters.iter().filter_map(|c| c.notes.as_ref()).map(|n| n.to_string()).collect();
    assert!(all.contains("In a cell.") && all.contains("On a contents line."), "{all}");
    assert_eq!(prev.chapters.iter().map(|c| c.counts.comments).sum::<usize>(), 2);

    let odt = r#"<text:h text:outline-level="1">Chapter 1. A</text:h><table:table><table:table-row><table:table-cell><text:p>x<office:annotation><dc:creator>Z</dc:creator><text:p>ODT cell note.</text:p></office:annotation></text:p></table:table-cell></table:table-row></table:table>"#;
    let prev = preview_from_bytes("c.odt", &build_odt("", odt)).unwrap();
    assert!(prev.chapters[0].notes.as_ref().unwrap().to_string().contains("ODT cell note."));
}

#[test]
fn unreadable_notes_or_comments_parts_are_errors_not_silent_losses() {
    let b = format!("{}<w:p><w:r><w:t>x</w:t></w:r><w:r><w:footnoteReference w:id=\"2\"/></w:r></w:p>", p(Some("Heading1"), "Chapter 1"));
    for part in ["word/footnotes.xml", "word/endnotes.xml", "word/comments.xml"] {
        let bad = build_docx_parts(&b, &[(part, b"<w:footnotes><w:footnote w:id=\"2\"><w:p></w:q>".to_vec())]);
        assert!(preview_from_bytes("x.docx", &bad).is_err(), "{part}");
        let not_utf8 = build_docx_parts(&b, &[(part, vec![0xff, 0xfe, 0x00])]);
        assert!(preview_from_bytes("x.docx", &not_utf8).is_err(), "{part}");
    }
}

#[test]
fn an_odt_subtitle_inheriting_from_heading_is_not_a_chapter() {
    let styles = br#"<?xml version="1.0"?><office:document-styles xmlns:office="o" xmlns:style="s" xmlns:fo="f"><office:styles><style:style style:name="Heading" style:family="paragraph"/><style:style style:name="Title" style:family="paragraph" style:parent-style-name="Heading"/><style:style style:name="Subtitle" style:family="paragraph" style:parent-style-name="Heading"/></office:styles></office:document-styles>"#.to_vec();
    let mut b = String::from(r#"<text:p text:style-name="Title">The Salt Road</text:p><text:p text:style-name="Subtitle">A novel</text:p>"#);
    for i in 1..=3 {
        b.push_str(&format!(r#"<text:h text:outline-level="1">Chapter {i}. T{i}</text:h><text:p>{}.</text:p>"#, words(150)));
    }
    let prev = preview_from_bytes("s.odt", &super::odt::tests::build_odt_parts("", &b, &[("styles.xml", styles)])).unwrap();
    assert_eq!(prev.chapters.len(), 4, "{:?}", rows(&prev));
    assert_eq!(prev.chapters[0].kind, "front_matter");
    assert!(extract(&prev.chapters[0]).contains("A novel"));
    assert_eq!(rows(&prev)[1], r("chapter", Some("1"), "T1"));
}

#[test]
fn drawings_that_are_not_pictures_are_listed_not_dropped() {
    let shape = r#"<w:r><w:drawing><wp:inline><wp:docPr id="1" name="Chart 1"/><a:graphic><a:graphicData uri="chart"/></a:graphic></wp:inline></w:drawing></w:r>"#;
    let b = format!("{}<w:p>{shape}</w:p>", p(Some("Heading1"), "Chapter 1. Charts"));
    let prev = docx(&b, None);
    assert_eq!(prev.chapters[0].counts.images_skipped, 1);
    assert!(prev.skipped_images.iter().any(|s| s.contains("chart, shape or other drawing")), "{:?}", prev.skipped_images);
    // a text box is text, not a lost drawing
    let tb = r#"<w:r><w:drawing><wp:inline><wps:txbx><w:txbxContent><w:p><w:r><w:t>Boxed words</w:t></w:r></w:p></w:txbxContent></wps:txbx></wp:inline></w:drawing></w:r>"#;
    let prev = docx(&format!("{}<w:p>{tb}</w:p>", p(Some("Heading1"), "Chapter 1. Box")), None);
    assert!(extract(&prev.chapters[0]).contains("Boxed words"));
    assert_eq!(prev.chapters[0].counts.images_skipped, 0);

    let odt = r#"<text:h text:outline-level="1">Chapter 1. C</text:h><text:p>See <draw:frame><draw:object xlink:href="Object 1"/></draw:frame> here.</text:p>"#;
    let prev = preview_from_bytes("c.odt", &build_odt("", odt)).unwrap();
    assert_eq!(prev.chapters[0].counts.images_skipped, 1);
    assert!(prev.skipped_images.iter().any(|s| s.contains("chart or embedded object")));
}

#[test]
fn a_picture_matching_an_already_described_asset_is_not_counted_as_missing_alt() {
    use crate::commands::assets::{import_asset_bytes, update_asset_alt};
    let conn = crate::db::open_in_memory().unwrap();
    let book = crate::commands::chapters::ensure_default_book(&conn).unwrap();
    let dir = TmpDir::new();
    let asset = import_asset_bytes(&conn, &dir.0, &book.world_id, "known.png", PNG).unwrap();
    update_asset_alt(&conn, &asset.id, "A red square").unwrap();
    let b = format!("{}<w:p>{}</w:p>", p(Some("Heading1"), "Chapter 1. Pic"), drawing("rId1", "", ""));
    let bytes = build_docx_parts(&b, &[("word/_rels/document.xml.rels", rels(&[("rId1", "media/a.png", false)])), ("word/media/a.png", PNG.to_vec())]);
    let mut prev = preview_from_bytes("p.docx", &bytes).unwrap();
    assert_eq!(prev.chapters[0].counts.images_missing_alt, 1, "the file itself has no description");
    store::store_images(&conn, &dir.0, &book.world_id, &mut prev).unwrap();
    assert_eq!(prev.chapters[0].counts.images_missing_alt, 0, "the matching asset already has alt text, which the export gate accepts");
    let img = prev.chapters[0].content["content"].as_array().unwrap().iter().find(|n| n["type"] == "image").unwrap();
    assert_eq!(img["attrs"]["alt"], "A red square");
    assert_eq!(img["attrs"]["assetId"], asset.id.as_str());
}
