//! App themes (IDEA.md 4.14): JSON files in `<app data>/themes/` that set CSS variables. They are
//! separate from book styles (how the finished book looks). The built-in themes ship in the frontend
//! bundle (`src/lib/themes/*.json`, also embedded here so the variable allowlist cannot drift).
//!
//! File format: `{ "id": "sepia", "name": "Sepia", "variables": { "--bg": "#f4ecd8", ... } }`.
//! Variables you leave out fall back to the Light theme (so files written before `--divider`, `--radius`,
//! `--density`, `--font-size-*` and `--line-height` existed keep loading). A user file whose id matches a built-in
//! ("light", "dark", "high-contrast") is ignored with a warning, so built-ins cannot be shadowed.
//! Bad files never stop startup; each produces a warning instead.

use crate::db::{DbError, DbResult};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};

pub const BUILTIN: &[(&str, &str)] = &[
    ("light", include_str!("../../../src/lib/themes/light.json")),
    ("dark", include_str!("../../../src/lib/themes/dark.json")),
    ("high-contrast", include_str!("../../../src/lib/themes/high-contrast.json")),
];
const MAX_FILE_BYTES: u64 = 64 * 1024;
const MAX_FILES: usize = 100;

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub variables: BTreeMap<String, String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ThemeList {
    pub themes: Vec<Theme>,
    pub warnings: Vec<String>,
    /// The folder users drop theme files into.
    pub dir: String,
}

pub fn themes_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("themes")
}

/// The CSS variables a theme may set: exactly those the built-in Light theme defines.
pub fn allowed_variables() -> HashSet<String> {
    let light: serde_json::Value = serde_json::from_str(BUILTIN[0].1).expect("light.json is valid");
    light["variables"].as_object().expect("light.json has variables").keys().cloned().collect()
}

fn valid_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= 40
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// A value is plain CSS: letters, digits, spaces and `# % . , ( ) ' " - _ /` only. That excludes `;`,
/// braces, angle brackets, backslash escapes, `@` rules and `:` (so no `url(data:...)`); the checks below
/// additionally refuse functions and comments that could fetch or run something.
pub fn check_value(v: &str) -> Result<(), String> {
    if v.is_empty() || v.len() > 200 {
        return Err("must be 1 to 200 characters".into());
    }
    let ok = |c: char| c.is_ascii_alphanumeric() || " #%.,()'\"-_/".contains(c);
    if let Some(bad) = v.chars().find(|c| !ok(*c)) {
        return Err(format!("contains the character {bad:?}"));
    }
    let squashed: String = v.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    for banned in ["url(", "expression", "javascript", "image", "/*", "*/", "//", "attr(", "env("] {
        if squashed.contains(banned) {
            return Err(format!("contains '{banned}'"));
        }
    }
    let (open, close) = (v.matches('(').count(), v.matches(')').count());
    if open != close {
        return Err("has unbalanced parentheses".into());
    }
    Ok(())
}

/// The non-colour variables with a strict numeric grammar: name, allowed units (empty string = unitless),
/// and the inclusive range in the canonical unit (px for lengths; `rem` is converted at 16px per rem).
/// Mirrored by `SCALARS` in `src/lib/themes/validate.ts`; `value-parity.json` keeps the two in step.
const SCALARS: &[(&str, &[&str], f64, f64)] = &[
    ("--radius", &["px", "rem"], 0.0, 24.0),
    ("--density", &[""], 0.8, 1.4),
    ("--font-size-base", &["px"], 12.0, 24.0),
    ("--font-size-ui", &["px"], 11.0, 20.0),
    ("--line-height", &[""], 1.2, 2.2),
];

/// `digits[.digits]` (at most 3 digits each side) then a unit suffix; nothing else (no sign, exponent, space).
fn split_number(s: &str) -> Option<(f64, &str)> {
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(s.len());
    let (num, unit) = s.split_at(end);
    let mut parts = num.split('.');
    let int = parts.next()?;
    let frac = parts.next();
    if parts.next().is_some() || int.is_empty() || int.len() > 3 || frac.is_some_and(|f| f.is_empty() || f.len() > 3) {
        return None;
    }
    Some((num.parse::<f64>().ok()?, unit))
}

/// Validates one variable's value: the general `check_value` rules, plus the strict grammar and bounds for the
/// non-colour variables (`--radius`, `--density`, `--font-size-*`, `--line-height`).
pub fn check_variable(name: &str, v: &str) -> Result<(), String> {
    check_value(v)?;
    let Some((_, units, lo, hi)) = SCALARS.iter().find(|s| s.0 == name).copied() else { return Ok(()) };
    let v = v.trim();
    let bad = || {
        let u = if units == [""] { "a plain number".to_string() } else { format!("a number with {}", units.join(" or ")) };
        format!("must be {u} from {lo} to {hi}{}", if units.contains(&"rem") { " (px; or rem at 16px each)" } else { "" })
    };
    let (n, unit) = split_number(v).ok_or_else(bad)?;
    if !units.contains(&unit) {
        return Err(bad());
    }
    let px = if unit == "rem" { n * 16.0 } else { n };
    if px < lo || px > hi {
        return Err(bad());
    }
    Ok(())
}

/// Parses and validates one theme file's text.
pub fn parse_theme(text: &str, allowed: &HashSet<String>) -> Result<Theme, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("not valid JSON ({e})"))?;
    let obj = v.as_object().ok_or("must be a JSON object")?;
    let id = obj.get("id").and_then(|x| x.as_str()).ok_or("missing \"id\"")?;
    if !valid_id(id) {
        return Err("\"id\" must be 1 to 40 characters: lowercase letters, digits and hyphens".into());
    }
    let name = obj.get("name").and_then(|x| x.as_str()).ok_or("missing \"name\"")?.trim();
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(|c| c.is_control()) {
        return Err("\"name\" must be 1 to 60 characters".into());
    }
    let vars = obj.get("variables").and_then(|x| x.as_object()).ok_or("missing \"variables\" object")?;
    if vars.is_empty() {
        return Err("\"variables\" is empty".into());
    }
    let mut variables = BTreeMap::new();
    for (k, val) in vars {
        if !allowed.contains(k) {
            return Err(format!("unknown variable \"{k}\""));
        }
        let s = val.as_str().ok_or_else(|| format!("\"{k}\" must be a string"))?;
        check_variable(k, s).map_err(|e| format!("\"{k}\" {e}"))?;
        variables.insert(k.clone(), s.trim().to_string());
    }
    Ok(Theme { id: id.into(), name: name.into(), variables })
}

/// Reads every `*.json` file directly inside `dir` (subfolders such as `examples/` are ignored).
pub fn list_themes(dir: &Path) -> ThemeList {
    let mut out = ThemeList { themes: vec![], warnings: vec![], dir: dir.display().to_string() };
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return out,
        Err(e) => {
            out.warnings.push(format!("Could not read the themes folder: {e}"));
            return out;
        }
    };
    let allowed = allowed_variables();
    let builtin_ids: HashSet<&str> = BUILTIN.iter().map(|(id, _)| *id).collect();
    let mut files: Vec<_> = entries.filter_map(|e| e.ok()).collect();
    files.sort_by_key(|e| e.file_name());
    let mut seen: HashSet<String> = HashSet::new();
    let mut count = 0;
    for e in files {
        let path = e.path();
        let fname = e.file_name().to_string_lossy().to_string();
        let is_file = e.file_type().map(|t| t.is_file()).unwrap_or(false); // symlinks are skipped
        if !is_file || path.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("json")) != Some(true) {
            continue;
        }
        count += 1;
        if count > MAX_FILES {
            out.warnings.push(format!("Only the first {MAX_FILES} theme files are read; skipped {fname}"));
            continue;
        }
        let text = match std::fs::metadata(&path) {
            Ok(m) if m.len() > MAX_FILE_BYTES => {
                out.warnings.push(format!("{fname}: file is larger than {} KB", MAX_FILE_BYTES / 1024));
                continue;
            }
            _ => match std::fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    out.warnings.push(format!("{fname}: could not be read ({e})"));
                    continue;
                }
            },
        };
        match parse_theme(&text, &allowed) {
            Ok(t) if builtin_ids.contains(t.id.as_str()) => {
                out.warnings.push(format!("{fname}: id \"{}\" belongs to a built-in theme; choose another id", t.id))
            }
            Ok(t) if !seen.insert(t.id.clone()) => {
                out.warnings.push(format!("{fname}: another theme file already uses id \"{}\"", t.id))
            }
            Ok(t) => out.themes.push(t),
            Err(e) => out.warnings.push(format!("{fname}: {e}")),
        }
    }
    out.themes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// Writes copies of the built-in themes to `themes/examples/` (never overwriting) so they can be copied up
/// a level and edited. Failures are ignored: examples are a convenience.
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub fn seed_examples(dir: &Path) {
    let ex = dir.join("examples");
    if std::fs::create_dir_all(&ex).is_err() {
        return;
    }
    for (id, text) in BUILTIN {
        let p = ex.join(format!("{id}.json"));
        if !p.exists() {
            let _ = std::fs::write(p, text);
        }
    }
}

// ---------------------------------------------------------------
// Editing: save, delete, import, export (the in-app theme editor)
//
// Every write goes through `parse_theme`/`check_value` above, so the editor can never store anything the
// loader would refuse. The file name is derived from the validated id (`[a-z0-9-]` only), never from user
// text, so nothing can leave the themes folder. Built-in ids are never written, overwritten or deleted.
// ---------------------------------------------------------------

fn invalid<T>(m: impl Into<String>) -> DbResult<T> {
    Err(DbError::Invalid(m.into()))
}

fn is_builtin(id: &str) -> bool {
    BUILTIN.iter().any(|(b, _)| *b == id)
}

/// Every `*.json` regular file directly in `dir`, sorted by name (the loader's order: first one wins an id).
fn json_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut v: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("json")) == Some(true))
        .collect();
    v.sort();
    v
}

fn read_theme_file(path: &Path, allowed: &HashSet<String>) -> Option<Theme> {
    if std::fs::metadata(path).ok()?.len() > MAX_FILE_BYTES {
        return None;
    }
    parse_theme(&std::fs::read_to_string(path).ok()?, allowed).ok()
}

/// The file holding the user theme `id`, as the loader would pick it.
fn find_file_for_id(dir: &Path, id: &str) -> Option<PathBuf> {
    let allowed = allowed_variables();
    json_files(dir).into_iter().find(|p| read_theme_file(p, &allowed).map(|t| t.id == id).unwrap_or(false))
}

/// `my-theme` from "My Theme!", never empty.
pub fn slugify(name: &str) -> String {
    let mut s = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    let s: String = s.trim_matches('-').chars().take(32).collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "theme".into() } else { s }
}

/// An id that is a valid slug, not built-in, and not used by any theme or file in `dir`.
pub fn unique_id(dir: &Path, wanted: &str) -> String {
    let allowed = allowed_variables();
    let mut used: HashSet<String> = BUILTIN.iter().map(|(i, _)| i.to_string()).collect();
    for p in json_files(dir) {
        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
            used.insert(stem.to_lowercase());
        }
        if let Some(t) = read_theme_file(&p, &allowed) {
            used.insert(t.id);
        }
    }
    let base = slugify(wanted);
    if !used.contains(&base) {
        return base;
    }
    for n in 2.. {
        let suffix = format!("-{n}");
        let stem: String = base.chars().take(40 - suffix.len()).collect();
        let c = format!("{}{suffix}", stem.trim_end_matches('-'));
        if !used.contains(&c) {
            return c;
        }
    }
    unreachable!()
}

fn pretty(t: &Theme) -> String {
    let mut s = serde_json::to_string_pretty(t).expect("theme serializes");
    s.push('\n');
    s
}

/// Writes `theme` (already validated) to `<id>.json`, or to the file that already holds this id.
fn write_theme(dir: &Path, theme: &Theme) -> DbResult<()> {
    let text = pretty(theme);
    if text.len() as u64 > MAX_FILE_BYTES {
        return invalid(format!("A theme file can be at most {} KB.", MAX_FILE_BYTES / 1024));
    }
    std::fs::create_dir_all(dir).map_err(|e| DbError::Invalid(format!("Could not create the themes folder: {e}")))?;
    let dest = match find_file_for_id(dir, &theme.id) {
        Some(p) => p,
        None => {
            if json_files(dir).len() >= MAX_FILES {
                return invalid(format!("The themes folder is full ({MAX_FILES} theme files); delete one first."));
            }
            // `<id>.json`, or `<id>-fileN.json` when that name is held by something that is not this theme.
            let mut name = format!("{}.json", theme.id);
            let mut n = 1;
            while std::fs::symlink_metadata(dir.join(&name)).is_ok() {
                n += 1;
                if n > 1000 {
                    return invalid("Could not find a free file name for this theme.");
                }
                name = format!("{}-file{n}.json", theme.id);
            }
            dir.join(name)
        }
    };
    // Defence in depth: the id is already `[a-z0-9-]`, but the destination must be a plain file in `dir`.
    if dest.parent() != Some(dir) || dest.components().any(|c| matches!(c, Component::ParentDir)) {
        return invalid("That theme file name is not allowed.");
    }
    if let Ok(m) = std::fs::symlink_metadata(&dest) {
        if !m.is_file() {
            return invalid("That theme file is a folder or link; refusing to overwrite it.");
        }
    }
    crate::export::write_atomic(&dest, text.as_bytes())
}

fn build(id: &str, name: &str, variables: &BTreeMap<String, String>) -> DbResult<Theme> {
    let json = serde_json::json!({ "id": id, "name": name, "variables": variables }).to_string();
    let theme = parse_theme(&json, &allowed_variables()).map_err(DbError::Invalid)?;
    if theme.variables.values().any(|v| v.is_empty()) {
        return invalid("Values cannot be blank.");
    }
    Ok(theme)
}

/// Creates or updates a user theme. `id: None` creates a new one with a unique id derived from the name.
/// Built-in ids are refused. Returns the stored (trimmed, validated) theme.
pub fn save_theme(dir: &Path, id: Option<&str>, name: &str, variables: &BTreeMap<String, String>) -> DbResult<Theme> {
    let id = match id {
        Some(i) => i.to_string(),
        None => unique_id(dir, name),
    };
    if is_builtin(&id) {
        return invalid(format!("\"{id}\" is a built-in theme and cannot be changed; save a copy instead."));
    }
    let theme = build(&id, name, variables)?;
    write_theme(dir, &theme)?;
    Ok(theme)
}

/// Deletes a user theme's file. Built-in themes and unknown ids are refused.
pub fn delete_theme(dir: &Path, id: &str) -> DbResult<()> {
    if is_builtin(id) {
        return invalid("Built-in themes cannot be deleted.");
    }
    if !valid_id(id) {
        return invalid("That is not a valid theme id.");
    }
    let Some(path) = find_file_for_id(dir, id) else { return Err(DbError::NotFound(format!("theme \"{id}\""))) };
    std::fs::remove_file(&path).map_err(|e| DbError::Invalid(format!("Could not delete the theme: {e}")))
}

/// Imports theme JSON text. The same validation as the loader applies; the id is made unique (an import
/// never replaces a built-in or an existing theme).
pub fn import_theme_json(dir: &Path, text: &str) -> DbResult<Theme> {
    if text.len() as u64 > MAX_FILE_BYTES {
        return invalid(format!("A theme file can be at most {} KB.", MAX_FILE_BYTES / 1024));
    }
    let parsed = parse_theme(text, &allowed_variables()).map_err(DbError::Invalid)?;
    let id = unique_id(dir, &parsed.id);
    let theme = build(&id, &parsed.name, &parsed.variables)?;
    write_theme(dir, &theme)?;
    Ok(theme)
}

/// Imports a `.json` file chosen in a file dialog. The path is untrusted: it must be an absolute path to a
/// regular (non-link) `.json` file no larger than the theme size limit.
pub fn import_theme_file(dir: &Path, path: &Path) -> DbResult<Theme> {
    if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return invalid("Choose a full path to a .json theme file.");
    }
    if path.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("json")) != Some(true) {
        return invalid("Only .json theme files can be imported.");
    }
    let meta = std::fs::symlink_metadata(path).map_err(|e| DbError::Invalid(format!("Could not read that file: {e}")))?;
    if !meta.is_file() {
        return invalid("That is not a regular file.");
    }
    if meta.len() > MAX_FILE_BYTES {
        return invalid(format!("A theme file can be at most {} KB.", MAX_FILE_BYTES / 1024));
    }
    let text = std::fs::read_to_string(path).map_err(|e| DbError::Invalid(format!("Could not read that file as text: {e}")))?;
    import_theme_json(dir, &text)
}

/// The theme (built-in or user) as pretty JSON, ready to copy or save as a file.
pub fn get_theme_json(dir: &Path, id: &str) -> DbResult<String> {
    if let Some((_, text)) = BUILTIN.iter().find(|(b, _)| *b == id) {
        let t = parse_theme(text, &allowed_variables()).map_err(DbError::Invalid)?;
        return Ok(pretty(&t));
    }
    let allowed = allowed_variables();
    match find_file_for_id(dir, id).and_then(|p| read_theme_file(&p, &allowed)) {
        Some(t) => Ok(pretty(&t)),
        None => Err(DbError::NotFound(format!("theme \"{id}\""))),
    }
}

/// Writes a theme's JSON to a `.json` path chosen with the save dialog.
pub fn export_theme_file(dir: &Path, id: &str, dest: &Path) -> DbResult<()> {
    let text = get_theme_json(dir, id)?;
    crate::export::check_dest_ext(dest, "json")?;
    crate::export::write_atomic(dest, text.as_bytes())
}

// ---------------------------------------------------------------
// Themes in the database (the browser build)
//
// The desktop keeps themes as files (above). The browser has no app folder: it passes an empty one, which `store_in_db`
// reads as "use the `app_themes` table" (migration 0013), the same convention as image blobs. Every theme still goes
// through `parse_theme`/`build`, on the way in and again on the way out, so a hand-edited row can never reach the page.
// ---------------------------------------------------------------

/// True when the app folder is the browser's empty one: custom themes live in the database.
pub fn store_in_db(data_dir: &Path) -> bool {
    data_dir.as_os_str().is_empty()
}

fn row_json(id: &str, name: &str, variables: &str) -> String {
    // `variables` is stored JSON text; embed it as a value so the file validator sees exactly what a file would hold.
    let vars: serde_json::Value = serde_json::from_str(variables).unwrap_or(serde_json::Value::Null);
    serde_json::json!({ "id": id, "name": name, "variables": vars }).to_string()
}

fn db_rows(conn: &rusqlite::Connection) -> DbResult<Vec<(String, String, String)>> {
    let mut st = conn.prepare("SELECT id, name, variables FROM app_themes ORDER BY created_at, id")?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// The stored themes, validated like files (a bad row becomes a warning); `dir` is empty (there is no folder).
pub fn db_list_themes(conn: &rusqlite::Connection) -> DbResult<ThemeList> {
    let allowed = allowed_variables();
    let mut out = ThemeList { themes: vec![], warnings: vec![], dir: String::new() };
    for (id, name, vars) in db_rows(conn)? {
        match parse_theme(&row_json(&id, &name, &vars), &allowed) {
            Ok(t) if is_builtin(&t.id) => out.warnings.push(format!("Theme \"{id}\": id belongs to a built-in theme")),
            Ok(t) => out.themes.push(t),
            Err(e) => out.warnings.push(format!("Theme \"{id}\": {e}")),
        }
    }
    out.themes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

fn db_has(conn: &rusqlite::Connection, id: &str) -> DbResult<bool> {
    Ok(conn.query_row("SELECT count(*) FROM app_themes WHERE id=?1", [id], |r| r.get::<_, i64>(0))? > 0)
}

fn db_unique_id(conn: &rusqlite::Connection, wanted: &str) -> DbResult<String> {
    let base = slugify(wanted);
    let taken = |c: &str| -> DbResult<bool> { Ok(is_builtin(c) || db_has(conn, c)?) };
    if !taken(&base)? {
        return Ok(base);
    }
    for n in 2.. {
        let suffix = format!("-{n}");
        let stem: String = base.chars().take(40 - suffix.len()).collect();
        let c = format!("{}{suffix}", stem.trim_end_matches('-'));
        if !taken(&c)? {
            return Ok(c);
        }
    }
    unreachable!()
}

fn db_write(conn: &rusqlite::Connection, theme: &Theme) -> DbResult<()> {
    let vars = serde_json::to_string(&theme.variables).expect("variables serialize");
    if vars.len() as u64 > MAX_FILE_BYTES {
        return invalid(format!("A theme can be at most {} KB.", MAX_FILE_BYTES / 1024));
    }
    if !db_has(conn, &theme.id)? && conn.query_row("SELECT count(*) FROM app_themes", [], |r| r.get::<_, i64>(0))? as usize >= MAX_FILES {
        return invalid(format!("You can keep at most {MAX_FILES} custom themes; delete one first."));
    }
    conn.execute(
        "INSERT INTO app_themes (id, name, variables) VALUES (?1, ?2, ?3) ON CONFLICT(id) DO UPDATE SET name=excluded.name, variables=excluded.variables",
        rusqlite::params![theme.id, theme.name, vars],
    )?;
    Ok(())
}

/// `save_theme` against the database: same validation, ids and built-in protection.
pub fn db_save_theme(conn: &rusqlite::Connection, id: Option<&str>, name: &str, variables: &BTreeMap<String, String>) -> DbResult<Theme> {
    let id = match id {
        Some(i) => i.to_string(),
        None => db_unique_id(conn, name)?,
    };
    if is_builtin(&id) {
        return invalid(format!("\"{id}\" is a built-in theme and cannot be changed; save a copy instead."));
    }
    let theme = build(&id, name, variables)?;
    db_write(conn, &theme)?;
    Ok(theme)
}

pub fn db_delete_theme(conn: &rusqlite::Connection, id: &str) -> DbResult<()> {
    if is_builtin(id) {
        return invalid("Built-in themes cannot be deleted.");
    }
    if !valid_id(id) {
        return invalid("That is not a valid theme id.");
    }
    if conn.execute("DELETE FROM app_themes WHERE id=?1", [id])? == 0 {
        return Err(DbError::NotFound(format!("theme \"{id}\"")));
    }
    Ok(())
}

/// `import_theme_json` against the database (an import never replaces a built-in or an existing theme).
pub fn db_import_theme_json(conn: &rusqlite::Connection, text: &str) -> DbResult<Theme> {
    if text.len() as u64 > MAX_FILE_BYTES {
        return invalid(format!("A theme file can be at most {} KB.", MAX_FILE_BYTES / 1024));
    }
    let parsed = parse_theme(text, &allowed_variables()).map_err(DbError::Invalid)?;
    let id = db_unique_id(conn, &parsed.id)?;
    let theme = build(&id, &parsed.name, &parsed.variables)?;
    db_write(conn, &theme)?;
    Ok(theme)
}

/// `get_theme_json` against the database (built-ins as before).
pub fn db_get_theme_json(conn: &rusqlite::Connection, id: &str) -> DbResult<String> {
    if is_builtin(id) {
        return get_theme_json(Path::new(""), id);
    }
    db_list_themes(conn)?.themes.into_iter().find(|t| t.id == id).map(|t| pretty(&t)).ok_or_else(|| DbError::NotFound(format!("theme \"{id}\"")))
}

/// Imports a picked theme file's bytes (browser). Same checks as the desktop file import, minus the path rules.
pub fn db_import_theme_bytes(conn: &rusqlite::Connection, bytes: &[u8]) -> DbResult<Theme> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return invalid(format!("A theme file can be at most {} KB.", MAX_FILE_BYTES / 1024));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| DbError::Invalid("Could not read that file as text.".into()))?;
    db_import_theme_json(conn, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed() -> HashSet<String> {
        allowed_variables()
    }
    fn theme(id: &str, vars: &str) -> String {
        format!(r#"{{"id":"{id}","name":"Test","variables":{vars}}}"#)
    }

    #[test]
    fn built_ins_are_valid_and_complete() {
        let a = allowed();
        assert!(a.contains("--bg") && a.contains("--m-character") && a.contains("--spell") && a.contains("--font-prose"));
        for (id, text) in BUILTIN {
            let t = parse_theme(text, &a).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert_eq!(&t.id, id);
            assert_eq!(t.variables.len(), a.len(), "{id} should set every variable so it can be copied as a template");
        }
    }

    #[test]
    fn accepts_a_good_theme_with_partial_variables() {
        let t = parse_theme(&theme("sepia", r##"{"--bg":"#f4ecd8","--fg":"rgb(10 10 10 / 90%)","--font-prose":"'Iowan Old Style', Georgia, serif"}"##), &allowed()).unwrap();
        assert_eq!(t.id, "sepia");
        assert_eq!(t.variables.len(), 3);
        assert_eq!(t.variables["--bg"], "#f4ecd8");
    }

    #[test]
    fn rejects_unknown_variable_names() {
        let a = allowed();
        for k in ["--evil", "bg", "--bg;--x", "color", "--BG", "--proto__"] {
            let e = parse_theme(&theme("x", &format!(r##"{{"{k}":"#fff"}}"##)), &a).unwrap_err();
            assert!(e.contains("unknown variable"), "{k}: {e}");
        }
    }

    #[test]
    fn rejects_css_injection_in_values() {
        let a = allowed();
        for bad in [
            "url(https://evil.example/x.png)", "URL( data:image/png;base64,AA )", "u\\72l(x)", "red; background: url(x)",
            "red } body { display:none", "expression(alert(1))", "javascript:alert(1)", "red /* x */", "@import 'x'",
            "<script>", "image-set(x 1x)", "u rl(x)", "attr(x)", "env(x)", "red\\", "calc(1px", "", "a//b", "red;",
            "url\t(x)", &"x".repeat(201),
        ] {
            let json = serde_json::json!({"id":"x","name":"X","variables":{"--bg":bad}}).to_string();
            assert!(parse_theme(&json, &a).is_err(), "should reject {bad:?}");
        }
        let non_string = r#"{"id":"x","name":"X","variables":{"--bg":5}}"#;
        assert!(parse_theme(non_string, &a).is_err());
    }

    #[test]
    fn rejects_malformed_files() {
        let a = allowed();
        for bad in [
            "", "{", "[]", "null", r#"{"id":"x"}"#, r##"{"name":"X","variables":{"--bg":"#fff"}}"##,
            r#"{"id":"x","name":"X"}"#, r#"{"id":"x","name":"X","variables":{}}"#, r#"{"id":"x","name":"X","variables":[]}"#,
            r##"{"id":"Bad Id","name":"X","variables":{"--bg":"#fff"}}"##, r##"{"id":"../x","name":"X","variables":{"--bg":"#fff"}}"##,
            r##"{"id":"x","name":"","variables":{"--bg":"#fff"}}"##,
        ] {
            assert!(parse_theme(bad, &a).is_err(), "should reject {bad:?}");
        }
    }

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tmp() -> Tmp {
        let p = std::env::temp_dir().join(format!("wf-themes-test-{}", crate::db::new_id()));
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }

    #[test]
    fn list_reads_good_files_and_warns_about_bad_ones() {
        let t = tmp();
        let w = |n: &str, s: &str| std::fs::write(t.0.join(n), s).unwrap();
        w("b-sepia.json", &theme("sepia", r##"{"--bg":"#f4ecd8"}"##));
        w("a-ocean.json", &theme("ocean", r##"{"--bg":"#001f3f","--fg":"#fff"}"##));
        w("broken.json", "{ not json");
        w("evil.json", &theme("evil", r#"{"--bg":"url(http://x)"}"#));
        w("clash.json", &theme("dark", r##"{"--bg":"#000"}"##));
        w("dupe.json", &theme("sepia", r##"{"--bg":"#fff"}"##));
        w("notes.txt", "ignore me");
        w("huge.json", &format!("{}{}", theme("huge", r##"{"--bg":"#fff"}"##), " ".repeat(70_000)));
        std::fs::create_dir_all(t.0.join("examples")).unwrap();
        std::fs::write(t.0.join("examples/light.json"), "{}").unwrap();
        let l = list_themes(&t.0);
        let ids: Vec<&str> = l.themes.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids.len(), 2, "{ids:?} {:?}", l.warnings);
        assert!(ids.contains(&"ocean") && ids.contains(&"sepia"));
        let w = l.warnings.join("\n");
        for needle in ["broken.json", "evil.json", "built-in", "dupe.json", "huge.json"] {
            assert!(w.contains(needle), "missing warning for {needle}: {w}");
        }
        assert!(!w.contains("notes.txt") && !w.contains("examples"));
    }

    #[test]
    fn missing_folder_is_not_an_error_and_examples_are_seeded_once() {
        let t = tmp();
        let dir = t.0.join("themes");
        let l = list_themes(&dir);
        assert!(l.themes.is_empty() && l.warnings.is_empty());
        seed_examples(&dir);
        assert!(dir.join("examples/dark.json").is_file());
        std::fs::write(dir.join("examples/dark.json"), "edited").unwrap();
        seed_examples(&dir);
        assert_eq!(std::fs::read_to_string(dir.join("examples/dark.json")).unwrap(), "edited");
        // seeded examples are not themselves loaded, and copying one up with a new id works
        assert!(list_themes(&dir).themes.is_empty());
        let copy = BUILTIN[1].1.replace("\"id\": \"dark\"", "\"id\": \"my-dark\"");
        std::fs::write(dir.join("my-dark.json"), copy).unwrap();
        let l = list_themes(&dir);
        assert_eq!(l.themes.len(), 1, "{:?}", l.warnings);
    }

    // ---- editor commands ----

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }
    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir).map(|r| r.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
        v.sort();
        v
    }

    #[test]
    fn check_value_matches_the_shared_fixture() {
        let f: serde_json::Value = serde_json::from_str(include_str!("../../../src/lib/themes/value-parity.json")).unwrap();
        for v in f["ok"].as_array().unwrap() {
            assert!(check_value(v.as_str().unwrap()).is_ok(), "should accept {v}");
        }
        for v in f["bad"].as_array().unwrap() {
            assert!(check_value(v.as_str().unwrap()).is_err(), "should reject {v}");
        }
    }

    #[test]
    fn scalar_variables_match_the_shared_fixture() {
        let f: serde_json::Value = serde_json::from_str(include_str!("../../../src/lib/themes/value-parity.json")).unwrap();
        let scalars = f["scalars"].as_object().unwrap();
        assert_eq!(scalars.len(), SCALARS.len(), "fixture covers every scalar variable");
        for (name, cases) in scalars {
            assert!(allowed_variables().contains(name), "{name} is in light.json");
            for v in cases["ok"].as_array().unwrap() {
                assert!(check_variable(name, v.as_str().unwrap()).is_ok(), "{name} should accept {v}");
            }
            for v in cases["bad"].as_array().unwrap() {
                assert!(check_variable(name, v.as_str().unwrap()).is_err(), "{name} should reject {v}");
            }
        }
    }

    #[test]
    fn scalar_bounds_are_inclusive_and_errors_name_the_range() {
        for (name, units, lo, hi) in SCALARS {
            let u = units[0];
            assert!(check_variable(name, &format!("{lo}{u}")).is_ok(), "{name} min");
            assert!(check_variable(name, &format!("{hi}{u}")).is_ok(), "{name} max");
            let e = check_variable(name, &format!("{}{u}", hi + 1.0)).unwrap_err();
            assert!(e.contains(&format!("{lo}")) && e.contains(&format!("{hi}")), "{name}: {e}");
        }
        // other variables keep the plain rules: a colour-looking value is not range-checked
        assert!(check_variable("--bg", "#fff").is_ok());
    }

    #[test]
    fn scalar_values_cannot_smuggle_css() {
        let a = allowed();
        for name in ["--radius", "--density", "--font-size-base", "--font-size-ui", "--line-height"] {
            for bad in ["4px; background: url(x)", "4px;", "url(x)", "calc(4px)", "calc(1px + 1px)", "var(--bg)", "4px } body {", "4px /* c */", "expression(1)", "4px\\"] {
                let json = serde_json::json!({"id":"x","name":"X","variables":{name:bad}}).to_string();
                assert!(parse_theme(&json, &a).is_err(), "{name} should reject {bad:?}");
                assert!(save_theme(Path::new("/nonexistent/never-written"), None, "X", &vars(&[(name, bad)])).is_err(), "save {name} {bad:?}");
            }
            let json = serde_json::json!({"id":"x","name":"X","variables":{name:5}}).to_string();
            assert!(parse_theme(&json, &a).is_err(), "{name} must be a string");
        }
    }

    #[test]
    fn older_themes_without_the_newer_variables_still_load_and_save() {
        let a = allowed();
        let all: Vec<&String> = a.iter().collect();
        assert!(all.len() >= 22, "light.json defines the full set: {all:?}");
        // a 14-variable theme (colours + fonts only, before --border split and the scalars) and a 16-variable one
        let v14 = r##"{"--bg":"#f4ecd8","--surface":"#eee","--fg":"#222","--muted":"#555","--border":"#999","--hover":"#ddd","--accent":"#a33","--accent-soft":"#fdd","--font-ui":"system-ui","--font-prose":"Georgia, serif","--m-character":"#a33","--m-place":"#383","--m-group":"#a63","--m-thing":"#36a"}"##;
        let v16 = format!(r##"{},"--m-ambiguous":"#666","--spell":"#c33"}}"##, &v14[..v14.len() - 1]);
        for (n, text) in [(14, v14.to_string()), (16, v16)] {
            let t = parse_theme(&theme("old", &text), &a).unwrap_or_else(|e| panic!("{n} variables: {e}"));
            assert_eq!(t.variables.len(), n);
            assert!(!t.variables.contains_key("--divider") && !t.variables.contains_key("--radius"));
        }
        // and they are listed and re-saved as-is (missing variables are not invented by the backend)
        let t = tmp();
        std::fs::write(t.0.join("old.json"), theme("old", v14)).unwrap();
        let l = list_themes(&t.0);
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert_eq!(l.themes[0].variables.len(), 14);
        let saved = save_theme(&t.0, Some("old"), "Old", &l.themes[0].variables).unwrap();
        assert_eq!(saved.variables.len(), 14);
    }

    #[test]
    fn built_ins_set_the_new_variables_to_the_documented_defaults() {
        for (id, text) in BUILTIN {
            let t = parse_theme(text, &allowed()).unwrap();
            for (k, v) in [("--radius", "4px"), ("--density", "1"), ("--font-size-base", "16px"), ("--font-size-ui", "16px"), ("--line-height", "1.7")] {
                assert_eq!(t.variables[k], v, "{id} {k}");
            }
            assert!(check_variable("--divider", &t.variables["--divider"]).is_ok());
        }
        assert_eq!(parse_theme(BUILTIN[2].1, &allowed()).unwrap().variables["--divider"], "#fff");
    }

    #[test]
    fn save_creates_a_file_and_round_trips_through_the_loader() {
        let t = tmp();
        let dir = t.0.join("themes"); // does not exist yet
        let saved = save_theme(&dir, None, "  Sepia Night! ", &vars(&[("--bg", " #f4ecd8 "), ("--font-prose", "Georgia, 'Times New Roman', serif")])).unwrap();
        assert_eq!(saved.id, "sepia-night");
        assert_eq!(saved.name, "Sepia Night!");
        assert_eq!(saved.variables["--bg"], "#f4ecd8");
        assert_eq!(names(&dir), vec!["sepia-night.json"]);
        let l = list_themes(&dir);
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert_eq!(l.themes, vec![saved.clone()]);
        // update in place by id, keeping one file
        let again = save_theme(&dir, Some("sepia-night"), "Renamed", &vars(&[("--bg", "#000000")])).unwrap();
        assert_eq!(again.name, "Renamed");
        assert_eq!(names(&dir), vec!["sepia-night.json"]);
        assert_eq!(list_themes(&dir).themes[0].variables["--bg"], "#000000");
        // no temp files left behind
        assert!(names(&dir).iter().all(|n| !n.contains("tmp")));
    }

    #[test]
    fn save_refuses_built_in_ids_and_never_touches_them() {
        let t = tmp();
        for id in ["light", "dark", "high-contrast"] {
            let e = save_theme(&t.0, Some(id), "Mine", &vars(&[("--bg", "#fff")])).unwrap_err().to_string();
            assert!(e.contains("built-in"), "{e}");
        }
        assert!(names(&t.0).is_empty());
        // a name that slugs to a built-in id gets a different id
        let s = save_theme(&t.0, None, "Dark", &vars(&[("--bg", "#111")])).unwrap();
        assert_eq!(s.id, "dark-2");
        let s2 = save_theme(&t.0, None, "Light", &vars(&[("--bg", "#eee")])).unwrap();
        assert_eq!(s2.id, "light-2");
    }

    #[test]
    fn save_ids_are_unique_and_confined_to_the_folder() {
        let t = tmp();
        let a = save_theme(&t.0, None, "Ocean", &vars(&[("--bg", "#001f3f")])).unwrap();
        let b = save_theme(&t.0, None, "Ocean", &vars(&[("--bg", "#002f5f")])).unwrap();
        let c = save_theme(&t.0, None, "ocean", &vars(&[("--bg", "#003f7f")])).unwrap();
        assert_eq!((a.id.as_str(), b.id.as_str(), c.id.as_str()), ("ocean", "ocean-2", "ocean-3"));
        // names with path characters become harmless slugs
        let d = save_theme(&t.0, None, "../../etc/passwd", &vars(&[("--bg", "#fff")])).unwrap();
        assert_eq!(d.id, "etc-passwd");
        let e = save_theme(&t.0, None, "..\\..\\x/ \u{202e}", &vars(&[("--bg", "#fff")])).unwrap();
        assert!(valid_id(&e.id));
        // explicit ids that are not plain slugs are refused
        for bad in ["../evil", "a/b", "a\\b", "..", ".", "", "UPPER", "a.json", "a b", "con\0x", &"x".repeat(41)] {
            assert!(save_theme(&t.0, Some(bad), "X", &vars(&[("--bg", "#fff")])).is_err(), "{bad:?}");
        }
        for n in names(&t.0) {
            assert!(n.ends_with(".json") && !n.contains('/') && !n.starts_with('.'), "{n}");
        }
        assert!(!t.0.parent().unwrap().join("etc").exists());
    }

    #[test]
    fn save_does_not_clobber_a_file_that_belongs_to_another_theme() {
        let t = tmp();
        // "ocean.json" holds a theme whose id is "deep"; saving a new theme with id "ocean" must not overwrite it
        std::fs::write(t.0.join("ocean.json"), theme("deep", r##"{"--bg":"#000"}"##)).unwrap();
        let s = save_theme(&t.0, Some("ocean"), "Ocean", &vars(&[("--bg", "#fff")])).unwrap();
        assert_eq!(s.id, "ocean");
        let l = list_themes(&t.0);
        assert_eq!(l.themes.len(), 2, "{:?}", l.warnings);
        assert_eq!(std::fs::read_to_string(t.0.join("ocean.json")).unwrap(), theme("deep", r##"{"--bg":"#000"}"##));
        // and a hand-named file keeps its name when its theme is edited
        std::fs::write(t.0.join("my-own-name.json"), theme("mine", r##"{"--bg":"#000"}"##)).unwrap();
        save_theme(&t.0, Some("mine"), "Mine 2", &vars(&[("--bg", "#111")])).unwrap();
        assert!(std::fs::read_to_string(t.0.join("my-own-name.json")).unwrap().contains("#111"));
        assert!(!t.0.join("mine.json").exists());
    }

    #[test]
    fn save_rejects_bad_values_names_and_variables() {
        let t = tmp();
        let ok = |k: &str, v: &str| save_theme(&t.0, None, "X", &vars(&[(k, v)]));
        for bad in ["red;", "url(http://x)", "red } body {", "{", "}", "red /* x */", "javascript:1", "@import 'x'", "", "   ", "calc(1px", &"x".repeat(201)] {
            assert!(ok("--bg", bad).is_err(), "value {bad:?}");
        }
        for k in ["--evil", "bg", "--bg;--x", "--BG", ""] {
            assert!(ok(k, "#fff").unwrap_err().to_string().contains("unknown variable"), "{k}");
        }
        for name in ["", "   ", "a\nb", &"n".repeat(61)] {
            assert!(save_theme(&t.0, None, name, &vars(&[("--bg", "#fff")])).is_err(), "name {name:?}");
        }
        assert!(save_theme(&t.0, None, "X", &BTreeMap::new()).is_err());
        assert!(names(&t.0).is_empty(), "nothing should be written for rejected input");
    }

    #[test]
    fn save_enforces_the_size_and_count_limits() {
        let t = tmp();
        // many valid variables cannot exceed the limit (the variable list is fixed), so check the count limit
        for i in 0..MAX_FILES {
            std::fs::write(t.0.join(format!("t{i}.json")), theme(&format!("t{i}"), r##"{"--bg":"#fff"}"##)).unwrap();
        }
        let e = save_theme(&t.0, None, "One too many", &vars(&[("--bg", "#fff")])).unwrap_err().to_string();
        assert!(e.contains("full"), "{e}");
        // updating an existing one still works
        assert!(save_theme(&t.0, Some("t5"), "Updated", &vars(&[("--bg", "#000")])).is_ok());
        let big = " ".repeat(70_000);
        assert!(import_theme_json(&t.0, &format!("{}{big}", theme("big", r##"{"--bg":"#fff"}"##))).unwrap_err().to_string().contains("KB"));
    }

    #[test]
    fn delete_removes_user_themes_only() {
        let t = tmp();
        let s = save_theme(&t.0, None, "Gone", &vars(&[("--bg", "#fff")])).unwrap();
        std::fs::write(t.0.join("keep.json"), theme("keep", r##"{"--bg":"#000"}"##)).unwrap();
        for id in ["light", "dark", "high-contrast"] {
            assert!(delete_theme(&t.0, id).unwrap_err().to_string().contains("Built-in"));
        }
        for bad in ["../keep", "keep.json", "", "nope", "KEEP"] {
            assert!(delete_theme(&t.0, bad).is_err(), "{bad:?}");
        }
        assert_eq!(names(&t.0), vec!["gone.json", "keep.json"]);
        delete_theme(&t.0, &s.id).unwrap();
        assert_eq!(names(&t.0), vec!["keep.json"]);
        assert!(delete_theme(&t.0, &s.id).is_err(), "already gone");
    }

    #[test]
    fn delete_never_removes_a_built_in_even_if_a_stray_file_claims_its_id() {
        let t = tmp();
        std::fs::write(t.0.join("light.json"), theme("light", r##"{"--bg":"#000"}"##)).unwrap();
        assert!(delete_theme(&t.0, "light").is_err());
        assert!(t.0.join("light.json").exists());
    }

    #[test]
    fn import_validates_and_assigns_unique_ids() {
        let t = tmp();
        let json = |id: &str| theme(id, r##"{"--bg":"#112233","--fg":"#ffeedd"}"##);
        let a = import_theme_json(&t.0, &json("dark")).unwrap();
        assert_eq!(a.id, "dark-2", "a built-in id is never reused");
        let b = import_theme_json(&t.0, &json("dark")).unwrap();
        assert_eq!(b.id, "dark-3");
        let c = import_theme_json(&t.0, &json("fresh")).unwrap();
        assert_eq!(c.id, "fresh");
        assert_eq!(list_themes(&t.0).themes.len(), 3);
        for bad in ["", "{", "[]", r#"{"id":"x","name":"X","variables":{"--bg":"url(x)"}}"#, r##"{"id":"../x","name":"X","variables":{"--bg":"#fff"}}"##, r##"{"id":"x","name":"X","variables":{"--nope":"#fff"}}"##] {
            assert!(import_theme_json(&t.0, bad).is_err(), "{bad:?}");
        }
        assert_eq!(list_themes(&t.0).themes.len(), 3);
    }

    #[test]
    #[cfg(unix)] // uses a Unix symlink
    fn import_file_confines_the_untrusted_path() {
        let t = tmp();
        let dir = t.0.join("themes");
        let src = t.0.join("in");
        std::fs::create_dir_all(&src).unwrap();
        let good = src.join("good.json");
        std::fs::write(&good, theme("imp", r##"{"--bg":"#112233"}"##)).unwrap();
        std::fs::write(src.join("notes.txt"), theme("imp", r##"{"--bg":"#112233"}"##)).unwrap();
        std::fs::write(src.join("big.json"), " ".repeat(70_000)).unwrap();
        std::fs::write(src.join("bad.json"), "{ nope").unwrap();
        assert_eq!(import_theme_file(&dir, &good).unwrap().id, "imp");
        assert!(import_theme_file(&dir, Path::new("good.json")).is_err(), "relative");
        assert!(import_theme_file(&dir, &src.join("..").join("in").join("good.json")).is_err(), "parent dir");
        assert!(import_theme_file(&dir, &src.join("notes.txt")).is_err(), "not .json");
        assert!(import_theme_file(&dir, &src.join("big.json")).unwrap_err().to_string().contains("KB"));
        assert!(import_theme_file(&dir, &src.join("bad.json")).is_err());
        assert!(import_theme_file(&dir, &src.join("missing.json")).is_err());
        assert!(import_theme_file(&dir, &src).is_err(), "a folder");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&good, src.join("link.json")).unwrap();
            assert!(import_theme_file(&dir, &src.join("link.json")).is_err(), "symlink");
        }
        assert_eq!(names(&dir), vec!["imp.json"]);
    }

    #[test]
    fn export_reads_back_what_the_loader_sees() {
        let t = tmp();
        let dir = t.0.join("themes");
        let s = save_theme(&dir, None, "Export Me", &vars(&[("--bg", "#101010"), ("--font-ui", "Menlo, monospace")])).unwrap();
        let text = get_theme_json(&dir, &s.id).unwrap();
        assert_eq!(parse_theme(&text, &allowed()).unwrap(), s);
        // built-ins export too
        for (id, _) in BUILTIN {
            let j = get_theme_json(&dir, id).unwrap();
            assert_eq!(&parse_theme(&j, &allowed()).unwrap().id, id);
        }
        assert!(get_theme_json(&dir, "nope").is_err());
        assert!(get_theme_json(&dir, "../x").is_err());
        // exported text imports back (round trip), with a fresh id
        let back = import_theme_json(&dir, &text).unwrap();
        assert_eq!(back.id, "export-me-2");
        assert_eq!(back.variables, s.variables);
        // file export: only absolute .json paths in an existing folder
        let out = t.0.join("out.json");
        export_theme_file(&dir, &s.id, &out).unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), text);
        assert!(export_theme_file(&dir, &s.id, &t.0.join("out.txt")).is_err());
        assert!(export_theme_file(&dir, &s.id, Path::new("rel.json")).is_err());
        assert!(export_theme_file(&dir, &s.id, &t.0.join("nofolder").join("a.json")).is_err());
        assert!(export_theme_file(&dir, "nope", &t.0.join("b.json")).is_err());
        assert!(!t.0.join("b.json").exists());
    }

    #[test]
    fn database_themes_follow_the_same_rules_as_files() {
        let conn = crate::db::open_in_memory().unwrap();
        assert!(store_in_db(Path::new("")) && !store_in_db(Path::new("/x")));
        assert!(db_list_themes(&conn).unwrap().themes.is_empty());
        // create (id derived from the name), duplicate names get a free id, update in place
        let a = db_save_theme(&conn, None, "Ocean Night", &vars(&[("--bg", "#001f3f"), ("--fg", "#ffffff")])).unwrap();
        assert_eq!(a.id, "ocean-night");
        let b = db_save_theme(&conn, None, "Ocean Night", &vars(&[("--bg", "#000000")])).unwrap();
        assert_eq!(b.id, "ocean-night-2");
        let a2 = db_save_theme(&conn, Some("ocean-night"), "Ocean Deep", &vars(&[("--bg", "#002244")])).unwrap();
        assert_eq!(a2.name, "Ocean Deep");
        let l = db_list_themes(&conn).unwrap();
        assert_eq!(l.themes.len(), 2);
        assert_eq!(l.dir, "");
        assert_eq!(l.themes.iter().find(|t| t.id == "ocean-night").unwrap().variables["--bg"], "#002244");
        // built-ins are protected, bad values refused, unknown ids not found
        assert!(db_save_theme(&conn, Some("dark"), "Dark", &vars(&[("--bg", "#000")])).is_err());
        assert_eq!(db_save_theme(&conn, None, "Light", &vars(&[("--bg", "#fff")])).unwrap().id, "light-2");
        assert!(db_save_theme(&conn, None, "Evil", &vars(&[("--bg", "url(http://x)")])).is_err());
        assert!(db_save_theme(&conn, None, "Blank", &vars(&[("--bg", " ")])).is_err());
        assert!(db_delete_theme(&conn, "light").is_err());
        assert!(matches!(db_delete_theme(&conn, "nope"), Err(DbError::NotFound(_))));
        // JSON out and back in (an import never replaces: fresh id)
        let text = db_get_theme_json(&conn, "ocean-night").unwrap();
        assert!(text.contains("\"--bg\": \"#002244\""));
        let back = db_import_theme_json(&conn, &text).unwrap();
        assert_eq!(back.id, "ocean-night-3");
        assert!(db_get_theme_json(&conn, "dark").unwrap().contains("\"id\": \"dark\""));
        assert!(db_get_theme_json(&conn, "nope").is_err());
        assert!(db_import_theme_json(&conn, "{ not json").is_err());
        assert!(db_import_theme_bytes(&conn, &[0xff, 0xfe]).unwrap_err().to_string().contains("text"));
        assert_eq!(db_import_theme_bytes(&conn, text.as_bytes()).unwrap().id, "ocean-night-4");
        // delete
        db_delete_theme(&conn, "ocean-night-2").unwrap();
        assert!(!db_list_themes(&conn).unwrap().themes.iter().any(|t| t.id == "ocean-night-2"));
    }

    #[test]
    fn a_hand_edited_database_row_is_a_warning_not_a_theme() {
        let conn = crate::db::open_in_memory().unwrap();
        conn.execute("INSERT INTO app_themes (id, name, variables) VALUES ('evil','Evil','{\"--bg\":\"url(http://x)\"}')", []).unwrap();
        conn.execute("INSERT INTO app_themes (id, name, variables) VALUES ('dark','Clash','{\"--bg\":\"#000\"}')", []).unwrap();
        conn.execute("INSERT INTO app_themes (id, name, variables) VALUES ('junk','Junk','not json')", []).unwrap();
        let l = db_list_themes(&conn).unwrap();
        assert!(l.themes.is_empty(), "{:?}", l.themes);
        assert_eq!(l.warnings.len(), 3);
    }

    #[test]
    fn database_themes_survive_a_database_round_trip() {
        let mut conn = crate::db::open_in_memory().unwrap();
        db_save_theme(&conn, None, "Kept", &vars(&[("--bg", "#112233")])).unwrap();
        let bytes = conn.serialize(rusqlite::MAIN_DB).unwrap().to_vec();
        let again = crate::db::connection_from_bytes(&bytes).unwrap();
        assert_eq!(db_list_themes(&again).unwrap().themes[0].name, "Kept");
    }

    #[test]
    fn slugify_is_total() {
        assert_eq!(slugify("My Theme!"), "my-theme");
        assert_eq!(slugify("  --  "), "theme");
        assert_eq!(slugify("\u{202e}\u{1f600}"), "theme");
        assert!(valid_id(&slugify(&"ab ".repeat(40))));
        assert!(slugify(&"a".repeat(100)).len() <= 32);
    }
}
