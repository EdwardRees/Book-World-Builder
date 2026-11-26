use super::*;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::HashMap;
use std::io::{Read, Seek};

/// Maps style ids to heading levels using word/styles.xml.
fn heading_styles(xml: &str) -> HashMap<String, u8> {
    let mut map = HashMap::new();
    let mut reader = Reader::from_str(xml);
    let mut cur_id: Option<String> = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                "style" => {
                    cur_id = attr(&e, "styleId");
                }
                "name" => {
                    if let (Some(id), Some(name)) = (&cur_id, attr(&e, "val")) {
                        if let Some(l) = level_from_name(&name).or_else(|| level_from_name(id)) {
                            map.insert(id.clone(), l);
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    map
}

fn level_from_name(name: &str) -> Option<u8> {
    let n = name.to_lowercase();
    if n == "title" {
        return Some(1);
    }
    let rest = n.strip_prefix("heading")?.trim();
    rest.parse::<u8>().ok().filter(|l| (1..=9).contains(l)).or(Some(1).filter(|_| rest.is_empty()))
}

fn on(e: &quick_xml::events::BytesStart) -> bool {
    !matches!(attr(e, "val").as_deref(), Some("0") | Some("false") | Some("none"))
}

pub fn parse<R: Read + Seek>(reader: R) -> DbResult<Parsed> {
    let mut zip = open_zip(reader)?;
    let doc_xml = read_zip_entry(&mut zip, "word/document.xml")?
        .ok_or_else(|| DbError::Invalid("This .docx has no word/document.xml.".into()))?;
    let styles = read_zip_entry(&mut zip, "word/styles.xml")?.map(|s| heading_styles(&s)).unwrap_or_default();

    let mut out = Parsed::default();
    let mut rd = Reader::from_str(&doc_xml);
    let mut para: Option<Para> = None;
    let mut style_id: Option<String> = None;
    let mut numbered = false;
    let (mut in_ppr, mut in_run, mut in_rpr, mut in_t) = (false, false, false, false);
    let mut skip_depth = 0usize; // inside w:del / w:moveFrom
    let mut fmt = Run::default();

    loop {
        let ev = rd.read_event().map_err(xml_err)?;
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let is_empty = matches!(ev, Event::Empty(_));
                let name = e.local_name();
                match name.as_ref() {
                    "del" | "moveFrom" => {
                        out.tracked_changes_found = true;
                        if !is_empty {
                            skip_depth += 1;
                        }
                    }
                    "ins" | "moveTo" => out.tracked_changes_found = true,
                    _ if skip_depth > 0 => {}
                    "p" => {
                        if !is_empty {
                            para = Some(Para::new(ParaKind::Normal));
                            style_id = None;
                            numbered = false;
                        }
                    }
                    "pPr" => in_ppr = !is_empty,
                    "pStyle" if in_ppr => style_id = attr(e, "val"),
                    "numPr" if in_ppr => numbered = true,
                    "r" => {
                        in_run = !is_empty;
                        fmt = Run::default();
                    }
                    "rPr" if in_run => in_rpr = !is_empty,
                    "b" if in_rpr => fmt.bold = on(e),
                    "i" if in_rpr => fmt.italic = on(e),
                    "u" if in_rpr => fmt.underline = on(e),
                    "smallCaps" if in_rpr => fmt.small_caps = on(e),
                    "t" if in_run && !is_empty => in_t = true,
                    "tab" if in_run && !in_rpr => {
                        if let Some(p) = para.as_mut() {
                            p.push(Run { text: " ".into(), ..fmt.clone() });
                        }
                    }
                    "br" | "cr" if in_run => {
                        if attr(e, "type").as_deref() != Some("page") {
                            if let Some(p) = para.as_mut() {
                                p.push(Run { text: "\n".into(), ..fmt.clone() });
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::End(ref e) => match e.local_name().as_ref() {
                "del" | "moveFrom" => skip_depth = skip_depth.saturating_sub(1),
                _ if skip_depth > 0 => {}
                "pPr" => in_ppr = false,
                "rPr" => in_rpr = false,
                "r" => in_run = false,
                "t" => in_t = false,
                "p" => {
                    if let Some(mut p) = para.take() {
                        let heading = style_id.as_ref().and_then(|s| styles.get(s)).copied()
                            .or_else(|| style_id.as_deref().and_then(level_from_name));
                        p.kind = match (heading, numbered) {
                            (Some(l), _) => ParaKind::Heading(l),
                            (None, true) => ParaKind::ListItem,
                            _ => ParaKind::Normal,
                        };
                        // A table of contents repeats chapter headings; it must not create chapters.
                        let is_toc = style_id.as_deref().map(str::to_lowercase).is_some_and(|s| {
                            s.strip_prefix("toc").is_some_and(|r| r.is_empty() || r.starts_with(|c: char| c.is_ascii_digit() || c == ' ') || r == "heading")
                        });
                        if !is_toc {
                            out.paras.push(p);
                        }
                    }
                }
                _ => {}
            },
            Event::Text(ref t) if in_t && skip_depth == 0 => {
                if let Some(p) = para.as_mut() {
                    p.push(Run { text: t.to_string(), ..fmt.clone() });
                }
            }
            Event::GeneralRef(ref r) if in_t && skip_depth == 0 => {
                if let Some(p) = para.as_mut() {
                    p.push(Run { text: resolve_ref(r), ..fmt.clone() });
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

    /// Builds a minimal .docx in memory from body XML (and optional styles.xml).
    pub fn build_docx(body: &str, styles: Option<&str>) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("word/document.xml", o).unwrap();
            write!(z, r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#).unwrap();
            if let Some(s) = styles {
                z.start_file("word/styles.xml", o).unwrap();
                write!(z, r#"<?xml version="1.0"?><w:styles xmlns:w="x">{s}</w:styles>"#).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    pub fn p(style: Option<&str>, text: &str) -> String {
        let st = style.map(|s| format!(r#"<w:pPr><w:pStyle w:val="{s}"/></w:pPr>"#)).unwrap_or_default();
        format!(r#"<w:p>{st}<w:r><w:t>{text}</w:t></w:r></w:p>"#)
    }

    #[test]
    fn parses_text_formatting_and_entities() {
        let body = r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Bold &amp; </w:t></w:r><w:r><w:rPr><w:i/><w:smallCaps/></w:rPr><w:t xml:space="preserve">it “q”</w:t></w:r></w:p>"#;
        let parsed = parse(std::io::Cursor::new(build_docx(body, None))).unwrap();
        assert_eq!(parsed.paras.len(), 1);
        let r = &parsed.paras[0].runs;
        assert_eq!(r[0].text, "Bold & ");
        assert!(r[0].bold && !r[0].italic);
        assert!(r[1].italic && r[1].small_caps);
        assert_eq!(r[1].text, "it “q”");
    }

    #[test]
    fn heading_styles_resolved_by_name_and_id() {
        let styles = r#"<w:style w:styleId="Kapitel"><w:name w:val="heading 1"/></w:style>"#;
        let body = format!("{}{}{}", p(Some("Kapitel"), "A"), p(Some("Heading2"), "B"), p(None, "C"));
        let parsed = parse(std::io::Cursor::new(build_docx(&body, Some(styles)))).unwrap();
        let kinds: Vec<_> = parsed.paras.iter().map(|p| p.kind).collect();
        assert_eq!(kinds, [ParaKind::Heading(1), ParaKind::Heading(2), ParaKind::Normal]);
    }

    #[test]
    fn tracked_changes_accepted_and_flagged() {
        let body = r#"<w:p><w:r><w:t>Keep </w:t></w:r><w:del><w:r><w:delText>gone</w:delText></w:r></w:del><w:ins><w:r><w:t>added</w:t></w:r></w:ins></w:p>"#;
        let parsed = parse(std::io::Cursor::new(build_docx(body, None))).unwrap();
        assert!(parsed.tracked_changes_found);
        assert_eq!(parsed.paras[0].text(), "Keep added");
    }

    #[test]
    fn rejects_non_zip() {
        assert!(parse(std::io::Cursor::new(b"hello".to_vec())).is_err());
    }
}
