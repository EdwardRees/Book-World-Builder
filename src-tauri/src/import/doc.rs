//! Paragraphs -> TipTap JSON, plus the review counts for what the paragraphs held.
//!
//! The editor schema has no table, footnote or comment node, so: table rows become one paragraph
//! each (cells joined with " | "), footnotes and endnotes become `[n]` markers with a numbered
//! "Notes" list at the end of the chapter, and comments become author notes (never body text).

use super::*;
use serde_json::json;

pub struct BuildCtx<'a> {
    pub images: &'a [ParsedImage],
    pub notes: &'a [Note],
    pub comments: &'a [Comment],
    /// The heading level that starts chapters; sub-headings are remapped relative to it.
    pub heading_base: u8,
    /// Treat a lone blank paragraph between two body paragraphs as a scene break.
    pub blank_breaks: bool,
    /// The book's paragraph default; a paragraph's value equal to it is left unset.
    pub default: &'a ParaFormat,
}

pub struct Built {
    pub doc: Value,
    /// Author notes from comments, a TipTap `doc`.
    pub notes: Option<Value>,
    pub counts: Counts,
}

fn run_nodes(runs: &[Run]) -> Vec<Value> {
    let mut out = vec![];
    for r in runs {
        let mut marks = vec![];
        if r.bold { marks.push(json!({"type":"bold"})); }
        if r.italic { marks.push(json!({"type":"italic"})); }
        if r.underline { marks.push(json!({"type":"underline"})); }
        if r.small_caps { marks.push(json!({"type":"smallCaps"})); }
        for (i, piece) in r.text.split('\n').enumerate() {
            if i > 0 {
                out.push(json!({"type":"hardBreak"}));
            }
            if !piece.is_empty() {
                let mut n = json!({"type":"text","text":piece});
                if !marks.is_empty() {
                    n["marks"] = Value::Array(marks.clone());
                }
                out.push(n);
            }
        }
    }
    out
}

fn heading_level(n: u8, base: u8) -> u8 {
    if n <= base.saturating_add(1) { 2 } else { 3 }
}

fn excerpt(text: &str) -> String {
    let t: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > 60 {
        format!("{}…", t.chars().take(60).collect::<String>().trim_end())
    } else {
        t
    }
}

struct ListItem {
    level: u8,
    ordered: bool,
    start: i64,
    id: String,
    blocks: Vec<Value>,
}

fn nest_lists(items: &[ListItem], i: &mut usize, level: u8) -> Vec<Value> {
    struct Cur { ordered: bool, start: i64, id: String, li: Vec<Value> }
    fn close(cur: Option<Cur>, lists: &mut Vec<Value>) {
        if let Some(c) = cur {
            lists.push(if c.ordered {
                json!({"type":"orderedList","attrs":{"start":c.start},"content":c.li})
            } else {
                json!({"type":"bulletList","content":c.li})
            });
        }
    }
    let mut lists = vec![];
    let mut cur: Option<Cur> = None;
    while *i < items.len() && items[*i].level >= level {
        let it = &items[*i];
        if it.level > level {
            let sub = nest_lists(items, i, level + 1);
            let c = cur.get_or_insert_with(|| Cur { ordered: it.ordered, start: it.start, id: it.id.clone(), li: vec![] });
            match c.li.last_mut().and_then(|l| l["content"].as_array_mut()) {
                Some(content) => content.extend(sub),
                None => {
                    let mut content = vec![json!({"type":"paragraph"})];
                    content.extend(sub);
                    c.li.push(json!({"type":"listItem","content":content}));
                }
            }
            continue;
        }
        let same = cur.as_ref().is_some_and(|c| c.ordered == it.ordered && (!it.ordered || c.id == it.id));
        if !same {
            close(cur.take(), &mut lists);
            cur = Some(Cur { ordered: it.ordered, start: it.start, id: it.id.clone(), li: vec![] });
        }
        if let Some(c) = cur.as_mut() {
            c.li.push(json!({"type":"listItem","content":it.blocks.clone()}));
        }
        *i += 1;
    }
    close(cur, &mut lists);
    lists
}

struct Builder<'a> {
    ctx: &'a BuildCtx<'a>,
    blocks: Vec<Value>,
    items: Vec<ListItem>,
    counts: Counts,
    note_order: Vec<usize>,
    comment_notes: Vec<(String, usize)>,
    seen_comments: Vec<usize>,
}

impl<'a> Builder<'a> {
    fn flush_list(&mut self) {
        if self.items.is_empty() {
            return;
        }
        let items = std::mem::take(&mut self.items);
        // a level can only be one deeper than the item before it
        let mut prev: i32 = -1;
        let items: Vec<ListItem> = items
            .into_iter()
            .map(|mut it| {
                it.level = (it.level as i32).min(prev + 1).max(0) as u8;
                prev = it.level as i32;
                it
            })
            .collect();
        let mut i = 0;
        while i < items.len() {
            let lists = nest_lists(&items, &mut i, 0);
            self.blocks.extend(lists);
        }
    }

    fn note_no(&mut self, idx: usize) -> usize {
        match self.note_order.iter().position(|n| *n == idx) {
            Some(p) => p + 1,
            None => {
                self.note_order.push(idx);
                self.note_order.len()
            }
        }
    }

    fn image_node(&mut self, idx: usize, use_alt: Option<&str>) -> Option<Value> {
        let img = self.ctx.images.get(idx)?;
        if img.skipped.is_some() {
            self.counts.images_skipped += 1;
            return None;
        }
        let alt = use_alt.map(str::trim).filter(|a| !a.is_empty()).unwrap_or(img.alt.trim()).to_string();
        self.counts.images += 1;
        if alt.is_empty() {
            self.counts.images_missing_alt += 1;
        }
        Some(json!({"type":"image","attrs":{"assetId":null,"alt":alt,"caption":"","importKey":img.sha}}))
    }

    /// Splits a paragraph around its pictures. `wrap` turns inline nodes into the paragraph-level block.
    fn inline_blocks(&mut self, p: &Para, wrap: &dyn Fn(Vec<Value>) -> Value) -> Vec<Value> {
        let mut out = vec![];
        let mut cur: Vec<Run> = vec![];
        let mut emitted_image = false;
        let mut saw_image = false;
        for r in &p.runs {
            if let Some(idx) = r.image {
                saw_image = true;
                if cur.iter().any(|c| !c.text.trim().is_empty()) {
                    out.push(wrap(run_nodes(&std::mem::take(&mut cur))));
                }
                cur.clear();
                if let Some(n) = self.image_node(idx, r.alt.as_deref()) {
                    out.push(n);
                    emitted_image = true;
                }
            } else if let Some(idx) = r.note {
                if idx < self.ctx.notes.len() {
                    let k = self.note_no(idx);
                    cur.push(Run { text: format!("[{k}]"), ..Default::default() });
                }
            } else {
                cur.push(r.clone());
            }
        }
        if cur.iter().any(|c| !c.text.trim().is_empty()) || (!emitted_image && !saw_image) {
            out.push(wrap(run_nodes(&cur)));
        }
        out
    }

    fn note_comments(&mut self, p: &Para) {
        let ex = excerpt(&p.text());
        self.add_comments(&p.comments, &ex);
    }

    fn add_comments(&mut self, ids: &[usize], ex: &str) {
        for &ci in ids {
            if self.seen_comments.contains(&ci) {
                continue;
            }
            self.seen_comments.push(ci);
            if let Some(c) = self.ctx.comments.get(ci) {
                if !c.text.trim().is_empty() {
                    let anchor = if ex.is_empty() { "an image or blank line".to_string() } else { format!("“{ex}”") };
                    let who = if c.author.trim().is_empty() { String::new() } else { format!(" ({})", c.author.trim()) };
                    self.comment_notes.push((format!("On {anchor}: {}{who}", c.text.trim()), ci));
                }
            }
        }
    }
}

/// Builds a TipTap doc. Empty spacing paragraphs collapse; consecutive list items group into lists.
/// `extra_comments` are comments anchored on paragraphs the caller consumed (a chapter heading).
pub fn build(paras: &[Para], ctx: &BuildCtx, extra_comments: Vec<(usize, String)>) -> Built {
    let mut b = Builder { ctx, blocks: vec![], items: vec![], counts: Counts::default(), note_order: vec![], comment_notes: vec![], seen_comments: vec![] };
    for (ci, ex) in &extra_comments {
        b.add_comments(&[*ci], ex);
    }
    let mut last_body = false; // the last non-blank paragraph was plain body text
    let mut blank_pending = false;
    for p in paras {
        b.note_comments(p);
        if p.is_blank() {
            blank_pending = true;
            continue;
        }
        let was_blank = std::mem::replace(&mut blank_pending, false);
        let is_body = matches!(p.kind, ParaKind::Normal) && !p.is_break();
        if ctx.blank_breaks && was_blank && last_body && is_body {
            b.flush_list();
            b.blocks.push(json!({"type":"sceneBreak","attrs":{"style":"default"}}));
            b.counts.blank_breaks += 1;
        }
        last_body = is_body;
        if p.is_break() {
            b.flush_list();
            b.blocks.push(scene_break_node(p, ctx));
            continue;
        }
        match p.kind {
            ParaKind::ListItem => {
                let mut blocks = b.inline_blocks(p, &|n| json!({"type":"paragraph","content":n}));
                if blocks.first().is_none_or(|f| f["type"] != "paragraph") {
                    blocks.insert(0, json!({"type":"paragraph"}));
                }
                let li = p.list.clone().unwrap_or(ListInfo { ordered: false, level: 0, id: String::new(), start: 1 });
                b.items.push(ListItem { level: li.level, ordered: li.ordered, start: li.start, id: li.id, blocks });
            }
            ParaKind::Heading(n) => {
                b.flush_list();
                let level = heading_level(n, ctx.heading_base);
                let fa = attrs_for(p, &ParaFormat::default());
                let blocks = b.inline_blocks(p, &|n| with_attrs(json!({"type":"heading","attrs":{"level":level},"content":n}), &fa));
                b.blocks.extend(blocks);
            }
            ParaKind::TableRow | ParaKind::Normal => {
                b.flush_list();
                if p.table_start {
                    b.counts.tables += 1;
                }
                let fa = attrs_for(p, ctx.default);
                let blocks = b.inline_blocks(p, &|n| with_attrs(json!({"type":"paragraph","content":n}), &fa));
                b.blocks.extend(blocks);
            }
        }
    }
    b.flush_list();
    if !b.note_order.is_empty() {
        let order = b.note_order.clone();
        let items: Vec<Value> = order
            .iter()
            .filter_map(|&i| ctx.notes.get(i))
            .map(|n| json!({"type":"listItem","content":[{"type":"paragraph","content":run_nodes(&n.runs)}]}))
            .collect();
        b.counts.notes = items.len();
        b.blocks.push(json!({"type":"heading","attrs":{"level":3},"content":[{"type":"text","text":"Notes"}]}));
        b.blocks.push(json!({"type":"orderedList","attrs":{"start":1},"content":items}));
    }
    if b.blocks.is_empty() {
        b.blocks.push(json!({"type":"paragraph"}));
    }
    let notes = if b.comment_notes.is_empty() {
        None
    } else {
        b.counts.comments = b.comment_notes.len();
        let paras: Vec<Value> = b.comment_notes.iter().map(|(t, _)| json!({"type":"paragraph","content":[{"type":"text","text":t}]})).collect();
        Some(json!({"type":"doc","content":paras}))
    };
    Built { doc: json!({"type":"doc","content":b.blocks}), notes, counts: b.counts }
}

fn scene_break_node(p: &Para, ctx: &BuildCtx) -> Value {
    if let Some(img) = p.runs.iter().find_map(|r| r.image).and_then(|i| ctx.images.get(i)).filter(|i| i.skipped.is_none()) {
        return json!({"type":"sceneBreak","attrs":{"style":"asset","assetId":null,"importKey":img.sha}});
    }
    let style = if p.text().contains('❦') { "fleuron" } else { "default" };
    json!({"type":"sceneBreak","attrs":{"style":style}})
}

/// True when blank paragraphs are rare enough that a lone one between body paragraphs is a scene break.
pub fn blank_lines_are_breaks(paras: &[Para]) -> bool {
    let body = |p: &Para| matches!(p.kind, ParaKind::Normal) && !p.is_blank() && !p.is_break();
    let (mut between, mut other_blank, mut nonblank) = (0usize, 0usize, 0usize);
    let mut i = 0;
    while i < paras.len() {
        if paras[i].is_blank() {
            let start = i;
            while i < paras.len() && paras[i].is_blank() {
                i += 1;
            }
            let prev_body = start > 0 && body(&paras[start - 1]);
            let next_body = i < paras.len() && body(&paras[i]);
            if prev_body && next_body {
                between += 1;
            } else {
                other_blank += i - start;
            }
        } else {
            nonblank += 1;
            i += 1;
        }
    }
    let _ = other_blank;
    between >= 1 && between * 12 <= nonblank
}

pub fn doc_word_count(doc: &Value) -> i64 {
    crate::commands::chapters::count_words(&crate::commands::chapters::extract_plain_text(doc))
}

/// The book's paragraph default: per field, the value held by more than half of the body paragraphs
/// (normal, non-break, with text). A field with no such value (including an exact 50/50 split) stays unset.
pub fn body_default(paras: &[Para]) -> ParaFormat {
    let body: Vec<&ParaFormat> = paras
        .iter()
        .filter(|p| matches!(p.kind, ParaKind::Normal) && !p.is_break() && !p.text().is_empty())
        .map(|p| &p.fmt)
        .collect();
    fn mode<T: PartialEq + Clone>(vals: impl Iterator<Item = Option<T>>, total: usize) -> Option<T> {
        let mut tally: Vec<(T, usize)> = vec![];
        for v in vals.flatten() {
            match tally.iter_mut().find(|(t, _)| *t == v) {
                Some((_, n)) => *n += 1,
                None => tally.push((v, 1)),
            }
        }
        let mut best: Option<(T, usize)> = None;
        for (v, n) in tally {
            if best.as_ref().is_none_or(|(_, b)| n > *b) {
                best = Some((v, n));
            }
        }
        best.filter(|(_, n)| n * 2 > total).map(|(v, _)| v)
    }
    let n = body.len();
    // `+ 0.0` turns a rounded -0.0 into 0.0
    let num = |f: fn(&ParaFormat) -> Option<f64>| mode(body.iter().map(|p| f(p).map(|x| x + 0.0)), n);
    ParaFormat {
        indent_first: num(|p| p.indent_first),
        indent_left: num(|p| p.indent_left),
        indent_right: num(|p| p.indent_right),
        space_before: num(|p| p.space_before),
        space_after: num(|p| p.space_after),
        line_height: num(|p| p.line_height),
        align: mode(body.iter().map(|p| p.align.clone()), n),
    }
}

/// The fields of `full` that differ from `default`. A field `full` leaves unset means the format's
/// neutral value (no indent or spacing, single line height, left aligned), so when `default` sets that
/// field the neutral value is returned; otherwise the paragraph would pick up the default's value.
/// With an empty `default` this is `full` unchanged.
pub fn diff_against(full: &ParaFormat, default: &ParaFormat) -> ParaFormat {
    fn eff<T: PartialEq + Clone>(v: &Option<T>, d: &Option<T>, neutral: T) -> Option<T> {
        let v = v.clone().or_else(|| d.as_ref().map(|_| neutral));
        v.filter(|x| Some(x) != d.as_ref())
    }
    let (f, d) = (full, default);
    ParaFormat {
        indent_first: eff(&f.indent_first, &d.indent_first, 0.0),
        indent_left: eff(&f.indent_left, &d.indent_left, 0.0),
        indent_right: eff(&f.indent_right, &d.indent_right, 0.0),
        space_before: eff(&f.space_before, &d.space_before, 0.0),
        space_after: eff(&f.space_after, &d.space_after, 0.0),
        line_height: eff(&f.line_height, &d.line_height, 1.0),
        align: eff(&f.align, &d.align, "left".to_string()),
    }
}

/// The paragraph's format fields that differ from `default`, as node attrs; `None` when all match.
/// Body paragraphs pass the book default; headings pass an empty default (the book default never
/// applies to them), so they keep exactly what the source set.
fn attrs_for(p: &Para, default: &ParaFormat) -> Option<serde_json::Map<String, Value>> {
    match serde_json::to_value(diff_against(&p.fmt, default)) {
        Ok(Value::Object(m)) if !m.is_empty() => Some(m),
        _ => None,
    }
}

/// Adds format attrs to a `paragraph`/`heading` node, keeping any attrs it already has.
fn with_attrs(mut node: Value, attrs: &Option<serde_json::Map<String, Value>>) -> Value {
    if let Some(a) = attrs {
        match node.get_mut("attrs").and_then(Value::as_object_mut) {
            Some(existing) => existing.extend(a.clone()),
            None => node["attrs"] = Value::Object(a.clone()),
        }
    }
    node
}

#[cfg(test)]
mod tests {
    use super::*;

    fn para(kind: ParaKind, text: &str, fmt: ParaFormat) -> Para {
        let mut p = Para::new(kind);
        p.push(Run { text: text.into(), ..Default::default() });
        p.fmt = fmt;
        p
    }
    fn blank() -> Para {
        Para::new(ParaKind::Normal)
    }
    fn indented() -> ParaFormat {
        ParaFormat { indent_first: Some(36.0), space_after: Some(0.0), ..Default::default() }
    }
    fn build_with(paras: &[Para], default: &ParaFormat, blank_breaks: bool) -> Value {
        let ctx = BuildCtx { images: &[], notes: &[], comments: &[], heading_base: 1, blank_breaks, default };
        build(paras, &ctx, vec![]).doc
    }

    #[test]
    fn body_default_is_the_mode_of_normal_paragraphs() {
        let mut paras: Vec<Para> = (0..7).map(|i| para(ParaKind::Normal, &format!("Body {i}"), indented())).collect();
        paras.push(para(ParaKind::Normal, "Other a", ParaFormat { indent_first: Some(0.0), space_after: Some(12.0), ..Default::default() }));
        paras.push(para(ParaKind::Normal, "Other b", ParaFormat { indent_first: Some(18.0), ..Default::default() }));
        paras.push(para(ParaKind::Normal, "Other c", ParaFormat { align: Some("center".into()), ..Default::default() }));
        // not body text: these do not vote
        for _ in 0..10 {
            paras.push(para(ParaKind::Heading(1), "Heading", ParaFormat { indent_first: Some(0.0), ..Default::default() }));
            paras.push(para(ParaKind::ListItem, "Item", ParaFormat { indent_first: Some(0.0), ..Default::default() }));
            paras.push(para(ParaKind::Normal, "* * *", ParaFormat { indent_first: Some(0.0), ..Default::default() }));
            paras.push(Para { fmt: ParaFormat { indent_first: Some(0.0), ..Default::default() }, ..blank() });
        }
        let d = body_default(&paras);
        assert_eq!(d, ParaFormat { indent_first: Some(36.0), space_after: Some(0.0), ..Default::default() });
    }

    #[test]
    fn no_default_when_no_majority() {
        let paras = vec![
            para(ParaKind::Normal, "a", ParaFormat { indent_first: Some(0.0), line_height: Some(1.0), ..Default::default() }),
            para(ParaKind::Normal, "b", ParaFormat { indent_first: Some(12.0), line_height: Some(1.15), ..Default::default() }),
            para(ParaKind::Normal, "c", ParaFormat { indent_first: Some(18.0), line_height: Some(1.5), ..Default::default() }),
            para(ParaKind::Normal, "d", ParaFormat { indent_first: Some(36.0), line_height: Some(2.0), ..Default::default() }),
        ];
        assert_eq!(body_default(&paras), ParaFormat::default());
    }

    #[test]
    fn no_default_from_a_tie_or_two_different_paragraphs() {
        let f = |x: f64| ParaFormat { indent_first: Some(x), ..Default::default() };
        let two = vec![para(ParaKind::Normal, "a", f(0.0)), para(ParaKind::Normal, "b", f(36.0))];
        assert_eq!(body_default(&two), ParaFormat::default());
        let half = vec![
            para(ParaKind::Normal, "a", f(36.0)),
            para(ParaKind::Normal, "b", f(36.0)),
            para(ParaKind::Normal, "c", f(0.0)),
            para(ParaKind::Normal, "d", f(18.0)),
        ];
        assert_eq!(body_default(&half), ParaFormat::default());
    }

    #[test]
    fn attrs_written_only_when_different_from_default() {
        let default = indented();
        let paras = vec![
            para(ParaKind::Normal, "Same as the book", indented()),
            para(ParaKind::Normal, "Flush", ParaFormat { indent_first: Some(0.0), space_after: Some(0.0), ..Default::default() }),
            para(ParaKind::Normal, "Unspecified", ParaFormat::default()),
        ];
        let doc = build_with(&paras, &default, false);
        let c = doc["content"].as_array().unwrap();
        assert_eq!(c[0]["type"], "paragraph");
        assert!(c[0].get("attrs").is_none(), "{}", c[0]);
        assert_eq!(c[1]["attrs"], json!({"indentFirst": 0.0}));
        // unset means the neutral value (0), not the book's 36pt; its neutral space after equals the default
        assert_eq!(c[2]["attrs"], json!({"indentFirst": 0.0}));
    }

    #[test]
    fn unset_paragraph_gets_explicit_neutral_when_default_set() {
        let default = ParaFormat {
            indent_first: Some(36.0), indent_left: Some(10.0), indent_right: Some(10.0), space_before: Some(6.0),
            space_after: Some(6.0), line_height: Some(1.5), align: None,
        };
        let paras = vec![
            para(ParaKind::Normal, "Dialogue", ParaFormat::default()),
            para(ParaKind::Heading(1), "A heading", ParaFormat::default()),
        ];
        let doc = build_with(&paras, &default, false);
        let c = doc["content"].as_array().unwrap();
        let neutral = json!({
            "indentFirst": 0.0, "indentLeft": 0.0, "indentRight": 0.0, "spaceBefore": 0.0, "spaceAfter": 0.0, "lineHeight": 1.0,
        });
        assert_eq!(c[0]["attrs"], neutral, "align stays unset because the default has none");
        // the book default never applies to headings, so they are diffed against nothing: no neutral fill
        assert_eq!(c[1]["attrs"], json!({"level": 2}));
        let own = ParaFormat { indent_first: Some(36.0), space_after: Some(12.0), ..Default::default() };
        let doc = build_with(&[para(ParaKind::Heading(1), "Same as body", own)], &default, false);
        assert_eq!(doc["content"][0]["attrs"], json!({"level": 2, "indentFirst": 36.0, "spaceAfter": 12.0}), "a value equal to the body default is kept");

        let centred = ParaFormat { align: Some("center".into()), ..Default::default() };
        let doc = build_with(&[para(ParaKind::Normal, "x", ParaFormat::default())], &centred, false);
        assert_eq!(doc["content"][0]["attrs"], json!({"align": "left"}));
    }

    #[test]
    fn no_neutral_attrs_when_default_unset() {
        let doc = build_with(&[para(ParaKind::Normal, "Plain", ParaFormat::default())], &ParaFormat::default(), false);
        assert!(doc["content"][0].get("attrs").is_none(), "{}", doc["content"][0]);
    }

    #[test]
    fn headings_get_attrs_lists_and_scene_breaks_do_not() {
        let default = ParaFormat::default();
        let fmt = ParaFormat { align: Some("center".into()), space_before: Some(24.0), ..Default::default() };
        let mut item = para(ParaKind::ListItem, "An item", fmt.clone());
        item.list = Some(ListInfo { ordered: false, level: 0, id: String::new(), start: 1 });
        let paras = vec![
            para(ParaKind::Heading(1), "A heading", fmt.clone()),
            item,
            para(ParaKind::Normal, "* * *", fmt.clone()),
            para(ParaKind::Normal, "Body", fmt.clone()),
        ];
        let doc = build_with(&paras, &default, false);
        let c = doc["content"].as_array().unwrap();
        assert_eq!(c[0]["type"], "heading");
        assert_eq!(c[0]["attrs"], json!({"level": 2, "align": "center", "spaceBefore": 24.0}));
        assert_eq!(c[1]["type"], "bulletList");
        assert!(c[1]["content"][0]["content"][0].get("attrs").is_none(), "{}", c[1]);
        assert_eq!(c[2]["type"], "sceneBreak");
        assert_eq!(c[2]["attrs"], json!({"style": "default"}));
        assert_eq!(c[3]["attrs"], json!({"align": "center", "spaceBefore": 24.0}));
    }

    #[test]
    fn blank_breaks_still_detected_with_spacing() {
        let default = indented();
        let spaced = ParaFormat { space_after: Some(12.0), ..indented() };
        let paras = vec![
            para(ParaKind::Normal, "One", indented()),
            Para { fmt: spaced.clone(), ..blank() },
            para(ParaKind::Normal, "Two", spaced),
        ];
        let doc = build_with(&paras, &default, true);
        let types: Vec<&str> = doc["content"].as_array().unwrap().iter().map(|n| n["type"].as_str().unwrap()).collect();
        assert_eq!(types, ["paragraph", "sceneBreak", "paragraph"]);
        assert_eq!(doc["content"][2]["attrs"], json!({"spaceAfter": 12.0}));
    }
}
