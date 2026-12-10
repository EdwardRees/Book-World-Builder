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
    size_hp: Option<u32>,
}

#[derive(Clone, Default)]
struct St {
    parent: Option<String>,
    fmt: Fmt,
    centered: bool,
    break_before: bool,
    pfmt: ParaFormat,
    /// From styles.xml: used for paragraph cues only, never as run formatting (the exporter keeps
    /// formatting in named styles, so applying them would mark every run).
    named: bool,
}

#[derive(Default)]
struct Styles {
    map: HashMap<String, St>,
    /// list style -> 0-based level -> (ordered, start)
    lists: HashMap<String, HashMap<u8, (bool, i64)>>,
}

#[derive(Default)]
struct PRes {
    heading: Option<u8>,
    fmt: ParaFormat,
    centered: bool,
    break_before: bool,
    bold: bool,
    size_hp: Option<u32>,
    scene_break: bool,
}

/// `Heading_20_1` -> `Heading 1`.
fn decode_name(n: &str) -> String {
    n.replace("_20_", " ").replace("_5f_", "_")
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

fn pt_to_hp(v: &str) -> Option<u32> {
    let n = v.trim().strip_suffix("pt")?.parse::<f64>().ok()?;
    if n.is_finite() && n > 0.0 && n < 1000.0 { Some((n * 2.0).round() as u32) } else { None }
}

/// An ODF length (`pt`, `in`, `cm`, `mm`, `px` at 96dpi) in points.
fn length_to_pt(v: &str) -> Option<f64> {
    let v = v.trim();
    let (num, k) = [("pt", 1.0), ("in", 72.0), ("cm", 72.0 / 2.54), ("mm", 72.0 / 25.4), ("px", 0.75)]
        .into_iter()
        .find_map(|(u, k)| v.strip_suffix(u).map(|n| (n, k)))?;
    let n = num.trim().parse::<f64>().ok()?;
    n.is_finite().then_some(n * k)
}

/// `fo:line-height` as a multiplier: only percentages (`150%`); fixed lengths are ignored.
fn line_height_mult(v: &str) -> Option<f64> {
    let n = v.trim().strip_suffix('%')?.trim().parse::<f64>().ok()?;
    n.is_finite().then_some(n / 100.0)
}

fn read_pfmt(e: &quick_xml::events::BytesStart) -> ParaFormat {
    let len = |n: &str| attr(e, n).as_deref().and_then(length_to_pt);
    ParaFormat {
        indent_first: len("text-indent"),
        indent_left: len("margin-left"),
        indent_right: len("margin-right"),
        space_before: len("margin-top"),
        space_after: len("margin-bottom"),
        line_height: attr(e, "line-height").as_deref().and_then(line_height_mult),
        align: attr(e, "text-align").and_then(|a| match a.as_str() {
            "start" | "left" => Some("left".to_string()),
            "end" | "right" => Some("right".to_string()),
            "center" | "justify" => Some(a),
            _ => None,
        }),
    }
}

impl Styles {
    fn resolve_para(&self, name: Option<&str>) -> PRes {
        let mut r = PRes::default();
        let mut cur = name.map(str::to_string);
        let mut hops = 0;
        while let Some(n) = cur.take() {
            hops += 1;
            if hops > 8 {
                break;
            }
            let decoded = decode_name(&n);
            if r.heading.is_none() {
                // LibreOffice's Title, Subtitle and similar styles inherit from a bare "Heading" style, which
                // must not make them chapter headings; only "Heading N", Title and chapter styles count.
                r.heading = super::docx::level_from_name(&decoded).filter(|_| norm(&decoded) != "heading");
            }
            if norm(&decoded) == "scenebreak" {
                r.scene_break = true;
            }
            let Some(s) = self.map.get(&n) else { break };
            r.centered |= s.centered;
            r.fmt = r.fmt.merged_over(&s.pfmt);
            r.break_before |= s.break_before;
            r.bold |= s.fmt.bold;
            if r.size_hp.is_none() {
                r.size_hp = s.fmt.size_hp;
            }
            cur = s.parent.clone();
        }
        r
    }

    /// Run formatting of a character or paragraph style that came from content.xml.
    fn run_fmt(&self, name: &str) -> Option<Fmt> {
        self.map.get(name).filter(|s| !s.named).map(|s| s.fmt)
    }
}

fn read_styles(xml: &str, named: bool, into: &mut Styles) {
    let mut rd = Reader::from_str(xml);
    let mut cur: Option<String> = None;
    let mut cur_list: Option<String> = None;
    loop {
        let ev = rd.read_event();
        match ev {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let empty = matches!(ev, Ok(Event::Empty(_)));
                match e.local_name().as_ref() {
                    "style" => {
                        cur = attr(e, "name");
                        if let Some(n) = &cur {
                            let st = into.map.entry(n.clone()).or_default();
                            st.named = named;
                            st.parent = attr(e, "parent-style-name");
                            if attr(e, "master-page-name").is_some_and(|m| !m.is_empty()) {
                                st.break_before = true;
                            }
                        }
                        if empty {
                            cur = None;
                        }
                    }
                    "text-properties" => {
                        if let Some(st) = cur.as_ref().and_then(|n| into.map.get_mut(n)) {
                            st.fmt.bold = matches!(attr(e, "font-weight").as_deref(), Some("bold") | Some("700") | Some("800") | Some("900"));
                            st.fmt.italic = matches!(attr(e, "font-style").as_deref(), Some("italic") | Some("oblique"));
                            st.fmt.underline = attr(e, "text-underline-style").is_some_and(|v| v != "none");
                            st.fmt.small_caps = attr(e, "font-variant").as_deref() == Some("small-caps");
                            st.fmt.size_hp = attr(e, "font-size").as_deref().and_then(pt_to_hp);
                        }
                    }
                    "paragraph-properties" => {
                        if let Some(st) = cur.as_ref().and_then(|n| into.map.get_mut(n)) {
                            st.centered = attr(e, "text-align").as_deref() == Some("center");
                            st.pfmt = read_pfmt(e);
                            if attr(e, "break-before").as_deref() == Some("page") {
                                st.break_before = true;
                            }
                        }
                    }
                    "list-style" => {
                        cur_list = attr(e, "name");
                        if let Some(n) = &cur_list {
                            into.lists.entry(n.clone()).or_default();
                        }
                        if empty {
                            cur_list = None;
                        }
                    }
                    "list-level-style-number" | "list-level-style-bullet" | "list-level-style-image" => {
                        if let Some(l) = cur_list.as_ref().and_then(|n| into.lists.get_mut(n)) {
                            let level: u8 = attr(e, "level").and_then(|v| v.parse::<u8>().ok()).unwrap_or(1).clamp(1, 10) - 1;
                            let ordered = e.local_name().as_ref() == "list-level-style-number";
                            let start = attr(e, "start-value").and_then(|v| v.parse::<i64>().ok()).unwrap_or(1).max(0);
                            l.insert(level, (ordered, start));
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                "style" => cur = None,
                "list-style" => cur_list = None,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
}

#[derive(PartialEq)]
enum CollectorKind {
    Note,
    Comment,
}

struct Collector {
    kind: CollectorKind,
    author: String,
    paras: Vec<Para>,
    saved_lists: Vec<(Option<String>, String)>,
}

struct PS {
    para: Para,
    fmt: Fmt,
    spans: Vec<Fmt>,
}

#[derive(Default)]
struct Frame {
    href: Option<String>,
    title: String,
    desc: String,
    /// The frame holds a chart or other embedded object.
    object: bool,
}

fn note_runs(paras: Vec<Para>) -> Vec<Run> {
    let mut merged = Para::new(ParaKind::Normal);
    let mut first = true;
    for p in paras {
        if p.is_blank() {
            continue;
        }
        if !first {
            merged.push(Run { text: "\n".into(), ..Default::default() });
        }
        first = false;
        for r in p.runs.into_iter().filter(|r| r.image.is_none() && r.note.is_none()) {
            merged.push(r);
        }
    }
    merged.runs
}

pub fn parse<R: Read + Seek>(reader: R) -> DbResult<Parsed> {
    let mut pkg = open_package(reader)?;
    let xml = pkg.read_xml("content.xml")?
        .ok_or_else(|| DbError::Invalid("This .odt has no content.xml.".into()))?;

    let mut styles = Styles::default();
    if let Ok(Some(s)) = pkg.read_xml("styles.xml") {
        read_styles(&s, true, &mut styles);
    }
    read_styles(&xml, false, &mut styles);

    let mut out = Parsed::default();
    let mut image_cache: HashMap<String, usize> = HashMap::new();
    let (mut uses, mut overflow, mut shape): (usize, Option<usize>, Option<usize>) = (0, None, None);
    let mut rd = Reader::from_str(&xml);
    let mut pstack: Vec<PS> = vec![];
    let mut collectors: Vec<Collector> = vec![];
    let mut frames: Vec<Frame> = vec![];
    let mut lists: Vec<(Option<String>, String)> = vec![]; // (style name, top-level id)
    let mut list_counter = 0usize;
    let mut skip_depth = 0usize; // tracked changes, generated contents index
    let (mut in_citation, mut in_creator, mut in_date) = (false, false, false);
    let mut alt_cap: Option<bool> = None; // Some(false)=svg:title, Some(true)=svg:desc
    let mut tbl_depth = 0usize;
    let mut cell: Option<Vec<Run>> = None;
    let mut row: Vec<Vec<Run>> = vec![];
    let mut first_row = true;
    let mut orphans: Vec<usize> = vec![];
    let mut row_comments: Vec<usize> = vec![]; // comments on paragraphs inside table cells ride on the row

    let mk = |text: String, f: Fmt| Run { text, bold: f.bold, italic: f.italic, underline: f.underline, small_caps: f.small_caps, size_hp: f.size_hp, ..Default::default() };

    loop {
        let ev = rd.read_event().map_err(xml_err)?;
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let is_empty = matches!(ev, Event::Empty(_));
                let local = e.local_name();
                let name: &str = local.as_ref();
                match name {
                    "tracked-changes" | "table-of-content" => {
                        if name == "tracked-changes" {
                            out.tracked_changes_found = true;
                        }
                        if !is_empty {
                            skip_depth += 1;
                        }
                        continue;
                    }
                    _ => {}
                }
                if skip_depth > 0 {
                    continue;
                }
                match name {
                    "note" if !is_empty => {
                        collectors.push(Collector { kind: CollectorKind::Note, author: String::new(), paras: vec![], saved_lists: std::mem::take(&mut lists) });
                    }
                    "annotation" if !is_empty => {
                        collectors.push(Collector { kind: CollectorKind::Comment, author: String::new(), paras: vec![], saved_lists: std::mem::take(&mut lists) });
                    }
                    "note-citation" if !is_empty => in_citation = true,
                    "creator" if !is_empty && !collectors.is_empty() => in_creator = true,
                    "date" | "date-string" if !is_empty && !collectors.is_empty() => in_date = true,
                    "title" | "desc" if !is_empty => alt_cap = Some(name == "desc"),
                    "table" if !is_empty => tbl_depth += 1,
                    "table-row" if tbl_depth == 1 => row.clear(),
                    "table-cell" if tbl_depth == 1 && !is_empty => cell = Some(vec![]),
                    "list" => {
                        let own = attr(e, "style-name");
                        let style = own.or_else(|| lists.last().and_then(|l| l.0.clone()));
                        let id = match lists.first() {
                            Some(top) => top.1.clone(),
                            None => {
                                list_counter += 1;
                                format!("{}#{list_counter}", style.clone().unwrap_or_default())
                            }
                        };
                        lists.push((style, id));
                    }
                    "p" | "h" => {
                        let is_h = name == "h";
                        let style_name = attr(e, "style-name");
                        let pres = styles.resolve_para(style_name.as_deref());
                        let mut para = Para::new(ParaKind::Normal);
                        para.kind = if is_h {
                            ParaKind::Heading(attr(e, "outline-level").and_then(|l| l.parse().ok()).unwrap_or(1))
                        } else if let Some(l) = pres.heading {
                            ParaKind::Heading(l)
                        } else if !lists.is_empty() && tbl_depth == 0 {
                            ParaKind::ListItem
                        } else {
                            ParaKind::Normal
                        };
                        if matches!(para.kind, ParaKind::ListItem) {
                            let level = (lists.len() - 1).min(8) as u8;
                            let (style, id) = lists.last().cloned().unwrap_or_default();
                            let (ordered, start) = style.as_ref().and_then(|s| styles.lists.get(s)).and_then(|m| m.get(&level)).copied().unwrap_or((false, 1));
                            para.list = Some(ListInfo { ordered, level, id: if let Some(top) = lists.first() { top.1.clone() } else { id }, start });
                        }
                        para.style = style_name.clone();
                        para.scene_break_style = pres.scene_break;
                        para.centered = pres.centered;
                        para.fmt = pres.fmt.clone().normalised();
                        para.page_break_before = pres.break_before;
                        para.style_bold = pres.bold;
                        para.style_size_hp = pres.size_hp;
                        let fmt = style_name.as_deref().and_then(|s| styles.run_fmt(s)).unwrap_or_default();
                        if is_empty {
                            if tbl_depth == 0 && collectors.is_empty() {
                                out.paras.push(para);
                            }
                        } else {
                            pstack.push(PS { para, fmt, spans: vec![] });
                        }
                    }
                    "span" if !is_empty => {
                        if let Some(ps) = pstack.last_mut() {
                            let base = ps.spans.last().copied().unwrap_or(ps.fmt);
                            let f = attr(e, "style-name").and_then(|s| styles.run_fmt(&s));
                            ps.spans.push(match f {
                                Some(f) => Fmt {
                                    bold: base.bold || f.bold,
                                    italic: base.italic || f.italic,
                                    underline: base.underline || f.underline,
                                    small_caps: base.small_caps || f.small_caps,
                                    size_hp: f.size_hp.or(base.size_hp),
                                },
                                None => base,
                            });
                        }
                    }
                    "s" | "tab" | "line-break" => {
                        if let Some(ps) = pstack.last_mut() {
                            let f = ps.spans.last().copied().unwrap_or(ps.fmt);
                            let text = match name {
                                "s" => " ".repeat(attr(e, "c").and_then(|c| c.parse::<usize>().ok()).unwrap_or(1).min(500)),
                                "tab" => " ".to_string(),
                                _ => "\n".to_string(),
                            };
                            ps.para.push(mk(text, f));
                        }
                    }
                    "frame" if !is_empty => frames.push(Frame::default()),
                    "object" | "object-ole" => {
                        if let Some(f) = frames.last_mut() {
                            f.object = true;
                        }
                    }
                    "image" => {
                        if let Some(f) = frames.last_mut() {
                            if f.href.is_none() {
                                f.href = attr(e, "href");
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::End(ref e) => {
                let local = e.local_name();
                let name: &str = local.as_ref();
                if matches!(name, "tracked-changes" | "table-of-content") {
                    skip_depth = skip_depth.saturating_sub(1);
                    continue;
                }
                if skip_depth > 0 {
                    continue;
                }
                match name {
                    "note-citation" => in_citation = false,
                    "creator" => in_creator = false,
                    "date" | "date-string" => in_date = false,
                    "title" | "desc" => alt_cap = None,
                    "list" => {
                        lists.pop();
                    }
                    "span" => {
                        if let Some(ps) = pstack.last_mut() {
                            ps.spans.pop();
                        }
                    }
                    "p" | "h" => {
                        let Some(ps) = pstack.pop() else { continue };
                        let para = ps.para;
                        if let Some(c) = collectors.last_mut() {
                            c.paras.push(para);
                        } else if tbl_depth > 0 && pstack.is_empty() {
                            row_comments.extend(para.comments.iter().copied());
                            if let Some(c) = cell.as_mut() {
                                if !c.is_empty() && !para.is_blank() {
                                    c.push(Run { text: " ".into(), ..Default::default() });
                                }
                                c.extend(para.runs);
                            }
                        } else {
                            out.paras.push(para);
                        }
                    }
                    "note" => {
                        if let Some(c) = collectors.pop() {
                            lists = c.saved_lists;
                            let runs = note_runs(c.paras);
                            if !runs.is_empty() {
                                out.notes.push(Note { runs });
                                if let Some(ps) = pstack.last_mut() {
                                    ps.para.runs.push(Run { note: Some(out.notes.len() - 1), ..Default::default() });
                                }
                            }
                        }
                    }
                    "annotation" => {
                        if let Some(c) = collectors.pop() {
                            lists = c.saved_lists;
                            let text = c.paras.iter().map(|p| p.text()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
                            if c.kind == CollectorKind::Comment {
                                out.comments.push(Comment { author: c.author, text });
                                let ci = out.comments.len() - 1;
                                match pstack.last_mut() {
                                    Some(ps) => ps.para.comments.push(ci),
                                    None => orphans.push(ci),
                                }
                            }
                        }
                    }
                    "table-cell" if tbl_depth == 1 => row.push(cell.take().unwrap_or_default()),
                    "table-row" if tbl_depth == 1 => {
                        let mut p = Para::new(ParaKind::TableRow);
                        let mut any = false;
                        for (i, c) in row.drain(..).enumerate() {
                            if i > 0 {
                                p.push(Run { text: " | ".into(), ..Default::default() });
                            }
                            any |= c.iter().any(|r| !r.text.trim().is_empty() || r.image.is_some());
                            for r in c {
                                p.push(r);
                            }
                        }
                        p.comments = std::mem::take(&mut row_comments);
                        if any || !p.comments.is_empty() {
                            p.table_start = any && first_row;
                            if any {
                                first_row = false;
                            }
                            out.paras.push(p);
                        }
                    }
                    "table" => {
                        tbl_depth = tbl_depth.saturating_sub(1);
                        if tbl_depth == 0 {
                            first_row = true;
                        }
                    }
                    "frame" => {
                        let Some(f) = frames.pop() else { continue };
                        let alt = if f.desc.trim().is_empty() { f.title.trim().to_string() } else { f.desc.trim().to_string() };
                        let idx = match f.href {
                            None if f.object => {
                                // a chart or embedded object is not a picture: list it rather than drop it silently
                                *shape.get_or_insert_with(|| {
                                    out.images.push(ParsedImage::skipped("object", String::new(), "a chart or embedded object, not a picture"));
                                    out.images.len() - 1
                                })
                            }
                            None => continue,
                            Some(href) => {
                                uses += 1;
                                if uses > MAX_IMAGE_USES {
                                    *overflow.get_or_insert_with(|| {
                                        out.images.push(ParsedImage::skipped("pictures", String::new(), &format!("more than {MAX_IMAGE_USES} picture uses in the file")));
                                        out.images.len() - 1
                                    })
                                } else if href.contains(':') || href.contains("..") {
                                    out.images.push(ParsedImage::skipped("linked picture", alt.clone(), "linked from outside the file, not embedded"));
                                    out.images.len() - 1
                                } else {
                                    match resolve_target("", &href) {
                                        // each picture is loaded once however often it is used; alt text travels on the use
                                        Some(n) => match image_cache.get(&n) {
                                            Some(&i) => i,
                                            None => {
                                                let i = load_image(&mut pkg, &n, alt.clone(), &mut out.images);
                                                image_cache.insert(n, i);
                                                i
                                            }
                                        },
                                        None => {
                                            out.images.push(ParsedImage::skipped("picture", alt.clone(), "its location in the file is not usable"));
                                            out.images.len() - 1
                                        }
                                    }
                                }
                            }
                        };
                        let run = Run { image: Some(idx), alt: Some(alt), ..Default::default() };
                        match pstack.last_mut() {
                            Some(ps) => ps.para.runs.push(run),
                            None => {
                                let mut p = Para::new(ParaKind::Normal);
                                p.runs.push(run);
                                if let Some(c) = collectors.last_mut() {
                                    c.paras.push(p);
                                } else if tbl_depth > 0 {
                                    if let Some(c) = cell.as_mut() {
                                        c.extend(p.runs);
                                    }
                                } else {
                                    out.paras.push(p);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(ref t) if skip_depth == 0 => {
                let s = t.to_string();
                route_text(s, &mut pstack, &mut collectors, &mut frames, alt_cap, in_citation, in_creator, in_date, &mk);
            }
            Event::GeneralRef(ref r) if skip_depth == 0 => {
                let s = resolve_ref(r);
                route_text(s, &mut pstack, &mut collectors, &mut frames, alt_cap, in_citation, in_creator, in_date, &mk);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    orphans.append(&mut row_comments);
    if !orphans.is_empty() {
        match out.paras.first_mut() {
            Some(p) => p.comments.extend(orphans),
            None => {
                let mut p = Para::new(ParaKind::Normal);
                p.comments = orphans;
                out.paras.push(p);
            }
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn route_text(
    s: String,
    pstack: &mut [PS],
    collectors: &mut [Collector],
    frames: &mut [Frame],
    alt_cap: Option<bool>,
    in_citation: bool,
    in_creator: bool,
    in_date: bool,
    mk: &dyn Fn(String, Fmt) -> Run,
) {
    if in_citation || in_date {
        return;
    }
    if in_creator {
        if let Some(c) = collectors.last_mut() {
            c.author.push_str(&s);
        }
        return;
    }
    if let Some(is_desc) = alt_cap {
        if let Some(f) = frames.last_mut() {
            if is_desc { f.desc.push_str(&s) } else { f.title.push_str(&s) }
        }
        return;
    }
    if let Some(ps) = pstack.last_mut() {
        let f = ps.spans.last().copied().unwrap_or(ps.fmt);
        ps.para.push(mk(s, f));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    pub fn build_odt(auto_styles: &str, body: &str) -> Vec<u8> {
        build_odt_parts(auto_styles, body, &[])
    }

    pub fn build_odt_parts(auto_styles: &str, body: &str, extra: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file("content.xml", zip::write::SimpleFileOptions::default()).unwrap();
            write!(z, r#"<?xml version="1.0"?><office:document-content xmlns:office="o" xmlns:text="t" xmlns:style="s" xmlns:fo="f" xmlns:draw="d" xmlns:svg="v" xmlns:xlink="x" xmlns:table="tb" xmlns:dc="dc"><office:automatic-styles>{auto_styles}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"#).unwrap();
            for (name, bytes) in extra {
                z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(bytes).unwrap();
            }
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
    fn tracked_changes_skipped_and_footnotes_become_notes() {
        let body = r#"<text:tracked-changes><text:changed-region><text:deletion><text:p>deleted</text:p></text:deletion></text:changed-region></text:tracked-changes><text:p>Kept<text:note text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>footnote</text:p></text:note-body></text:note></text:p>"#;
        let parsed = parse(std::io::Cursor::new(build_odt("", body))).unwrap();
        assert!(parsed.tracked_changes_found);
        assert_eq!(parsed.paras.len(), 1);
        assert_eq!(parsed.paras[0].text(), "Kept");
        assert_eq!(parsed.notes.len(), 1);
        assert_eq!(parsed.notes[0].runs[0].text, "footnote");
        assert_eq!(parsed.paras[0].runs.last().unwrap().note, Some(0));
    }

    #[test]
    fn list_items() {
        let body = r#"<text:list><text:list-item><text:p>one</text:p></text:list-item></text:list><text:p>after</text:p>"#;
        let parsed = parse(std::io::Cursor::new(build_odt("", body))).unwrap();
        assert_eq!(parsed.paras[0].kind, ParaKind::ListItem);
        assert_eq!(parsed.paras[1].kind, ParaKind::Normal);
    }

    #[test]
    fn list_styles_tell_numbered_from_bullets() {
        let styles = r#"<text:list-style style:name="L1"><text:list-level-style-bullet text:level="1"/></text:list-style><text:list-style style:name="L2"><text:list-level-style-number text:level="1" text:start-value="4"/><text:list-level-style-number text:level="2"/></text:list-style>"#;
        let body = r#"<text:list text:style-name="L1"><text:list-item><text:p>b</text:p></text:list-item></text:list><text:list text:style-name="L2"><text:list-item><text:p>n</text:p><text:list><text:list-item><text:p>sub</text:p></text:list-item></text:list></text:list-item></text:list>"#;
        let parsed = parse(std::io::Cursor::new(build_odt(styles, body))).unwrap();
        let l: Vec<_> = parsed.paras.iter().map(|p| p.list.clone().unwrap()).collect();
        assert!(!l[0].ordered);
        assert!(l[1].ordered && l[1].start == 4 && l[1].level == 0);
        assert!(l[2].ordered && l[2].level == 1, "a nested list inherits its parent's style");
    }

    fn fmt_of(auto: &str, body: &str, styles_xml: Option<&str>) -> ParaFormat {
        let extra: Vec<(&str, Vec<u8>)> = match styles_xml {
            Some(x) => vec![("styles.xml", format!(r#"<?xml version="1.0"?><office:document-styles xmlns:office="o" xmlns:text="t" xmlns:style="s" xmlns:fo="f"><office:styles>{x}</office:styles></office:document-styles>"#).into_bytes())],
            None => vec![],
        };
        parse(std::io::Cursor::new(build_odt_parts(auto, body, &extra))).unwrap().paras[0].fmt.clone()
    }

    #[test]
    fn reads_text_indent_margins_and_line_height() {
        let auto = r#"<style:style style:name="P1"><style:paragraph-properties fo:text-indent="0.5in" fo:margin-left="0.25in" fo:margin-right="6pt" fo:margin-top="6pt" fo:margin-bottom="0.1667in" fo:line-height="150%" fo:text-align="justify"/></style:style>"#;
        let f = fmt_of(auto, r#"<text:p text:style-name="P1">x</text:p>"#, None);
        assert_eq!(f.indent_first, Some(36.0));
        assert_eq!(f.indent_left, Some(18.0));
        assert_eq!(f.indent_right, Some(6.0));
        assert_eq!(f.space_before, Some(6.0));
        assert_eq!(f.space_after, Some(12.0));
        assert_eq!(f.line_height, Some(1.5));
        assert_eq!(f.align.as_deref(), Some("justify"));
    }

    #[test]
    fn named_style_in_styles_xml_resolves() {
        let st = r#"<style:style style:name="Body"><style:paragraph-properties fo:margin-bottom="10pt" fo:text-align="end"/></style:style>"#;
        let f = fmt_of("", r#"<text:p text:style-name="Body">x</text:p>"#, Some(st));
        assert_eq!(f.space_after, Some(10.0));
        assert_eq!(f.align.as_deref(), Some("right"));
        assert_eq!(f.indent_first, None);
    }

    #[test]
    fn parent_style_inherited() {
        let st = r#"<style:style style:name="Base"><style:paragraph-properties fo:text-indent="18pt" fo:margin-bottom="8pt" fo:text-align="start"/></style:style>"#;
        let auto = r#"<style:style style:name="P1" style:parent-style-name="Base"><style:paragraph-properties fo:margin-bottom="2pt"/></style:style>"#;
        let f = fmt_of(auto, r#"<text:p text:style-name="P1">x</text:p>"#, Some(st));
        assert_eq!(f.indent_first, Some(18.0));
        assert_eq!(f.space_after, Some(2.0));
        assert_eq!(f.align.as_deref(), Some("left"));
    }

    #[test]
    fn lengths_in_cm_mm_pt_in_all_convert() {
        let auto = r#"<style:style style:name="P1"><style:paragraph-properties fo:margin-left="2.54cm" fo:margin-right="25.4mm" fo:margin-top="12pt" fo:margin-bottom="96px" fo:text-indent="1in"/></style:style>"#;
        let f = fmt_of(auto, r#"<text:p text:style-name="P1">x</text:p>"#, None);
        assert_eq!(f.indent_left, Some(72.0));
        assert_eq!(f.indent_right, Some(72.0));
        assert_eq!(f.space_before, Some(12.0));
        assert_eq!(f.space_after, Some(72.0));
        assert_eq!(f.indent_first, Some(72.0));
    }

    #[test]
    fn unspecified_and_bad_values_stay_none() {
        let auto = r#"<style:style style:name="P1"><style:paragraph-properties fo:margin-left="abc" fo:line-height="0.5in"/></style:style>"#;
        let f = fmt_of(auto, r#"<text:p text:style-name="P1">x</text:p>"#, None);
        assert_eq!(f.indent_left, None);
        assert_eq!(f.align, None);
    }

    #[test]
    fn malformed_xml_is_an_error() {
        let r = parse(std::io::Cursor::new(build_odt("", "<text:p>unclosed</text:h>")));
        assert!(r.is_err());
        assert!(parse(std::io::Cursor::new(b"nope".to_vec())).is_err());
    }
}
