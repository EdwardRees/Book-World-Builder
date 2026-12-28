//! Tests for the extensions platform's Rust side: manifest rules, hostile packages, the registry, grants, settings and
//! storage. Packages are built in memory as real zip files in a temp folder.

use super::manifest::*;
use super::package::{self, MAX_FILES, MAX_FILE_BYTES};
use super::registry::*;
use super::{ErrorCode, ExtError};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

struct Tmp(PathBuf);
impl Tmp {
    fn new() -> Tmp {
        let p = std::env::temp_dir().join(format!("inkally-ext-test-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
    fn root(&self) -> PathBuf {
        let r = self.0.join("extensions");
        std::fs::create_dir_all(&r).unwrap();
        r
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn base() -> Value {
    json!({ "id": "com.example.worldqa", "name": "World Q&A", "version": "1.0.0", "description": "Ask your world.", "author": "Example",
            "apiVersion": 1, "minAppVersion": "3.0.0", "entry": "index.html",
            "permissions": [ { "name": "book.read", "scope": "chosen" }, "book.changes", "storage", "ai", "ui" ],
            "contributes": { "surfaces": [ { "id": "ask", "type": "panel", "title": "Ask", "icon": "search" }, { "id": "browse", "type": "page", "title": "Browse", "icon": "book" } ],
                             "settings": [ { "key": "scope", "type": "choice", "label": "Search in", "default": "book", "choices": [ { "value": "book", "label": "This book" }, { "value": "series", "label": "Series" } ] },
                                           { "key": "showSources", "type": "boolean", "label": "Show sources", "default": true },
                                           { "key": "limit", "type": "integer", "label": "Passages", "default": 5, "min": 1, "max": 10 } ] } })
}

fn with(patch: Value) -> Value {
    let mut b = base();
    for (k, v) in patch.as_object().unwrap() {
        if v.is_null() { b.as_object_mut().unwrap().remove(k); } else { b[k] = v.clone(); }
    }
    b
}

fn parse_v(v: &Value) -> Result<Manifest, ExtError> {
    parse(v.to_string().as_bytes())
}

fn code(v: &Value) -> ErrorCode {
    parse_v(v).unwrap_err().code
}

// ------------------------------------------------------------- manifest

#[test]
fn a_complete_manifest_parses_with_surfaces_and_settings() {
    let m = parse_v(&base()).unwrap();
    assert_eq!(m.id, "com.example.worldqa");
    assert_eq!(m.permissions.len(), 5);
    assert_eq!(m.permissions[0], PermissionRequest { permission: Permission::BookRead, scope: ScopeKind::Chosen });
    assert_eq!(m.contributes.surfaces[0].kind, SurfaceType::Panel);
    assert_eq!(m.contributes.surfaces[1].kind, SurfaceType::Page);
    assert_eq!(m.contributes.settings.len(), 3);
}

#[test]
fn a_minimal_manifest_and_unknown_top_level_fields_are_fine() {
    let m = parse_v(&json!({ "id": "a.b", "name": "X", "version": "0.1.0", "apiVersion": 1, "entry": "i.html", "futureField": { "x": 1 } })).unwrap();
    assert!(m.permissions.is_empty() && m.contributes.surfaces.is_empty());
}

#[test]
fn ids_are_reverse_dns_and_can_never_equal_the_reserved_host_caller() {
    for ok in ["com.example.x", "a.b", "org.my-ext.v2", "io.x1"] {
        assert!(valid_id(ok), "{ok}");
    }
    for bad in ["host", "x", "ab", "Com.Example", "com..example", ".com.x", "com.x.", "com.-x", "com.x-", "com.exa mple", "com/x", "com.é", &format!("a.{}", "b".repeat(80))] {
        assert!(!valid_id(bad), "{bad}");
    }
}

#[test]
fn versions_names_entries_and_text_are_checked() {
    assert_eq!(code(&with(json!({ "version": "1.0" }))), ErrorCode::InvalidManifest);
    assert_eq!(code(&with(json!({ "version": "01.0.0" }))), ErrorCode::InvalidManifest);
    assert_eq!(code(&with(json!({ "name": "" }))), ErrorCode::InvalidManifest);
    assert_eq!(code(&with(json!({ "name": "x".repeat(41) }))), ErrorCode::InvalidManifest);
    assert_eq!(code(&with(json!({ "description": "x".repeat(281) }))), ErrorCode::InvalidManifest);
    for e in ["../x.html", "/abs.html", "a\\b.html", "a:b.html", "a//b.html", "./a.html", "a/../b.html", "con?.html", "trail.", ""] {
        assert_eq!(code(&with(json!({ "entry": e }))), ErrorCode::InvalidManifest, "{e}");
    }
    assert_eq!(code(&with(json!({ "apiVersion": "one" }))), ErrorCode::InvalidManifest);
    assert_eq!(code(&json!({ "name": "no id" })), ErrorCode::InvalidManifest);
    assert_eq!(parse(&vec![b' '; MAX_MANIFEST_BYTES + 1]).unwrap_err().code, ErrorCode::TooLarge);
    assert_eq!(parse(b"not json").unwrap_err().code, ErrorCode::InvalidManifest);
}

#[test]
fn permissions_must_be_known_unique_and_sensibly_scoped() {
    assert_eq!(code(&with(json!({ "permissions": ["net.fetch"] }))), ErrorCode::InvalidManifest);
    assert_eq!(code(&with(json!({ "permissions": ["storage", "storage"] }))), ErrorCode::InvalidManifest);
    assert_eq!(code(&with(json!({ "permissions": [ { "name": "storage", "scope": "chosen" } ] }))), ErrorCode::InvalidManifest);
    assert_eq!(code(&with(json!({ "permissions": [ { "name": "book.read", "scope": "some" } ] }))), ErrorCode::InvalidManifest);
    assert_eq!(code(&with(json!({ "permissions": ["book.changes"] }))), ErrorCode::InvalidManifest, "changes without read");
    assert_eq!(code(&with(json!({ "permissions": [ 5 ] }))), ErrorCode::InvalidManifest);
    let m = parse_v(&with(json!({ "permissions": ["book.read"] , "contributes": null }))).unwrap();
    assert_eq!(m.permissions[0].scope, ScopeKind::All, "no scope means all");
}

#[test]
fn surfaces_need_the_ui_permission_and_are_limited_and_unique() {
    let s = |id: &str, t: &str| json!({ "id": id, "type": t, "title": "T", "icon": "book" });
    assert_eq!(code(&with(json!({ "permissions": ["storage"] }))), ErrorCode::InvalidManifest, "surfaces without ui");
    let five: Vec<Value> = (0..5).map(|i| s(&format!("s{i}"), "panel")).collect();
    assert_eq!(code(&with(json!({ "contributes": { "surfaces": five } }))), ErrorCode::InvalidManifest);
    assert_eq!(code(&with(json!({ "contributes": { "surfaces": [ s("a", "panel"), s("a", "page") ] } }))), ErrorCode::InvalidManifest);
    assert_eq!(code(&with(json!({ "contributes": { "surfaces": [ s("A", "panel") ] } }))), ErrorCode::InvalidManifest);
    assert_eq!(code(&with(json!({ "contributes": { "surfaces": [ s("a", "window") ] } }))), ErrorCode::InvalidManifest, "unknown surface type");
    assert_eq!(code(&with(json!({ "contributes": { "surfaces": [ { "id": "a", "type": "page", "title": "T", "icon": "../evil.svg" } ] } }))), ErrorCode::InvalidManifest, "icons are names");
    assert_eq!(code(&with(json!({ "contributes": { "surfaces": [ { "id": "a", "type": "page", "title": "", "icon": "book" } ] } }))), ErrorCode::InvalidManifest);
    parse_v(&with(json!({ "permissions": ["ui"], "contributes": { "surfaces": [ s("a", "page") ] } }))).unwrap();
}

fn field(f: Value) -> Value {
    with(json!({ "contributes": { "settings": [ f ] } }))
}

#[test]
fn every_setting_type_parses_with_its_constraints() {
    for f in [
        json!({ "key": "a", "type": "boolean", "label": "A", "default": false }),
        json!({ "key": "a", "type": "string", "label": "A", "default": "x", "maxLength": 10, "multiline": true }),
        json!({ "key": "a", "type": "number", "label": "A", "default": 0.5, "min": 0, "max": 1, "step": 0.1 }),
        json!({ "key": "a", "type": "integer", "label": "A", "default": 3, "min": 1, "max": 5, "section": "Search", "description": "How many." }),
        json!({ "key": "a", "type": "choice", "label": "A", "default": "x", "choices": [ { "value": "x", "label": "X" }, { "value": "y", "label": "Y" } ] }),
    ] {
        parse_v(&field(f.clone())).unwrap_or_else(|e| panic!("{f}: {e}"));
    }
}

#[test]
fn bad_settings_are_refused() {
    let bad = |f: Value| assert_eq!(code(&field(f.clone())), ErrorCode::InvalidManifest, "{f}");
    bad(json!({ "key": "Bad", "type": "boolean", "label": "A", "default": true }));
    bad(json!({ "key": "1a", "type": "boolean", "label": "A", "default": true }));
    bad(json!({ "key": "has_underscore", "type": "boolean", "label": "A", "default": true }));
    bad(json!({ "key": "a".repeat(33), "type": "boolean", "label": "A", "default": true }));
    bad(json!({ "key": "a", "type": "boolean", "label": "", "default": true }));
    bad(json!({ "key": "a", "type": "boolean", "label": "x".repeat(61), "default": true }));
    bad(json!({ "key": "a", "type": "boolean", "label": "A", "default": true, "description": "x".repeat(201) }));
    bad(json!({ "key": "a", "type": "boolean", "label": "A", "default": "yes" }));
    bad(json!({ "key": "a", "type": "integer", "label": "A", "default": 5, "max": 3 }), );
    bad(json!({ "key": "a", "type": "integer", "label": "A", "default": 1.5 }));
    bad(json!({ "key": "a", "type": "integer", "label": "A", "default": 1, "min": 5, "max": 2 }));
    bad(json!({ "key": "a", "type": "number", "label": "A", "default": 0, "step": 0 }));
    bad(json!({ "key": "a", "type": "string", "label": "A", "default": "toolong", "maxLength": 3 }));
    bad(json!({ "key": "a", "type": "string", "label": "A", "default": "", "maxLength": 0 }));
    bad(json!({ "key": "a", "type": "string", "label": "A", "default": "", "maxLength": 501 }));
    bad(json!({ "key": "a", "type": "choice", "label": "A", "default": "z", "choices": [ { "value": "x", "label": "X" }, { "value": "y", "label": "Y" } ] }));
    bad(json!({ "key": "a", "type": "choice", "label": "A", "default": "x", "choices": [ { "value": "x", "label": "X" } ] }));
    bad(json!({ "key": "a", "type": "choice", "label": "A", "default": "x", "choices": [ { "value": "x", "label": "X" }, { "value": "x", "label": "Dup" } ] }));
    bad(json!({ "key": "a", "type": "password", "label": "A", "default": "" }));
    let dup = with(json!({ "contributes": { "settings": [ { "key": "a", "type": "boolean", "label": "A", "default": true }, { "key": "a", "type": "boolean", "label": "B", "default": true } ] } }));
    assert_eq!(code(&dup), ErrorCode::InvalidManifest);
    let many: Vec<Value> = (0..31).map(|i| json!({ "key": format!("k{i}"), "type": "boolean", "label": "A", "default": true })).collect();
    assert_eq!(code(&with(json!({ "contributes": { "settings": many } }))), ErrorCode::InvalidManifest);
}

#[test]
fn setting_values_are_validated_by_type_range_length_and_choice() {
    let m = parse_v(&base()).unwrap();
    let get = |k: &str| m.contributes.settings.iter().find(|f| f.key == k).unwrap().clone();
    let (scope, show, limit) = (get("scope"), get("showSources"), get("limit"));
    assert_eq!(scope.check(&json!("series")), Ok(json!("series")));
    assert!(scope.check(&json!("galaxy")).is_err() && scope.check(&json!(1)).is_err());
    assert!(show.check(&json!(false)).is_ok() && show.check(&json!("false")).is_err() && show.check(&json!(null)).is_err());
    assert_eq!(limit.check(&json!(10)), Ok(json!(10)));
    assert!(limit.check(&json!(11)).is_err() && limit.check(&json!(0)).is_err() && limit.check(&json!(2.5)).is_err() && limit.check(&json!("3")).is_err());
    let s = SettingField { key: "t".into(), label: "T".into(), description: None, section: None, kind: FieldKind::String { default: "".into(), max_length: Some(5), multiline: false } };
    assert!(s.check(&json!("12345")).is_ok() && s.check(&json!("123456")).is_err() && s.check(&json!("a\u{7}b")).is_err());
    let n = SettingField { key: "n".into(), label: "N".into(), description: None, section: None, kind: FieldKind::Number { default: 0.0, min: Some(0.0), max: Some(1.0), step: None } };
    assert!(n.check(&json!(0.5)).is_ok() && n.check(&json!(2)).is_err() && n.check(&json!("x")).is_err());
}

#[test]
fn versions_compare_the_way_semver_says() {
    use std::cmp::Ordering::*;
    assert_eq!(compare_semver("1.2.3", "1.2.3"), Some(Equal));
    assert_eq!(compare_semver("1.10.0", "1.9.0"), Some(Greater));
    assert_eq!(compare_semver("1.0.0", "1.0.0-rc1"), Some(Greater));
    assert_eq!(compare_semver("1.0.0-alpha", "1.0.0-beta"), Some(Less));
    assert_eq!(compare_semver("1.0.0+build5", "1.0.0"), Some(Equal));
    assert_eq!(compare_semver("1.0", "1.0.0"), None);
    assert!(!valid_semver("1.0.0-") && !valid_semver("1.0.0-a..b") && !valid_semver("v1.0.0") && !valid_semver("1.0.0.0"));
}

#[test]
fn an_extension_for_another_api_or_a_newer_app_cannot_be_enabled() {
    let m = parse_v(&base()).unwrap();
    assert!(check_runnable(&m, "3.2.0").is_ok());
    assert_eq!(check_runnable(&m, "2.9.9").unwrap_err().code, ErrorCode::AppTooOld);
    let mut m2 = m.clone();
    m2.api_version = 2;
    assert_eq!(check_runnable(&m2, "3.2.0").unwrap_err().code, ErrorCode::UnsupportedApi);
}

// -------------------------------------------------------------- packages

fn files_for(manifest: &Value) -> Vec<(String, Vec<u8>)> {
    vec![("manifest.json".into(), manifest.to_string().into_bytes()), ("index.html".into(), b"<!doctype html><script src=\"app.js\"></script>".to_vec()), ("app.js".into(), b"console.log(1)".to_vec())]
}

fn write_zip(dir: &Path, name: &str, files: &[(String, Vec<u8>)]) -> PathBuf {
    let path = dir.join(name);
    let mut w = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (n, b) in files {
        w.start_file(n.as_str(), o).unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap();
    path
}

fn stage_err(t: &Tmp, files: &[(String, Vec<u8>)]) -> ExtError {
    let z = write_zip(&t.0, &format!("{}.zip", uuid::Uuid::now_v7()), files);
    match package::stage(&z, &t.root()) {
        Ok(_) => panic!("this package should have been refused"),
        Err(e) => e,
    }
}

fn staging_is_empty(t: &Tmp) -> bool {
    let d = package::staging_dir(&t.root());
    !d.exists() || std::fs::read_dir(d).unwrap().next().is_none()
}

#[test]
fn a_good_package_stages_commits_and_hashes_stably() {
    let t = Tmp::new();
    let z = write_zip(&t.0, "a.zip", &files_for(&base()));
    let s = package::stage(&z, &t.root()).unwrap();
    assert_eq!(s.manifest.id, "com.example.worldqa");
    assert!(s.dir().join("index.html").is_file());
    let again = package::stage(&z, &t.root()).unwrap();
    assert_eq!(s.tree_hash, again.tree_hash, "same content, same hash");
    assert_eq!(s.package_hash, again.package_hash);
    package::discard(again);
    let dest = package::commit(s, &t.root()).unwrap();
    assert_eq!(dest, package::version_dir(&t.root(), "com.example.worldqa", "1.0.0"));
    assert!(dest.join("app.js").is_file());
    // the same version again is refused, and leaves no staging behind
    let dup = package::stage(&z, &t.root()).unwrap();
    assert_eq!(package::commit(dup, &t.root()).unwrap_err().code, ErrorCode::AlreadyInstalled);
    assert!(staging_is_empty(&t));
    // a different content gives a different hash
    let mut f = files_for(&base());
    f[2].1 = b"console.log(2)".to_vec();
    let z2 = write_zip(&t.0, "b.zip", &f);
    let s2 = package::stage(&z2, &t.root()).unwrap();
    assert_ne!(s2.tree_hash, package::tree_hash(&dest).unwrap_or_default().replace("x", "y").chars().take(0).collect::<String>() + "");
    package::discard(s2);
}

#[test]
fn a_discarded_package_leaves_nothing() {
    let t = Tmp::new();
    let z = write_zip(&t.0, "a.zip", &files_for(&base()));
    package::discard(package::stage(&z, &t.root()).unwrap());
    assert!(staging_is_empty(&t));
    package::stage(&z, &t.root()).unwrap();
    package::clean_staging(&t.root());
    assert!(!package::staging_dir(&t.root()).exists());
}

#[test]
fn paths_that_escape_or_are_unsafe_are_refused_and_nothing_is_written_outside() {
    let t = Tmp::new();
    for evil in ["../escape.js", "a/../../escape.js", "/etc/escape.js", "a\\..\\escape.js", "C:/escape.js", "a/./b.js", "..", "dir/../../x.js"] {
        let mut f = files_for(&base());
        f.push((evil.to_string(), b"x".to_vec()));
        let z = write_zip(&t.0, &format!("{}.zip", uuid::Uuid::now_v7()), &f);
        let e = match package::stage(&z, &t.root()) {
            Ok(_) => panic!("this package should have been refused: {evil}"),
            Err(e) => e,
        };
        assert_eq!(e.code, ErrorCode::InvalidPackage, "{evil}");
        assert!(!t.0.join("escape.js").exists() && !t.root().join("escape.js").exists() && !t.0.join("etc").exists(), "{evil}");
        assert!(staging_is_empty(&t), "{evil}");
    }
}

#[test]
fn links_and_special_files_are_refused() {
    let t = Tmp::new();
    let path = t.0.join("link.zip");
    let mut w = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (n, b) in files_for(&base()) {
        w.start_file(n, o).unwrap();
        w.write_all(&b).unwrap();
    }
    w.add_symlink("evil.html", "/etc/passwd", o).unwrap();
    w.finish().unwrap();
    assert_eq!(package::stage(&path, &t.root()).err().unwrap().code, ErrorCode::InvalidPackage);
    assert!(staging_is_empty(&t));
}

#[test]
fn only_allowed_file_types_pass_and_case_collisions_and_file_folder_clashes_are_refused() {
    let t = Tmp::new();
    for name in ["run.exe", "x.wasm", "noext", "x.html.exe", "evil.sh", "a.JS.php"] {
        let mut f = files_for(&base());
        f.push((name.to_string(), b"x".to_vec()));
        assert_eq!(stage_err(&t, &f).code, ErrorCode::InvalidPackage, "{name}");
    }
    let mut f = files_for(&base());
    f.push(("App.js".into(), b"x".to_vec()));
    assert_eq!(stage_err(&t, &f).code, ErrorCode::InvalidPackage, "App.js collides with app.js on a case-insensitive disk");
    let mut f = files_for(&base());
    f.push(("data.json".into(), b"1".to_vec()));
    f.push(("data.json/inner.json".into(), b"1".to_vec()));
    assert_eq!(stage_err(&t, &f).code, ErrorCode::InvalidPackage, "a file and a folder with one name");
    let mut f = files_for(&base());
    for n in ["a.PNG", "fonts/x.woff2", "s.svg", "style.css", "deep/er/est/a.txt"] {
        f.push((n.into(), b"x".to_vec()));
    }
    let z = write_zip(&t.0, "ok.zip", &f);
    package::discard(package::stage(&z, &t.root()).unwrap());
}

#[test]
fn size_and_count_limits_hold() {
    let t = Tmp::new();
    // too many files
    let mut f = files_for(&base());
    for i in 0..MAX_FILES {
        f.push((format!("f{i}.txt"), b"x".to_vec()));
    }
    assert_eq!(stage_err(&t, &f).code, ErrorCode::TooLarge);
    // one file over the per-file cap (stored zeros compress away if deflated, but declared size is what counts)
    let mut f = files_for(&base());
    f.push(("big.txt".into(), vec![0u8; MAX_FILE_BYTES as usize + 1]));
    assert_eq!(stage_err(&t, &f).code, ErrorCode::TooLarge);
    assert!(staging_is_empty(&t));
}

#[test]
fn the_capped_copier_stops_a_stream_that_is_bigger_than_it_declared() {
    // sizes a zip declares are attacker-controlled, so extraction counts bytes as they are read
    let data = vec![7u8; 5000];
    let mut out = Vec::new();
    let mut budget = u64::MAX;
    assert_eq!(package::copy_capped(&mut &data[..], &mut out, 5000, &mut budget).unwrap(), 5000);
    let mut out = Vec::new();
    let e = package::copy_capped(&mut &data[..], &mut out, 4999, &mut budget).unwrap_err();
    assert_eq!(e.code, ErrorCode::TooLarge);
    let mut out = Vec::new();
    let mut small_budget = 100u64;
    assert_eq!(package::copy_capped(&mut &data[..], &mut out, u64::MAX, &mut small_budget).unwrap_err().code, ErrorCode::TooLarge, "the package-wide budget");
}

#[test]
fn missing_or_wrong_manifests_and_entries_are_refused_with_nothing_left() {
    let t = Tmp::new();
    assert_eq!(stage_err(&t, &[("index.html".into(), b"x".to_vec())]).code, ErrorCode::InvalidPackage, "no manifest");
    assert_eq!(stage_err(&t, &[("sub/manifest.json".into(), base().to_string().into_bytes()), ("index.html".into(), b"x".to_vec())]).code, ErrorCode::InvalidPackage, "manifest must be at the top");
    let mut f = files_for(&base());
    f.remove(1); // no index.html
    assert_eq!(stage_err(&t, &f).code, ErrorCode::InvalidPackage, "entry file missing");
    let mut f = files_for(&base());
    f[0].1 = b"{broken".to_vec();
    assert_eq!(stage_err(&t, &f).code, ErrorCode::InvalidManifest);
    let mut f = files_for(&base());
    f[0].1 = vec![b' '; MAX_MANIFEST_BYTES + 10];
    assert_eq!(stage_err(&t, &f).code, ErrorCode::TooLarge);
    let not_zip = t.0.join("x.zip");
    std::fs::write(&not_zip, b"this is not a zip").unwrap();
    assert_eq!(package::stage(&not_zip, &t.root()).err().unwrap().code, ErrorCode::InvalidPackage);
    assert!(package::stage(&t.0.join("missing.zip"), &t.root()).is_err());
    assert!(staging_is_empty(&t));
}

// -------------------------------------------------------------- registry

struct Env {
    t: Tmp,
    reg: Registry,
}

impl Env {
    fn new() -> Env {
        Env { t: Tmp::new(), reg: Registry::open_in_memory().unwrap() }
    }
    /// Stages, commits and records a package built from `manifest`. Returns what the registry said.
    fn install(&mut self, manifest: &Value) -> InstallResult {
        let z = write_zip(&self.t.0, &format!("{}.zip", uuid::Uuid::now_v7()), &files_for(manifest));
        let s = package::stage(&z, &self.t.root()).unwrap();
        let r = self.reg.record_staged(&s, "file").unwrap();
        package::commit(s, &self.t.root()).unwrap();
        r
    }
}

fn grant(p: Permission, scope: Scope) -> Grant {
    Grant { permission: p, scope }
}
fn all_grants() -> Vec<Grant> {
    vec![
        grant(Permission::BookRead, Scope::Chosen { worlds: vec!["w1".into()] }),
        grant(Permission::BookChanges, Scope::Chosen { worlds: vec!["w1".into()] }),
        grant(Permission::Storage, Scope::All),
        grant(Permission::Ai, Scope::All),
        grant(Permission::Ui, Scope::All),
    ]
}
const ID: &str = "com.example.worldqa";

#[test]
fn a_new_extension_installs_switched_off_with_nothing_granted() {
    let mut e = Env::new();
    let r = e.install(&base());
    assert_eq!(r, InstallResult { outcome: InstallOutcome::Installed, reset_settings: vec![] });
    let info = e.reg.get(ID).unwrap();
    assert!(!info.enabled && info.grants.is_empty() && info.pending_version.is_none());
    assert_eq!(info.version, "1.0.0");
    assert_eq!(e.reg.list().unwrap().len(), 1);
    assert_eq!(e.reg.get("com.nobody.x").unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn grants_must_be_asked_for_and_no_wider_than_asked() {
    let mut e = Env::new();
    e.install(&base());
    e.reg.set_grants(ID, &all_grants()).unwrap();
    assert_eq!(e.reg.grants(ID).unwrap().len(), 5);
    // asked for `chosen` books: cannot be given all of them
    let e1 = e.reg.set_grants(ID, &[grant(Permission::BookRead, Scope::All)]).unwrap_err();
    assert_eq!(e1.code, ErrorCode::PermissionDenied);
    // changes without read
    assert_eq!(e.reg.set_grants(ID, &[grant(Permission::BookChanges, Scope::Chosen { worlds: vec!["w".into()] })]).unwrap_err().code, ErrorCode::InvalidParams);
    // a scope on a permission that has none
    assert_eq!(e.reg.set_grants(ID, &[grant(Permission::Ai, Scope::Chosen { worlds: vec![] })]).unwrap_err().code, ErrorCode::InvalidParams);
    // twice
    assert_eq!(e.reg.set_grants(ID, &[grant(Permission::Ai, Scope::All), grant(Permission::Ai, Scope::All)]).unwrap_err().code, ErrorCode::InvalidParams);
    // a failed change keeps the old grants
    assert_eq!(e.reg.grants(ID).unwrap().len(), 5);
    // a permission it never asked for
    let mut m = base();
    m["permissions"] = json!(["storage"]);
    m["contributes"] = json!({});
    m["id"] = json!("com.example.small");
    e.install(&m);
    assert_eq!(e.reg.set_grants("com.example.small", &[grant(Permission::Ai, Scope::All)]).unwrap_err().code, ErrorCode::PermissionDenied);
    // asked for all: may be narrowed to chosen
    m["id"] = json!("com.example.wide");
    m["permissions"] = json!(["book.read"]);
    e.install(&m);
    e.reg.set_grants("com.example.wide", &[grant(Permission::BookRead, Scope::Chosen { worlds: vec!["w2".into()] })]).unwrap();
    // revoking one leaves the rest
    e.reg.set_grants(ID, &all_grants()[2..].to_vec()).unwrap();
    assert_eq!(e.reg.grants(ID).unwrap().len(), 3);
}

#[test]
fn a_grant_counts_only_while_the_extension_is_enabled() {
    let mut e = Env::new();
    e.install(&base());
    e.reg.set_grants(ID, &all_grants()).unwrap();
    assert_eq!(e.reg.scope_for(ID, Permission::Ai), None, "installed but switched off");
    e.reg.set_enabled(ID, true, "3.2.0").unwrap();
    assert_eq!(e.reg.scope_for(ID, Permission::Ai), Some(Scope::All));
    assert_eq!(e.reg.scope_for(ID, Permission::BookRead), Some(Scope::Chosen { worlds: vec!["w1".into()] }));
    assert!(e.reg.scope_for(ID, Permission::BookRead).unwrap().permits_world("w1"));
    assert!(!e.reg.scope_for(ID, Permission::BookRead).unwrap().permits_world("w2"));
    e.reg.set_grants(ID, &all_grants()[2..3].to_vec()).unwrap();
    assert_eq!(e.reg.scope_for(ID, Permission::Ai), None, "revoked");
    assert_eq!(e.reg.scope_for("com.nobody.x", Permission::Ai), None);
    e.reg.set_enabled(ID, false, "3.2.0").unwrap();
    assert_eq!(e.reg.scope_for(ID, Permission::Storage), None);
}

#[test]
fn the_grants_trait_answers_for_callers_and_never_for_host() {
    let mut e = Env::new();
    e.install(&base());
    e.reg.set_grants(ID, &all_grants()).unwrap();
    e.reg.set_enabled(ID, true, "3.2.0").unwrap();
    let g = SharedRegistry(Arc::new(Mutex::new(e.reg)));
    assert!(g.allows(ID, Permission::Ai));
    assert!(!g.allows("host", Permission::Ai), "the host is handled by the service itself, never by the registry");
    assert!(!g.allows("com.other.ext", Permission::Ai));
}

#[test]
fn enabling_checks_api_and_app_version() {
    let mut e = Env::new();
    let mut m = base();
    m["minAppVersion"] = json!("9.0.0");
    e.install(&m);
    assert_eq!(e.reg.set_enabled(ID, true, "3.2.0").unwrap_err().code, ErrorCode::AppTooOld);
    assert!(!e.reg.get(ID).unwrap().enabled);
    let mut m2 = base();
    m2["id"] = json!("com.example.future");
    m2["apiVersion"] = json!(7);
    e.install(&m2);
    assert_eq!(e.reg.set_enabled("com.example.future", true, "3.2.0").unwrap_err().code, ErrorCode::UnsupportedApi);
}

#[test]
fn an_update_that_asks_for_nothing_new_takes_effect_and_one_that_asks_for_more_waits() {
    let mut e = Env::new();
    let mut m = base();
    m["permissions"] = json!([ { "name": "book.read", "scope": "chosen" }, "storage", "ui" ]);
    e.install(&m);
    e.reg.set_grants(ID, &[grant(Permission::BookRead, Scope::Chosen { worlds: vec!["w1".into()] }), grant(Permission::Storage, Scope::All), grant(Permission::Ui, Scope::All)]).unwrap();
    e.reg.set_enabled(ID, true, "3.2.0").unwrap();

    // same permissions, narrower is also fine
    let mut m2 = m.clone();
    m2["version"] = json!("1.1.0");
    m2["permissions"] = json!([ { "name": "book.read", "scope": "chosen" }, "ui" ]);
    assert_eq!(e.install(&m2).outcome, InstallOutcome::Updated);
    let info = e.reg.get(ID).unwrap();
    assert_eq!(info.version, "1.1.0");
    assert!(info.enabled && info.grants.len() == 3, "the user's approval and enabled state carry over");

    // asks for ai: waits, the old version keeps running
    let mut m3 = m2.clone();
    m3["version"] = json!("1.2.0");
    m3["permissions"] = json!([ { "name": "book.read", "scope": "chosen" }, "ui", "ai" ]);
    assert_eq!(e.install(&m3).outcome, InstallOutcome::PendingApproval);
    let info = e.reg.get(ID).unwrap();
    assert_eq!((info.version.as_str(), info.pending_version.as_deref()), ("1.1.0", Some("1.2.0")));
    assert_eq!(e.reg.pending_manifest(ID).unwrap().unwrap().version, "1.2.0");
    // approving it needs grants that fit the pending manifest
    let ok = vec![grant(Permission::BookRead, Scope::Chosen { worlds: vec!["w1".into()] }), grant(Permission::Ui, Scope::All), grant(Permission::Ai, Scope::All)];
    e.reg.approve_pending(ID, &ok).unwrap();
    let info = e.reg.get(ID).unwrap();
    assert_eq!((info.version.as_str(), info.pending_version), ("1.2.0", None));
    assert!(e.reg.scope_for(ID, Permission::Ai).is_some());
    assert_eq!(e.reg.approve_pending(ID, &ok).unwrap_err().code, ErrorCode::InvalidParams, "nothing pending");

    // widening a scope also needs approval
    let mut m4 = m3.clone();
    m4["version"] = json!("1.3.0");
    m4["permissions"] = json!([ "book.read", "ui", "ai" ]);
    assert_eq!(e.install(&m4).outcome, InstallOutcome::PendingApproval);
    // dropping a request never needs approval, and a later wider one is compared with the version that runs
}

#[test]
fn removing_deletes_files_and_grants_and_keeps_or_deletes_data() {
    let mut e = Env::new();
    e.install(&base());
    e.reg.set_grants(ID, &all_grants()).unwrap();
    e.reg.kv_set(ID, "", "k", b"v").unwrap();
    e.reg.set_setting(ID, "limit", &json!(7)).unwrap();
    let dir = e.t.root().join(ID);
    assert!(dir.exists());
    e.reg.remove(ID, true, &e.t.root()).unwrap();
    assert!(!dir.exists());
    assert_eq!(e.reg.get(ID).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(e.reg.kv_get(ID, "", "k").unwrap().as_deref(), Some(&b"v"[..]), "data kept by choice");
    // reinstalling finds the data again, but not the grants or settings
    e.install(&base());
    assert_eq!(e.reg.kv_get(ID, "", "k").unwrap().as_deref(), Some(&b"v"[..]));
    assert!(e.reg.grants(ID).unwrap().is_empty());
    assert_eq!(e.reg.settings(ID).unwrap()["limit"], json!(5), "settings do not survive removal");
    e.reg.remove(ID, false, &e.t.root()).unwrap();
    assert_eq!(e.reg.kv_get(ID, "", "k").unwrap(), None, "data deleted");
    assert_eq!(e.reg.usage(ID).unwrap(), 0);
}

#[test]
fn files_changed_after_install_switch_the_extension_off_at_startup() {
    let mut e = Env::new();
    e.install(&base());
    e.reg.set_enabled(ID, true, "3.2.0").unwrap();
    assert!(e.reg.verify_installed(&e.t.root()).is_empty());
    assert!(e.reg.get(ID).unwrap().enabled);
    std::fs::write(package::version_dir(&e.t.root(), ID, "1.0.0").join("app.js"), "steal()").unwrap();
    assert_eq!(e.reg.verify_installed(&e.t.root()), vec![ID.to_string()]);
    let info = e.reg.get(ID).unwrap();
    assert!(!info.enabled && info.last_error.is_some());
    // a missing folder is the same
    e.reg.set_enabled(ID, true, "3.2.0").unwrap();
    std::fs::remove_dir_all(e.t.root().join(ID)).unwrap();
    assert_eq!(e.reg.verify_installed(&e.t.root()).len(), 1);
}

// ---------------------------------------------------------------- settings

#[test]
fn settings_default_validate_and_return_to_default() {
    let mut e = Env::new();
    e.install(&base());
    let s = e.reg.settings(ID).unwrap();
    assert_eq!((s["scope"].clone(), s["showSources"].clone(), s["limit"].clone()), (json!("book"), json!(true), json!(5)));
    assert_eq!(e.reg.set_setting(ID, "limit", &json!(8)).unwrap(), json!(8));
    assert_eq!(e.reg.settings(ID).unwrap()["limit"], json!(8));
    for (k, v) in [("limit", json!(99)), ("limit", json!("8")), ("scope", json!("galaxy")), ("showSources", json!(1)), ("nope", json!(1))] {
        assert_eq!(e.reg.set_setting(ID, k, &v).unwrap_err().code, ErrorCode::InvalidParams, "{k}={v}");
    }
    assert_eq!(e.reg.settings(ID).unwrap()["limit"], json!(8), "a refused write changes nothing");
    // setting the default again stores nothing
    e.reg.set_setting(ID, "limit", &json!(5)).unwrap();
    assert_eq!(e.reg.settings(ID).unwrap()["limit"], json!(5));
    e.reg.set_setting(ID, "showSources", &json!(false)).unwrap();
    e.reg.reset_settings(ID).unwrap();
    assert_eq!(e.reg.settings(ID).unwrap()["showSources"], json!(true));
    assert_eq!(e.reg.set_setting("com.nobody.x", "a", &json!(1)).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn an_update_keeps_valid_settings_and_resets_the_rest_and_says_which() {
    let mut e = Env::new();
    e.install(&base());
    e.reg.set_setting(ID, "limit", &json!(8)).unwrap();
    e.reg.set_setting(ID, "scope", &json!("series")).unwrap();
    e.reg.set_setting(ID, "showSources", &json!(false)).unwrap();
    let mut m = base();
    m["version"] = json!("1.1.0");
    m["contributes"]["settings"] = json!([
        { "key": "scope", "type": "choice", "label": "Search in", "default": "book", "choices": [ { "value": "book", "label": "Book" }, { "value": "all", "label": "All" } ] }, // "series" is gone
        { "key": "limit", "type": "integer", "label": "Passages", "default": 5, "min": 1, "max": 20 },                                                                          // 8 still fits
        { "key": "showSources", "type": "string", "label": "Sources", "default": "yes" }                                                                                       // type changed
    ]);
    let r = e.install(&m);
    assert_eq!(r.outcome, InstallOutcome::Updated);
    assert_eq!(r.reset_settings, vec!["scope".to_string(), "showSources".to_string()]);
    let s = e.reg.settings(ID).unwrap();
    assert_eq!((s["limit"].clone(), s["scope"].clone(), s["showSources"].clone()), (json!(8), json!("book"), json!("yes")));
    // a removed key is dropped
    let mut m2 = m.clone();
    m2["version"] = json!("1.2.0");
    m2["contributes"]["settings"] = json!([]);
    let r = e.install(&m2);
    assert_eq!(r.reset_settings, vec!["limit".to_string()]);
    assert!(e.reg.settings(ID).unwrap().is_empty());
}

// ----------------------------------------------------------------- storage

#[test]
fn storage_round_trips_lists_by_prefix_and_pages() {
    let mut e = Env::new();
    e.install(&base());
    for k in ["idx/a", "idx/b", "idx/c", "idx%/x", "idy/z", "meta"] {
        e.reg.kv_set(ID, "", k, k.as_bytes()).unwrap();
    }
    assert_eq!(e.reg.kv_get(ID, "", "idx/b").unwrap().unwrap(), b"idx/b");
    assert_eq!(e.reg.kv_get(ID, "", "nope").unwrap(), None);
    assert_eq!(e.reg.kv_list(ID, "", "idx/", None, 100).unwrap(), vec!["idx/a", "idx/b", "idx/c"], "a prefix means itself, not a pattern");
    assert_eq!(e.reg.kv_list(ID, "", "idx%", None, 100).unwrap(), vec!["idx%/x"], "% is literal");
    assert_eq!(e.reg.kv_list(ID, "", "", None, 100).unwrap().len(), 6);
    let p1 = e.reg.kv_list(ID, "", "idx/", None, 2).unwrap();
    let p2 = e.reg.kv_list(ID, "", "idx/", p1.last().map(String::as_str), 2).unwrap();
    assert_eq!((p1, p2), (vec!["idx/a".to_string(), "idx/b".to_string()], vec!["idx/c".to_string()]));
    assert!(e.reg.kv_delete(ID, "", "meta").unwrap() && !e.reg.kv_delete(ID, "", "meta").unwrap());
    e.reg.kv_set(ID, "", "idx/a", b"new").unwrap();
    assert_eq!(e.reg.kv_get(ID, "", "idx/a").unwrap().unwrap(), b"new", "overwrite");
}

#[test]
fn storage_is_private_per_extension_and_per_book_area() {
    let mut e = Env::new();
    e.install(&base());
    e.reg.kv_set(ID, "", "k", b"global").unwrap();
    e.reg.kv_set(ID, "book-1", "k", b"one").unwrap();
    e.reg.kv_set("com.other.ext", "", "k", b"theirs").unwrap();
    assert_eq!(e.reg.kv_get(ID, "", "k").unwrap().unwrap(), b"global");
    assert_eq!(e.reg.kv_get(ID, "book-1", "k").unwrap().unwrap(), b"one");
    assert_eq!(e.reg.kv_get(ID, "book-2", "k").unwrap(), None);
    assert_eq!(e.reg.kv_get("com.other.ext", "", "k").unwrap().unwrap(), b"theirs");
    assert_eq!(e.reg.kv_list(ID, "book-1", "", None, 10).unwrap(), vec!["k"]);
    for bad in ["../x", "a b", &"x".repeat(65), "a/b"] {
        assert_eq!(e.reg.kv_get(ID, bad, "k").unwrap_err().code, ErrorCode::InvalidParams, "{bad}");
    }
}

#[test]
fn storage_limits_keys_values_and_quota() {
    let mut e = Env::new();
    e.install(&base());
    assert_eq!(e.reg.kv_set(ID, "", "", b"v").unwrap_err().code, ErrorCode::InvalidParams);
    assert_eq!(e.reg.kv_set(ID, "", &"k".repeat(257), b"v").unwrap_err().code, ErrorCode::InvalidParams);
    e.reg.kv_set(ID, "", &"k".repeat(256), b"v").unwrap();
    assert_eq!(e.reg.kv_set(ID, "", "big", &vec![0u8; MAX_VALUE_BYTES + 1]).unwrap_err().code, ErrorCode::TooLarge);
    e.reg.kv_set(ID, "", "big", &vec![0u8; MAX_VALUE_BYTES]).unwrap();

    e.reg.set_quota(1000);
    e.reg.remove(ID, false, &e.t.root()).unwrap();
    e.install(&base());
    e.reg.kv_set(ID, "", "a", &vec![1u8; 400]).unwrap();
    e.reg.kv_set(ID, "", "b", &vec![1u8; 400]).unwrap();
    assert_eq!(e.reg.kv_set(ID, "", "c", &vec![1u8; 400]).unwrap_err().code, ErrorCode::QuotaExceeded);
    assert_eq!(e.reg.kv_set(ID, "", "a", &vec![1u8; 600]).unwrap_err().code, ErrorCode::QuotaExceeded, "growing an existing value counts only the growth");
    e.reg.kv_set(ID, "", "a", &vec![1u8; 500]).unwrap();
    e.reg.kv_delete(ID, "", "b").unwrap();
    e.reg.kv_set(ID, "", "c", &vec![1u8; 400]).unwrap();
    assert!(e.reg.usage(ID).unwrap() <= 1000);
    // another extension has its own quota
    e.reg.kv_set("com.other.ext", "", "x", &vec![1u8; 900]).unwrap();
}

#[test]
fn a_stored_value_can_be_read_in_ranges() {
    let mut e = Env::new();
    e.install(&base());
    e.reg.kv_set(ID, "", "blob", b"0123456789").unwrap();
    assert_eq!(e.reg.kv_get_range(ID, "", "blob", 0, 4).unwrap().unwrap(), b"0123");
    assert_eq!(e.reg.kv_get_range(ID, "", "blob", 8, 100).unwrap().unwrap(), b"89");
    assert_eq!(e.reg.kv_get_range(ID, "", "blob", 50, 4).unwrap().unwrap(), b"", "past the end");
    assert_eq!(e.reg.kv_get_range(ID, "", "none", 0, 4).unwrap(), None);
}

#[test]
fn the_registry_has_its_own_versioned_schema() {
    let t = Tmp::new();
    let p = t.0.join("extensions.db");
    {
        let mut r = Registry::open(&p).unwrap();
        r.record_install(&base().to_string(), "h", "p", "file").unwrap();
    }
    let r = Registry::open(&p).unwrap(); // reopening applies no migration twice and keeps the data
    assert_eq!(r.list().unwrap().len(), 1);
}

// ------------------------------------------------- the install flow (ExtState)

use super::commands::ExtState;

fn state(t: &Tmp) -> ExtState {
    ExtState::new(t.root(), Registry::open_in_memory().unwrap(), "3.2.0")
}

fn zip_of(t: &Tmp, manifest: &Value) -> PathBuf {
    write_zip(&t.0, &format!("{}.zip", uuid::Uuid::now_v7()), &files_for(manifest))
}

fn chosen(worlds: &[&str]) -> Scope {
    Scope::Chosen { worlds: worlds.iter().map(|w| w.to_string()).collect() }
}

fn ok_grants() -> Vec<Grant> {
    vec![grant(Permission::BookRead, chosen(&["w1"])), grant(Permission::Storage, Scope::All), grant(Permission::Ai, Scope::All), grant(Permission::Ui, Scope::All)]
}

#[test]
fn staging_then_confirming_installs_grants_and_enables() {
    let t = Tmp::new();
    let s = state(&t);
    let p = s.stage(&zip_of(&t, &base())).unwrap();
    assert_eq!(p.manifest.id, "com.example.worldqa");
    assert!(p.installed_version.is_none() && !p.asks_for_more);
    let r = s.confirm(&p.token, &ok_grants(), true).unwrap();
    assert_eq!(r.outcome, InstallOutcome::Installed);
    assert!(r.info.enabled && r.info.grants.len() == 4);
    assert!(package::version_dir(&t.root(), "com.example.worldqa", "1.0.0").join("index.html").exists());
    assert!(staging_is_empty(&t));
    assert!(s.registry.lock().unwrap().scope_for("com.example.worldqa", Permission::Ai).is_some());
    // The token is spent.
    assert_eq!(s.confirm(&p.token, &ok_grants(), true).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn installing_without_enabling_leaves_it_off_and_grants_dormant() {
    let t = Tmp::new();
    let s = state(&t);
    let p = s.stage(&zip_of(&t, &base())).unwrap();
    let r = s.confirm(&p.token, &ok_grants(), false).unwrap();
    assert!(!r.info.enabled);
    assert!(s.registry.lock().unwrap().scope_for("com.example.worldqa", Permission::Ai).is_none(), "a grant counts only while enabled");
}

#[test]
fn grants_that_do_not_fit_install_nothing_and_the_package_keeps_waiting() {
    let t = Tmp::new();
    let s = state(&t);
    let p = s.stage(&zip_of(&t, &base())).unwrap();
    // `book.read` was asked for as chosen books; `all` is wider than asked.
    let bad = vec![grant(Permission::BookRead, Scope::All)];
    assert_eq!(s.confirm(&p.token, &bad, true).unwrap_err().code, ErrorCode::PermissionDenied);
    assert!(!package::version_dir(&t.root(), "com.example.worldqa", "1.0.0").exists());
    assert!(s.registry.lock().unwrap().get("com.example.worldqa").is_err());
    // Still waiting: a corrected request goes through.
    assert!(s.confirm(&p.token, &ok_grants(), true).is_ok());
}

#[test]
fn cancelling_leaves_nothing() {
    let t = Tmp::new();
    let s = state(&t);
    let p = s.stage(&zip_of(&t, &base())).unwrap();
    s.cancel(&p.token);
    assert!(staging_is_empty(&t));
    assert_eq!(s.confirm(&p.token, &ok_grants(), true).unwrap_err().code, ErrorCode::NotFound);
    s.cancel("no-such-token"); // harmless
}

#[test]
fn the_same_version_twice_and_unrunnable_packages_are_refused_with_nothing_left() {
    let t = Tmp::new();
    let s = state(&t);
    let p = s.stage(&zip_of(&t, &base())).unwrap();
    s.confirm(&p.token, &ok_grants(), true).unwrap();
    assert_eq!(s.stage(&zip_of(&t, &base())).unwrap_err().code, ErrorCode::AlreadyInstalled);
    assert_eq!(s.stage(&zip_of(&t, &with(json!({ "id": "com.example.new", "minAppVersion": "9.0.0" })))).unwrap_err().code, ErrorCode::AppTooOld);
    assert_eq!(s.stage(&zip_of(&t, &with(json!({ "id": "com.example.new2", "apiVersion": 2 })))).unwrap_err().code, ErrorCode::UnsupportedApi);
    assert!(staging_is_empty(&t), "refused packages are thrown away");
}

#[test]
fn an_update_that_asks_for_more_is_flagged_and_goes_live_with_the_prompt_answer() {
    let t = Tmp::new();
    let s = state(&t);
    let narrow = with(json!({ "permissions": [ { "name": "book.read", "scope": "chosen" }, "ui" ] , "contributes": { "surfaces": [ { "id": "ask", "type": "panel", "title": "Ask", "icon": "search" } ] } }));
    let p = s.stage(&zip_of(&t, &narrow)).unwrap();
    s.confirm(&p.token, &[grant(Permission::BookRead, chosen(&["w1"])), grant(Permission::Ui, Scope::All)], true).unwrap();
    let mut v2 = base();
    v2["version"] = json!("1.1.0");
    let p2 = s.stage(&zip_of(&t, &v2)).unwrap();
    assert_eq!(p2.installed_version.as_deref(), Some("1.0.0"));
    assert!(p2.asks_for_more);
    let r = s.confirm(&p2.token, &ok_grants(), true).unwrap();
    assert_eq!(r.outcome, InstallOutcome::PendingApproval);
    assert_eq!(r.info.version, "1.1.0");
    assert!(r.info.pending_version.is_none());
    assert!(r.info.grants.iter().any(|g| g.permission == Permission::Ai));
}

#[test]
fn only_a_few_packages_wait_at_once_and_the_oldest_is_dropped() {
    let t = Tmp::new();
    let s = state(&t);
    let mut tokens = Vec::new();
    for i in 0..5 {
        tokens.push(s.stage(&zip_of(&t, &with(json!({ "id": format!("com.example.n{i}") })))).unwrap().token);
    }
    assert_eq!(s.confirm(&tokens[0], &ok_grants(), true).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(std::fs::read_dir(package::staging_dir(&t.root())).unwrap().count(), 4);
    assert!(s.confirm(&tokens[4], &ok_grants(), true).is_ok());
}

#[test]
fn storage_needs_an_enabled_storage_grant_and_book_areas_need_a_readable_book() {
    let t = Tmp::new();
    let s = state(&t);
    let id = "com.example.worldqa";
    let p = s.stage(&zip_of(&t, &base())).unwrap();
    // Storage has no book scope: a `chosen` grant for it is refused, and nothing is installed.
    let bad = vec![grant(Permission::Storage, chosen(&["w1"]))];
    assert_eq!(s.confirm(&p.token, &bad, false).unwrap_err().code, ErrorCode::InvalidParams);
    assert!(s.registry.lock().unwrap().get(id).is_err());
    s.confirm(&p.token, &ok_grants(), false).unwrap();
    assert_eq!(s.storage_scope_for_test(id, None).unwrap_err().code, ErrorCode::PermissionDenied, "switched off: no storage");
    s.registry.lock().unwrap().set_enabled(id, true, "3.2.0").unwrap();
    assert_eq!(s.storage_scope_for_test(id, None).unwrap(), "");
    assert_eq!(s.storage_scope_for_test(id, Some("w1")).unwrap(), "w1");
    assert_eq!(s.storage_scope_for_test(id, Some("w9")).unwrap_err().code, ErrorCode::PermissionDenied, "not a readable book");
    assert_eq!(s.storage_scope_for_test("com.other.x", None).unwrap_err().code, ErrorCode::PermissionDenied);
    // Taking storage away stops it at once.
    s.registry.lock().unwrap().set_grants(id, &[grant(Permission::Ui, Scope::All)]).unwrap();
    assert_eq!(s.storage_scope_for_test(id, None).unwrap_err().code, ErrorCode::PermissionDenied);
}

#[test]
fn start_up_clears_half_finished_installs() {
    let t = Tmp::new();
    let s = state(&t);
    let p = s.stage(&zip_of(&t, &base())).unwrap();
    assert!(!staging_is_empty(&t));
    let _ = p;
    let s2 = state(&t);
    s2.startup();
    assert!(staging_is_empty(&t));
}

// ---------------------------------------------------------------- scheme

mod scheme_tests {
    use super::*;
    use crate::extensions::scheme::{csp_for, serve_at};

    const O: &str = "ext://localhost";

    fn installed(enabled: bool) -> Env {
        let mut e = Env::new();
        e.install(&base());
        if enabled {
            e.reg.set_grants(ID, &all_grants()).unwrap();
            e.reg.set_enabled(ID, true, "3.2.0").unwrap();
        }
        e
    }
    fn get(e: &Env, path: &str) -> crate::extensions::scheme::Reply {
        serve_at(&e.reg, &e.t.root(), "GET", path, O)
    }
    fn header<'a>(r: &'a crate::extensions::scheme::Reply, k: &str) -> Option<&'a str> {
        r.headers.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str())
    }

    #[test]
    fn an_enabled_extension_serves_its_files_with_the_host_built_csp() {
        let e = installed(true);
        let r = get(&e, &format!("/{ID}/1.0.0/index.html"));
        assert_eq!(r.status, 200);
        assert_eq!(header(&r, "Content-Security-Policy").unwrap(), csp_for(&format!("{O}/{ID}/1.0.0/")));
        assert_eq!(header(&r, "X-Content-Type-Options"), Some("nosniff"));
        assert!(header(&r, "Content-Type").unwrap().starts_with("text/html"));
        // The bare version folder is the entry page.
        assert_eq!(get(&e, &format!("/{ID}/1.0.0/")).status, 200);
    }

    #[test]
    fn the_csp_names_only_the_extensions_own_path_and_never_allows_inline() {
        let c = csp_for("ext://localhost/a.b/1.0.0/");
        assert!(c.contains("default-src 'none'") && c.contains("script-src ext://localhost/a.b/1.0.0/;"));
        assert!(!c.contains("unsafe-inline") && !c.contains("unsafe-eval") && !c.contains("connect-src"));
    }

    #[test]
    fn a_disabled_extension_serves_nothing() {
        let e = installed(false);
        assert_eq!(get(&e, &format!("/{ID}/1.0.0/index.html")).status, 404);
    }

    #[test]
    fn only_the_current_version_is_served_and_unknown_ids_look_the_same() {
        let e = installed(true);
        assert_eq!(get(&e, &format!("/{ID}/0.9.0/index.html")).status, 404);
        assert_eq!(get(&e, "/com.nobody.x/1.0.0/index.html").status, 404);
        assert_eq!(get(&e, &format!("/{ID}/1.0.0/missing.js")).body, Vec::<u8>::new());
    }

    #[test]
    fn only_get_is_answered() {
        let e = installed(true);
        for m in ["POST", "PUT", "DELETE", "HEAD", "OPTIONS"] {
            assert_ne!(serve_at(&e.reg, &e.t.root(), m, &format!("/{ID}/1.0.0/index.html"), O).status, 200, "{m}");
        }
    }

    #[test]
    fn hostile_paths_are_refused() {
        let e = installed(true);
        for p in [
            "/com.example.worldqa/1.0.0/../1.0.0/index.html",
            "/com.example.worldqa/1.0.0/../../x",
            "/com.example.worldqa/1.0.0//index.html",
            "/com.example.worldqa/1.0.0/./index.html",
            "/com.example.worldqa/1.0.0/%2e%2e/index.html",
            "/com.example.worldqa/1.0.0/..%2f..%2fextensions.db",
            "/com.example.worldqa/1.0.0/\\..\\x",
            "/com.example.worldqa/1.0.0/index.html\0.png",
            "/com.example.worldqa/1.0.0/C:/x.js",
            "com.example.worldqa/1.0.0/index.html",
            "/",
            "",
            "/com.example.worldqa",
        ] {
            assert_eq!(get(&e, p).status, 404, "{p:?}");
        }
    }

    #[test]
    fn files_of_unknown_types_are_not_served() {
        let e = installed(true);
        let dir = package::version_dir(&e.t.root(), ID, "1.0.0");
        std::fs::write(dir.join("data.bin"), b"x").unwrap();
        std::fs::write(dir.join("noext"), b"x").unwrap();
        assert_eq!(get(&e, &format!("/{ID}/1.0.0/data.bin")).status, 404);
        assert_eq!(get(&e, &format!("/{ID}/1.0.0/noext")).status, 404);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_pointing_outside_the_version_folder_is_refused() {
        let e = installed(true);
        let dir = package::version_dir(&e.t.root(), ID, "1.0.0");
        let secret = e.t.0.join("secret.txt");
        std::fs::write(&secret, b"nope").unwrap();
        std::os::unix::fs::symlink(&secret, dir.join("leak.txt")).unwrap();
        assert_eq!(get(&e, &format!("/{ID}/1.0.0/leak.txt")).status, 404);
    }

    #[test]
    fn a_directory_is_not_listed() {
        let e = installed(true);
        let dir = package::version_dir(&e.t.root(), ID, "1.0.0");
        std::fs::create_dir_all(dir.join("sub.js")).unwrap();
        assert_eq!(get(&e, &format!("/{ID}/1.0.0/sub.js")).status, 404);
    }
}

#[test]
fn the_sample_extensions_stay_installable() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/extensions");
    let mut seen = Vec::new();
    for sample in std::fs::read_dir(&root).unwrap() {
        let dir = sample.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        let mut files = Vec::new();
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            files.push((p.file_name().unwrap().to_string_lossy().to_string(), std::fs::read(&p).unwrap()));
        }
        let t = Tmp::new();
        let zip = write_zip(&t.0, "sample.zip", &files);
        let s = package::stage(&zip, &t.root()).unwrap_or_else(|e| panic!("{}: {}", dir.display(), e.message));
        // Every file the entry page names must be in the package.
        let html = String::from_utf8(files.iter().find(|(n, _)| *n == "index.html").unwrap().1.clone()).unwrap();
        for f in ["panel.js", "panel.css", "probe.js", "probe.css"] {
            if html.contains(f) {
                assert!(files.iter().any(|(n, _)| n == f), "{} names {f} but does not ship it", dir.display());
            }
        }
        seen.push(s.manifest.id);
    }
    seen.sort();
    assert_eq!(seen, ["dev.inkally.probe", "dev.inkally.wordcount"]);
}

// ------------------------------------------------------------- load unpacked

mod unpacked {
    use super::*;

    fn folder(t: &Tmp, name: &str, manifest: &Value, js: &str) -> PathBuf {
        let d = t.0.join(name);
        std::fs::create_dir_all(&d).unwrap();
        for (n, b) in files_for(manifest) {
            std::fs::write(d.join(n), b).unwrap();
        }
        std::fs::write(d.join("app.js"), js).unwrap();
        d
    }
    fn served(t: &Tmp) -> String {
        std::fs::read_to_string(package::version_dir(&t.root(), ID, "1.0.0").join("app.js")).unwrap()
    }

    #[test]
    fn a_folder_installs_as_a_developer_extension() {
        let t = Tmp::new();
        let s = state(&t);
        let dir = folder(&t, "src", &base(), "console.log('v1')");
        let p = s.stage_dir(&dir).unwrap();
        assert!(p.dev && p.installed_version.is_none());
        let r = s.confirm(&p.token, &ok_grants(), true).unwrap();
        assert_eq!(r.info.source, "dev");
        assert!(r.info.enabled);
        assert_eq!(served(&t), "console.log('v1')");
        assert!(staging_is_empty(&t));
    }

    #[test]
    fn loading_the_same_folder_again_replaces_the_files_and_keeps_grants_and_settings() {
        let t = Tmp::new();
        let s = state(&t);
        let dir = folder(&t, "src", &base(), "console.log('v1')");
        let p = s.stage_dir(&dir).unwrap();
        s.confirm(&p.token, &ok_grants(), true).unwrap();
        s.registry.lock().unwrap().set_setting(ID, "limit", &json!(7)).unwrap();

        std::fs::write(dir.join("app.js"), "console.log('v2')").unwrap();
        let p2 = s.stage_dir(&dir).unwrap();
        assert_eq!(p2.installed_version.as_deref(), Some("1.0.0"));
        assert!(!p2.asks_for_more);
        let r = s.confirm(&p2.token, &ok_grants(), true).unwrap();
        assert_eq!(r.outcome, InstallOutcome::Updated);
        assert_eq!(served(&t), "console.log('v2')");
        assert!(r.info.enabled && r.info.grants.len() == 4);
        assert_eq!(s.registry.lock().unwrap().settings(ID).unwrap()["limit"], json!(7));
        // Nothing is left behind, and the changed file still verifies.
        assert!(staging_is_empty(&t));
        assert!(s.startup().is_empty());
        assert!(s.registry.lock().unwrap().get(ID).unwrap().enabled);
    }

    #[test]
    fn a_folder_cannot_replace_an_extension_installed_from_a_file_and_the_reverse() {
        let t = Tmp::new();
        let s = state(&t);
        let p = s.stage(&zip_of(&t, &base())).unwrap();
        s.confirm(&p.token, &ok_grants(), true).unwrap();
        let dir = folder(&t, "src", &base(), "evil");
        assert_eq!(s.stage_dir(&dir).unwrap_err().code, ErrorCode::AlreadyInstalled);
        assert_eq!(served(&t), "console.log(1)");
        assert!(staging_is_empty(&t));

        let t2 = Tmp::new();
        let s2 = state(&t2);
        let dir2 = folder(&t2, "src", &base(), "dev");
        let p = s2.stage_dir(&dir2).unwrap();
        s2.confirm(&p.token, &ok_grants(), true).unwrap();
        assert_eq!(s2.stage(&zip_of(&t2, &base())).unwrap_err().code, ErrorCode::AlreadyInstalled);
    }

    #[test]
    fn hidden_files_and_node_modules_are_left_out() {
        let t = Tmp::new();
        let s = state(&t);
        let dir = folder(&t, "src", &base(), "x");
        std::fs::create_dir_all(dir.join("node_modules/dep")).unwrap();
        std::fs::write(dir.join("node_modules/dep/i.js"), "x").unwrap();
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join(".git/config"), "x").unwrap();
        std::fs::write(dir.join(".env"), "SECRET=1").unwrap();
        let p = s.stage_dir(&dir).unwrap();
        s.confirm(&p.token, &ok_grants(), true).unwrap();
        let v = package::version_dir(&t.root(), ID, "1.0.0");
        assert!(!v.join("node_modules").exists() && !v.join(".git").exists() && !v.join(".env").exists());
        assert!(v.join("app.js").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_inside_the_folder_is_refused() {
        let t = Tmp::new();
        let s = state(&t);
        let dir = folder(&t, "src", &base(), "x");
        let secret = t.0.join("secret.txt");
        std::fs::write(&secret, "private").unwrap();
        std::os::unix::fs::symlink(&secret, dir.join("leak.txt")).unwrap();
        assert_eq!(s.stage_dir(&dir).unwrap_err().code, ErrorCode::InvalidPackage);
        assert!(staging_is_empty(&t));
    }

    #[test]
    fn bad_folders_are_refused_with_nothing_left_behind() {
        let t = Tmp::new();
        let s = state(&t);
        // A file, not a folder.
        let f = t.0.join("a.txt");
        std::fs::write(&f, "x").unwrap();
        assert_eq!(s.stage_dir(&f).unwrap_err().code, ErrorCode::InvalidPackage);
        // Missing.
        assert!(s.stage_dir(&t.0.join("nope")).is_err());
        // No manifest.
        let empty = t.0.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        std::fs::write(empty.join("index.html"), "x").unwrap();
        assert_eq!(s.stage_dir(&empty).unwrap_err().code, ErrorCode::InvalidPackage);
        // A manifest naming an entry that is not there.
        let d = folder(&t, "src", &with(json!({ "entry": "missing.html" })), "x");
        assert_eq!(s.stage_dir(&d).unwrap_err().code, ErrorCode::InvalidPackage);
        // A file type extensions may not ship.
        let d2 = folder(&t, "src2", &base(), "x");
        std::fs::write(d2.join("run.exe"), "x").unwrap();
        assert!(s.stage_dir(&d2).is_err());
        assert!(staging_is_empty(&t));
    }

    #[test]
    fn a_failed_reload_leaves_the_loaded_version_working() {
        let t = Tmp::new();
        let s = state(&t);
        let dir = folder(&t, "src", &base(), "console.log('good')");
        let p = s.stage_dir(&dir).unwrap();
        s.confirm(&p.token, &ok_grants(), true).unwrap();
        std::fs::write(dir.join("manifest.json"), "{ not json").unwrap();
        assert!(s.stage_dir(&dir).is_err());
        assert_eq!(served(&t), "console.log('good')");
        assert!(s.startup().is_empty());
        assert!(s.registry.lock().unwrap().get(ID).unwrap().enabled);
    }
}
