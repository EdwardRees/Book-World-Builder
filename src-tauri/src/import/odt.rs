use super::*;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;
use std::io::{Read, Seek};

#[derive(Clone, Copy, Default)]
struct Fmt {
    bold: bool,
    italic: bool,
    underline: bool,
    small_caps: bool,
}

pub fn parse<R: Read + Seek>(reader: R) -> DbResult<Parsed> {
    let mut zip = open_zip(reader)?;
    let xml = read_zip_entry(&mut zip, "content.xml")?
        .ok_or_else(|| DbError::Invalid("This .odt has no content.xml.".into()))?;

    let mut out = Parsed::default();
    let mut rd = Reader::from_str(&xml);
    let mut styles: HashMap<String, Fmt> = HashMap::new();
    let mut cur_style: Option<String> = None;
    let mut para: Option<Para> = None;
    let mut para_fmt = Fmt::default();
    let mut para_kind = ParaKind::Normal;
    let mut span_stack: Vec<Fmt> = vec![];
    let mut list_depth = 0usize;
    let mut skip_depth = 0usize; // tracked-changes block, footnotes

    let run = |text: String, f: Fmt| Run { text, bold: f.bold, italic: f.italic, underline: f.underline, small_caps: f.small_caps };

    loop {
        let ev = rd.read_event().map_err(xml_err)?;
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let is_empty = matches!(ev, Event::Empty(_));
                let name = e.local_name();
                match name.as_ref() {
                    "tracked-changes" | "note" | "annotation" | "table-of-content" | "title" | "desc" => {
                        if name.as_ref() == "tracked-changes" {
                            out.tracked_changes_found = true;
                        }
                        if !is_empty {
                            skip_depth += 1;
                        }
                    }
                    _ if skip_depth > 0 => {}
                    "style" => {
                        cur_style = attr(e, "name");
                        if let Some(n) = &cur_style {
                            styles.entry(n.clone()).or_default();
                        }
                        if is_empty {
                            cur_style = None;
                        }
                    }
                    "text-properties" => {
                        if let Some(n) = &cur_style {
                            let f = styles.entry(n.clone()).or_default();
                            f.bold = matches!(attr(e, "font-weight").as_deref(), Some("bold") | Some("700") | Some("800") | Some("900"));
                            f.italic = matches!(attr(e, "font-style").as_deref(), Some("italic") | Some("oblique"));
                            f.underline = attr(e, "text-underline-style").is_some_and(|v| v != "none");
                            f.small_caps = attr(e, "font-variant").as_deref() == Some("small-caps");
                        }
                    }
                    "list" => list_depth += 1,
                    "p" | "h" => {
                        let is_h = name.as_ref() == "h";
                        para_fmt = attr(e, "style-name").and_then(|s| styles.get(&s).copied()).unwrap_or_default();
                        para_kind = if is_h {
                            ParaKind::Heading(attr(e, "outline-level").and_then(|l| l.parse().ok()).unwrap_or(1))
                        } else if list_depth > 0 {
                            ParaKind::ListItem
                        } else {
                            ParaKind::Normal
                        };
                        span_stack.clear();
                        if is_empty {
                            out.paras.push(Para::new(para_kind));
                        } else {
                            para = Some(Para::new(para_kind));
                        }
                    }
                    "span" if !is_empty => {
                        let base = span_stack.last().copied().unwrap_or(para_fmt);
                        let f = attr(e, "style-name").and_then(|s| styles.get(&s).copied());
                        span_stack.push(match f {
                            Some(f) => Fmt {
                                bold: base.bold || f.bold,
                                italic: base.italic || f.italic,
                                underline: base.underline || f.underline,
                                small_caps: base.small_caps || f.small_caps,
                            },
                            None => base,
                        });
                    }
                    "s" => {
                        let n: usize = attr(e, "c").and_then(|c| c.parse().ok()).unwrap_or(1);
                        let f = span_stack.last().copied().unwrap_or(para_fmt);
                        if let Some(p) = para.as_mut() {
                            p.push(run(" ".repeat(n), f));
                        }
                    }
                    "tab" => {
                        let f = span_stack.last().copied().unwrap_or(para_fmt);
                        if let Some(p) = para.as_mut() {
                            p.push(run(" ".into(), f));
                        }
                    }
                    "line-break" => {
                        let f = span_stack.last().copied().unwrap_or(para_fmt);
                        if let Some(p) = para.as_mut() {
                            p.push(run("\n".into(), f));
                        }
                    }
                    _ => {}
                }
            }
            Event::End(ref e) => match e.local_name().as_ref() {
                "tracked-changes" | "note" | "annotation" | "table-of-content" | "title" | "desc" => skip_depth = skip_depth.saturating_sub(1),
                _ if skip_depth > 0 => {}
                "style" => cur_style = None,
                "list" => list_depth = list_depth.saturating_sub(1),
                "span" => {
                    span_stack.pop();
                }
                "p" | "h" => {
                    if let Some(mut p) = para.take() {
                        p.kind = para_kind;
                        out.paras.push(p);
                    }
                }
                _ => {}
            },
            Event::Text(ref t) if skip_depth == 0 => {
                let f = span_stack.last().copied().unwrap_or(para_fmt);
                if let Some(p) = para.as_mut() {
                    p.push(run(t.to_string(), f));
                }
            }
            Event::GeneralRef(ref r) if skip_depth == 0 => {
                let f = span_stack.last().copied().unwrap_or(para_fmt);
                if let Some(p) = para.as_mut() {
                    p.push(run(resolve_ref(r), f));
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    pub fn build_odt(auto_styles: &str, body: &str) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file("content.xml", zip::write::SimpleFileOptions::default()).unwrap();
            write!(z, r#"<?xml version="1.0"?><office:document-content xmlns:office="o" xmlns:text="t" xmlns:style="s" xmlns:fo="f"><office:automatic-styles>{auto_styles}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"#).unwrap();
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn parses_headings_spans_and_spacing() {
        let styles = r#"<style:style style:name="T1"><style:text-properties fo:font-weight="bold"/></style:style>"#;
        let body = r#"<text:h text:outline-level="1">Chapter 1. Start</text:h><text:p>A <text:span text:style-name="T1">bold</text:span>   <text:s text:c="2"/>x &amp; y</text:p><text:p/>"#;
        let parsed = parse(std::io::Cursor::new(build_odt(styles, body))).unwrap();
        assert_eq!(parsed.paras.len(), 3);
        assert_eq!(parsed.paras[0].kind, ParaKind::Heading(1));
        let runs = &parsed.paras[1].runs;
        assert!(runs.iter().any(|r| r.bold && r.text == "bold"));
        assert!(parsed.paras[1].text().ends_with("x & y"));
    }

    #[test]
    fn tracked_changes_and_footnotes_skipped() {
        let body = r#"<text:tracked-changes><text:changed-region><text:deletion><text:p>deleted</text:p></text:deletion></text:changed-region></text:tracked-changes><text:p>Kept<text:note><text:note-body><text:p>footnote</text:p></text:note-body></text:note></text:p>"#;
        let parsed = parse(std::io::Cursor::new(build_odt("", body))).unwrap();
        assert!(parsed.tracked_changes_found);
        assert_eq!(parsed.paras.len(), 1);
        assert_eq!(parsed.paras[0].text(), "Kept");
    }

    #[test]
    fn list_items() {
        let body = r#"<text:list><text:list-item><text:p>one</text:p></text:list-item></text:list><text:p>after</text:p>"#;
        let parsed = parse(std::io::Cursor::new(build_odt("", body))).unwrap();
        assert_eq!(parsed.paras[0].kind, ParaKind::ListItem);
        assert_eq!(parsed.paras[1].kind, ParaKind::Normal);
    }
}
