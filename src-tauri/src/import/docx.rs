use super::*;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek};

// ---------------------------------------------------------------
// styles.xml, numbering.xml, relationships
// ---------------------------------------------------------------

#[derive(Default, Clone)]
struct StyleInfo {
    id: String,
    name: String,
    based_on: Option<String>,
    centered: Option<bool>,
    bold: Option<bool>,
    size_hp: Option<u32>,
    num: Option<(String, u8)>,
    page_break_before: bool,
    fmt: ParaFormat,
}

#[derive(Default)]
struct Styles {
    map: HashMap<String, StyleInfo>,
    doc_default: ParaFormat,
    /// The paragraph style marked `w:default="1"` (Normal): it applies to paragraphs with no pStyle.
    default_para: Option<String>,
}

#[derive(Default, Clone)]
struct Resolved {
    heading: Option<u8>,
    centered: bool,
    bold: bool,
    size_hp: Option<u32>,
    num: Option<(String, u8)>,
    page_break_before: bool,
    scene_break: bool,
    fmt: ParaFormat,
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// Heading level for a style name or id: `Heading 3` is 3, `Title` is 0, common custom chapter styles are 1.
pub(super) fn level_from_name(name: &str) -> Option<u8> {
    let n = name.trim().to_lowercase();
    if n == "title" {
        return Some(0);
    }
    if matches!(norm(&n).as_str(), "chaptertitle" | "chapterheading" | "chapterhead" | "chaptername" | "chapter") {
        return Some(1);
    }
    let rest = n.strip_prefix("heading")?.trim();
    rest.parse::<u8>().ok().filter(|l| (1..=9).contains(l)).or(Some(1).filter(|_| rest.is_empty()))
}

impl Styles {
    fn resolve(&self, id: Option<&str>) -> Resolved {
        let mut r = Resolved::default();
        let (mut have_c, mut have_b, mut have_s, mut have_n, mut have_h) = (false, false, false, false, false);
        let mut cur = id.map(str::to_string);
        let mut hops = 0;
        let mut chain: Vec<&ParaFormat> = vec![];
        // an id that has no style definition may still be a heading id such as "Heading1"
        if let Some(i) = id {
            if !self.map.contains_key(i) {
                r.heading = level_from_name(i);
                r.scene_break = norm(i) == "scenebreak";
            }
        }
        while let Some(sid) = cur.take() {
            hops += 1;
            if hops > 8 {
                break;
            }
            let Some(s) = self.map.get(&sid) else {
                // a parent that has no definition may still be a built-in heading id ("Heading2")
                if !have_h {
                    r.heading = level_from_name(&sid);
                }
                if norm(&sid) == "scenebreak" {
                    r.scene_break = true;
                }
                break;
            };
            if !have_h {
                if let Some(l) = level_from_name(&s.name).or_else(|| level_from_name(&s.id)) {
                    r.heading = Some(l);
                    have_h = true;
                }
            }
            if norm(&s.name) == "scenebreak" || norm(&s.id) == "scenebreak" {
                r.scene_break = true;
            }
            if !have_c {
                if let Some(c) = s.centered {
                    r.centered = c;
                    have_c = true;
                }
            }
            if !have_b {
                if let Some(b) = s.bold {
                    r.bold = b;
                    have_b = true;
                }
            }
            if !have_s {
                if let Some(z) = s.size_hp {
                    r.size_hp = Some(z);
                    have_s = true;
                }
            }
            if !have_n {
                if let Some(n) = &s.num {
                    r.num = Some(n.clone());
                    have_n = true;
                }
            }
            r.page_break_before |= s.page_break_before;
            chain.push(&s.fmt);
            cur = s.based_on.clone();
        }
        // root-most first: docDefaults, then the based-on chain down to the paragraph's style
        r.fmt = chain.iter().rev().fold(self.doc_default.clone(), |acc, f| f.merged_over(&acc));
        r
    }
}

fn val_on(e: &quick_xml::events::BytesStart) -> bool {
    !matches!(attr(e, "val").as_deref(), Some("0") | Some("false") | Some("none") | Some("off"))
}

fn twips(e: &quick_xml::events::BytesStart, name: &str) -> Option<f64> {
    attr(e, name).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).map(|v| v / 20.0)
}

/// Reads `w:ind`, `w:spacing` and `w:jc` (inside a `w:pPr`) into `f`; other elements are ignored.
fn read_ppr_fmt(name: &str, e: &quick_xml::events::BytesStart, f: &mut ParaFormat) {
    match name {
        "ind" => {
            if let Some(v) = twips(e, "firstLine") {
                f.indent_first = Some(v);
            }
            if let Some(h) = twips(e, "hanging") {
                f.indent_first = Some(-h);
            }
            if let Some(v) = twips(e, "left").or_else(|| twips(e, "start")) {
                f.indent_left = Some(v);
            }
            if let Some(v) = twips(e, "right").or_else(|| twips(e, "end")) {
                f.indent_right = Some(v);
            }
        }
        "spacing" => {
            if let Some(v) = twips(e, "before") {
                f.space_before = Some(v);
            }
            if let Some(v) = twips(e, "after") {
                f.space_after = Some(v);
            }
            if matches!(attr(e, "lineRule").as_deref(), None | Some("auto")) {
                if let Some(v) = attr(e, "line").and_then(|v| v.trim().parse::<f64>().ok()) {
                    f.line_height = Some(v / 240.0);
                }
            }
        }
        "jc" => {
            f.align = match attr(e, "val").as_deref() {
                Some("left") | Some("start") => Some("left".to_string()),
                Some("center") | Some("centre") => Some("center".to_string()),
                Some("right") | Some("end") => Some("right".to_string()),
                Some("both") | Some("justify") => Some("justify".to_string()),
                _ => None,
            };
        }
        _ => {}
    }
}

fn parse_styles(xml: &str) -> Styles {
    let mut st = Styles::default();
    let mut rd = Reader::from_str(xml);
    let mut cur: Option<StyleInfo> = None;
    let (mut in_ppr, mut in_rpr, mut in_numpr) = (false, false, false);
    let mut in_change = false;
    let mut num_id: Option<String> = None;
    let mut ilvl: u8 = 0;
    loop {
        let ev = rd.read_event();
        match ev {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let empty = matches!(ev, Ok(Event::Empty(_)));
                match e.local_name().as_ref() {
                    "style" => {
                        cur = Some(StyleInfo { id: attr(e, "styleId").unwrap_or_default(), ..Default::default() });
                        let is_default = matches!(attr(e, "default").as_deref(), Some("1") | Some("true") | Some("on"));
                        if is_default && attr(e, "type").as_deref() == Some("paragraph") && st.default_para.is_none() {
                            st.default_para = attr(e, "styleId");
                        }
                        in_ppr = false;
                        in_rpr = false;
                    }
                    "name" => {
                        if let Some(c) = cur.as_mut() {
                            c.name = attr(e, "val").unwrap_or_default();
                        }
                    }
                    "basedOn" => {
                        if let Some(c) = cur.as_mut() {
                            c.based_on = attr(e, "val");
                        }
                    }
                    "pPrChange" => in_change = !empty,
                    "pPr" => in_ppr = !empty,
                    "rPr" => in_rpr = !empty,
                    n @ ("ind" | "spacing") if in_ppr && !in_change => match cur.as_mut() {
                        Some(c) => read_ppr_fmt(n, e, &mut c.fmt),
                        None => read_ppr_fmt(n, e, &mut st.doc_default),
                    },
                    "numPr" if in_ppr && !in_change => {
                        in_numpr = !empty;
                        num_id = None;
                        ilvl = 0;
                    }
                    "ilvl" if in_numpr => ilvl = attr(e, "val").and_then(|v| v.parse().ok()).unwrap_or(0),
                    "numId" if in_numpr => num_id = attr(e, "val"),
                    "jc" if in_ppr && !in_change => {
                        match cur.as_mut() {
                            Some(c) => read_ppr_fmt("jc", e, &mut c.fmt),
                            None => read_ppr_fmt("jc", e, &mut st.doc_default),
                        }
                        if let Some(c) = cur.as_mut() {
                            c.centered = Some(matches!(attr(e, "val").as_deref(), Some("center") | Some("centre")));
                        }
                    }
                    "pageBreakBefore" if in_ppr && !in_change => {
                        if let Some(c) = cur.as_mut() {
                            c.page_break_before = val_on(e);
                        }
                    }
                    "b" if in_rpr => {
                        if let Some(c) = cur.as_mut() {
                            c.bold = Some(val_on(e));
                        }
                    }
                    "sz" if in_rpr => {
                        if let Some(c) = cur.as_mut() {
                            c.size_hp = attr(e, "val").and_then(|v| v.parse().ok());
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                "style" => {
                    if let Some(c) = cur.take() {
                        st.map.insert(c.id.clone(), c);
                    }
                }
                "pPrChange" => in_change = false,
                "pPr" => in_ppr = false,
                "rPr" => in_rpr = false,
                "numPr" => {
                    in_numpr = false;
                    if let (Some(c), Some(id)) = (cur.as_mut(), num_id.take()) {
                        c.num = Some((id, ilvl));
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    st
}

#[derive(Default)]
struct Numbering {
    /// abstractNumId -> ilvl -> (ordered, start)
    abstracts: HashMap<String, HashMap<u8, (bool, i64)>>,
    /// numId -> (abstractNumId, ilvl -> start override)
    nums: HashMap<String, (String, HashMap<u8, i64>)>,
}

fn parse_numbering(xml: &str) -> Numbering {
    let mut n = Numbering::default();
    let mut rd = Reader::from_str(xml);
    let mut cur_abs: Option<String> = None;
    let mut cur_lvl: Option<u8> = None;
    let mut cur_num: Option<String> = None;
    let mut cur_ovr: Option<u8> = None;
    loop {
        match rd.read_event() {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => match e.local_name().as_ref() {
                "abstractNum" => cur_abs = attr(e, "abstractNumId"),
                "lvl" => {
                    cur_lvl = attr(e, "ilvl").and_then(|v| v.parse().ok());
                    if let (Some(a), Some(l)) = (&cur_abs, cur_lvl) {
                        n.abstracts.entry(a.clone()).or_default().entry(l).or_insert((false, 1));
                    }
                }
                "start" if cur_num.is_none() => {
                    if let (Some(a), Some(l)) = (&cur_abs, cur_lvl) {
                        if let Some(e2) = n.abstracts.get_mut(a).and_then(|m| m.get_mut(&l)) {
                            e2.1 = attr(e, "val").and_then(|v| v.parse().ok()).unwrap_or(1);
                        }
                    }
                }
                "numFmt" if cur_num.is_none() => {
                    if let (Some(a), Some(l)) = (&cur_abs, cur_lvl) {
                        if let Some(e2) = n.abstracts.get_mut(a).and_then(|m| m.get_mut(&l)) {
                            e2.0 = !matches!(attr(e, "val").as_deref(), Some("bullet") | Some("none") | None);
                        }
                    }
                }
                "num" => {
                    cur_num = attr(e, "numId");
                    if let Some(id) = &cur_num {
                        n.nums.entry(id.clone()).or_default();
                    }
                }
                "abstractNumId" => {
                    if let (Some(id), Some(a)) = (&cur_num, attr(e, "val")) {
                        n.nums.entry(id.clone()).or_default().0 = a;
                    }
                }
                "lvlOverride" => cur_ovr = attr(e, "ilvl").and_then(|v| v.parse().ok()),
                "startOverride" => {
                    if let (Some(id), Some(l), Some(v)) = (&cur_num, cur_ovr, attr(e, "val").and_then(|v| v.parse::<i64>().ok())) {
                        n.nums.entry(id.clone()).or_default().1.insert(l, v);
                    }
                }
                _ => {}
            },
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                "abstractNum" => {
                    cur_abs = None;
                    cur_lvl = None;
                }
                "lvl" => cur_lvl = None,
                "num" => {
                    cur_num = None;
                    cur_ovr = None;
                }
                "lvlOverride" => cur_ovr = None,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    n
}

impl Numbering {
    /// A list's kind at `ilvl`. Unknown ids are treated as a bullet list.
    fn list_info(&self, num_id: &str, ilvl: u8) -> ListInfo {
        let (abs, ovr) = self.nums.get(num_id).cloned().unwrap_or_default();
        let lvl = self.abstracts.get(&abs).and_then(|m| m.get(&ilvl)).copied();
        let (ordered, start) = lvl.unwrap_or((false, 1));
        let start = ovr.get(&ilvl).copied().unwrap_or(start).max(0);
        ListInfo { ordered, level: ilvl.min(8), id: num_id.to_string(), start }
    }
}

struct Rel {
    target: String,
    external: bool,
}

fn parse_rels(xml: &str) -> HashMap<String, Rel> {
    let mut m = HashMap::new();
    let mut rd = Reader::from_str(xml);
    loop {
        match rd.read_event() {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) if e.local_name().as_ref() == "Relationship" => {
                if let (Some(id), Some(t)) = (attr(e, "Id"), attr(e, "Target")) {
                    m.insert(id, Rel { target: t, external: attr(e, "TargetMode").is_some_and(|v| v.eq_ignore_ascii_case("External")) });
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    m
}

// ---------------------------------------------------------------
// The body parser (document.xml, footnotes.xml, endnotes.xml, comments.xml)
// ---------------------------------------------------------------

struct Group {
    id: String,
    author: String,
    paras: Vec<Para>,
}

#[derive(Default)]
struct PartOut {
    paras: Vec<Para>,
    groups: Vec<Group>,
}

#[derive(Default)]
struct Draw {
    descr: String,
    title: String,
    rid: Option<String>,
    linked: bool,
    /// The drawing holds a text box, whose paragraphs are imported as text.
    has_text: bool,
}

struct PState {
    para: Para,
    style_id: Option<String>,
    num: Option<(String, u8)>,
    direct_center: Option<bool>,
    direct_fmt: ParaFormat,
    in_ppr_change: bool,
    in_ppr: bool,
    in_numpr: bool,
    in_sectpr: bool,
    in_run: bool,
    in_rpr: bool,
    in_t: bool,
    fmt: Run,
    draw: Option<Draw>,
}

struct Env<'a, R: Read + Seek> {
    pkg: &'a mut Package<R>,
    styles: &'a Styles,
    numbering: &'a Numbering,
    rels: &'a HashMap<String, Rel>,
    images: Vec<ParsedImage>,
    image_cache: HashMap<String, usize>,
    note_ids: HashMap<(bool, String), usize>,
    comment_ids: HashMap<String, usize>,
    attached: HashSet<usize>,
    tracked: bool,
    pending_break: bool,
    uses: usize,
    overflow: Option<usize>,
    shape: Option<usize>,
}

impl<R: Read + Seek> Env<'_, R> {
    /// Which picture a drawing shows (an index into `images`) and the alt text for this use of it.
    /// Each picture is loaded once however often it is used; alt text travels on the use, not the picture.
    fn image_for(&mut self, d: &Draw) -> Option<(usize, String)> {
        let alt = if d.descr.trim().is_empty() { d.title.trim().to_string() } else { d.descr.trim().to_string() };
        let Some(rid) = &d.rid else {
            // a chart, shape or other drawing that is not a picture: listed on the review screen, not dropped silently
            if d.has_text {
                return None;
            }
            let i = *self.shape.get_or_insert_with(|| {
                self.images.push(ParsedImage::skipped("drawing", String::new(), "a chart, shape or other drawing, not a picture"));
                self.images.len() - 1
            });
            return Some((i, String::new()));
        };
        self.uses += 1;
        if self.uses > MAX_IMAGE_USES {
            let i = *self.overflow.get_or_insert_with(|| {
                self.images.push(ParsedImage::skipped("pictures", String::new(), &format!("more than {MAX_IMAGE_USES} picture uses in the file")));
                self.images.len() - 1
            });
            return Some((i, String::new()));
        }
        if d.linked || self.rels.get(rid).is_some_and(|r| r.external) {
            self.images.push(ParsedImage::skipped("linked picture", alt.clone(), "linked from outside the file, not embedded"));
            return Some((self.images.len() - 1, alt));
        }
        let name = match self.rels.get(rid) {
            Some(r) => resolve_target("word", &r.target),
            None => None,
        };
        let Some(name) = name else {
            self.images.push(ParsedImage::skipped("picture", alt.clone(), "its location in the file is not usable"));
            return Some((self.images.len() - 1, alt));
        };
        if let Some(&i) = self.image_cache.get(&name) {
            return Some((i, alt));
        }
        let i = load_image(self.pkg, &name, alt.clone(), &mut self.images);
        self.image_cache.insert(name, i);
        Some((i, alt))
    }
}

fn is_toc_style(id: &str) -> bool {
    let s = id.to_lowercase();
    s.strip_prefix("toc").is_some_and(|r| r.is_empty() || r.starts_with(|c: char| c.is_ascii_digit() || c == ' ') || r == "heading")
}

fn new_pstate() -> PState {
    PState {
        para: Para::new(ParaKind::Normal), style_id: None, num: None, direct_center: None, direct_fmt: ParaFormat::default(), in_ppr_change: false,
        in_ppr: false, in_numpr: false, in_sectpr: false, in_run: false, in_rpr: false, in_t: false,
        fmt: Run::default(), draw: None,
    }
}

fn run_part<R: Read + Seek>(xml: &str, env: &mut Env<R>) -> DbResult<PartOut> {
    let mut out = PartOut::default();
    let mut rd = Reader::from_str(xml);
    let mut stack: Vec<PState> = vec![];
    let mut skip_depth = 0usize; // inside w:del / w:moveFrom
    let mut fallback_depth = 0usize; // inside mc:Fallback (a second copy of a drawing)
    let mut group: Option<(Group, bool)> = None; // (collector, skip separators)
    let mut tbl_depth = 0usize;
    let mut cell: Option<Vec<Run>> = None;
    let mut row: Vec<Vec<Run>> = vec![];
    // comments on paragraphs that are folded into a table row or dropped as contents lines move to the next kept paragraph
    let mut row_comments: Vec<usize> = vec![];
    let mut carry: Vec<usize> = vec![];
    let mut first_row = true;

    loop {
        let ev = rd.read_event().map_err(xml_err)?;
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let is_empty = matches!(ev, Event::Empty(_));
                let local = e.local_name();
                let name: &str = local.as_ref();
                if name == "Fallback" {
                    if !is_empty {
                        fallback_depth += 1;
                    }
                    continue;
                }
                if fallback_depth > 0 {
                    continue;
                }
                match name {
                    "del" | "moveFrom" => {
                        env.tracked = true;
                        if !is_empty {
                            skip_depth += 1;
                        }
                        continue;
                    }
                    "ins" | "moveTo" => env.tracked = true,
                    _ => {}
                }
                if skip_depth > 0 {
                    continue;
                }
                match name {
                    "footnote" | "endnote" | "comment" if !is_empty => {
                        let skip = matches!(attr(e, "type").as_deref(), Some("separator") | Some("continuationSeparator") | Some("continuationNotice"));
                        let g = Group { id: attr(e, "id").unwrap_or_default(), author: attr(e, "author").unwrap_or_default(), paras: vec![] };
                        group = Some((g, skip));
                    }
                    "tbl" => tbl_depth += 1,
                    "tr" if tbl_depth == 1 => {
                        row.clear();
                    }
                    "tc" if tbl_depth == 1 && !is_empty => cell = Some(vec![]),
                    "p" => {
                        let mut s = new_pstate();
                        if env.pending_break {
                            s.para.page_break_before = true;
                            env.pending_break = false;
                        }
                        if !is_empty {
                            stack.push(s);
                        } else if tbl_depth == 0 && group.is_none() && stack.is_empty() {
                            out.paras.push(s.para); // a self-closed empty paragraph (a blank line)
                        }
                    }
                    "commentRangeStart" | "commentReference" => {
                        if let (Some(s), Some(id)) = (stack.last_mut(), attr(e, "id")) {
                            if let Some(&ci) = env.comment_ids.get(&id) {
                                if env.attached.insert(ci) {
                                    s.para.comments.push(ci);
                                }
                            }
                        }
                    }
                    "footnoteReference" | "endnoteReference" => {
                        if let (Some(s), Some(id)) = (stack.last_mut(), attr(e, "id")) {
                            if let Some(&ni) = env.note_ids.get(&(name == "endnoteReference", id)) {
                                s.para.runs.push(Run { note: Some(ni), ..Default::default() });
                            }
                        }
                    }
                    _ => {
                        let Some(s) = stack.last_mut() else { continue };
                        match name {
                            "pPrChange" => s.in_ppr_change = !is_empty,
                            "pPr" => s.in_ppr = !is_empty,
                            "pStyle" if s.in_ppr && !s.in_ppr_change => s.style_id = attr(e, "val"),
                            "numPr" if s.in_ppr && !s.in_ppr_change => s.in_numpr = !is_empty,
                            "ilvl" if s.in_numpr => {
                                let lvl = attr(e, "val").and_then(|v| v.parse().ok()).unwrap_or(0);
                                s.num = Some((s.num.take().map(|n| n.0).unwrap_or_default(), lvl));
                            }
                            "numId" if s.in_numpr => {
                                let id = attr(e, "val").unwrap_or_default();
                                let lvl = s.num.take().map(|n| n.1).unwrap_or(0);
                                s.num = Some((id, lvl));
                            }
                            n @ ("ind" | "spacing") if s.in_ppr && !s.in_ppr_change => read_ppr_fmt(n, e, &mut s.direct_fmt),
                            "jc" if s.in_ppr && !s.in_ppr_change => {
                                s.direct_center = Some(matches!(attr(e, "val").as_deref(), Some("center") | Some("centre")));
                                read_ppr_fmt("jc", e, &mut s.direct_fmt);
                            }
                            "pageBreakBefore" if s.in_ppr && !s.in_ppr_change => {
                                if val_on(e) {
                                    s.para.page_break_before = true;
                                }
                            }
                            "sectPr" if s.in_ppr => {
                                s.in_sectpr = !is_empty;
                                env.pending_break = true;
                            }
                            "type" if s.in_sectpr => {
                                if attr(e, "val").as_deref() == Some("continuous") {
                                    env.pending_break = false;
                                }
                            }
                            "r" => {
                                s.in_run = !is_empty;
                                s.fmt = Run::default();
                            }
                            "rPr" if s.in_run => s.in_rpr = !is_empty,
                            "b" if s.in_rpr => s.fmt.bold = val_on(e),
                            "i" if s.in_rpr => s.fmt.italic = val_on(e),
                            "u" if s.in_rpr => s.fmt.underline = val_on(e),
                            "smallCaps" if s.in_rpr => s.fmt.small_caps = val_on(e),
                            "sz" if s.in_rpr => s.fmt.size_hp = attr(e, "val").and_then(|v| v.parse().ok()),
                            "t" if s.in_run && !is_empty => s.in_t = true,
                            "tab" if s.in_run && !s.in_rpr && !s.in_ppr => {
                                s.para.push(Run { text: " ".into(), ..s.fmt.clone() });
                            }
                            "br" | "cr" if s.in_run => {
                                if attr(e, "type").as_deref() == Some("page") {
                                    if s.para.runs.iter().all(|r| r.text.trim().is_empty() && r.image.is_none()) {
                                        s.para.page_break_before = true;
                                    } else {
                                        env.pending_break = true;
                                    }
                                } else {
                                    s.para.push(Run { text: "\n".into(), ..s.fmt.clone() });
                                }
                            }
                            "drawing" | "pict" if s.in_run && !is_empty => s.draw = Some(Draw::default()),
                            "txbxContent" => {
                                if let Some(d) = s.draw.as_mut() {
                                    d.has_text = true;
                                }
                            }
                            "docPr" | "cNvPr" => {
                                if let Some(d) = s.draw.as_mut() {
                                    if d.descr.is_empty() {
                                        d.descr = attr(e, "descr").unwrap_or_default();
                                    }
                                    if d.title.is_empty() {
                                        d.title = attr(e, "title").unwrap_or_default();
                                    }
                                }
                            }
                            "blip" => {
                                if let Some(d) = s.draw.as_mut() {
                                    if d.rid.is_none() {
                                        if let Some(l) = attr(e, "link").filter(|v| !v.is_empty()) {
                                            d.rid = Some(l);
                                            d.linked = true;
                                        } else {
                                            d.rid = attr(e, "embed");
                                        }
                                    }
                                }
                            }
                            "imagedata" => {
                                if let Some(d) = s.draw.as_mut() {
                                    if d.rid.is_none() {
                                        d.rid = attr(e, "id");
                                        if d.rid.is_none() {
                                            d.rid = attr(e, "link");
                                            d.linked = d.rid.is_some();
                                        }
                                        if d.descr.is_empty() {
                                            d.descr = attr(e, "title").unwrap_or_default();
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            Event::End(ref e) => {
                let local = e.local_name();
                let name: &str = local.as_ref();
                if name == "Fallback" {
                    fallback_depth = fallback_depth.saturating_sub(1);
                    continue;
                }
                if fallback_depth > 0 {
                    continue;
                }
                if matches!(name, "del" | "moveFrom") {
                    skip_depth = skip_depth.saturating_sub(1);
                    continue;
                }
                if skip_depth > 0 {
                    continue;
                }
                match name {
                    "footnote" | "endnote" | "comment" => {
                        if let Some((g, skip)) = group.take() {
                            if !skip {
                                out.groups.push(g);
                            }
                        }
                    }
                    "tbl" => {
                        tbl_depth = tbl_depth.saturating_sub(1);
                        if tbl_depth == 0 {
                            first_row = true;
                        }
                    }
                    "tc" if tbl_depth == 1 => {
                        row.push(cell.take().unwrap_or_default());
                    }
                    "tr" if tbl_depth == 1 => {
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
                    "pPrChange" => {
                        if let Some(s) = stack.last_mut() {
                            s.in_ppr_change = false;
                        }
                    }
                    "pPr" => {
                        if let Some(s) = stack.last_mut() {
                            s.in_ppr = false;
                        }
                    }
                    "numPr" => {
                        if let Some(s) = stack.last_mut() {
                            s.in_numpr = false;
                        }
                    }
                    "sectPr" => {
                        if let Some(s) = stack.last_mut() {
                            s.in_sectpr = false;
                        }
                    }
                    "rPr" => {
                        if let Some(s) = stack.last_mut() {
                            s.in_rpr = false;
                        }
                    }
                    "t" => {
                        if let Some(s) = stack.last_mut() {
                            s.in_t = false;
                        }
                    }
                    "r" => {
                        if let Some(s) = stack.last_mut() {
                            s.in_run = false;
                        }
                    }
                    "drawing" | "pict" => {
                        let d = stack.last_mut().and_then(|s| s.draw.take());
                        if let Some(d) = d {
                            if let Some((i, alt)) = env.image_for(&d) {
                                if let Some(s) = stack.last_mut() {
                                    s.para.runs.push(Run { image: Some(i), alt: Some(alt), ..Default::default() });
                                }
                            }
                        }
                    }
                    "p" => {
                        let Some(s) = stack.pop() else { continue };
                        let mut p = s.para;
                        if p.is_blank() && p.page_break_before {
                            env.pending_break = true; // a page break on its own line starts the next paragraph on a new page
                        }
                        let mut r = env.styles.resolve(s.style_id.as_deref());
                        if s.style_id.is_none() {
                            // a paragraph with no pStyle is in the default style (Normal); only its layout is
                            // taken, so heading, bold, size and centring cues for chapter detection are unchanged
                            if let Some(d) = env.styles.default_para.as_deref() {
                                r.fmt = env.styles.resolve(Some(d)).fmt;
                            }
                        }
                        if s.style_id.as_deref().is_some_and(is_toc_style) {
                            carry.extend(p.comments); // a generated contents list repeats chapter headings; it must not create chapters
                            continue;
                        }
                        let num = s.num.clone().or(r.num.clone()).filter(|(id, _)| !id.is_empty() && id != "0");
                        p.kind = match (r.heading, &num) {
                            (Some(l), _) => ParaKind::Heading(l),
                            (None, Some((id, lvl))) => {
                                p.list = Some(env.numbering.list_info(id, *lvl));
                                ParaKind::ListItem
                            }
                            _ => ParaKind::Normal,
                        };
                        p.style = s.style_id.clone();
                        p.scene_break_style = r.scene_break;
                        p.centered = s.direct_center.unwrap_or(r.centered);
                        p.fmt = s.direct_fmt.merged_over(&r.fmt).normalised();
                        p.page_break_before |= r.page_break_before;
                        p.style_bold = r.bold;
                        p.style_size_hp = r.size_hp;
                        if let Some((g, _)) = group.as_mut() {
                            g.paras.push(p);
                        } else if tbl_depth > 0 && stack.is_empty() {
                            row_comments.extend(p.comments.iter().copied());
                            if let Some(c) = cell.as_mut() {
                                if !c.is_empty() && !p.is_blank() {
                                    c.push(Run { text: " ".into(), ..Default::default() });
                                }
                                c.extend(p.runs);
                            }
                        } else {
                            p.comments.append(&mut carry);
                            out.paras.push(p);
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(ref t) if skip_depth == 0 && fallback_depth == 0 => {
                if let Some(s) = stack.last_mut().filter(|s| s.in_t) {
                    s.para.push(Run { text: t.to_string(), ..s.fmt.clone() });
                }
            }
            Event::GeneralRef(ref r) if skip_depth == 0 && fallback_depth == 0 => {
                if let Some(s) = stack.last_mut().filter(|s| s.in_t) {
                    s.para.push(Run { text: resolve_ref(r), ..s.fmt.clone() });
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    carry.append(&mut row_comments);
    if !carry.is_empty() {
        match out.paras.last_mut() {
            Some(p) => p.comments.extend(carry),
            None => {
                let mut p = Para::new(ParaKind::Normal);
                p.comments = carry;
                out.paras.push(p);
            }
        }
    }
    Ok(out)
}

fn note_runs(paras: Vec<Para>) -> Vec<Run> {
    let mut runs: Vec<Run> = vec![];
    for p in paras {
        if p.is_blank() {
            continue;
        }
        if !runs.is_empty() {
            runs.push(Run { text: "\n".into(), ..Default::default() });
        }
        runs.extend(p.runs.into_iter().filter(|r| r.image.is_none() && r.note.is_none()));
    }
    // merge neighbouring runs of equal format
    let mut merged = Para::new(ParaKind::Normal);
    for r in runs {
        merged.push(r);
    }
    merged.runs
}

pub fn parse<R: Read + Seek>(reader: R) -> DbResult<Parsed> {
    let mut pkg = open_package(reader)?;
    let doc_xml = pkg.read_xml("word/document.xml")?
        .ok_or_else(|| DbError::Invalid("This .docx has no word/document.xml.".into()))?;
    let styles = pkg.read_xml("word/styles.xml").ok().flatten().map(|s| parse_styles(&s)).unwrap_or_default();
    let numbering = pkg.read_xml("word/numbering.xml").ok().flatten().map(|s| parse_numbering(&s)).unwrap_or_default();
    let rels = pkg.read_xml("word/_rels/document.xml.rels").ok().flatten().map(|s| parse_rels(&s)).unwrap_or_default();
    // Notes and comments are content: a part that cannot be read is an error, not a silent loss
    // (styles, numbering and relationships only affect formatting, so those stay lenient).
    let foot = pkg.read_xml("word/footnotes.xml")?;
    let end = pkg.read_xml("word/endnotes.xml")?;
    let comm = pkg.read_xml("word/comments.xml")?;

    let mut parsed = Parsed::default();
    let mut env = Env {
        pkg: &mut pkg, styles: &styles, numbering: &numbering, rels: &rels, images: vec![], image_cache: HashMap::new(),
        note_ids: HashMap::new(), comment_ids: HashMap::new(), attached: HashSet::new(), tracked: false, pending_break: false, uses: 0, overflow: None, shape: None,
    };

    for (xml, is_end) in [(foot, false), (end, true)] {
        let Some(xml) = xml else { continue };
        let part = run_part(&xml, &mut env)?;
        for g in part.groups {
            let runs = note_runs(g.paras);
            if runs.is_empty() {
                continue;
            }
            parsed.notes.push(Note { runs });
            env.note_ids.insert((is_end, g.id), parsed.notes.len() - 1);
        }
    }
    if let Some(xml) = comm {
        let part = run_part(&xml, &mut env)?;
        for g in part.groups {
            let text = g.paras.iter().map(|p| p.text()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
            parsed.comments.push(Comment { author: g.author, text });
            env.comment_ids.insert(g.id, parsed.comments.len() - 1);
        }
    }
    env.pending_break = false;
    let part = run_part(&doc_xml, &mut env)?;
    parsed.paras = part.paras;
    parsed.tracked_changes_found = env.tracked;
    // comments that never found an anchor are kept on the first paragraph so none is lost
    let unanchored: Vec<usize> = (0..parsed.comments.len()).filter(|i| !env.attached.contains(i)).collect();
    parsed.images = env.images;
    if !unanchored.is_empty() {
        match parsed.paras.first_mut() {
            Some(p) => p.comments.extend(unanchored),
            None => {
                let mut p = Para::new(ParaKind::Normal);
                p.comments = unanchored;
                parsed.paras.push(p);
            }
        }
    }
    Ok(parsed)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    /// Builds a minimal .docx in memory from body XML (and optional styles.xml).
    pub fn build_docx(body: &str, styles: Option<&str>) -> Vec<u8> {
        let mut parts: Vec<(&str, Vec<u8>)> = vec![];
        if let Some(s) = styles {
            parts.push(("word/styles.xml", format!(r#"<?xml version="1.0"?><w:styles xmlns:w="x">{s}</w:styles>"#).into_bytes()));
        }
        build_docx_parts(body, &parts)
    }

    /// Builds a .docx with extra raw parts (numbering, footnotes, rels, media, ...).
    pub fn build_docx_parts(body: &str, extra: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("word/document.xml", o).unwrap();
            write!(z, r#"<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="wp" xmlns:a="a" xmlns:pic="pic" xmlns:mc="mc"><w:body>{body}</w:body></w:document>"#).unwrap();
            for (name, bytes) in extra {
                z.start_file(*name, o).unwrap();
                z.write_all(bytes).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    pub fn p(style: Option<&str>, text: &str) -> String {
        let st = style.map(|s| format!(r#"<w:pPr><w:pStyle w:val="{s}"/></w:pPr>"#)).unwrap_or_default();
        format!(r#"<w:p>{st}<w:r><w:t>{text}</w:t></w:r></w:p>"#)
    }

    /// A paragraph with direct formatting: centred and/or bold, optional size in half points.
    pub fn pf(text: &str, center: bool, bold: bool, size: Option<u32>) -> String {
        let jc = if center { r#"<w:pPr><w:jc w:val="center"/></w:pPr>"# } else { "" };
        let b = if bold { "<w:b/>" } else { "" };
        let sz = size.map(|s| format!(r#"<w:sz w:val="{s}"/>"#)).unwrap_or_default();
        format!(r#"<w:p>{jc}<w:r><w:rPr>{b}{sz}</w:rPr><w:t>{text}</w:t></w:r></w:p>"#)
    }

    pub fn pb() -> String {
        r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#.to_string()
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
    fn title_style_is_level_zero_and_custom_chapter_styles_are_level_one() {
        let styles = r#"<w:style w:styleId="Title"><w:name w:val="Title"/></w:style><w:style w:styleId="CT"><w:name w:val="Chapter Title"/></w:style><w:style w:styleId="Kid"><w:name w:val="Kid"/><w:basedOn w:val="Heading2"/></w:style>"#;
        let body = format!("{}{}{}", p(Some("Title"), "A"), p(Some("CT"), "B"), p(Some("Kid"), "C"));
        let parsed = parse(std::io::Cursor::new(build_docx(&body, Some(styles)))).unwrap();
        let kinds: Vec<_> = parsed.paras.iter().map(|p| p.kind).collect();
        assert_eq!(kinds, [ParaKind::Heading(0), ParaKind::Heading(1), ParaKind::Heading(2)]);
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

    #[test]
    fn malformed_xml_is_an_error_not_a_panic() {
        for body in ["<w:p><w:r><w:t>unclosed", "<w:p></w:q>", "<<<>>>", "<w:p><w:r><w:t>&bogus;</w:t></w:r></w:p></w:body></w:document></x>"] {
            let r = parse(std::io::Cursor::new(build_docx(body, None)));
            // either an error or a (possibly empty) parse; it must simply not panic
            let _ = r;
        }
        assert!(parse(std::io::Cursor::new(build_docx("<w:p><w:r><w:t>x</w:q>", None))).is_err());
    }

    #[test]
    fn page_breaks_and_alignment_are_read() {
        let body = format!("{}{}{}", pf("Title", true, true, Some(48)), pb(), p(None, "Next"));
        let parsed = parse(std::io::Cursor::new(build_docx(&body, None))).unwrap();
        assert!(parsed.paras[0].centered && parsed.paras[0].all_bold() && parsed.paras[0].size_hp() == Some(48));
        assert!(parsed.paras.last().unwrap().page_break_before);
    }

    #[test]
    fn numbering_distinguishes_ordered_and_bullets_and_start() {
        let numbering = br#"<?xml version="1.0"?><w:numbering xmlns:w="w"><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum><w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="lowerLetter"/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="3"/></w:lvlOverride></w:num></w:numbering>"#.to_vec();
        let li = |id: u32, lvl: u8, t: &str| format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{lvl}"/><w:numId w:val="{id}"/></w:numPr></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"#);
        let body = format!("{}{}{}", li(1, 0, "bullet"), li(2, 0, "three"), li(2, 1, "sub"));
        let parsed = parse(std::io::Cursor::new(build_docx_parts(&body, &[("word/numbering.xml", numbering)]))).unwrap();
        let l: Vec<_> = parsed.paras.iter().map(|p| p.list.clone().unwrap()).collect();
        assert!(!l[0].ordered);
        assert!(l[1].ordered && l[1].start == 3 && l[1].id == "2");
        assert!(l[2].ordered && l[2].level == 1);
    }

    fn fmt_of(body: &str, styles: Option<&str>) -> ParaFormat {
        parse(std::io::Cursor::new(build_docx(body, styles))).unwrap().paras[0].fmt.clone()
    }

    #[test]
    fn reads_direct_indent_and_spacing() {
        let body = r#"<w:p><w:pPr><w:ind w:firstLine="720" w:left="360"/><w:spacing w:before="120" w:after="240" w:line="360" w:lineRule="auto"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>"#;
        let f = fmt_of(body, None);
        assert_eq!(f.indent_first, Some(36.0));
        assert_eq!(f.indent_left, Some(18.0));
        assert_eq!(f.space_before, Some(6.0));
        assert_eq!(f.space_after, Some(12.0));
        assert_eq!(f.line_height, Some(1.5));
    }

    #[test]
    fn style_chain_and_doc_defaults_resolve() {
        let styles = r#"<w:docDefaults><w:pPrDefault><w:pPr><w:spacing w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:styleId="Body"><w:name w:val="Body"/><w:pPr><w:ind w:firstLine="720"/><w:spacing w:after="100"/></w:pPr></w:style><w:style w:styleId="Kid"><w:name w:val="Kid"/><w:basedOn w:val="Body"/><w:pPr><w:spacing w:after="200"/></w:pPr></w:style>"#;
        let f = fmt_of(&p(Some("Kid"), "x"), Some(styles));
        assert_eq!(f.indent_first, Some(36.0));
        assert_eq!(f.space_after, Some(10.0));
        assert_eq!(f.line_height, Some(1.15));
    }

    #[test]
    fn the_default_paragraph_style_applies_to_paragraphs_without_a_style() {
        // Word writes no pStyle for Normal paragraphs; Normal's layout must still apply.
        let styles = r#"<w:docDefaults><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
            <w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:pPr><w:ind w:firstLine="1440"/></w:pPr></w:style>
            <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:pPr><w:ind w:firstLine="720"/><w:spacing w:after="0" w:line="480" w:lineRule="auto"/><w:jc w:val="center"/></w:pPr><w:rPr><w:b/><w:sz w:val="48"/></w:rPr></w:style>
            <w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:pPr><w:ind w:left="720"/></w:pPr></w:style>"#;
        let direct = r#"<w:p><w:pPr><w:spacing w:line="360" w:lineRule="auto"/></w:pPr><w:r><w:t>Direct</w:t></w:r></w:p>"#;
        let body = format!("{}{}{}", p(None, "Plain"), p(Some("Quote"), "Quoted"), direct);
        let parsed = parse(std::io::Cursor::new(build_docx(&body, Some(styles)))).unwrap();
        let f = &parsed.paras[0].fmt;
        assert_eq!((f.indent_first, f.line_height, f.space_after), (Some(36.0), Some(2.0), Some(0.0)));
        assert_eq!(f.align.as_deref(), Some("center"));
        // only the layout comes from the default style: heading, bold, size and centring cues are untouched
        let p0 = &parsed.paras[0];
        assert!(p0.kind == ParaKind::Normal && !p0.centered && !p0.style_bold && p0.style_size_hp.is_none() && p0.style.is_none());
        let q = &parsed.paras[1].fmt;
        assert_eq!((q.indent_first, q.indent_left, q.line_height), (Some(36.0), Some(36.0), Some(2.0)), "inherits via the chain");
        let d = &parsed.paras[2].fmt;
        assert_eq!((d.indent_first, d.line_height), (Some(36.0), Some(1.5)), "direct formatting wins");
    }

    #[test]
    fn direct_formatting_overrides_style() {
        let styles = r#"<w:style w:styleId="Body"><w:name w:val="Body"/><w:pPr><w:ind w:firstLine="720"/><w:jc w:val="center"/></w:pPr></w:style>"#;
        let body = r#"<w:p><w:pPr><w:pStyle w:val="Body"/><w:ind w:firstLine="0"/><w:jc w:val="right"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>"#;
        let f = fmt_of(body, Some(styles));
        assert_eq!(f.indent_first, Some(0.0));
        assert_eq!(f.align.as_deref(), Some("right"));
    }

    #[test]
    fn hanging_indent_is_negative_first() {
        let body = r#"<w:p><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>"#;
        let f = fmt_of(body, None);
        assert_eq!(f.indent_first, Some(-18.0));
        assert_eq!(f.indent_left, Some(36.0));
    }

    #[test]
    fn jc_values_map() {
        for (v, want) in [("both", "justify"), ("right", "right"), ("center", "center"), ("left", "left"), ("start", "left")] {
            let body = format!(r#"<w:p><w:pPr><w:jc w:val="{v}"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>"#);
            assert_eq!(fmt_of(&body, None).align.as_deref(), Some(want), "{v}");
        }
    }

    #[test]
    fn extreme_values_are_clamped() {
        let body = r#"<w:p><w:pPr><w:ind w:left="99999999"/><w:spacing w:after="abc"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>"#;
        let f = fmt_of(body, None);
        assert_eq!(f.indent_left, Some(720.0));
        assert_eq!(f.space_after, None);
    }

    #[test]
    fn tracked_ppr_change_formatting_is_ignored() {
        let body = r#"<w:p><w:pPr><w:ind w:left="720"/><w:jc w:val="right"/><w:pPrChange w:id="1"><w:pPr><w:ind w:left="0"/><w:spacing w:after="999"/><w:jc w:val="center"/></w:pPr></w:pPrChange></w:pPr><w:r><w:t>x</w:t></w:r></w:p>"#;
        let parsed = parse(std::io::Cursor::new(build_docx(body, None))).unwrap();
        let f = &parsed.paras[0].fmt;
        assert_eq!(f.indent_left, Some(36.0));
        assert_eq!(f.space_after, None);
        assert_eq!(f.align.as_deref(), Some("right"));
        assert!(!parsed.paras[0].centered);
        let styles = r#"<w:style w:styleId="S"><w:name w:val="S"/><w:pPr><w:ind w:left="720"/><w:pPrChange w:id="2"><w:pPr><w:ind w:left="0"/></w:pPr></w:pPrChange></w:pPr></w:style>"#;
        assert_eq!(fmt_of(&p(Some("S"), "x"), Some(styles)).indent_left, Some(36.0));
    }

    #[test]
    fn tracked_ppr_change_style_numbering_and_page_break_are_ignored() {
        let change = r#"<w:pPrChange w:id="1"><w:pPr><w:pStyle w:val="Heading1"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr><w:pageBreakBefore/></w:pPr></w:pPrChange>"#;
        let body = format!(
            r#"<w:p><w:pPr><w:pStyle w:val="Body"/>{change}</w:pPr><w:r><w:t>Styled</w:t></w:r></w:p><w:p><w:pPr>{change}</w:pPr><w:r><w:t>Plain</w:t></w:r></w:p>"#
        );
        let styles = r#"<w:style w:type="paragraph" w:styleId="Body"><w:name w:val="Body"/></w:style>"#;
        let parsed = parse(std::io::Cursor::new(build_docx(&body, Some(styles)))).unwrap();
        for (p, style) in parsed.paras.iter().zip([Some("Body"), None]) {
            assert_eq!(p.kind, ParaKind::Normal, "{}", p.text());
            assert_eq!(p.style.as_deref(), style, "{}", p.text());
            assert!(p.list.is_none() && !p.page_break_before, "{}", p.text());
        }
        // the same inside a style definition
        let styles = r#"<w:style w:type="paragraph" w:styleId="S"><w:name w:val="S"/><w:pPr><w:pPrChange w:id="2"><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr><w:pageBreakBefore/></w:pPr></w:pPrChange></w:pPr></w:style>"#;
        let parsed = parse(std::io::Cursor::new(build_docx(&p(Some("S"), "x"), Some(styles)))).unwrap();
        assert!(parsed.paras[0].list.is_none() && !parsed.paras[0].page_break_before && parsed.paras[0].kind == ParaKind::Normal);
    }

    #[test]
    fn partial_ind_elements_do_not_clear_earlier_values() {
        let body = r#"<w:p><w:pPr><w:ind w:left="720"/><w:ind w:firstLine="360"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>"#;
        let f = fmt_of(body, None);
        assert_eq!((f.indent_left, f.indent_first), (Some(36.0), Some(18.0)));
    }
}
