//! App themes (IDEA.md 4.14): JSON files in `<app data>/themes/` that set CSS variables. They are
//! separate from book styles (how the finished book looks). The built-in themes ship in the frontend
//! bundle (`src/lib/themes/*.json`, also embedded here so the variable allowlist cannot drift).
//!
//! File format: `{ "id": "sepia", "name": "Sepia", "variables": { "--bg": "#f4ecd8", ... } }`.
//! Variables you leave out fall back to the Light theme. A user file whose id matches a built-in
//! ("light", "dark", "high-contrast") is ignored with a warning, so built-ins cannot be shadowed.
//! Bad files never stop startup; each produces a warning instead.

use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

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
        check_value(s).map_err(|e| format!("\"{k}\" {e}"))?;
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
}
