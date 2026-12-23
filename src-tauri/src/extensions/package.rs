//! Reading an extension package (a zip) safely.
//!
//! A package is untrusted input. The pipeline is: hash the file, **validate every entry before extracting any of them**
//! (path, type, size, count, collisions), read and validate the manifest, then extract into a staging folder under a
//! hard byte cap enforced *while reading* (the sizes a zip declares are attacker-controlled), and only then move the
//! folder into place with one rename. A failure at any step leaves nothing behind.

use super::manifest::{self, Manifest};
use super::{ErrorCode, ExtError, ExtResult};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const MAX_UNCOMPRESSED_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
pub const MAX_FILES: usize = 2000;
/// File types an extension may ship. No `wasm` in v1: it would run code that `script-src` does not name (revisit later).
pub const ALLOWED_EXTENSIONS: &[&str] =
    &["html", "js", "mjs", "css", "json", "txt", "md", "png", "jpg", "jpeg", "gif", "webp", "svg", "woff", "woff2"];

pub struct Staged {
    pub manifest: Manifest,
    /// The validated `manifest.json` exactly as shipped; this is what the registry stores and re-parses.
    pub manifest_json: String,
    dir: PathBuf,
    /// SHA-256 of the package file (what a marketplace entry's hash is compared with).
    pub package_hash: String,
    /// SHA-256 over every extracted file's path and content, re-checked before the extension loads.
    pub tree_hash: String,
    /// Loaded from a folder by a developer ("Load unpacked"): the same version may be loaded again to replace it.
    pub dev: bool,
}

fn invalid(msg: impl Into<String>) -> ExtError {
    ExtError::new(ErrorCode::InvalidPackage, msg)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn staging_dir(root: &Path) -> PathBuf {
    root.join(".staging")
}

/// Removes staging folders a crash left behind. Called at startup.
/// Removes leftover packed folders from an earlier attempt that was interrupted.
pub fn clean_staging_packs(root: &Path) {
    if let Ok(rd) = fs::read_dir(staging_dir(root)) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with("pack-") {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

pub fn clean_staging(root: &Path) {
    let _ = fs::remove_dir_all(staging_dir(root));
}

pub fn version_dir(root: &Path, id: &str, version: &str) -> PathBuf {
    root.join(id).join(version)
}

fn file_hash(path: &Path) -> std::io::Result<String> {
    let mut f = fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

/// A stable hash of a folder: every file's relative path and content hash, in sorted order.
pub fn tree_hash(dir: &Path) -> std::io::Result<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> std::io::Result<()> {
        for e in fs::read_dir(dir)? {
            let e = e?;
            let p = e.path();
            let ft = e.file_type()?;
            if ft.is_dir() {
                walk(base, &p, out)?;
            } else {
                let rel = p.strip_prefix(base).unwrap().components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
                out.push((rel, p));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files)?;
    files.sort();
    let mut h = Sha256::new();
    for (rel, p) in files {
        h.update(rel.as_bytes());
        h.update([0]);
        h.update(file_hash(&p)?.as_bytes());
        h.update([b'\n']);
    }
    Ok(hex(&h.finalize()))
}

struct Entry {
    index: usize,
    path: String,
}

/// Step 1: look at every entry without extracting anything.
fn vet_entries(zip: &mut zip::ZipArchive<fs::File>) -> ExtResult<Vec<Entry>> {
    if zip.len() > MAX_FILES * 2 {
        return Err(ExtError::new(ErrorCode::TooLarge, "This extension package has too many files."));
    }
    let mut files: Vec<Entry> = Vec::new();
    let mut lower = HashSet::new();
    let mut declared: u64 = 0;
    for i in 0..zip.len() {
        let f = zip.by_index_raw(i).map_err(|_| invalid("This extension package is damaged."))?;
        // Symlinks (and any other special file) could point outside the folder once extracted.
        if let Some(mode) = f.unix_mode()
            && !matches!(mode & 0o170000, 0 | 0o100000 | 0o040000)
        {
            return Err(invalid("This extension package contains a link or special file, which is not allowed."));
        }
        if f.is_symlink() {
            return Err(invalid("This extension package contains a link, which is not allowed."));
        }
        if f.encrypted() {
            return Err(invalid("This extension package is password-protected, which is not supported."));
        }
        let name = f.name().map(|n| n.to_string()).map_err(|_| invalid("This extension package contains a file name that cannot be read."))?;
        // The library normalises paths (an absolute `/etc/x` becomes `etc/x`). A package that ships such a name is
        // malformed or hostile, so refuse it outright instead of quietly rewriting it.
        let raw = name.strip_suffix('/').unwrap_or(&name);
        if raw.starts_with('/') || raw.split('/').any(|c| c.is_empty() || c == "." || c == ".." || c.contains(':') || c.contains('\\')) {
            return Err(invalid("This extension package contains an unsafe file path."));
        }
        let Some(enclosed) = f.enclosed_name() else {
            return Err(invalid("This extension package contains an unsafe file path."));
        };
        let path = enclosed.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
        if f.is_dir() {
            if !path.is_empty() && !manifest::valid_rel_path(&path) {
                return Err(invalid("This extension package contains an unsafe folder name."));
            }
            continue;
        }
        if name.contains('\\') || !manifest::valid_rel_path(&path) {
            return Err(invalid("This extension package contains an unsafe file name."));
        }
        let ext = path.rsplit('.').next().filter(|_| path.contains('.')).unwrap_or("").to_ascii_lowercase();
        if !ALLOWED_EXTENSIONS.contains(&ext.as_str()) {
            return Err(invalid(format!("This extension package contains a type of file that is not allowed (\"{}\").", path.chars().take(60).collect::<String>())));
        }
        // On a case-insensitive disk "A.js" and "a.js" are one file; refuse the ambiguity.
        if !lower.insert(path.to_lowercase()) {
            return Err(invalid("This extension package contains two files whose names differ only by capital letters."));
        }
        if f.size() > MAX_FILE_BYTES {
            return Err(ExtError::new(ErrorCode::TooLarge, "A file in this extension package is too large."));
        }
        declared = declared.saturating_add(f.size());
        files.push(Entry { index: i, path });
        if files.len() > MAX_FILES {
            return Err(ExtError::new(ErrorCode::TooLarge, "This extension package has too many files."));
        }
    }
    if declared > MAX_UNCOMPRESSED_BYTES {
        return Err(ExtError::new(ErrorCode::TooLarge, "This extension package is too large."));
    }
    // A name cannot be both a file and a folder ("a" and "a/b").
    let set: HashSet<&str> = files.iter().map(|e| e.path.as_str()).collect();
    for e in &files {
        let mut p = e.path.as_str();
        while let Some((parent, _)) = p.rsplit_once('/') {
            if set.contains(parent) {
                return Err(invalid("This extension package has a file and a folder with the same name."));
            }
            p = parent;
        }
    }
    Ok(files)
}

/// Copies at most `limit` bytes; one more means the entry was larger than allowed. Counts toward `budget`.
pub(crate) fn copy_capped(r: &mut impl Read, w: &mut impl Write, limit: u64, budget: &mut u64) -> ExtResult<u64> {
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = r.read(&mut buf).map_err(|_| invalid("This extension package is damaged."))?;
        if n == 0 {
            return Ok(total);
        }
        total += n as u64;
        if total > limit || n as u64 > *budget {
            return Err(ExtError::new(ErrorCode::TooLarge, "This extension package is larger than it says it is."));
        }
        *budget -= n as u64;
        w.write_all(&buf[..n])?;
    }
}

/// Validates the package at `zip_path` and extracts it into a fresh staging folder under `root`. Nothing is installed yet.
pub fn stage(zip_path: &Path, root: &Path) -> ExtResult<Staged> {
    let package_hash = file_hash(zip_path)?;
    let file = fs::File::open(zip_path)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| invalid("This file is not a valid extension package (it is not a zip file)."))?;
    let entries = vet_entries(&mut zip)?;

    // The manifest, read under its own small cap.
    let mi = entries.iter().find(|e| e.path == "manifest.json").ok_or_else(|| invalid("This extension package has no manifest.json at its top level."))?;
    let mut mbytes = Vec::new();
    {
        let mut f = zip.by_index(mi.index).map_err(|_| invalid("This extension package is damaged."))?;
        let mut budget = u64::MAX;
        copy_capped(&mut f, &mut mbytes, manifest::MAX_MANIFEST_BYTES as u64, &mut budget).map_err(|e| if e.code == ErrorCode::TooLarge { ExtError::new(ErrorCode::TooLarge, "This extension's manifest is too large.") } else { e })?;
    }
    let manifest = manifest::parse(&mbytes)?;
    if !entries.iter().any(|e| e.path == manifest.entry) {
        return Err(invalid("This extension package does not contain the entry file its manifest names."));
    }

    let dir = staging_dir(root).join(uuid::Uuid::now_v7().to_string());
    fs::create_dir_all(&dir)?;
    let result = (|| -> ExtResult<String> {
        let mut budget = MAX_UNCOMPRESSED_BYTES;
        for e in &entries {
            let dest = dir.join(&e.path);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut f = zip.by_index(e.index).map_err(|_| invalid("This extension package is damaged."))?;
            // create_new: never overwrite, even if an earlier entry produced the same path.
            let mut out = fs::OpenOptions::new().write(true).create_new(true).open(&dest)?;
            copy_capped(&mut f, &mut out, MAX_FILE_BYTES, &mut budget)?;
        }
        Ok(tree_hash(&dir)?)
    })();
    match result {
        Ok(tree_hash) => Ok(Staged { manifest, manifest_json: String::from_utf8_lossy(&mbytes).into_owned(), dir, package_hash, tree_hash, dev: false }),
        Err(e) => {
            let _ = fs::remove_dir_all(&dir);
            Err(e)
        }
    }
}

/// Moves a staged package into `root/<id>/<version>/`. Fails if that version is already installed (on Windows a rename
/// onto an existing folder fails, and replacing a version in place would break its recorded hash).
pub fn commit(staged: Staged, root: &Path) -> ExtResult<PathBuf> {
    let dest = version_dir(root, &staged.manifest.id, &staged.manifest.version);
    if dest.exists() {
        let _ = fs::remove_dir_all(&staged.dir);
        return Err(ExtError::new(ErrorCode::AlreadyInstalled, "This version of the extension is already installed."));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Err(e) = fs::rename(&staged.dir, &dest) {
        let _ = fs::remove_dir_all(&staged.dir);
        return Err(e.into());
    }
    Ok(dest)
}

/// Throws a staged package away (the user cancelled at the permission prompt).
pub fn discard(staged: Staged) {
    let _ = fs::remove_dir_all(&staged.dir);
}

impl Staged {
    #[cfg(test)]
    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

const MAX_PACK_DEPTH: usize = 12;

/// Packs a developer's folder into a zip so it goes through exactly the same checks as any package. Hidden entries
/// (names starting with `.`) and `node_modules` are left out; a link or any other special file is refused, since the
/// folder is the developer's but what it points at may not be.
pub fn pack_dir(dir: &Path, out: &Path) -> ExtResult<()> {
    let meta = fs::symlink_metadata(dir).map_err(|_| invalid("That folder could not be read."))?;
    if !meta.is_dir() {
        return Err(invalid("Choose the folder that contains manifest.json."));
    }
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), String::new(), 0usize)];
    while let Some((d, prefix, depth)) = stack.pop() {
        if depth > MAX_PACK_DEPTH {
            return Err(invalid("That folder is nested too deeply."));
        }
        for e in fs::read_dir(&d).map_err(|_| invalid("That folder could not be read."))? {
            let e = e.map_err(|_| invalid("That folder could not be read."))?;
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            let rel = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            let ft = e.file_type().map_err(|_| invalid("That folder could not be read."))?;
            if ft.is_symlink() {
                return Err(invalid(format!("\"{rel}\" is a link. Extensions cannot contain links.")));
            } else if ft.is_dir() {
                stack.push((e.path(), rel, depth + 1));
            } else if ft.is_file() {
                files.push((rel, e.path()));
                if files.len() > MAX_FILES {
                    return Err(ExtError::new(ErrorCode::TooLarge, "That folder has too many files."));
                }
            } else {
                return Err(invalid(format!("\"{rel}\" is not an ordinary file.")));
            }
        }
    }
    files.sort();
    let mut w = zip::ZipWriter::new(fs::File::create(out)?);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (rel, path) in files {
        let len = fs::metadata(&path)?.len();
        if len > MAX_FILE_BYTES {
            return Err(ExtError::new(ErrorCode::TooLarge, format!("\"{rel}\" is too large.")));
        }
        w.start_file(rel.as_str(), opts).map_err(|_| invalid("That folder could not be packed."))?;
        let mut f = fs::File::open(&path)?;
        std::io::copy(&mut Read::take(&mut f, MAX_FILE_BYTES + 1), &mut w)?;
    }
    w.finish().map_err(|_| invalid("That folder could not be packed."))?;
    Ok(())
}

/// Like `commit`, but replaces a version that is already there (developer reloads). The old folder is moved aside
/// first and deleted only once the new one is in place, so a failure leaves the old version intact.
pub fn commit_replace(staged: Staged, root: &Path) -> ExtResult<PathBuf> {
    let dest = version_dir(root, &staged.manifest.id, &staged.manifest.version);
    let aside = staging_dir(root).join(format!("old-{}", uuid::Uuid::now_v7()));
    let had_old = dest.exists();
    if had_old {
        fs::create_dir_all(staging_dir(root))?;
        if let Err(e) = fs::rename(&dest, &aside) {
            let _ = fs::remove_dir_all(&staged.dir);
            return Err(e.into());
        }
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Err(e) = fs::rename(&staged.dir, &dest) {
        if had_old {
            let _ = fs::rename(&aside, &dest);
        }
        let _ = fs::remove_dir_all(&staged.dir);
        return Err(e.into());
    }
    if had_old {
        let _ = fs::remove_dir_all(&aside);
    }
    Ok(dest)
}
