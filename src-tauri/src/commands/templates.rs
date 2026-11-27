//! Entry templates ("starters", IDEA.md 4.9.3): data-driven definitions of an entry's infobox fields and
//! prompting sections.
//!
//! Built-in templates are JSON files in `src/lib/templates/` (id `builtin:<name>`); the author's own live in
//! `entry_templates`. An entry references an author template through `entries.template_id` (a real FK) and a
//! built-in one through `entries.builtin_template`; the two are never both set (see `entries::set_template_ref`).
//!
//! This module owns the definition *shape* (`validate_definition`) and CRUD for the author's templates.

use super::entries::ENTRY_TYPES;
use crate::db::{new_id, now, DbError, DbResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashSet;

pub const FIELD_KINDS: &[&str] = &["text", "longtext", "number", "entry-link", "select", "list"];
pub const MAX_FIELDS: usize = 60;
pub const MAX_SECTIONS: usize = 30;
pub const MAX_OPTIONS: usize = 40;
const MAX_LABEL: usize = 80;
const MAX_TEXT: usize = 500;

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Template {
    pub id: String,
    pub world_id: String,
    /// The entry type the template applies to.
    #[serde(rename = "type")]
    pub entry_type: String,
    pub name: String,
    /// `{ subtype?, description?, fields: [...], sections: [...] }`
    pub definition: Value,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct TemplateInput {
    #[serde(rename = "type")]
    pub entry_type: String,
    pub name: String,
    pub definition: Value,
}

#[derive(Debug, Deserialize, Default)]
pub struct TemplateUpdate {
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub entry_type: Option<String>,
    pub definition: Option<Value>,
}

fn bad(msg: impl Into<String>) -> DbError {
    DbError::Invalid(msg.into())
}

fn text_of<'a>(o: &'a Map<String, Value>, key: &str, ctx: &str, max: usize, required: bool) -> DbResult<Option<&'a str>> {
    match o.get(key) {
        None | Some(Value::Null) if !required => Ok(None),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() && required {
                return Err(bad(format!("{ctx}: '{key}' can't be empty")));
            }
            if t.chars().count() > max {
                return Err(bad(format!("{ctx}: '{key}' is too long (max {max} characters)")));
            }
            Ok(Some(t))
        }
        _ => Err(bad(format!("{ctx}: '{key}' must be text"))),
    }
}

fn only_keys(o: &Map<String, Value>, allowed: &[&str], ctx: &str) -> DbResult<()> {
    for k in o.keys() {
        if !allowed.contains(&k.as_str()) {
            return Err(bad(format!("{ctx}: unknown property '{k}'")));
        }
    }
    Ok(())
}

/// A field key: lowercase letter first, then letters, digits and underscores. Keys never start with `_`
/// (reserved), and the character set keeps them safe as JSON keys in `entries.fields`.
pub fn valid_field_key(k: &str) -> bool {
    let mut cs = k.chars();
    matches!(cs.next(), Some(c) if c.is_ascii_lowercase())
        && k.len() <= 40
        && cs.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn validate_field(f: &Value, i: usize, seen: &mut HashSet<String>) -> DbResult<()> {
    let ctx = format!("field {}", i + 1);
    let o = f.as_object().ok_or_else(|| bad(format!("{ctx} must be an object")))?;
    only_keys(o, &["key", "label", "kind", "placeholder", "help", "entry_types", "options"], &ctx)?;
    let key = text_of(o, "key", &ctx, 40, true)?.unwrap_or_default();
    if !valid_field_key(key) {
        return Err(bad(format!(
            "{ctx}: key '{key}' must start with a lowercase letter and use only lowercase letters, digits and underscores"
        )));
    }
    if !seen.insert(key.to_string()) {
        return Err(bad(format!("{ctx}: duplicate key '{key}'")));
    }
    text_of(o, "label", &ctx, MAX_LABEL, true)?;
    text_of(o, "placeholder", &ctx, MAX_TEXT, false)?;
    text_of(o, "help", &ctx, MAX_TEXT, false)?;
    let kind = text_of(o, "kind", &ctx, 20, true)?.unwrap_or_default();
    if !FIELD_KINDS.contains(&kind) {
        return Err(bad(format!("{ctx}: kind '{kind}' must be one of {}", FIELD_KINDS.join(", "))));
    }
    if kind != "entry-link" && o.contains_key("entry_types") {
        return Err(bad(format!("{ctx}: 'entry_types' only applies to entry-link fields")));
    }
    if kind != "select" && o.contains_key("options") {
        return Err(bad(format!("{ctx}: 'options' only applies to select fields")));
    }
    if let Some(v) = o.get("entry_types").filter(|v| !v.is_null()) {
        let arr = v.as_array().ok_or_else(|| bad(format!("{ctx}: 'entry_types' must be a list")))?;
        for t in arr {
            let t = t.as_str().ok_or_else(|| bad(format!("{ctx}: 'entry_types' must list entry types")))?;
            if !ENTRY_TYPES.contains(&t) {
                return Err(bad(format!("{ctx}: unknown entry type '{t}'")));
            }
        }
    }
    if kind == "select" {
        let arr = o
            .get("options")
            .and_then(Value::as_array)
            .filter(|a| !a.is_empty())
            .ok_or_else(|| bad(format!("{ctx}: a select field needs a non-empty 'options' list")))?;
        if arr.len() > MAX_OPTIONS {
            return Err(bad(format!("{ctx}: too many options (max {MAX_OPTIONS})")));
        }
        let mut opts = HashSet::new();
        for v in arr {
            let s = v.as_str().map(str::trim).filter(|s| !s.is_empty() && s.chars().count() <= MAX_LABEL);
            let s = s.ok_or_else(|| bad(format!("{ctx}: options must be non-empty text of at most {MAX_LABEL} characters")))?;
            if !opts.insert(s.to_lowercase()) {
                return Err(bad(format!("{ctx}: duplicate option '{s}'")));
            }
        }
    }
    Ok(())
}

/// Checks the shape of a template definition (the part stored in `entry_templates.definition`).
/// Built-in template files add `id`, `type`, `name` and `default` around the same shape; see
/// [`validate_builtin_file`].
pub fn validate_definition(def: &Value) -> DbResult<()> {
    let o = def.as_object().ok_or_else(|| bad("A template definition must be an object"))?;
    only_keys(o, &["subtype", "description", "fields", "sections"], "template")?;
    text_of(o, "subtype", "template", MAX_LABEL, false)?;
    text_of(o, "description", "template", MAX_TEXT, false)?;
    let fields = match o.get("fields") {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(a)) => a.as_slice(),
        _ => return Err(bad("template: 'fields' must be a list")),
    };
    if fields.len() > MAX_FIELDS {
        return Err(bad(format!("template: too many fields (max {MAX_FIELDS})")));
    }
    let mut seen = HashSet::new();
    for (i, f) in fields.iter().enumerate() {
        validate_field(f, i, &mut seen)?;
    }
    let sections = match o.get("sections") {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(a)) => a.as_slice(),
        _ => return Err(bad("template: 'sections' must be a list")),
    };
    if sections.len() > MAX_SECTIONS {
        return Err(bad(format!("template: too many sections (max {MAX_SECTIONS})")));
    }
    for (i, s) in sections.iter().enumerate() {
        let ctx = format!("section {}", i + 1);
        let so = s.as_object().ok_or_else(|| bad(format!("{ctx} must be an object")))?;
        only_keys(so, &["title", "prompt"], &ctx)?;
        text_of(so, "title", &ctx, MAX_LABEL, true)?;
        text_of(so, "prompt", &ctx, MAX_TEXT, false)?;
    }
    Ok(())
}

#[cfg(test)]
/// A built-in template file: `{ id: "builtin:x", type, name, default?, ...definition }`.
pub fn validate_builtin_file(file: &Value) -> DbResult<()> {
    let o = file.as_object().ok_or_else(|| bad("A template file must be an object"))?;
    let id = o.get("id").and_then(Value::as_str).unwrap_or("");
    if !super::entries::valid_builtin_ref(id) {
        return Err(bad(format!("template id '{id}' must look like builtin:name")));
    }
    let t = o.get("type").and_then(Value::as_str).unwrap_or("");
    if !ENTRY_TYPES.contains(&t) {
        return Err(bad(format!("template {id}: unknown entry type '{t}'")));
    }
    text_of(o, "name", id, MAX_LABEL, true)?;
    if o.get("default").is_some_and(|d| !d.is_boolean()) {
        return Err(bad(format!("template {id}: 'default' must be true or false")));
    }
    let mut def = o.clone();
    for k in ["id", "type", "name", "default"] {
        def.remove(k);
    }
    validate_definition(&Value::Object(def))
}

/// Trims text and drops empty optional values so stored definitions are tidy.
fn normalize(def: &Value) -> Value {
    fn clean(v: &Value) -> Value {
        match v {
            Value::String(s) => Value::String(s.trim().to_string()),
            Value::Array(a) => Value::Array(a.iter().map(clean).collect()),
            Value::Object(o) => Value::Object(
                o.iter()
                    .filter(|(_, v)| !v.is_null() && !matches!(v, Value::String(s) if s.trim().is_empty()))
                    .map(|(k, v)| (k.clone(), clean(v)))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
    let mut d = clean(def);
    if let Some(o) = d.as_object_mut() {
        o.entry("fields").or_insert_with(|| json!([]));
        o.entry("sections").or_insert_with(|| json!([]));
    }
    d
}

fn check_type(t: &str) -> DbResult<()> {
    if ENTRY_TYPES.contains(&t) { Ok(()) } else { Err(bad(format!("unknown entry type '{t}'"))) }
}

fn clean_name(n: &str) -> DbResult<String> {
    let n = n.trim();
    if n.is_empty() {
        return Err(bad("A template needs a name"));
    }
    if n.chars().count() > MAX_LABEL {
        return Err(bad(format!("A template name can be at most {MAX_LABEL} characters")));
    }
    Ok(n.to_string())
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Template> {
    let def: String = r.get(4)?;
    Ok(Template {
        id: r.get(0)?,
        world_id: r.get(1)?,
        entry_type: r.get(2)?,
        name: r.get(3)?,
        definition: serde_json::from_str(&def).unwrap_or_else(|_| json!({ "fields": [], "sections": [] })),
        created_at: r.get(5)?,
        updated_at: r.get(6)?,
    })
}

const COLS: &str = "id, world_id, type, name, definition, created_at, updated_at";

pub fn get_template(conn: &Connection, id: &str) -> DbResult<Template> {
    conn.query_row(&format!("SELECT {COLS} FROM entry_templates WHERE id=?1"), [id], row)
        .optional()?
        .ok_or_else(|| DbError::NotFound(format!("template {id}")))
}

pub fn list_templates(conn: &Connection, world_id: &str) -> DbResult<Vec<Template>> {
    let mut st = conn.prepare(&format!("SELECT {COLS} FROM entry_templates WHERE world_id=?1 ORDER BY name COLLATE NOCASE, id"))?;
    let rows = st.query_map([world_id], row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn name_taken(conn: &Connection, world_id: &str, name: &str, except: &str) -> DbResult<bool> {
    let mut st = conn.prepare("SELECT name FROM entry_templates WHERE world_id=?1 AND id<>?2")?;
    let names = st.query_map(params![world_id, except], |r| r.get::<_, String>(0))?;
    let lower = name.to_lowercase();
    for n in names {
        if n?.to_lowercase() == lower {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn create_template(conn: &Connection, world_id: &str, input: TemplateInput) -> DbResult<Template> {
    check_type(&input.entry_type)?;
    let name = clean_name(&input.name)?;
    validate_definition(&input.definition)?;
    let exists: i64 = conn.query_row("SELECT count(*) FROM worlds WHERE id=?1", [world_id], |r| r.get(0))?;
    if exists == 0 {
        return Err(DbError::NotFound(format!("world {world_id}")));
    }
    if name_taken(conn, world_id, &name, "")? {
        return Err(bad(format!("You already have a template called “{name}”.")));
    }
    let (id, ts) = (new_id(), now());
    conn.execute(
        "INSERT INTO entry_templates (id, world_id, type, name, definition, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?6)",
        params![id, world_id, input.entry_type, name, normalize(&input.definition).to_string(), ts],
    )?;
    get_template(conn, &id)
}

pub fn update_template(conn: &Connection, id: &str, u: TemplateUpdate) -> DbResult<Template> {
    let cur = get_template(conn, id)?;
    let name = match &u.name {
        Some(n) => clean_name(n)?,
        None => cur.name.clone(),
    };
    let entry_type = match &u.entry_type {
        Some(t) => {
            check_type(t)?;
            t.clone()
        }
        None => cur.entry_type.clone(),
    };
    let definition = match &u.definition {
        Some(d) => {
            validate_definition(d)?;
            normalize(d)
        }
        None => cur.definition.clone(),
    };
    if name_taken(conn, &cur.world_id, &name, id)? {
        return Err(bad(format!("You already have a template called “{name}”.")));
    }
    conn.execute(
        "UPDATE entry_templates SET name=?1, type=?2, definition=?3, updated_at=?4 WHERE id=?5",
        params![name, entry_type, definition.to_string(), now(), id],
    )?;
    get_template(conn, id)
}

/// Deletes a template. Entries that used it keep their field values and fall back to the default for their
/// type (`entries.template_id` is ON DELETE SET NULL).
pub fn delete_template(conn: &Connection, id: &str) -> DbResult<()> {
    get_template(conn, id)?;
    conn.execute("DELETE FROM entry_templates WHERE id=?1", [id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::chapters::ensure_default_book;
    use crate::commands::entries::*;
    use crate::db::open_in_memory;

    fn ok(v: Value) {
        validate_definition(&v).unwrap_or_else(|e| panic!("expected valid, got {e}"));
    }
    fn err(v: Value) -> String {
        validate_definition(&v).expect_err("expected invalid").to_string()
    }

    #[test]
    fn accepts_a_full_definition() {
        ok(json!({
            "subtype": "city", "description": "d",
            "fields": [
                {"key":"ruler","label":"Ruler","kind":"entry-link","entry_types":["character","faction"]},
                {"key":"mood","label":"Mood","kind":"select","options":["Calm","Tense"]},
                {"key":"pop","label":"Population","kind":"number"},
                {"key":"notes","label":"Notes","kind":"longtext","placeholder":"p","help":"h"},
                {"key":"name2","label":"Name","kind":"text"}
            ],
            "sections": [{"title":"History","prompt":"What happened?"},{"title":"Only a title"}]
        }));
        ok(json!({}));
        ok(json!({"fields": []}));
    }

    #[test]
    fn rejects_bad_shapes() {
        assert!(err(json!([])).contains("must be an object"));
        assert!(err(json!({"extra": 1})).contains("unknown property 'extra'"));
        assert!(err(json!({"fields": {}})).contains("'fields' must be a list"));
        assert!(err(json!({"fields": [1]})).contains("field 1 must be an object"));
        assert!(err(json!({"fields": [{"key":"a","label":"A","kind":"text","bogus":1}]})).contains("unknown property 'bogus'"));
        assert!(err(json!({"fields": [{"key":"a","label":"A","kind":"date"}]})).contains("must be one of"));
        assert!(err(json!({"fields": [{"key":"a","kind":"text"}]})).contains("'label'"));
        assert!(err(json!({"fields": [{"key":"a","label":"  ","kind":"text"}]})).contains("can't be empty"));
        assert!(err(json!({"fields": [{"key":"a","label":"A"}]})).contains("'kind'"));
    }

    #[test]
    fn field_keys_are_safe_and_unique() {
        for bad_key in ["", "Role", "1st", "_template", "a-b", "a b", "ünï", &"a".repeat(41)] {
            let e = err(json!({"fields": [{"key": bad_key, "label":"x", "kind":"text"}]}));
            assert!(e.contains("key") || e.contains("empty") || e.contains("long"), "{bad_key}: {e}");
        }
        let e = err(json!({"fields": [
            {"key":"a","label":"A","kind":"text"}, {"key":"a","label":"B","kind":"text"}]}));
        assert!(e.contains("duplicate key 'a'"));
        assert!(valid_field_key("first_appearance") && valid_field_key("a1"));
    }

    #[test]
    fn select_and_link_rules() {
        assert!(err(json!({"fields": [{"key":"a","label":"A","kind":"select"}]})).contains("options"));
        assert!(err(json!({"fields": [{"key":"a","label":"A","kind":"select","options":[]}]})).contains("options"));
        assert!(err(json!({"fields": [{"key":"a","label":"A","kind":"select","options":["x","X"]}]})).contains("duplicate option"));
        assert!(err(json!({"fields": [{"key":"a","label":"A","kind":"select","options":[" "]}]})).contains("non-empty"));
        assert!(err(json!({"fields": [{"key":"a","label":"A","kind":"text","options":["x"]}]})).contains("only applies to select"));
        assert!(err(json!({"fields": [{"key":"a","label":"A","kind":"text","entry_types":["place"]}]})).contains("only applies to entry-link"));
        assert!(err(json!({"fields": [{"key":"a","label":"A","kind":"entry-link","entry_types":["monster"]}]})).contains("unknown entry type"));
        assert!(err(json!({"fields": [{"key":"a","label":"A","kind":"entry-link","entry_types":"place"}]})).contains("must be a list"));
        ok(json!({"fields": [{"key":"a","label":"A","kind":"entry-link"}]})); // any type allowed
    }

    #[test]
    fn limits() {
        let many: Vec<Value> = (0..=MAX_FIELDS).map(|i| json!({"key": format!("k{i}"), "label":"x", "kind":"text"})).collect();
        assert!(err(json!({"fields": many})).contains("too many fields"));
        let secs: Vec<Value> = (0..=MAX_SECTIONS).map(|i| json!({"title": format!("s{i}")})).collect();
        assert!(err(json!({"sections": secs})).contains("too many sections"));
        assert!(err(json!({"sections": [{"title": "x".repeat(81)}]})).contains("too long"));
        assert!(err(json!({"sections": [{"prompt": "x"}]})).contains("'title'"));
        assert!(err(json!({"sections": [{"title": "a", "x": 1}]})).contains("unknown property"));
    }

    const BUILTINS: &[(&str, &str)] = &[
        ("character", include_str!("../../../src/lib/templates/character.json")),
        ("family", include_str!("../../../src/lib/templates/family.json")),
        ("faction", include_str!("../../../src/lib/templates/faction.json")),
        ("region", include_str!("../../../src/lib/templates/region.json")),
        ("city", include_str!("../../../src/lib/templates/city.json")),
        ("landmark", include_str!("../../../src/lib/templates/landmark.json")),
        ("item", include_str!("../../../src/lib/templates/item.json")),
        ("event", include_str!("../../../src/lib/templates/event.json")),
        ("creature", include_str!("../../../src/lib/templates/creature.json")),
        ("belief", include_str!("../../../src/lib/templates/belief.json")),
        ("concept", include_str!("../../../src/lib/templates/concept.json")),
        ("system", include_str!("../../../src/lib/templates/system.json")),
    ];

    #[test]
    fn every_builtin_template_file_is_valid() {
        let mut ids = HashSet::new();
        for (name, src) in BUILTINS {
            let v: Value = serde_json::from_str(src).unwrap_or_else(|e| panic!("{name}.json: {e}"));
            validate_builtin_file(&v).unwrap_or_else(|e| panic!("{name}.json: {e}"));
            assert_eq!(v["id"], format!("builtin:{name}"), "file name and id agree");
            assert!(ids.insert(v["id"].as_str().unwrap().to_string()));
            assert!(!v["sections"].as_array().unwrap().is_empty(), "{name} has prompting sections");
        }
        assert_eq!(ids.len(), 12, "the starter set from IDEA.md 4.9.3 plus systems (V1.5)");
    }

    #[test]
    fn system_template_has_structured_lists() {
        let v: Value = serde_json::from_str(include_str!("../../../src/lib/templates/system.json")).unwrap();
        assert_eq!(v["type"], "system");
        let lists: Vec<&str> = v["fields"].as_array().unwrap().iter().filter(|f| f["kind"] == "list").map(|f| f["key"].as_str().unwrap()).collect();
        assert_eq!(lists, ["costs", "limits", "exceptions"]);
        ok(json!({"fields": [{"key":"costs","label":"Costs","kind":"list","help":"h"}]}));
        assert!(err(json!({"fields": [{"key":"a","label":"A","kind":"list","options":["x"]}]})).contains("only applies to select"));
    }

    #[test]
    fn belief_template_separates_belief_from_truth() {
        let v: Value = serde_json::from_str(BUILTINS.iter().find(|(n, _)| *n == "belief").unwrap().1).unwrap();
        let keys: Vec<&str> = v["fields"].as_array().unwrap().iter().map(|f| f["key"].as_str().unwrap()).collect();
        assert!(keys.contains(&"believed") && keys.contains(&"truth"));
    }

    #[test]
    fn character_template_keeps_the_original_field_keys() {
        let v: Value = serde_json::from_str(BUILTINS[0].1).unwrap();
        let keys: Vec<&str> = v["fields"].as_array().unwrap().iter().map(|f| f["key"].as_str().unwrap()).collect();
        for k in ["role", "age", "goals", "first_appearance"] {
            assert!(keys.contains(&k), "{k} must survive the migration");
        }
    }

    #[test]
    fn builtin_validation_requires_id_type_and_name() {
        assert!(validate_builtin_file(&json!({"id":"city","type":"place","name":"x"})).is_err());
        assert!(validate_builtin_file(&json!({"id":"builtin:x","type":"zzz","name":"x"})).is_err());
        assert!(validate_builtin_file(&json!({"id":"builtin:x","type":"place"})).is_err());
        assert!(validate_builtin_file(&json!({"id":"builtin:x","type":"place","name":"x","default":"yes"})).is_err());
        validate_builtin_file(&json!({"id":"builtin:x","type":"place","name":"x","default":true,"fields":[]})).unwrap();
    }

    #[test]
    fn crud_round_trip_and_name_uniqueness() {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        let def = json!({"fields":[{"key":"rank","label":" Rank ","kind":"text","placeholder":"  "}], "sections": []});
        let t = create_template(&conn, &b.world_id, TemplateInput { entry_type: "faction".into(), name: " Order ".into(), definition: def }).unwrap();
        assert_eq!(t.name, "Order");
        assert_eq!(t.definition["fields"][0]["label"], "Rank", "text is trimmed");
        assert!(t.definition["fields"][0].get("placeholder").is_none(), "blank optional text is dropped");
        assert!(create_template(&conn, &b.world_id, TemplateInput { entry_type: "faction".into(), name: "ORDER".into(), definition: json!({}) }).is_err());
        assert!(create_template(&conn, &b.world_id, TemplateInput { entry_type: "x".into(), name: "n".into(), definition: json!({}) }).is_err());
        assert!(create_template(&conn, &b.world_id, TemplateInput { entry_type: "item".into(), name: "n".into(), definition: json!({"fields":[{"key":"A"}]}) }).is_err());
        assert!(create_template(&conn, &b.world_id, TemplateInput { entry_type: "item".into(), name: " ".into(), definition: json!({}) }).is_err());
        assert!(create_template(&conn, "nope", TemplateInput { entry_type: "item".into(), name: "n".into(), definition: json!({}) }).is_err());

        let t2 = create_template(&conn, &b.world_id, TemplateInput { entry_type: "item".into(), name: "Relic".into(), definition: json!({}) }).unwrap();
        assert_eq!(t2.definition["fields"], json!([]));
        assert!(update_template(&conn, &t2.id, TemplateUpdate { name: Some("order".into()), ..Default::default() }).is_err());
        let u = update_template(&conn, &t2.id, TemplateUpdate { name: Some("Relics".into()), entry_type: Some("event".into()), definition: Some(json!({"fields":[{"key":"k","label":"K","kind":"number"}]})) }).unwrap();
        assert_eq!((u.name.as_str(), u.entry_type.as_str()), ("Relics", "event"));
        assert!(update_template(&conn, &t2.id, TemplateUpdate { definition: Some(json!({"fields":[{"key":"k"}]})), ..Default::default() }).is_err());
        assert_eq!(list_templates(&conn, &b.world_id).unwrap().len(), 2);

        delete_template(&conn, &t.id).unwrap();
        assert_eq!(list_templates(&conn, &b.world_id).unwrap().len(), 1);
        assert!(delete_template(&conn, &t.id).is_err());
    }

    #[test]
    fn deleting_a_template_detaches_entries_but_keeps_their_fields() {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        let t = create_template(&conn, &b.world_id, TemplateInput { entry_type: "item".into(), name: "T".into(), definition: json!({}) }).unwrap();
        let e = create_entry(&conn, &b.world_id, "item", "Sword").unwrap();
        let e = update_entry(&conn, &e.summary.id, EntryUpdate { template_ref: Some(Some(t.id.clone())), fields: Some(json!({"k":"v"})), ..Default::default() }).unwrap();
        assert_eq!(e.template_ref.as_deref(), Some(t.id.as_str()));
        delete_template(&conn, &t.id).unwrap();
        let e = get_entry(&conn, &e.summary.id).unwrap();
        assert_eq!(e.template_ref, None);
        assert_eq!(e.fields["k"], "v");
    }

    #[test]
    fn entries_reference_builtin_or_author_templates_never_both() {
        let conn = open_in_memory().unwrap();
        let b = ensure_default_book(&conn).unwrap();
        let t = create_template(&conn, &b.world_id, TemplateInput { entry_type: "place".into(), name: "T".into(), definition: json!({}) }).unwrap();
        let e = create_entry(&conn, &b.world_id, "place", "Rome").unwrap().summary.id;
        let set = |r: Option<&str>| update_entry(&conn, &e, EntryUpdate { template_ref: Some(r.map(str::to_string)), ..Default::default() });
        assert_eq!(set(Some("builtin:city")).unwrap().template_ref.as_deref(), Some("builtin:city"));
        let cols = |c: &Connection| -> (Option<String>, Option<String>) {
            c.query_row("SELECT template_id, builtin_template FROM entries WHERE id=?1", [&e], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
        };
        assert_eq!(cols(&conn), (None, Some("builtin:city".into())));
        assert_eq!(set(Some(&t.id)).unwrap().template_ref.as_deref(), Some(t.id.as_str()));
        assert_eq!(cols(&conn), (Some(t.id.clone()), None), "switching clears the other column");
        // unrelated updates keep the reference
        update_entry(&conn, &e, EntryUpdate { summary: Some(Some("x".into())), ..Default::default() }).unwrap();
        assert_eq!(cols(&conn).0.as_deref(), Some(t.id.as_str()));
        assert!(set(Some("builtin:")).is_err());
        assert!(set(Some("builtin:Bad Name")).is_err());
        assert!(set(Some("no-such-template")).is_err());
        assert_eq!(set(None).unwrap().template_ref, None);
        assert_eq!(cols(&conn), (None, None));
        // a template from another world is refused
        conn.execute("INSERT INTO worlds (id, name, created_at, updated_at) VALUES ('w2','W2','t','t')", []).unwrap();
        let foreign = create_template(&conn, "w2", TemplateInput { entry_type: "place".into(), name: "F".into(), definition: json!({}) }).unwrap();
        assert!(set(Some(&foreign.id)).is_err());
    }
}
