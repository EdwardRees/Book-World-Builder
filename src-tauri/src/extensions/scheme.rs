//! The `ext` URI scheme: how an extension's own files reach its sandboxed frame. `ext://localhost/<id>/<version>/<path>`
//! on macOS and Linux, `http://ext.localhost/<id>/<version>/<path>` on Windows.
//!
//! A request is answered only if the extension is installed, **enabled**, and the version in the URL is its current
//! one; only `GET`; only a regular file inside that version's folder. Every other case is the same empty 404, so a
//! frame cannot probe what is installed. The Content-Security-Policy is built here from the extension's own path, never
//! from anything the extension ships, and limits what its frame may load to that path (spike-verified on WebKit and
//! WebView2: path-scoped sources match, and a different extension's script is blocked).

use super::manifest;
use super::package;
use super::registry::Registry;
use std::path::{Path, PathBuf};

/// The URL prefix the frame is served from on this platform.
pub fn origin() -> &'static str {
    if cfg!(windows) { "http://ext.localhost" } else { "ext://localhost" }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

/// The CSP for one extension version. `base` is the version's URL prefix with a trailing slash.
pub fn csp_for(base: &str) -> String {
    format!("default-src 'none'; script-src {base}; style-src {base}; img-src {base} data:; font-src {base}; form-action 'none'; base-uri 'none'")
}

fn content_type(path: &str) -> Option<&'static str> {
    Some(match path.rsplit('.').next()?.to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "md" => "text/markdown; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        _ => return None,
    })
}

fn not_found() -> Reply {
    Reply { status: 404, headers: vec![("Content-Type", "text/plain; charset=utf-8".into()), ("X-Content-Type-Options", "nosniff".into()), ("Cache-Control", "no-store".into())], body: Vec::new() }
}

/// Splits `/<id>/<version>/<rest>`; `None` for anything that is not exactly that shape. No percent-decoding is done, so a
/// path containing `%` is refused rather than interpreted.
fn parse(path: &str) -> Option<(&str, &str, &str)> {
    if path.contains('%') || path.contains('\\') || path.contains('\0') {
        return None;
    }
    let mut it = path.strip_prefix('/')?.splitn(3, '/');
    let (id, version, rest) = (it.next()?, it.next()?, it.next().unwrap_or(""));
    (manifest::valid_id(id) && manifest::valid_semver(version)).then_some((id, version, rest))
}

/// The answer when the registry cannot be read.
pub fn serve_unavailable() -> Reply {
    not_found()
}

/// Answers one request. `reg` is the registry, `root` the extensions folder.
pub fn serve(reg: &Registry, root: &Path, method: &str, path: &str) -> Reply {
    serve_at(reg, root, method, path, origin())
}

pub(crate) fn serve_at(reg: &Registry, root: &Path, method: &str, path: &str, origin: &str) -> Reply {
    if method != "GET" {
        return Reply { status: 405, ..not_found() };
    }
    let Some((id, version, rest)) = parse(path) else { return not_found() };
    let Ok(info) = reg.get(id) else { return not_found() };
    if !info.enabled || info.version != version {
        return not_found();
    }
    // The bare version folder is the extension's entry page.
    let rel = if rest.is_empty() { info.manifest.entry.clone() } else { rest.to_string() };
    if !manifest::valid_rel_path(&rel) {
        return not_found();
    }
    let Some(ct) = content_type(&rel) else { return not_found() };
    let dir = package::version_dir(root, id, version);
    let Some(file) = regular_file_inside(&dir, &rel) else { return not_found() };
    let Ok(body) = std::fs::read(&file) else { return not_found() };
    let base = format!("{origin}/{id}/{version}/");
    Reply {
        status: 200,
        headers: vec![
            ("Content-Type", ct.into()),
            ("Content-Security-Policy", csp_for(&base)),
            ("X-Content-Type-Options", "nosniff".into()),
            // Updates and disabling must take effect at once, and the frame has an opaque origin, so module scripts and
            // fonts need CORS to be allowed for it. The files are the extension's own and carry nothing private.
            ("Cache-Control", "no-store".into()),
            ("Access-Control-Allow-Origin", "*".into()),
        ],
        body,
    }
}

/// `dir/rel` if it is an ordinary file (not a link) whose real location is still inside `dir`.
fn regular_file_inside(dir: &Path, rel: &str) -> Option<PathBuf> {
    let file = dir.join(rel);
    let meta = std::fs::symlink_metadata(&file).ok()?;
    if !meta.is_file() {
        return None;
    }
    let (real, root) = (std::fs::canonicalize(&file).ok()?, std::fs::canonicalize(dir).ok()?);
    real.starts_with(&root).then_some(file)
}
