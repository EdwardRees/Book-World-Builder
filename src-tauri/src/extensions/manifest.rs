//! `manifest.json`: parsing and validation. A manifest is attacker-controlled input, so every field is checked, every
//! length capped, and unknown top-level fields are ignored (a newer manifest can still be read well enough to say "needs
//! a newer InkAlly").

use super::{ErrorCode, ExtError, ExtResult, SUPPORTED_API_VERSIONS};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashSet;

pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
pub const MAX_SURFACES: usize = 4;
pub const MAX_SETTINGS: usize = 30;

/// Icons an extension may name. The icon is a name from this fixed set, never a file, so no extension-supplied markup
/// appears in the app's own chrome. **[call]**
pub const ICONS: &[&str] = &["search", "book", "users", "map", "clock", "tag", "list", "sparkles", "chart", "puzzle", "note", "globe"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Permission {
    #[serde(rename = "book.read")]
    BookRead,
    #[serde(rename = "book.changes")]
    BookChanges,
    #[serde(rename = "storage")]
    Storage,
    #[serde(rename = "ai")]
    Ai,
    #[serde(rename = "ui")]
    Ui,
}

impl Permission {
    pub fn name(self) -> &'static str {
        match self {
            Permission::BookRead => "book.read",
            Permission::BookChanges => "book.changes",
            Permission::Storage => "storage",
            Permission::Ai => "ai",
            Permission::Ui => "ui",
        }
    }
    pub fn parse(s: &str) -> Option<Permission> {
        [Permission::BookRead, Permission::BookChanges, Permission::Storage, Permission::Ai, Permission::Ui].into_iter().find(|p| p.name() == s)
    }
}

/// How much of the user's books a permission reaches. Only `book.read` (and `book.changes`, which follows it) has a scope
/// other than `All`; the others ignore it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopeKind {
    All,
    Chosen,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PermissionRequest {
    pub permission: Permission,
    pub scope: ScopeKind,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawPermission {
    Name(String),
    Full { name: String, #[serde(default)] scope: Option<String> },
}

/// `panel` docks beside the current view; `page` fills the content area (platform design 3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceType {
    Panel,
    Page,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Surface {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: SurfaceType,
    pub title: String,
    pub icon: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

/// The type-specific part of a settings field (platform design 3.2). A constrained list, not JSON Schema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum FieldKind {
    Boolean { default: bool },
    String { default: String, #[serde(default)] max_length: Option<usize>, #[serde(default)] multiline: bool },
    Number { default: f64, #[serde(default)] min: Option<f64>, #[serde(default)] max: Option<f64>, #[serde(default)] step: Option<f64> },
    Integer { default: i64, #[serde(default)] min: Option<i64>, #[serde(default)] max: Option<i64> },
    Choice { default: String, choices: Vec<Choice> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingField {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub section: Option<String>,
    #[serde(flatten)]
    pub kind: FieldKind,
}

impl SettingField {
    pub fn default_value(&self) -> serde_json::Value {
        use serde_json::json;
        match &self.kind {
            FieldKind::Boolean { default } => json!(default),
            FieldKind::String { default, .. } => json!(default),
            FieldKind::Number { default, .. } => json!(default),
            FieldKind::Integer { default, .. } => json!(default),
            FieldKind::Choice { default, .. } => json!(default),
        }
    }

    /// Checks a value against this field and returns it in canonical form, or says why it is not acceptable.
    pub fn check(&self, v: &serde_json::Value) -> Result<serde_json::Value, &'static str> {
        use serde_json::json;
        match &self.kind {
            FieldKind::Boolean { .. } => v.as_bool().map(|b| json!(b)).ok_or("must be on or off"),
            FieldKind::String { max_length, .. } => {
                let s = v.as_str().ok_or("must be text")?;
                if s.chars().count() > max_length.unwrap_or(500).min(500) {
                    return Err("is too long");
                }
                if s.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
                    return Err("contains characters that are not allowed");
                }
                Ok(json!(s))
            }
            FieldKind::Number { min, max, .. } => {
                let n = v.as_f64().filter(|n| n.is_finite()).ok_or("must be a number")?;
                if min.is_some_and(|m| n < m) || max.is_some_and(|m| n > m) {
                    return Err("is out of range");
                }
                Ok(json!(n))
            }
            FieldKind::Integer { min, max, .. } => {
                let n = v.as_i64().ok_or("must be a whole number")?;
                if min.is_some_and(|m| n < m) || max.is_some_and(|m| n > m) {
                    return Err("is out of range");
                }
                Ok(json!(n))
            }
            FieldKind::Choice { choices, .. } => {
                let s = v.as_str().ok_or("must be one of the choices")?;
                if choices.iter().any(|c| c.value == s) { Ok(json!(s)) } else { Err("must be one of the choices") }
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Contributes {
    #[serde(default)]
    pub surfaces: Vec<Surface>,
    #[serde(default)]
    pub settings: Vec<SettingField>,
}

#[derive(Deserialize)]
struct RawManifest {
    id: String,
    name: String,
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    author: String,
    #[serde(rename = "apiVersion")]
    api_version: u32,
    #[serde(rename = "minAppVersion", default)]
    min_app_version: Option<String>,
    entry: String,
    #[serde(default)]
    permissions: Vec<RawPermission>,
    #[serde(default)]
    contributes: Contributes,
}

/// A validated manifest. Nothing in here needs re-checking by the rest of the code.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub api_version: u32,
    pub min_app_version: Option<String>,
    pub entry: String,
    pub permissions: Vec<PermissionRequest>,
    pub contributes: Contributes,
}

fn bad(msg: impl Into<String>) -> ExtError {
    ExtError::new(ErrorCode::InvalidManifest, msg)
}

pub fn parse(bytes: &[u8]) -> ExtResult<Manifest> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(ExtError::new(ErrorCode::TooLarge, "This extension's manifest is too large."));
    }
    let raw: RawManifest = serde_json::from_slice(bytes).map_err(|_| bad("This extension's manifest.json is missing required information or is not valid."))?;
    validate(raw)
}

fn validate(raw: RawManifest) -> ExtResult<Manifest> {
    if !valid_id(&raw.id) {
        return Err(bad("The extension's id must look like com.example.name (lowercase letters, digits, dots and hyphens)."));
    }
    let name = raw.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err(bad("The extension's name must be 1 to 40 characters."));
    }
    if !valid_semver(&raw.version) {
        return Err(bad("The extension's version must look like 1.2.3."));
    }
    if raw.description.chars().count() > 280 || raw.description.chars().any(|c| c.is_control() && c != '\n') {
        return Err(bad("The extension's description is too long (280 characters at most)."));
    }
    if raw.author.chars().count() > 80 || raw.author.chars().any(char::is_control) {
        return Err(bad("The extension's author name is too long."));
    }
    if let Some(m) = &raw.min_app_version
        && !valid_semver(m)
    {
        return Err(bad("The extension's minimum app version must look like 1.2.3."));
    }
    if !valid_rel_path(&raw.entry) {
        return Err(bad("The extension's entry file must be a plain relative path inside the package."));
    }

    let mut seen = HashSet::new();
    let mut permissions = Vec::new();
    for p in raw.permissions {
        let (name, scope) = match p {
            RawPermission::Name(n) => (n, None),
            RawPermission::Full { name, scope } => (name, scope),
        };
        let permission = Permission::parse(&name).ok_or_else(|| bad(format!("This extension asks for a permission this version of InkAlly does not know (\"{}\").", name.chars().take(40).collect::<String>())))?;
        if !seen.insert(permission) {
            return Err(bad("This extension lists the same permission twice."));
        }
        let scope = match scope.as_deref() {
            None | Some("all") => ScopeKind::All,
            Some("chosen") if matches!(permission, Permission::BookRead | Permission::BookChanges) => ScopeKind::Chosen,
            Some(_) => return Err(bad("This extension asks for a permission scope that is not allowed.")),
        };
        permissions.push(PermissionRequest { permission, scope });
    }
    // `book.changes` only reports on what the extension may read.
    if seen.contains(&Permission::BookChanges) && !seen.contains(&Permission::BookRead) {
        return Err(bad("An extension that asks to be told about changes must also ask to read books."));
    }

    let surfaces = &raw.contributes.surfaces;
    if surfaces.len() > MAX_SURFACES {
        return Err(bad("This extension adds too many panels or pages."));
    }
    if !surfaces.is_empty() && !seen.contains(&Permission::Ui) {
        return Err(bad("An extension that adds a panel or page must ask for the interface permission."));
    }
    let mut ids = HashSet::new();
    for p in surfaces {
        let id_ok = !p.id.is_empty() && p.id.len() <= 32 && p.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        let title_ok = !p.title.trim().is_empty() && p.title.chars().count() <= 40 && !p.title.chars().any(char::is_control);
        if !id_ok || !title_ok || !ICONS.contains(&p.icon.as_str()) || !ids.insert(p.id.clone()) {
            return Err(bad("One of this extension's panels or pages is not valid."));
        }
    }
    validate_settings(&raw.contributes.settings)?;

    Ok(Manifest {
        id: raw.id,
        name,
        version: raw.version,
        description: raw.description,
        author: raw.author,
        api_version: raw.api_version,
        min_app_version: raw.min_app_version,
        entry: raw.entry,
        permissions,
        contributes: raw.contributes,
    })
}

fn validate_settings(fields: &[SettingField]) -> ExtResult<()> {
    let err = |m: &str| bad(format!("One of this extension's settings is not valid: {m}"));
    if fields.len() > MAX_SETTINGS {
        return Err(bad("This extension has too many settings."));
    }
    let plain = |s: &str, max: usize| !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control);
    let mut keys = HashSet::new();
    for f in fields {
        let key_ok = f.key.len() <= 32 && f.key.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && f.key.bytes().all(|b| b.is_ascii_alphanumeric());
        if !key_ok {
            return Err(err("a key must start with a lowercase letter and use only letters and digits"));
        }
        if !keys.insert(f.key.as_str()) {
            return Err(err("two settings share a key"));
        }
        if !plain(&f.label, 60) {
            return Err(err("a label must be 1 to 60 characters"));
        }
        if f.description.as_deref().is_some_and(|d| d.chars().count() > 200 || d.chars().any(char::is_control)) {
            return Err(err("a description is too long"));
        }
        if f.section.as_deref().is_some_and(|s| !plain(s, 40)) {
            return Err(err("a section name must be 1 to 40 characters"));
        }
        match &f.kind {
            FieldKind::String { max_length: Some(m), .. } if *m == 0 || *m > 500 => return Err(err("text length is limited to 1 to 500 characters")),
            FieldKind::Number { min, max, step, default } => {
                let finite = [Some(*default), *min, *max, *step].into_iter().flatten().all(f64::is_finite);
                if !finite || step.is_some_and(|s| s <= 0.0) || matches!((min, max), (Some(a), Some(b)) if a > b) {
                    return Err(err("a number's range is not valid"));
                }
            }
            FieldKind::Integer { min, max, .. } if matches!((min, max), (Some(a), Some(b)) if a > b) => return Err(err("a number's range is not valid")),
            FieldKind::Choice { choices, .. } => {
                let mut vals = HashSet::new();
                if !(2..=20).contains(&choices.len()) || !choices.iter().all(|c| plain(&c.value, 60) && plain(&c.label, 60) && vals.insert(c.value.as_str())) {
                    return Err(err("a choice needs 2 to 20 distinct options with plain names"));
                }
            }
            _ => {}
        }
        // The default must satisfy the field's own constraints.
        f.check(&f.default_value()).map_err(|_| err("a default does not satisfy its own limits"))?;
    }
    Ok(())
}

/// Reverse-DNS: at least two dot-separated segments (so no id can equal the reserved caller `"host"`), each 1..=63 of
/// `[a-z0-9-]` not starting or ending with a hyphen; 3..=80 overall.
pub fn valid_id(id: &str) -> bool {
    if !(3..=80).contains(&id.len()) {
        return false;
    }
    let segs: Vec<&str> = id.split('.').collect();
    segs.len() >= 2
        && segs.iter().all(|s| {
            !s.is_empty() && s.len() <= 63 && !s.starts_with('-') && !s.ends_with('-') && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

/// A relative path inside a package: no empty parts, no `.` or `..`, no drive letters, backslashes, control characters or
/// characters Windows refuses, at most 8 deep and 200 long.
pub fn valid_rel_path(p: &str) -> bool {
    if p.is_empty() || p.len() > 200 || p.starts_with('/') {
        return false;
    }
    let parts: Vec<&str> = p.split('/').collect();
    parts.len() <= 8
        && parts.iter().all(|s| {
            !s.is_empty()
                && *s != "."
                && *s != ".."
                && !s.ends_with('.')
                && !s.ends_with(' ')
                && !s.chars().any(|c| c.is_control() || "<>:\"|?*\\".contains(c))
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Semver {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

pub fn parse_semver(s: &str) -> Option<Semver> {
    let s = s.split('+').next()?; // build metadata is ignored
    let (core, pre) = match s.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (s, None),
    };
    if let Some(p) = pre
        && (p.is_empty() || !p.split('.').all(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')))
    {
        return None;
    }
    let nums: Vec<&str> = core.split('.').collect();
    if nums.len() != 3 {
        return None;
    }
    let n = |x: &str| (!x.is_empty() && x.len() <= 9 && x.bytes().all(|b| b.is_ascii_digit()) && (x == "0" || !x.starts_with('0'))).then(|| x.parse::<u64>().ok()).flatten();
    Some(Semver { major: n(nums[0])?, minor: n(nums[1])?, patch: n(nums[2])?, pre: pre.map(String::from) })
}

pub fn valid_semver(s: &str) -> bool {
    s.len() <= 64 && parse_semver(s).is_some()
}

pub fn compare_semver(a: &str, b: &str) -> Option<Ordering> {
    let (a, b) = (parse_semver(a)?, parse_semver(b)?);
    let core = (a.major, a.minor, a.patch).cmp(&(b.major, b.minor, b.patch));
    Some(core.then_with(|| match (&a.pre, &b.pre) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater, // 1.0.0 is newer than 1.0.0-rc1
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => x.cmp(y),
    }))
}

/// Whether this app can run an extension with these requirements.
pub fn check_runnable(m: &Manifest, app_version: &str) -> ExtResult<()> {
    if !SUPPORTED_API_VERSIONS.contains(&m.api_version) {
        return Err(ExtError::new(ErrorCode::UnsupportedApi, "This extension was made for a different version of InkAlly's extension system. Update InkAlly or the extension."));
    }
    if let Some(min) = &m.min_app_version
        && compare_semver(app_version, min) == Some(Ordering::Less)
    {
        return Err(ExtError::new(ErrorCode::AppTooOld, format!("This extension needs InkAlly {min} or newer. Update InkAlly to use it.")));
    }
    Ok(())
}
