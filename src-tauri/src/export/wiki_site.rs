//! Publishable, spoiler-aware static wiki (IDEA.md 4.9, V2): the world's wiki as a folder (or .zip) of plain HTML that
//! a reader can open offline from `file://`.
//!
//! The author picks a spoiler *horizon* (everything, the end of a book, or a chapter). The horizon becomes a rank in
//! story order (`books.series_order`, `chapters.position`, via `STORY_ORDER`) and every piece of content is filtered
//! against it **before** anything is rendered, so withheld material cannot reach a page, a link, the search index or a
//! file name:
//!
//! * entries whose `reveal_chapter_id` ranks after the horizon are omitted entirely (NULL means "always revealed");
//! * links (`[[...]]`, `wikiLink` nodes, infobox entry-link fields, relationships, memberships, places, timeline
//!   participants) are resolved against the whole world and then rendered as links only when the target is
//!   visible, otherwise as the author's own typed text (links) or not at all (everything else);
//! * relationships and memberships need both ends visible, their own reveal point, and a start at or before the
//!   horizon; their bounds are inclusive and NULL means open (`end < horizon` reads as "formerly");
//! * "appears in" lists only chapters at or before the horizon; book states (off by default) only books up to it;
//! * timeline events need a chapter link at or before the horizon (an unanchored event is withheld unless the horizon
//!   is "everything"), and a hidden linked event entry hides the event;
//! * the data read is explicit: `entries.notes`, `memberships.notes`, `entries.body_text` and `entries_fts` (which
//!   hold per-book state text from every book) are never selected.
//!
//! `build_site` is pure over a `&Connection` and returns an in-memory file map plus a report for the author (which
//! includes the *names* of withheld entries: the report is shown in the app and is never written into the site).
//! The writers (`write_site_folder`, `site_zip_bytes`, `export_wiki_site`) validate every path.
//!
//! Offline mechanics: every page carries a CSP meta (`default-src 'none'`, no remote anything). Pages are script-free;
//! `search.html` embeds the index as a JSON data block and one inline script allowed by its SHA-256 (fetching a JSON
//! file does not work from `file://`). Styles are one inline block allowed by hash. Links are explicit `.html` paths.

use super::docx::xml_escape;
use super::{check_dest_ext, write_atomic, ImageData, ImageSource};
use crate::commands::books::STORY_ORDER;
use crate::commands::entries::ENTRY_TYPES;
use crate::commands::links::{normalize_target, LinkRef, Resolver};
use crate::commands::templates::FIELD_KINDS;
use crate::commands::themes::{allowed_variables, check_value, Theme, BUILTIN};
use crate::commands::timeline;
use crate::db::{new_id, DbError, DbResult};
use base64::Engine;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path};
use std::rc::Rc;

// ---------------------------------------------------------------
// Options and report
// ---------------------------------------------------------------

/// How much of the story the published wiki may reveal.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Horizon {
    /// No filtering by reveal point.
    Everything,
    /// Through the end of this book (and every book before it).
    Book { id: String },
    /// Through this chapter, inclusive.
    Chapter { id: String },
}

#[derive(Debug, Clone, Deserialize)]
pub struct WikiSiteOptions {
    pub horizon: Horizon,
    /// Per-book entry state (role, status, summary). Author-facing, so off unless asked for.
    #[serde(default)]
    pub include_states: bool,
    #[serde(default = "yes")]
    pub include_relationships: bool,
    #[serde(default = "yes")]
    pub include_timeline: bool,
    /// A theme id (built in or from the themes folder).
    #[serde(default = "light")]
    pub theme: String,
}

fn yes() -> bool {
    true
}
fn light() -> String {
    "light".into()
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct WikiEntryStatus {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    pub reveal_chapter_id: Option<String>,
    pub included: bool,
}

/// A withheld entry whose name or alias still appears in the text of visible pages (typed prose, link text).
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct NameMention {
    pub withheld_name: String,
    pub pages: Vec<String>,
}

#[derive(Debug, Serialize, Clone, Default)]
pub struct WikiSiteReport {
    pub horizon_label: String,
    /// Every entry in the world with whether it is published. Author-only.
    pub entries: Vec<WikiEntryStatus>,
    pub included: usize,
    pub withheld: usize,
    pub relationships_included: usize,
    pub relationships_withheld: usize,
    pub memberships_included: usize,
    pub memberships_withheld: usize,
    pub events_included: usize,
    pub events_withheld: usize,
    pub states_included: usize,
    pub name_mentions: Vec<NameMention>,
    pub warnings: Vec<String>,
    pub pages: usize,
    pub files: usize,
    pub bytes: u64,
}

pub struct SiteBuild {
    pub files: BTreeMap<String, Vec<u8>>,
    pub report: WikiSiteReport,
}

/// Image source for previews: the report does not depend on image files.
pub struct NoImages;
impl ImageSource for NoImages {
    fn image(&mut self, _asset_id: &str) -> Option<Rc<ImageData>> {
        None
    }
}

// ---------------------------------------------------------------
// Horizon
// ---------------------------------------------------------------

struct Plan {
    ranks: HashMap<String, i64>,
    /// `None` = everything. Otherwise the highest chapter rank that is revealed (-1: no chapter at all).
    limit: Option<i64>,
    /// Books reached by the horizon; `None` = all.
    books: Option<HashSet<String>>,
    label: String,
}

impl Plan {
    /// A reveal point or span start: NULL is "from the start". An unknown chapter id fails closed.
    fn revealed(&self, chapter: &Option<String>) -> bool {
        match (chapter, self.limit) {
            (None, _) | (_, None) => true,
            (Some(id), Some(l)) => self.ranks.get(id).is_some_and(|r| *r <= l),
        }
    }
    fn chapter_ok(&self, id: &str) -> bool {
        match self.limit {
            None => true,
            Some(l) => self.ranks.get(id).is_some_and(|r| *r <= l),
        }
    }
    fn book_ok(&self, id: &str) -> bool {
        self.books.as_ref().is_none_or(|s| s.contains(id))
    }
}

fn chapter_label(kind: &str, number: &Option<String>, title: &str) -> String {
    if kind == "chapter" {
        let t = if title.is_empty() { String::new() } else { format!(". {title}") };
        format!("Chapter {}{t}", number.as_deref().unwrap_or("")).trim().to_string()
    } else if !title.is_empty() {
        title.to_string()
    } else {
        kind.replace('_', " ")
    }
}

fn make_plan(conn: &Connection, world_id: &str, horizon: &Horizon) -> DbResult<Plan> {
    let world_ok: i64 = conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    if world_ok == 0 {
        return Err(DbError::NotFound(format!("world {world_id}")));
    }
    // (chapter id, book id, rank) in story order
    let mut st = conn.prepare(&format!(
        "SELECT c.id, b.id FROM chapters c JOIN books b ON b.id = c.book_id WHERE b.world_id=?1 ORDER BY {STORY_ORDER}"
    ))?;
    let chapters = st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
    let ranks: HashMap<String, i64> = chapters.iter().enumerate().map(|(i, (c, _))| (c.clone(), i as i64)).collect();
    let mut st = conn.prepare("SELECT id, title FROM books WHERE world_id=?1 ORDER BY series_order, created_at, id")?;
    let books = st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
    let through = |book_id: &str| -> Option<(HashSet<String>, i64)> {
        let pos = books.iter().position(|(b, _)| b == book_id)?;
        let set: HashSet<String> = books[..=pos].iter().map(|(b, _)| b.clone()).collect();
        let limit = chapters.iter().enumerate().filter(|(_, (_, b))| set.contains(b)).map(|(i, _)| i as i64).max().unwrap_or(-1);
        Some((set, limit))
    };
    match horizon {
        Horizon::Everything => Ok(Plan { ranks, limit: None, books: None, label: "the whole story".into() }),
        Horizon::Book { id } => {
            let (set, limit) = through(id).ok_or_else(|| DbError::NotFound(format!("book {id}")))?;
            let title = books.iter().find(|(b, _)| b == id).map(|(_, t)| t.clone()).unwrap_or_default();
            Ok(Plan { ranks, limit: Some(limit), books: Some(set), label: format!("the end of {title}") })
        }
        Horizon::Chapter { id } => {
            let rank = *ranks.get(id).ok_or_else(|| DbError::NotFound(format!("chapter {id}")))?;
            let (book_id, book_title, kind, number, title): (String, String, String, Option<String>, String) = conn.query_row(
                "SELECT b.id, b.title, c.kind, c.number_label, c.title FROM chapters c JOIN books b ON b.id=c.book_id WHERE c.id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )?;
            let (set, _) = through(&book_id).ok_or_else(|| DbError::NotFound(format!("book {book_id}")))?;
            Ok(Plan { ranks, limit: Some(rank), books: Some(set), label: format!("{book_title}, {}", chapter_label(&kind, &number, &title)) })
        }
    }
}

// ---------------------------------------------------------------
// Loaded world data (only what may be published; notes are never selected)
// ---------------------------------------------------------------

struct EntryRow {
    id: String,
    etype: String,
    name: String,
    subtype: Option<String>,
    summary: Option<String>,
    parent_id: Option<String>,
    body: Value,
    fields: Value,
    profile: Option<String>,
    template_id: Option<String>,
    builtin: Option<String>,
    reveal: Option<String>,
    visible: bool,
    file: String,
    aliases: Vec<(String, String)>,
    tags: Vec<String>,
}

struct Appearance {
    book_id: String,
    book_title: String,
    label: String,
    count: i64,
}

struct Rel {
    from: String,
    to: String,
    kind: String,
    label: Option<String>,
    directional: bool,
    description: Option<String>,
    start: Option<String>,
    end: Option<String>,
    reveal: Option<String>,
}

struct Mem {
    character: String,
    group: String,
    role: Option<String>,
    rank: Option<String>,
    start: Option<String>,
    end: Option<String>,
}

struct State {
    book_id: String,
    book_title: String,
    role: Option<String>,
    status: Option<String>,
    summary: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Span {
    Current,
    Former,
}

struct TemplateDef {
    etype: String,
    subtype: Option<String>,
    default: bool,
    fields: Vec<Field>,
}

#[derive(Clone)]
struct Field {
    key: String,
    label: String,
    kind: String,
}

const BUILTIN_TEMPLATES: &[(&str, &str)] = &[
    ("builtin:character", include_str!("../../../src/lib/templates/character.json")),
    ("builtin:family", include_str!("../../../src/lib/templates/family.json")),
    ("builtin:faction", include_str!("../../../src/lib/templates/faction.json")),
    ("builtin:region", include_str!("../../../src/lib/templates/region.json")),
    ("builtin:city", include_str!("../../../src/lib/templates/city.json")),
    ("builtin:landmark", include_str!("../../../src/lib/templates/landmark.json")),
    ("builtin:item", include_str!("../../../src/lib/templates/item.json")),
    ("builtin:event", include_str!("../../../src/lib/templates/event.json")),
    ("builtin:creature", include_str!("../../../src/lib/templates/creature.json")),
    ("builtin:belief", include_str!("../../../src/lib/templates/belief.json")),
    ("builtin:concept", include_str!("../../../src/lib/templates/concept.json")),
    ("builtin:system", include_str!("../../../src/lib/templates/system.json")),
];

fn parse_fields(v: &Value) -> Vec<Field> {
    v.get("fields")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    let key = f.get("key")?.as_str()?.to_string();
                    let kind = f.get("kind")?.as_str().filter(|k| FIELD_KINDS.contains(k))?.to_string();
                    Some(Field { label: f.get("label").and_then(Value::as_str).unwrap_or(&key).to_string(), key, kind })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn builtin_defs() -> Vec<(String, TemplateDef)> {
    BUILTIN_TEMPLATES
        .iter()
        .filter_map(|(id, text)| {
            let v: Value = serde_json::from_str(text).ok()?;
            Some((
                id.to_string(),
                TemplateDef {
                    etype: v.get("type")?.as_str()?.to_string(),
                    subtype: v.get("subtype").and_then(Value::as_str).map(str::to_string),
                    default: v.get("default").and_then(Value::as_bool).unwrap_or(false),
                    fields: parse_fields(&v),
                },
            ))
        })
        .collect()
}

/// The infobox fields that apply to an entry: its chosen template (author or built-in), else the built-in for its
/// subtype, else the default for its type (the same order as `templateFor` in `src/lib/templates`).
fn template_fields(conn: &Connection, e: &EntryRow, builtins: &[(String, TemplateDef)]) -> DbResult<Vec<Field>> {
    if let Some(id) = &e.template_id {
        let def: Option<String> = conn.query_row("SELECT definition FROM entry_templates WHERE id=?1", [id], |r| r.get(0)).optional()?;
        if let Some(v) = def.and_then(|d| serde_json::from_str::<Value>(&d).ok()) {
            return Ok(parse_fields(&v));
        }
    }
    if let Some(b) = &e.builtin {
        if let Some((_, d)) = builtins.iter().find(|(id, _)| id == b) {
            return Ok(d.fields.clone());
        }
    }
    let of_type: Vec<&TemplateDef> = builtins.iter().map(|(_, d)| d).filter(|d| d.etype == e.etype).collect();
    let same = |a: &Option<String>, b: &Option<String>| a.as_deref().map(|s| s.trim().to_lowercase()) == b.as_deref().map(|s| s.trim().to_lowercase());
    let pick = e
        .subtype
        .as_ref()
        .and_then(|_| of_type.iter().find(|d| d.subtype.is_some() && same(&d.subtype, &e.subtype)))
        .or_else(|| of_type.iter().find(|d| d.default && d.subtype.is_none()))
        .or_else(|| of_type.iter().find(|d| d.default));
    Ok(pick.map(|d| d.fields.clone()).unwrap_or_default())
}

// ---------------------------------------------------------------
// Context
// ---------------------------------------------------------------

struct Cx {
    plan: Plan,
    world_name: String,
    entries: Vec<EntryRow>,
    index: HashMap<String, usize>,
    resolver: Resolver,
    css: String,
    css_hash: String,
    /// Types that have at least one visible entry, in `ENTRY_TYPES` order.
    types: Vec<&'static str>,
    has_timeline: bool,
}

impl Cx {
    fn entry(&self, id: &str) -> Option<&EntryRow> {
        self.index.get(id).map(|i| &self.entries[*i])
    }
    fn visible(&self, id: &str) -> Option<&EntryRow> {
        self.entry(id).filter(|e| e.visible)
    }
    /// Link from a page at `depth` (0 = site root, 1 = inside `entries/`, 2 = inside `types/`) to an entry page.
    fn href(&self, e: &EntryRow, depth: usize) -> String {
        match depth {
            0 => format!("entries/{}.html", e.file),
            1 => format!("{}.html", e.file),
            _ => format!("../entries/{}.html", e.file),
        }
    }
}

fn type_plural(t: &str) -> &'static str {
    match t {
        "character" => "Characters",
        "faction" => "Factions",
        "family" => "Families",
        "place" => "Places",
        "item" => "Items",
        "event" => "Events",
        "concept" => "Concepts",
        "system" => "Systems and rules",
        _ => "Other",
    }
}

fn type_singular(t: &str) -> &'static str {
    match t {
        "character" => "Character",
        "faction" => "Faction",
        "family" => "Family",
        "place" => "Place",
        "item" => "Item",
        "event" => "Event",
        "concept" => "Concept",
        "system" => "System or rule",
        _ => "Other",
    }
}

/// A file-name-safe page name: lowercase ASCII letters, digits and hyphens. Anything else falls back to the entry id.
fn page_file(slug: &str, id: &str, used: &mut HashSet<String>) -> String {
    let clean: String = slug.chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-').collect();
    let clean = clean.trim_matches('-').to_string();
    let idpart: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect::<String>().to_lowercase();
    let mut base = if clean == slug && !clean.is_empty() { clean } else if clean.is_empty() { format!("entry-{idpart}") } else { format!("{clean}-{idpart}") };
    base.truncate(80);
    let mut name = base.clone();
    let mut n = 2;
    while !used.insert(name.clone()) {
        name = format!("{base}-{n}");
        n += 1;
    }
    name
}

fn theme_css(theme: &Theme) -> String {
    let allowed = allowed_variables();
    let light: Value = serde_json::from_str(BUILTIN[0].1).unwrap_or(Value::Null);
    let mut vars: BTreeMap<String, String> = light["variables"].as_object().map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()).unwrap_or_default();
    for (k, v) in &theme.variables {
        // whitelisted names and values only (the theme loader checked them already; this is the second lock)
        if allowed.contains(k) && check_value(v).is_ok() {
            vars.insert(k.clone(), v.clone());
        }
    }
    let mut css = String::from(":root{");
    for (k, v) in vars {
        css.push_str(&format!("{k}:{v};"));
    }
    css.push('}');
    css.push_str(BASE_CSS);
    css
}

const BASE_CSS: &str = "\
*{box-sizing:border-box}\
body{margin:0;background:var(--bg);color:var(--fg);font-family:var(--font-ui);line-height:1.55}\
a{color:var(--accent)}\
.skip{position:absolute;left:-999px}.skip:focus{left:8px;top:8px;background:var(--surface);padding:.3rem .6rem;z-index:5}\
header.site{background:var(--surface);border-bottom:1px solid var(--border);padding:.6rem 1rem;display:flex;flex-wrap:wrap;gap:.6rem 1.2rem;align-items:center}\
header.site .brand{font-weight:700;text-decoration:none}\
header.site nav ul{list-style:none;margin:0;padding:0;display:flex;flex-wrap:wrap;gap:.3rem 1rem}\
header.site form{margin-left:auto;display:flex;gap:.4rem;align-items:center}\
header.site label{position:absolute;left:-999px}\
input,button{font:inherit;color:var(--fg);background:var(--bg);border:1px solid var(--border);border-radius:4px;padding:.25rem .5rem}\
main{max-width:56rem;margin:0 auto;padding:1.2rem 1rem 3rem;font-family:var(--font-prose)}\
h1,h2,h3{font-family:var(--font-ui);line-height:1.25}\
h1{margin:.2rem 0 .2rem;font-size:1.8rem}h2{font-size:1.15rem;margin:1.6rem 0 .4rem;border-bottom:1px solid var(--border);padding-bottom:.2rem}\
.kind{color:var(--muted);font-family:var(--font-ui);margin:0 0 .8rem}.muted{color:var(--muted)}\
.summary{font-style:italic}\
.infobox{float:right;width:18rem;max-width:100%;margin:0 0 1rem 1.2rem;border:1px solid var(--border);border-radius:8px;background:var(--surface);padding:.7rem .9rem;font-family:var(--font-ui);font-size:.92rem}\
.infobox h2{margin:0 0 .4rem;border:0;font-size:.8rem;text-transform:uppercase;letter-spacing:.06em;color:var(--muted)}\
.infobox img{max-width:100%;height:auto;border-radius:4px}\
.infobox dl{margin:0}.infobox dt{font-size:.78rem;color:var(--muted);margin-top:.5rem}.infobox dd{margin:0;overflow-wrap:anywhere;white-space:pre-wrap}\
.infobox ul{margin:0;padding-left:1.1rem}\
figure{margin:1rem 0}figure img{max-width:100%;height:auto}figcaption{color:var(--muted);font-size:.9rem}\
blockquote{margin:.8rem 0;padding-left:1rem;border-left:3px solid var(--border);color:var(--muted)}\
pre{background:var(--surface);padding:.6rem .8rem;border-radius:4px;overflow:auto}code{font-family:ui-monospace,Menlo,Consolas,monospace;font-size:.9em}\
.scene-break{text-align:center;letter-spacing:.5em;margin:1.2rem 0;color:var(--muted)}\
.letter{margin:1rem 2rem;padding:.6rem 1.2rem .1rem;background:var(--surface);border:1px solid var(--border);border-left:4px solid var(--accent);border-radius:3px}\
.text-thread{margin:1rem 0;display:flex;flex-direction:column;gap:.5rem}\
.thread-message{max-width:75%;padding:.4rem .8rem;border-radius:14px;background:var(--surface);border:1px solid var(--border);align-self:flex-start}\
.thread-message[data-side=right]{align-self:flex-end;background:var(--accent-soft);border-color:var(--accent)}\
.thread-sender{font-weight:700;font-size:.8em;color:var(--muted)}\
.small-caps{font-variant-caps:small-caps}\
ul.plain{list-style:none;padding:0}ul.plain li{padding:.15rem 0}\
ul.cols{columns:2 14rem;list-style:none;padding:0}ul.cols li{break-inside:avoid;padding:.15rem 0}\
.tags{display:flex;flex-wrap:wrap;gap:.4rem;list-style:none;padding:0;font-family:var(--font-ui);font-size:.85rem}.tags li{border:1px solid var(--border);border-radius:99px;padding:0 .6rem}\
footer.site{max-width:56rem;margin:0 auto;padding:1rem;color:var(--muted);font-size:.85rem;border-top:1px solid var(--border);clear:both}\
.results li{padding:.4rem 0;border-bottom:1px solid var(--border)}\
@media (max-width:40rem){.infobox{float:none;width:auto;margin:0 0 1rem}}\
";

const SEARCH_JS: &str = r#"(function(){
var node=document.getElementById('search-data');var data=[];
try{data=JSON.parse(node.textContent||'[]');}catch(e){}
var input=document.getElementById('q2'),out=document.getElementById('results'),stat=document.getElementById('status');
function norm(s){return String(s||'').normalize('NFD').replace(/[̀-ͯ]/g,'').toLowerCase();}
var rows=data.map(function(d){return{d:d,name:norm(d.n),all:norm([d.n].concat(d.a||[],d.g||[],[d.t,d.s,d.x]).join(' '))};});
function run(){
var q=norm(input.value).split(/\s+/).filter(Boolean);
while(out.firstChild)out.removeChild(out.firstChild);
if(!q.length){stat.textContent=data.length+' pages to search.';return;}
var hits=[];
rows.forEach(function(r){var score=0;for(var i=0;i<q.length;i++){if(r.all.indexOf(q[i])<0){return;}score+=r.name.indexOf(q[i])>=0?2:1;}hits.push({r:r,score:score});});
hits.sort(function(a,b){return b.score-a.score||a.r.d.n.localeCompare(b.r.d.n);});
hits.slice(0,100).forEach(function(h){var li=document.createElement('li'),a=document.createElement('a');a.href=h.r.d.u;a.textContent=h.r.d.n;li.appendChild(a);
var m=document.createElement('span');m.className='muted';m.textContent=' ('+h.r.d.t+')';li.appendChild(m);
if(h.r.d.s){var p=document.createElement('div');p.textContent=h.r.d.s;li.appendChild(p);}out.appendChild(li);});
stat.textContent=hits.length===0?'No pages match.':hits.length+(hits.length===1?' page matches.':' pages match.');
}
try{var p=new URLSearchParams(location.search).get('q');if(p)input.value=p;}catch(e){}
input.addEventListener('input',run);
document.getElementById('search-form').addEventListener('submit',function(e){e.preventDefault();run();});
run();
})();"#;

fn sha256_b64(s: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(Sha256::digest(s.as_bytes()))
}

fn csp(css_hash: &str, script_hash: Option<&str>) -> String {
    let script = script_hash.map(|h| format!("script-src 'sha256-{h}'; ")).unwrap_or_default();
    format!("default-src 'none'; img-src 'self' file: data:; style-src 'sha256-{css_hash}'; {script}base-uri 'none'")
}

fn esc(s: &str) -> String {
    xml_escape(s)
}

/// One page's markup plus the text of everything the author wrote on it (for the name-mention check).
struct Out {
    html: String,
    text: String,
}

impl Out {
    fn new() -> Out {
        Out { html: String::new(), text: String::new() }
    }
    fn raw(&mut self, s: &str) {
        self.html.push_str(s);
    }
    /// Escaped text, also recorded for the mention scan.
    fn t(&mut self, s: &str) {
        self.html.push_str(&esc(s));
        self.text.push_str(s);
        self.text.push('\n');
    }
}

fn wrap(cx: &Cx, depth: usize, title: &str, main: &str, script: Option<&str>) -> String {
    let p = if depth == 0 { "" } else { "../" };
    let mut nav = format!("<li><a href=\"{p}index.html\">Home</a></li>");
    for t in &cx.types {
        nav.push_str(&format!("<li><a href=\"{p}types/{t}.html\">{}</a></li>", type_plural(t)));
    }
    if cx.has_timeline {
        nav.push_str(&format!("<li><a href=\"{p}timeline.html\">Timeline</a></li>"));
    }
    let script_hash = script.map(sha256_b64);
    let script_tag = script.map(|s| format!("<script>{s}</script>")).unwrap_or_default();
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
<meta http-equiv=\"Content-Security-Policy\" content=\"{}\"><meta name=\"referrer\" content=\"no-referrer\">\
<title>{}</title><style>{}</style></head><body>\
<a class=\"skip\" href=\"#main\">Skip to content</a>\
<header class=\"site\"><a class=\"brand\" href=\"{p}index.html\">{}</a><nav aria-label=\"Sections\"><ul>{nav}</ul></nav>\
<form action=\"{p}search.html\" method=\"get\" role=\"search\"><label for=\"q\">Search the wiki</label><input id=\"q\" type=\"search\" name=\"q\" placeholder=\"Search\"><button type=\"submit\">Search</button></form></header>\
<main id=\"main\">{main}</main>\
<footer class=\"site\">Includes world material up to {}.</footer>{script_tag}</body></html>\n",
        esc(&csp(&cx.css_hash, script_hash.as_deref())),
        esc(title),
        cx.css,
        esc(&cx.world_name),
        esc(&cx.plan.label),
    )
}

// ---------------------------------------------------------------
// Body rendering (TipTap JSON to HTML)
// ---------------------------------------------------------------

struct Acc<'a> {
    cx: &'a Cx,
    images: &'a mut dyn ImageSource,
    assets: &'a mut BTreeMap<String, Vec<u8>>,
    plain: String,
    /// Visible entries this body links to (for backlinks).
    targets: BTreeSet<String>,
}

fn safe_name(s: &str) -> String {
    let c: String = s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(64).collect();
    if c.is_empty() { "img".into() } else { c }
}

impl Acc<'_> {
    /// Stores the image file (named from its id, never its original file name) and returns its path from `entries/`.
    fn image_path(&mut self, asset_id: &str) -> Option<(String, Rc<ImageData>)> {
        let img = self.images.image(asset_id)?;
        let name = format!("assets/{}.{}", safe_name(asset_id), img.ext);
        self.assets.entry(name.clone()).or_insert_with(|| img.bytes.clone());
        Some((format!("../{name}"), img))
    }

    fn link(&mut self, target: &str, entry_id: Option<String>, out: &mut String) {
        let shown = normalize_target(target);
        let resolved = self.cx.resolver.resolve(&LinkRef { target: shown.clone(), entry_id });
        self.plain.push_str(&shown);
        match resolved.as_deref().and_then(|id| self.cx.visible(id)) {
            Some(e) => {
                self.targets.insert(e.id.clone());
                out.push_str(&format!("<a href=\"{}\">{}</a>", self.cx.href(e, 1), esc(&shown)));
            }
            // hidden, broken or ambiguous: the author's typed text, no link, no id, no slug
            None => out.push_str(&esc(&shown)),
        }
    }

    fn text(&mut self, s: &str, marks: &[Value], out: &mut String) {
        // split plain `[[target]]` occurrences (same grammar as `links::scan_text_links`)
        let chars: Vec<char> = s.chars().collect();
        let mut pieces: Vec<(bool, String)> = vec![];
        let (mut i, mut start) = (0, 0);
        while i + 1 < chars.len() {
            if chars[i] == '[' && chars[i + 1] == '[' {
                let mut j = i + 2;
                while j < chars.len() && !matches!(chars[j], '[' | ']' | '\n') {
                    j += 1;
                }
                if j > i + 2 && j + 1 < chars.len() && chars[j] == ']' && chars[j + 1] == ']' {
                    let target = normalize_target(&chars[i + 2..j].iter().collect::<String>());
                    if !target.is_empty() {
                        if i > start {
                            pieces.push((false, chars[start..i].iter().collect()));
                        }
                        pieces.push((true, target));
                        i = j + 2;
                        start = i;
                        continue;
                    }
                }
            }
            i += 1;
        }
        if start < chars.len() {
            pieces.push((false, chars[start..].iter().collect()));
        }
        for (is_link, p) in pieces {
            let mut inner = String::new();
            if is_link {
                self.link(&p, None, &mut inner);
            } else {
                self.plain.push_str(&p);
                inner.push_str(&esc(&p));
            }
            out.push_str(&wrap_marks(inner, marks));
        }
    }

    fn children(&mut self, n: &Value, out: &mut String) {
        for k in n.get("content").and_then(Value::as_array).into_iter().flatten() {
            self.node(k, out);
        }
    }

    fn block(&mut self, tag: &str, attrs: &str, n: &Value, out: &mut String) {
        out.push_str(&format!("<{tag}{attrs}>"));
        self.children(n, out);
        out.push_str(&format!("</{tag}>"));
        self.plain.push(' ');
    }

    fn node(&mut self, n: &Value, out: &mut String) {
        let attrs = n.get("attrs");
        let attr_str = |k: &str| attrs.and_then(|a| a.get(k)).and_then(Value::as_str).unwrap_or("");
        match n.get("type").and_then(Value::as_str).unwrap_or("") {
            "text" => {
                let marks: Vec<Value> = n.get("marks").and_then(Value::as_array).cloned().unwrap_or_default();
                self.text(n.get("text").and_then(Value::as_str).unwrap_or(""), &marks, out);
            }
            "paragraph" => self.block("p", "", n, out),
            "heading" => {
                let level = attrs.and_then(|a| a.get("level")).and_then(Value::as_i64).unwrap_or(1).clamp(1, 5) + 1;
                self.block(&format!("h{level}"), "", n, out)
            }
            "bulletList" => self.block("ul", "", n, out),
            "orderedList" => {
                let start = attrs.and_then(|a| a.get("start")).and_then(Value::as_i64).unwrap_or(1);
                self.block("ol", &format!(" start=\"{start}\""), n, out)
            }
            "listItem" => self.block("li", "", n, out),
            "blockquote" => self.block("blockquote", "", n, out),
            "codeBlock" => {
                out.push_str("<pre><code>");
                self.children(n, out);
                out.push_str("</code></pre>");
            }
            "horizontalRule" => out.push_str("<hr>"),
            "sceneBreak" => out.push_str("<div class=\"scene-break\" role=\"separator\">* * *</div>"),
            "letter" => self.block("div", " class=\"letter\" role=\"group\" aria-label=\"Letter\"", n, out),
            "textThread" => self.block("div", " class=\"text-thread\" role=\"group\" aria-label=\"Text thread\"", n, out),
            "textMessage" => {
                let side = if attr_str("side") == "right" { "right" } else { "left" };
                self.block("div", &format!(" class=\"thread-message\" data-side=\"{side}\""), n, out)
            }
            "textSender" => self.block("div", " class=\"thread-sender\"", n, out),
            "textBody" => self.block("div", " class=\"thread-body\"", n, out),
            "hardBreak" => {
                out.push_str("<br>");
                self.plain.push(' ');
            }
            "wikiLink" => {
                let target = attr_str("target").to_string();
                let id = Some(attr_str("entryId").to_string()).filter(|s| !s.is_empty());
                if !normalize_target(&target).is_empty() {
                    self.link(&target, id, out);
                }
            }
            "image" => {
                let asset = attr_str("assetId");
                if let Some((src, img)) = self.image_path(asset) {
                    let alt = Some(attr_str("alt")).filter(|a| !a.trim().is_empty()).map(str::to_string).unwrap_or_else(|| img.alt.clone());
                    let caption = attr_str("caption").trim().to_string();
                    out.push_str(&format!("<figure><img src=\"{}\" alt=\"{}\">", esc(&src), esc(&alt)));
                    if !caption.is_empty() {
                        out.push_str(&format!("<figcaption>{}</figcaption>", esc(&caption)));
                        self.plain.push_str(&caption);
                        self.plain.push(' ');
                    }
                    out.push_str("</figure>");
                }
            }
            _ => self.children(n, out),
        }
    }
}

fn safe_href(h: &str) -> bool {
    let l = h.to_ascii_lowercase();
    l.starts_with("https://") || l.starts_with("http://") || l.starts_with("mailto:")
}

fn wrap_marks(mut inner: String, marks: &[Value]) -> String {
    for m in marks.iter().rev() {
        let t = m.get("type").and_then(Value::as_str).unwrap_or("");
        inner = match t {
            "bold" => format!("<strong>{inner}</strong>"),
            "italic" => format!("<em>{inner}</em>"),
            "strike" => format!("<s>{inner}</s>"),
            "code" => format!("<code>{inner}</code>"),
            "smallCaps" => format!("<span class=\"small-caps\">{inner}</span>"),
            "link" => match m.get("attrs").and_then(|a| a.get("href")).and_then(Value::as_str).filter(|h| safe_href(h)) {
                Some(h) => format!("<a href=\"{}\" rel=\"noopener noreferrer\">{inner}</a>", esc(h)),
                None => inner,
            },
            _ => inner,
        };
    }
    inner
}

// ---------------------------------------------------------------
// Fields
// ---------------------------------------------------------------

fn list_items(v: &Value) -> Vec<(String, Option<String>)> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|it| {
            let text = it.get("text")?.as_str()?.trim().to_string();
            if text.is_empty() {
                return None;
            }
            Some((text, it.get("note").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).map(str::to_string)))
        })
        .collect()
}

fn scalar_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------
// Visibility of spans
// ---------------------------------------------------------------

fn span_state(plan: &Plan, start: &Option<String>, end: &Option<String>, reveal: &Option<String>) -> Option<Span> {
    if !plan.revealed(reveal) || !plan.revealed(start) {
        return None;
    }
    match (end, plan.limit) {
        (None, _) => Some(Span::Current),
        (Some(_), None) => Some(Span::Former),
        // inclusive end: a span that ends at the horizon chapter is still current there
        (Some(id), Some(l)) => match plan.ranks.get(id) {
            Some(r) if *r >= l => Some(Span::Current),
            Some(_) => Some(Span::Former),
            None => Some(Span::Former),
        },
    }
}

// ---------------------------------------------------------------
// Build
// ---------------------------------------------------------------

struct Loaded {
    appearances: HashMap<String, Vec<Appearance>>,
    rels: Vec<Rel>,
    mems: Vec<Mem>,
    states: HashMap<String, Vec<State>>,
}

fn load_entries(conn: &Connection, world_id: &str, plan: &Plan) -> DbResult<Vec<EntryRow>> {
    // `notes`, `body_text` and `visibility` are deliberately not selected.
    let mut st = conn.prepare(
        "SELECT id, type, name, slug, subtype, summary, parent_id, body, fields, profile_asset_id, template_id, builtin_template, reveal_chapter_id
         FROM entries WHERE world_id=?1 ORDER BY name COLLATE NOCASE, id",
    )?;
    let mut used = HashSet::new();
    let mut rows = st
        .query_map([world_id], |r| {
            let body: String = r.get(7)?;
            let fields: String = r.get(8)?;
            let id: String = r.get(0)?;
            let slug: String = r.get(3)?;
            Ok((
                EntryRow {
                    id,
                    etype: r.get(1)?,
                    name: r.get(2)?,
                    subtype: r.get(4)?,
                    summary: r.get(5)?,
                    parent_id: r.get(6)?,
                    body: serde_json::from_str(&body).unwrap_or(Value::Null),
                    fields: serde_json::from_str(&fields).unwrap_or(Value::Null),
                    profile: r.get(9)?,
                    template_id: r.get(10)?,
                    builtin: r.get(11)?,
                    reveal: r.get(12)?,
                    visible: false,
                    file: String::new(),
                    aliases: vec![],
                    tags: vec![],
                },
                slug,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for (e, slug) in &mut rows {
        e.visible = plan.revealed(&e.reveal);
        if e.visible {
            e.file = page_file(slug, &e.id, &mut used);
        }
    }
    let mut entries: Vec<EntryRow> = rows.into_iter().map(|(e, _)| e).collect();
    let pos: HashMap<String, usize> = entries.iter().enumerate().map(|(i, e)| (e.id.clone(), i)).collect();
    let mut st = conn.prepare("SELECT a.entry_id, a.alias, a.kind FROM aliases a JOIN entries e ON e.id=a.entry_id WHERE e.world_id=?1 ORDER BY a.alias COLLATE NOCASE, a.id")?;
    for r in st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))? {
        let (id, alias, kind) = r?;
        if let Some(i) = pos.get(&id) {
            entries[*i].aliases.push((alias, kind));
        }
    }
    let mut st = conn.prepare("SELECT et.entry_id, t.name FROM entry_tags et JOIN tags t ON t.id=et.tag_id WHERE t.world_id=?1 ORDER BY t.name COLLATE NOCASE")?;
    for r in st.query_map([world_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (id, tag) = r?;
        if let Some(i) = pos.get(&id) {
            entries[*i].tags.push(tag);
        }
    }
    Ok(entries)
}

fn load_rest(conn: &Connection, world_id: &str, plan: &Plan) -> DbResult<Loaded> {
    let mut appearances: HashMap<String, Vec<Appearance>> = HashMap::new();
    let mut st = conn.prepare(&format!(
        "SELECT m.entry_id, c.id, b.id, b.title, c.kind, c.number_label, c.title, m.mention_count
         FROM mentions m JOIN chapters c ON c.id=m.chapter_id JOIN books b ON b.id=c.book_id
         WHERE b.world_id=?1 ORDER BY {STORY_ORDER}"
    ))?;
    for r in st.query_map([world_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, Option<String>>(5)?, r.get::<_, String>(6)?, r.get::<_, i64>(7)?))
    })? {
        let (entry, chapter, book_id, book_title, kind, number, title, count) = r?;
        if plan.chapter_ok(&chapter) {
            appearances.entry(entry).or_default().push(Appearance { book_id, book_title, label: chapter_label(&kind, &number, &title), count });
        }
    }
    let mut rels = vec![];
    let mut st = conn.prepare(
        "SELECT from_entry_id, to_entry_id, kind, label, directional, description, start_chapter_id, end_chapter_id, reveal_chapter_id
         FROM relationships WHERE world_id=?1 ORDER BY created_at, id",
    )?;
    for r in st.query_map([world_id], |r| {
        Ok(Rel { from: r.get(0)?, to: r.get(1)?, kind: r.get(2)?, label: r.get(3)?, directional: r.get::<_, i64>(4)? != 0, description: r.get(5)?, start: r.get(6)?, end: r.get(7)?, reveal: r.get(8)? })
    })? {
        rels.push(r?);
    }
    let mut mems = vec![];
    // memberships.notes is author-facing and not selected
    let mut st = conn.prepare(
        "SELECT m.character_id, m.group_id, m.role, m.rank, m.start_chapter_id, m.end_chapter_id
         FROM memberships m JOIN entries e ON e.id=m.character_id WHERE e.world_id=?1 ORDER BY m.id",
    )?;
    for r in st.query_map([world_id], |r| {
        Ok(Mem { character: r.get(0)?, group: r.get(1)?, role: r.get(2)?, rank: r.get(3)?, start: r.get(4)?, end: r.get(5)? })
    })? {
        mems.push(r?);
    }
    let mut states: HashMap<String, Vec<State>> = HashMap::new();
    let mut st = conn.prepare(
        "SELECT s.entry_id, b.id, b.title, s.role, s.status, s.summary FROM entry_book_states s JOIN books b ON b.id=s.book_id
         WHERE b.world_id=?1 ORDER BY b.series_order, b.created_at, b.id",
    )?;
    for r in st.query_map([world_id], |r| {
        Ok((r.get::<_, String>(0)?, State { book_id: r.get(1)?, book_title: r.get(2)?, role: r.get(3)?, status: r.get(4)?, summary: r.get(5)? }))
    })? {
        let (entry, s) = r?;
        states.entry(entry).or_default().push(s);
    }
    Ok(Loaded { appearances, rels, mems, states })
}

fn nonblank(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// Builds the whole site in memory. `images` supplies image bytes (use `NoImages` for a preview).
pub fn build_site(conn: &Connection, world_id: &str, opts: &WikiSiteOptions, theme: &Theme, images: &mut dyn ImageSource) -> DbResult<SiteBuild> {
    let plan = make_plan(conn, world_id, &opts.horizon)?;
    let world_name: String = conn.query_row("SELECT name FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    let entries = load_entries(conn, world_id, &plan)?;
    let loaded = load_rest(conn, world_id, &plan)?;
    let builtins = builtin_defs();
    let index: HashMap<String, usize> = entries.iter().enumerate().map(|(i, e)| (e.id.clone(), i)).collect();
    let types: Vec<&'static str> = ENTRY_TYPES.iter().copied().filter(|t| entries.iter().any(|e| e.visible && e.etype == *t)).collect();
    let css = theme_css(theme);
    let css_hash = sha256_b64(&css);
    // timeline events that survive the horizon (decided before pages are written, because the nav shows the link)
    let events = if opts.include_timeline { visible_events(conn, world_id, &plan, &entries, &index)? } else { (vec![], 0, 0) };
    let cx = Cx { plan, world_name, entries, index, resolver: Resolver::load(conn, world_id)?, css, css_hash, types, has_timeline: !events.0.is_empty() };
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut assets: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut report = WikiSiteReport { horizon_label: cx.plan.label.clone(), ..Default::default() };

    // Phase 1: body HTML, plain text and outgoing links for every visible entry.
    struct Rendered {
        html: String,
        plain: String,
        targets: BTreeSet<String>,
        profile: Option<(String, String)>,
    }
    let mut rendered: HashMap<String, Rendered> = HashMap::new();
    for e in cx.entries.iter().filter(|e| e.visible) {
        let mut acc = Acc { cx: &cx, images: &mut *images, assets: &mut assets, plain: String::new(), targets: BTreeSet::new() };
        let mut html = String::new();
        acc.node(&e.body, &mut html);
        let profile = e.profile.as_deref().and_then(|a| acc.image_path(a)).map(|(src, img)| (src, img.alt.clone()));
        let (plain, targets) = (acc.plain, acc.targets);
        rendered.insert(e.id.clone(), Rendered { html, plain, targets, profile });
    }
    let mut backlinks: HashMap<String, BTreeSet<String>> = HashMap::new();
    for (src, r) in &rendered {
        for t in &r.targets {
            if t != src {
                backlinks.entry(t.clone()).or_default().insert(src.clone());
            }
        }
    }

    // Relationships and memberships, each decided once.
    let rel_state: Vec<Option<Span>> = loaded
        .rels
        .iter()
        .map(|r| {
            if !opts.include_relationships || cx.visible(&r.from).is_none() || cx.visible(&r.to).is_none() {
                return None;
            }
            span_state(&cx.plan, &r.start, &r.end, &r.reveal)
        })
        .collect();
    let mem_state: Vec<Option<Span>> = loaded
        .mems
        .iter()
        .map(|m| {
            if !opts.include_relationships || cx.visible(&m.character).is_none() || cx.visible(&m.group).is_none() {
                return None;
            }
            span_state(&cx.plan, &m.start, &m.end, &None)
        })
        .collect();
    if opts.include_relationships {
        report.relationships_included = rel_state.iter().flatten().count();
        report.relationships_withheld = loaded.rels.len() - report.relationships_included;
        report.memberships_included = mem_state.iter().flatten().count();
        report.memberships_withheld = loaded.mems.len() - report.memberships_included;
    }

    // Phase 2: entry pages.
    let mut page_text: Vec<(String, String)> = vec![]; // (page title, author text) for the name-mention scan
    let mut search: Vec<Value> = vec![];
    let mut counts_states = 0usize;
    for e in cx.entries.iter().filter(|e| e.visible) {
        let r = &rendered[&e.id];
        let mut o = Out::new();
        o.raw("<h1>");
        o.t(&e.name);
        o.raw("</h1><p class=\"kind\">");
        o.t(type_singular(&e.etype));
        if let Some(s) = nonblank(&e.subtype) {
            o.raw(" · ");
            o.t(s);
        }
        o.raw("</p>");

        // infobox
        let fields = template_fields(conn, e, &builtins)?;
        let mut rows = Out::new();
        for f in &fields {
            let Some(v) = e.fields.get(&f.key) else { continue };
            match f.kind.as_str() {
                "list" => {
                    let items = list_items(v);
                    if items.is_empty() {
                        continue;
                    }
                    rows.raw("<dt>");
                    rows.t(&f.label);
                    rows.raw("</dt><dd><ul>");
                    for (text, note) in items {
                        rows.raw("<li>");
                        rows.t(&text);
                        if let Some(n) = note {
                            rows.raw(" – ");
                            rows.t(&n);
                        }
                        rows.raw("</li>");
                    }
                    rows.raw("</ul></dd>");
                }
                "entry-link" => {
                    // a hidden or missing target drops the whole row: not even its label hints at it
                    let Some(t) = cx.visible(&scalar_text(v)) else { continue };
                    rows.raw("<dt>");
                    rows.t(&f.label);
                    rows.raw(&format!("</dt><dd><a href=\"{}\">", cx.href(t, 1)));
                    rows.t(&t.name);
                    rows.raw("</a></dd>");
                }
                _ => {
                    let text = scalar_text(v);
                    if text.is_empty() {
                        continue;
                    }
                    rows.raw("<dt>");
                    rows.t(&f.label);
                    rows.raw("</dt><dd>");
                    rows.t(&text);
                    rows.raw("</dd>");
                }
            }
        }
        if rows.html.is_empty() && r.profile.is_none() {
            // no infobox
        } else {
            o.raw("<aside class=\"infobox\" aria-label=\"Details\">");
            if let Some((src, alt)) = &r.profile {
                o.raw(&format!("<img src=\"{}\" alt=\"{}\">", esc(src), esc(alt)));
            }
            if !rows.html.is_empty() {
                o.raw("<h2>Details</h2><dl>");
                o.raw(&rows.html);
                o.raw("</dl>");
            }
            o.raw("</aside>");
            o.text.push_str(&rows.text);
        }

        if let Some(s) = nonblank(&e.summary) {
            o.raw("<p class=\"summary\">");
            o.t(s);
            o.raw("</p>");
        }
        if !e.aliases.is_empty() {
            o.raw("<p><strong>Also known as:</strong> ");
            let names: Vec<&str> = e.aliases.iter().map(|(a, _)| a.as_str()).collect();
            o.t(&names.join(", "));
            o.raw("</p>");
        }
        o.raw(&r.html);
        o.text.push_str(&r.plain);

        // place hierarchy: visible parent and children only
        if let Some(p) = e.parent_id.as_deref().and_then(|p| cx.visible(p)) {
            o.raw(&format!("<h2>Part of</h2><p><a href=\"{}\">", cx.href(p, 1)));
            o.t(&p.name);
            o.raw("</a></p>");
        }
        let kids: Vec<&EntryRow> = cx.entries.iter().filter(|c| c.visible && c.parent_id.as_deref() == Some(e.id.as_str())).collect();
        if !kids.is_empty() {
            o.raw("<h2>Contains</h2><ul class=\"plain\">");
            for k in kids {
                o.raw(&format!("<li><a href=\"{}\">", cx.href(k, 1)));
                o.t(&k.name);
                o.raw("</a></li>");
            }
            o.raw("</ul>");
        }

        // relationships
        let mut now_l = vec![];
        let mut former_l = vec![];
        for (rel, st) in loaded.rels.iter().zip(&rel_state) {
            let Some(st) = st else { continue };
            let (other, outgoing) = if rel.from == e.id { (&rel.to, true) } else if rel.to == e.id { (&rel.from, false) } else { continue };
            let Some(other) = cx.visible(other) else { continue };
            let mut li = Out::new();
            let label = nonblank(&rel.label).unwrap_or(rel.kind.as_str());
            if outgoing || !rel.directional {
                li.t(label);
                li.raw(&format!(": <a href=\"{}\">", cx.href(other, 1)));
                li.t(&other.name);
                li.raw("</a>");
            } else {
                li.raw(&format!("<a href=\"{}\">", cx.href(other, 1)));
                li.t(&other.name);
                li.raw("</a> (");
                li.t(label);
                li.raw(" of this entry)");
            }
            if let Some(d) = nonblank(&rel.description) {
                li.raw(" – ");
                li.t(d);
            }
            o.text.push_str(&li.text);
            (if *st == Span::Current { &mut now_l } else { &mut former_l }).push(li.html);
        }
        let list = |o: &mut Out, title: &str, items: &[String]| {
            if !items.is_empty() {
                o.raw(&format!("<h2>{title}</h2><ul class=\"plain\">"));
                for i in items {
                    o.raw(&format!("<li>{i}</li>"));
                }
                o.raw("</ul>");
            }
        };
        list(&mut o, "Relationships", &now_l);
        list(&mut o, "Former relationships", &former_l);

        // memberships (as member) and members (as group)
        let (mut now_m, mut former_m, mut now_g, mut former_g) = (vec![], vec![], vec![], vec![]);
        for (m, st) in loaded.mems.iter().zip(&mem_state) {
            let Some(st) = st else { continue };
            let (other_id, as_member) = if m.character == e.id { (&m.group, true) } else if m.group == e.id { (&m.character, false) } else { continue };
            let Some(other) = cx.visible(other_id) else { continue };
            let mut li = Out::new();
            li.raw(&format!("<a href=\"{}\">", cx.href(other, 1)));
            li.t(&other.name);
            li.raw("</a>");
            let extra: Vec<&str> = [nonblank(&m.role), nonblank(&m.rank)].into_iter().flatten().collect();
            if !extra.is_empty() {
                li.raw(" (");
                li.t(&extra.join(", "));
                li.raw(")");
            }
            o.text.push_str(&li.text);
            match (as_member, *st == Span::Current) {
                (true, true) => now_m.push(li.html),
                (true, false) => former_m.push(li.html),
                (false, true) => now_g.push(li.html),
                (false, false) => former_g.push(li.html),
            }
        }
        list(&mut o, "Member of", &now_m);
        list(&mut o, "Formerly member of", &former_m);
        list(&mut o, "Members", &now_g);
        list(&mut o, "Former members", &former_g);

        // per-book states (opt-in)
        if opts.include_states {
            let mut items = vec![];
            for s in loaded.states.get(&e.id).into_iter().flatten().filter(|s| cx.plan.book_ok(&s.book_id)) {
                let (role, status, summary) = (nonblank(&s.role), nonblank(&s.status), nonblank(&s.summary));
                if role.is_none() && status.is_none() && summary.is_none() {
                    continue;
                }
                let mut li = Out::new();
                li.raw("<strong>");
                li.t(&s.book_title);
                li.raw("</strong>");
                let head: Vec<&str> = [role, status].into_iter().flatten().collect();
                if !head.is_empty() {
                    li.raw(": ");
                    li.t(&head.join(", "));
                }
                if let Some(t) = summary {
                    li.raw(" – ");
                    li.t(t);
                }
                o.text.push_str(&li.text);
                items.push(li.html);
                counts_states += 1;
            }
            list(&mut o, "In each book", &items);
        }

        // appears in (chapters at or before the horizon only)
        let apps = loaded.appearances.get(&e.id).map(Vec::as_slice).unwrap_or(&[]);
        if !apps.is_empty() {
            o.raw("<h2>Appears in</h2>");
            let mut i = 0;
            while i < apps.len() {
                let book = &apps[i].book_id;
                o.raw("<h3>");
                o.t(&apps[i].book_title);
                o.raw("</h3><ul class=\"plain\">");
                while i < apps.len() && &apps[i].book_id == book {
                    o.raw("<li>");
                    o.t(&apps[i].label);
                    o.raw(&format!(" <span class=\"muted\">({} mention{})</span></li>", apps[i].count, if apps[i].count == 1 { "" } else { "s" }));
                    i += 1;
                }
                o.raw("</ul>");
            }
        }

        // linked from (visible pages only)
        if let Some(src) = backlinks.get(&e.id) {
            let mut linked: Vec<&EntryRow> = src.iter().filter_map(|id| cx.visible(id)).collect();
            linked.sort_by_key(|x| (x.name.to_lowercase(), x.id.clone()));
            if !linked.is_empty() {
                o.raw("<h2>Linked from</h2><ul class=\"plain\">");
                for s in linked {
                    o.raw(&format!("<li><a href=\"{}\">", cx.href(s, 1)));
                    o.t(&s.name);
                    o.raw("</a></li>");
                }
                o.raw("</ul>");
            }
        }
        if !e.tags.is_empty() {
            o.raw("<h2>Tags</h2><ul class=\"tags\">");
            for t in &e.tags {
                o.raw("<li>");
                o.t(t);
                o.raw("</li>");
            }
            o.raw("</ul>");
        }

        let title = format!("{} – {}", e.name, cx.world_name);
        files.insert(format!("entries/{}.html", e.file), wrap(&cx, 1, &title, &o.html, None).into_bytes());
        page_text.push((e.name.clone(), o.text));

        let snippet: String = r.plain.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(1500).collect();
        search.push(serde_json::json!({
            "n": e.name,
            "t": type_singular(&e.etype),
            "u": format!("entries/{}.html", e.file),
            "a": e.aliases.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(),
            "g": e.tags,
            "s": nonblank(&e.summary).unwrap_or(""),
            "x": snippet,
        }));
    }
    report.states_included = counts_states;

    // Listing pages.
    let list_item = |cx: &Cx, e: &EntryRow, depth: usize, o: &mut Out| {
        o.raw(&format!("<li><a href=\"{}\">", cx.href(e, depth)));
        o.t(&e.name);
        o.raw("</a>");
        if let Some(s) = nonblank(&e.summary) {
            o.raw(" <span class=\"muted\">– ");
            o.t(&s.chars().take(160).collect::<String>());
            o.raw("</span>");
        }
        o.raw("</li>");
    };
    for t in &cx.types {
        let mut o = Out::new();
        o.raw(&format!("<h1>{}</h1><ul class=\"plain\">", type_plural(t)));
        for e in cx.entries.iter().filter(|e| e.visible && e.etype == *t) {
            list_item(&cx, e, 2, &mut o);
        }
        o.raw("</ul>");
        files.insert(format!("types/{t}.html"), wrap(&cx, 2, &format!("{} – {}", type_plural(t), cx.world_name), &o.html, None).into_bytes());
    }
    {
        let mut o = Out::new();
        o.raw("<h1>");
        o.t(&cx.world_name);
        o.raw("</h1>");
        o.raw(&format!("<p class=\"kind\">A wiki of the world, covering the story up to {}.</p>", esc(&cx.plan.label)));
        if cx.types.is_empty() {
            o.raw("<p>There is nothing to show yet.</p>");
        } else {
            o.raw("<h2>Browse by type</h2><ul class=\"cols\">");
            for t in &cx.types {
                let n = cx.entries.iter().filter(|e| e.visible && e.etype == *t).count();
                o.raw(&format!("<li><a href=\"types/{t}.html\">{}</a> <span class=\"muted\">({n})</span></li>", type_plural(t)));
            }
            o.raw("</ul><h2>All entries</h2><ul class=\"cols\">");
            for e in cx.entries.iter().filter(|e| e.visible) {
                o.raw(&format!("<li><a href=\"{}\">", cx.href(e, 0)));
                o.t(&e.name);
                o.raw("</a></li>");
            }
            o.raw("</ul>");
        }
        files.insert("index.html".into(), wrap(&cx, 0, &cx.world_name, &o.html, None).into_bytes());
    }

    // Timeline.
    report.events_included = events.0.len();
    report.events_withheld = events.1;
    if !events.0.is_empty() {
        let mut o = Out::new();
        o.raw("<h1>Timeline</h1>");
        let mut cal = String::new();
        for (calendar_name, ev) in &events.0 {
            if *calendar_name != cal {
                cal = calendar_name.clone();
                if events.0.iter().map(|(c, _)| c).collect::<BTreeSet<_>>().len() > 1 {
                    o.raw("<h2>");
                    o.t(&cal);
                    o.raw("</h2>");
                }
            }
            o.raw("<h3>");
            o.t(&ev.label);
            o.raw(": ");
            o.t(&ev.title);
            o.raw("</h3>");
            if let Some(s) = nonblank(&ev.summary) {
                o.raw("<p>");
                o.t(s);
                o.raw("</p>");
            }
            let mut bits = vec![];
            if let Some(en) = ev.entry.as_ref().and_then(|x| cx.visible(&x.id)) {
                let mut b = Out::new();
                b.raw(&format!("Event page: <a href=\"{}\">", cx.href(en, 0)));
                b.t(&en.name);
                b.raw("</a>");
                o.text.push_str(&b.text);
                bits.push(b.html);
            }
            let people: Vec<&EntryRow> = ev.participants.iter().filter_map(|p| cx.visible(&p.id)).collect();
            if !people.is_empty() {
                let mut b = Out::new();
                b.raw("Involved: ");
                for (i, p) in people.iter().enumerate() {
                    if i > 0 {
                        b.raw(", ");
                    }
                    b.raw(&format!("<a href=\"{}\">", cx.href(p, 0)));
                    b.t(&p.name);
                    b.raw("</a>");
                }
                o.text.push_str(&b.text);
                bits.push(b.html);
            }
            for b in bits {
                o.raw(&format!("<p class=\"muted\">{b}</p>"));
            }
        }
        page_text.push(("Timeline".into(), o.text.clone()));
        files.insert("timeline.html".into(), wrap(&cx, 0, &format!("Timeline – {}", cx.world_name), &o.html, None).into_bytes());
    }

    // Search page: the index is a JSON data block (it cannot be fetched from file://), allowed script by hash.
    {
        let json = serde_json::to_string(&search)?
            .replace('<', "\\u003c")
            .replace('>', "\\u003e")
            .replace('&', "\\u0026")
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029");
        let main = format!(
            "<h1>Search</h1><form id=\"search-form\" role=\"search\"><label for=\"q2\">Search the wiki</label> <input id=\"q2\" type=\"search\" autocomplete=\"off\"> <button type=\"submit\">Search</button></form>\
<p id=\"status\" class=\"muted\" role=\"status\" aria-live=\"polite\"></p><ul id=\"results\" class=\"plain results\"></ul><noscript><p>Search needs JavaScript. Browse the type pages from the menu instead.</p></noscript>\
<script type=\"application/json\" id=\"search-data\">{json}</script>"
        );
        files.insert("search.html".into(), wrap(&cx, 0, &format!("Search – {}", cx.world_name), &main, Some(SEARCH_JS)).into_bytes());
    }
    for (path, bytes) in assets {
        files.insert(path, bytes);
    }

    // Report.
    report.entries = cx
        .entries
        .iter()
        .map(|e| WikiEntryStatus { id: e.id.clone(), name: e.name.clone(), entry_type: e.etype.clone(), reveal_chapter_id: e.reveal.clone(), included: e.visible })
        .collect();
    report.included = cx.entries.iter().filter(|e| e.visible).count();
    report.withheld = cx.entries.len() - report.included;
    report.name_mentions = name_mentions(&cx, &page_text);
    if !report.name_mentions.is_empty() {
        report.warnings.push(format!(
            "{} withheld {} still named in text on published pages (typed link text or prose). Links to them are plain text, but the words remain.",
            report.name_mentions.len(),
            if report.name_mentions.len() == 1 { "entry is" } else { "entries are" }
        ));
    }
    if opts.include_timeline && events.2 > 0 {
        report.warnings.push(format!("{} timeline event(s) have no chapter link and are withheld because the horizon is not \"everything\".", events.2));
    }
    report.pages = files.keys().filter(|k| k.ends_with(".html")).count();
    report.files = files.len();
    report.bytes = files.values().map(|v| v.len() as u64).sum();
    Ok(SiteBuild { files, report })
}

/// Events that may be published: (calendar name, event) in story-time order, the withheld count, and how many of the
/// withheld had no chapter link.
fn visible_events(conn: &Connection, world_id: &str, plan: &Plan, entries: &[EntryRow], index: &HashMap<String, usize>) -> DbResult<(Vec<(String, timeline::TimelineEvent)>, usize, usize)> {
    let total: i64 = conn.query_row("SELECT count(*) FROM timeline_events WHERE world_id=?1", [world_id], |r| r.get(0))?;
    if total == 0 {
        return Ok((vec![], 0, 0));
    }
    let is_visible = |id: &str| index.get(id).is_some_and(|i| entries[*i].visible);
    let (mut out, mut withheld, mut unanchored) = (vec![], 0usize, 0usize);
    for cal in timeline::list_calendars(conn, world_id)? {
        for ev in timeline::list_timeline(conn, world_id, Some(&cal.id), None)? {
            let by_chapter = match &ev.chapter_id {
                Some(c) => plan.chapter_ok(c),
                None => plan.limit.is_none(),
            };
            let entry_ok = ev.entry.as_ref().is_none_or(|e| is_visible(&e.id));
            if by_chapter && entry_ok {
                out.push((cal.name.clone(), ev));
            } else {
                withheld += 1;
                if ev.chapter_id.is_none() {
                    unanchored += 1;
                }
            }
        }
    }
    Ok((out, withheld, unanchored))
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether `needle` (already lowercased) occurs in `hay` (lowercased) as a whole word or phrase.
fn contains_word(hay: &str, needle: &str) -> bool {
    let mut from = 0;
    while let Some(p) = hay[from..].find(needle) {
        let s = from + p;
        let e = s + needle.len();
        let before = hay[..s].chars().next_back().is_none_or(|c| !is_word_char(c));
        let after = hay[e..].chars().next().is_none_or(|c| !is_word_char(c));
        if before && after {
            return true;
        }
        from = s + needle.chars().next().map_or(1, char::len_utf8);
    }
    false
}

fn name_mentions(cx: &Cx, pages: &[(String, String)]) -> Vec<NameMention> {
    let lowered: Vec<(&str, String)> = pages.iter().map(|(t, x)| (t.as_str(), x.to_lowercase())).collect();
    let mut out = vec![];
    for e in cx.entries.iter().filter(|e| !e.visible) {
        let names: Vec<String> = std::iter::once(e.name.as_str()).chain(e.aliases.iter().map(|(a, _)| a.as_str())).map(|n| n.trim().to_lowercase()).filter(|n| n.chars().count() >= 3).collect();
        let hit: Vec<String> = lowered.iter().filter(|(_, text)| names.iter().any(|n| contains_word(text, n))).map(|(t, _)| t.to_string()).take(20).collect();
        if !hit.is_empty() {
            out.push(NameMention { withheld_name: e.name.clone(), pages: hit });
        }
        if out.len() >= 100 {
            break;
        }
    }
    out
}

// ---------------------------------------------------------------
// Writers
// ---------------------------------------------------------------

/// Every key must be a plain relative path of normal components (no `..`, no root, no backslashes or colons).
pub fn validate_site_paths(files: &BTreeMap<String, Vec<u8>>) -> DbResult<()> {
    for k in files.keys() {
        let ok = !k.is_empty()
            && !k.contains(['\\', ':', '\0'])
            && Path::new(k).components().all(|c| matches!(c, Component::Normal(n) if !n.to_string_lossy().starts_with('.')))
            && Path::new(k).components().count() > 0;
        if !ok {
            return Err(DbError::Invalid(format!("Refusing to write the unsafe site path {k:?}.")));
        }
    }
    Ok(())
}

pub fn site_zip_bytes(files: &BTreeMap<String, Vec<u8>>) -> DbResult<Vec<u8>> {
    validate_site_paths(files)?;
    let zerr = |e: zip::result::ZipError| DbError::Invalid(format!("Could not build the .zip: {e}"));
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in files {
            z.start_file(name, opts).map_err(zerr)?;
            std::io::Write::write_all(&mut z, bytes).map_err(|e| DbError::Invalid(format!("Could not build the .zip: {e}")))?;
        }
        z.finish().map_err(zerr)?;
    }
    Ok(buf.into_inner())
}

/// Writes the site into a new folder or an existing empty one. Absolute path, no `..`, existing parent, never a link,
/// never a non-empty folder (nothing is overwritten).
pub fn write_site_folder(files: &BTreeMap<String, Vec<u8>>, dest: &Path) -> DbResult<()> {
    validate_site_paths(files)?;
    let bad = |m: &str| Err(DbError::Invalid(m.to_string()));
    if !dest.is_absolute() || dest.components().any(|c| matches!(c, Component::ParentDir)) {
        return bad("Choose a full folder path for the export.");
    }
    let Some(parent) = dest.parent().filter(|p| p.is_dir()) else { return bad("The parent folder for the export does not exist.") };
    let Some(name) = dest.file_name().and_then(|n| n.to_str()) else { return bad("Choose a folder name for the export.") };
    let werr = |e: std::io::Error| DbError::Invalid(format!("Could not write the site: {e}"));
    let fill = |root: &Path| -> std::io::Result<()> {
        for (rel, bytes) in files {
            let path = root.join(rel);
            if let Some(d) = path.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(&path, bytes)?;
        }
        Ok(())
    };
    match std::fs::symlink_metadata(dest) {
        Ok(m) if m.is_dir() => {
            if std::fs::read_dir(dest).map_err(werr)?.next().is_some() {
                return bad("That folder is not empty. Choose a new or empty folder; nothing is overwritten.");
            }
            if let Err(e) = fill(dest) {
                // the folder was empty when we started, so everything in it is ours
                if let Ok(rd) = std::fs::read_dir(dest) {
                    for c in rd.flatten() {
                        let _ = if c.path().is_dir() { std::fs::remove_dir_all(c.path()) } else { std::fs::remove_file(c.path()) };
                    }
                }
                return Err(werr(e));
            }
            Ok(())
        }
        Ok(_) => bad("That path is a file or link. Choose a new or empty folder."),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let tmp = parent.join(format!(".{name}.{}.tmp", new_id()));
            std::fs::create_dir(&tmp).map_err(werr)?;
            if let Err(e) = fill(&tmp).and_then(|_| std::fs::rename(&tmp, dest)) {
                let _ = std::fs::remove_dir_all(&tmp);
                return Err(werr(e));
            }
            Ok(())
        }
        Err(e) => Err(werr(e)),
    }
}

#[derive(Debug, Serialize, Clone)]
pub struct WikiExportResult {
    pub path: String,
    /// "folder" or "zip"
    pub kind: String,
    pub files: usize,
    pub bytes: u64,
    pub included: usize,
    pub withheld: usize,
    pub warnings: Vec<String>,
}

/// Builds and writes the site. A destination ending in `.zip` gets one zip file; anything else is a folder.
pub fn export_wiki_site(conn: &Connection, images: &mut dyn ImageSource, world_id: &str, dest: &Path, opts: &WikiSiteOptions, theme: &Theme) -> DbResult<WikiExportResult> {
    let is_zip = dest.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if is_zip {
        check_dest_ext(dest, "zip")?;
    }
    let built = build_site(conn, world_id, opts, theme, images)?;
    let bytes = if is_zip {
        let z = site_zip_bytes(&built.files)?;
        write_atomic(dest, &z)?;
        z.len() as u64
    } else {
        write_site_folder(&built.files, dest)?;
        built.report.bytes
    };
    Ok(WikiExportResult {
        path: dest.to_string_lossy().into_owned(),
        kind: if is_zip { "zip" } else { "folder" }.into(),
        files: built.report.files,
        bytes,
        included: built.report.included,
        withheld: built.report.withheld,
        warnings: built.report.warnings,
    })
}

/// Builds the site as one zip in memory (the browser build's export; there are no folders there). `path` in the
/// result is the zip's file name.
pub fn export_wiki_site_zip(conn: &Connection, images: &mut dyn ImageSource, world_id: &str, opts: &WikiSiteOptions, theme: &Theme) -> DbResult<(WikiExportResult, Vec<u8>)> {
    let built = build_site(conn, world_id, opts, theme, images)?;
    let zip = site_zip_bytes(&built.files)?;
    let result = WikiExportResult {
        path: "wiki.zip".into(),
        kind: "zip".into(),
        files: built.report.files,
        bytes: zip.len() as u64,
        included: built.report.included,
        withheld: built.report.withheld,
        warnings: built.report.warnings,
    };
    Ok((result, zip))
}

/// A theme by id: the built-in ones, then the author's theme files. Unknown ids are refused (no fallback to values
/// from the request).
pub fn resolve_theme(data_dir: &Path, id: &str) -> DbResult<Theme> {
    let allowed = allowed_variables();
    if let Some((_, text)) = BUILTIN.iter().find(|(b, _)| *b == id) {
        return crate::commands::themes::parse_theme(text, &allowed).map_err(DbError::Invalid);
    }
    crate::commands::themes::list_themes(&crate::commands::themes::themes_dir(data_dir))
        .themes
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| DbError::Invalid(format!("Unknown theme \"{id}\".")))
}

/// Like [`resolve_theme`], but where the author's themes live in the database (the browser's empty app folder) they
/// are read from there.
pub fn resolve_theme_in(conn: &rusqlite::Connection, data_dir: &Path, id: &str) -> DbResult<Theme> {
    if !crate::commands::themes::store_in_db(data_dir) {
        return resolve_theme(data_dir, id);
    }
    let allowed = allowed_variables();
    if let Some((_, text)) = BUILTIN.iter().find(|(b, _)| *b == id) {
        return crate::commands::themes::parse_theme(text, &allowed).map_err(DbError::Invalid);
    }
    crate::commands::themes::db_list_themes(conn)?
        .themes
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| DbError::Invalid(format!("Unknown theme \"{id}\".")))
}

#[cfg(test)]
mod tests;
