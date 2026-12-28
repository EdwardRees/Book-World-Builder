//! The registry: what is installed, which version runs, what the user approved, and each extension's private storage.
//! Its own SQLite file with its own migrations, never the shared `MIGRATIONS` (so the web build and book data are
//! untouched and a backup of a book never carries extension state).

use super::manifest::{self, Manifest, Permission, PermissionRequest, ScopeKind, SettingField};
use super::package;
#[cfg(test)]
use super::package::Staged;
use super::{ErrorCode, ExtError, ExtResult};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};

pub const MAX_KEY_BYTES: usize = 256;
pub const MAX_VALUE_BYTES: usize = 5 * 1024 * 1024;
/// Per extension, keys and values together. **[call]**
pub const STORAGE_QUOTA_BYTES: i64 = 200 * 1024 * 1024;

const MIGRATIONS: &[&str] = &[
    "CREATE TABLE extension (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        current_version TEXT NOT NULL,
        pending_version TEXT,
        enabled INTEGER NOT NULL DEFAULT 0,
        source TEXT NOT NULL,
        installed_at TEXT NOT NULL,
        last_error TEXT
    );
    CREATE TABLE version (
        extension_id TEXT NOT NULL REFERENCES extension(id) ON DELETE CASCADE,
        version TEXT NOT NULL,
        manifest_json TEXT NOT NULL,
        tree_hash TEXT NOT NULL,
        package_hash TEXT NOT NULL,
        installed_at TEXT NOT NULL,
        PRIMARY KEY (extension_id, version)
    );
    CREATE TABLE permission_grant (
        extension_id TEXT NOT NULL REFERENCES extension(id) ON DELETE CASCADE,
        permission TEXT NOT NULL,
        scope_json TEXT NOT NULL,
        granted_at TEXT NOT NULL,
        PRIMARY KEY (extension_id, permission)
    );
    -- Host-validated settings values (platform design 3.2). Only non-default values are stored.
    CREATE TABLE setting_value (
        extension_id TEXT NOT NULL REFERENCES extension(id) ON DELETE CASCADE,
        key TEXT NOT NULL,
        value_json TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        PRIMARY KEY (extension_id, key)
    );
    -- No foreign key on purpose: removing an extension can keep its data (the user's choice), and a reinstall finds it.
    CREATE TABLE storage_kv (
        extension_id TEXT NOT NULL,
        scope_key TEXT NOT NULL DEFAULT '',
        key TEXT NOT NULL,
        value BLOB NOT NULL,
        updated_at TEXT NOT NULL,
        PRIMARY KEY (extension_id, scope_key, key)
    );",
];

/// How much of the user's books a grant reaches. `Chosen` holds world ids (a world is a standalone book or a series).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Scope {
    All,
    Chosen { worlds: Vec<String> },
}

impl Scope {
    pub fn permits_world(&self, world_id: &str) -> bool {
        match self {
            Scope::All => true,
            Scope::Chosen { worlds } => worlds.iter().any(|w| w == world_id),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grant {
    pub permission: Permission,
    pub scope: Scope,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExtensionInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub pending_version: Option<String>,
    pub enabled: bool,
    pub source: String,
    pub last_error: Option<String>,
    pub manifest: Manifest,
    pub grants: Vec<Grant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallOutcome {
    /// A new extension, installed switched off with nothing granted yet.
    Installed,
    /// A new version of an installed extension that asks for nothing new: it is the current version now.
    Updated,
    /// A new version that asks for more: the old version keeps running until the user approves.
    PendingApproval,
}

/// What recording an install did, and which stored settings an update had to reset (so the user can be told).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstallResult {
    pub outcome: InstallOutcome,
    pub reset_settings: Vec<String>,
}

pub struct Registry {
    conn: Connection,
    quota: i64,
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn not_found() -> ExtError {
    ExtError::new(ErrorCode::NotFound, "That extension is not installed.")
}

/// Whether `new` asks for anything `old` did not: a permission it lacked, or a wider scope for one it had.
pub fn asks_for_more(old: &Manifest, new: &Manifest) -> bool {
    new.permissions.iter().any(|n| match old.permissions.iter().find(|o| o.permission == n.permission) {
        None => true,
        Some(o) => o.scope == ScopeKind::Chosen && n.scope == ScopeKind::All,
    })
}

fn request_for(m: &Manifest, p: Permission) -> Option<&PermissionRequest> {
    m.permissions.iter().find(|r| r.permission == p)
}

/// A grant must be something the manifest asked for, no wider than asked: asked `chosen` can only be granted `chosen`;
/// asked `all` can be granted `all` or narrowed to `chosen`.
pub fn check_grants_fit(m: &Manifest, grants: &[Grant]) -> ExtResult<()> {
    let mut seen = std::collections::HashSet::new();
    for g in grants {
        let req = request_for(m, g.permission).ok_or_else(|| ExtError::new(ErrorCode::PermissionDenied, "That extension did not ask for that permission."))?;
        if !seen.insert(g.permission) {
            return Err(ExtError::new(ErrorCode::InvalidParams, "The same permission was approved twice."));
        }
        match (&req.scope, &g.scope) {
            (ScopeKind::Chosen, Scope::All) => return Err(ExtError::new(ErrorCode::PermissionDenied, "That extension asked for chosen books, not all of them.")),
            (_, Scope::Chosen { worlds }) if worlds.len() > 1000 || worlds.iter().any(|w| w.is_empty() || w.len() > 64) => {
                return Err(ExtError::new(ErrorCode::InvalidParams, "The chosen books are not valid."))
            }
            _ => {}
        }
        if !matches!(g.permission, Permission::BookRead | Permission::BookChanges) && g.scope != Scope::All {
            return Err(ExtError::new(ErrorCode::InvalidParams, "That permission has no book scope."));
        }
    }
    // `book.changes` only follows what may be read.
    if grants.iter().any(|g| g.permission == Permission::BookChanges) && !grants.iter().any(|g| g.permission == Permission::BookRead) {
        return Err(ExtError::new(ErrorCode::InvalidParams, "Being told about changes needs permission to read books."));
    }
    Ok(())
}

fn valid_scope_key(k: &str) -> bool {
    k.is_empty() || (k.len() <= 64 && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
}

fn check_key(key: &str) -> ExtResult<()> {
    if key.is_empty() || key.len() > MAX_KEY_BYTES {
        return Err(ExtError::new(ErrorCode::InvalidParams, "A storage key must be 1 to 256 bytes."));
    }
    Ok(())
}

impl Registry {
    pub fn open(path: &Path) -> ExtResult<Registry> {
        Registry::init(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> ExtResult<Registry> {
        Registry::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> ExtResult<Registry> {
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        let applied: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(applied.max(0) as usize) {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
            tx.commit()?;
        }
        Ok(Registry { conn, quota: STORAGE_QUOTA_BYTES })
    }

    // ------------------------------------------------------------- install

    /// Records a package already moved into place by `package::commit`.
    pub fn record_install(&mut self, manifest_json: &str, tree_hash: &str, package_hash: &str, source: &str) -> ExtResult<InstallResult> {
        let m = &manifest::parse(manifest_json.as_bytes())?;
        let json = manifest_json;
        let tx = self.conn.transaction()?;
        let existing: Option<String> = tx.query_row("SELECT current_version FROM extension WHERE id = ?1", [&m.id], |r| r.get(0)).optional()?;
        let mut reset_settings = Vec::new();
        let outcome = match existing {
            None => {
                tx.execute(
                    "INSERT INTO extension (id, name, current_version, enabled, source, installed_at) VALUES (?1, ?2, ?3, 0, ?4, ?5)",
                    params![m.id, m.name, m.version, source, now()],
                )?;
                InstallOutcome::Installed
            }
            Some(cur) => {
                let old_json: String = tx.query_row("SELECT manifest_json FROM version WHERE extension_id = ?1 AND version = ?2", params![m.id, cur], |r| r.get(0))?;
                let old: Manifest = manifest_from_json(&old_json)?;
                if asks_for_more(&old, m) {
                    tx.execute("UPDATE extension SET pending_version = ?2 WHERE id = ?1", params![m.id, m.version])?;
                    InstallOutcome::PendingApproval
                } else {
                    tx.execute("UPDATE extension SET current_version = ?2, name = ?3, pending_version = NULL, last_error = NULL WHERE id = ?1", params![m.id, m.version, m.name])?;
                    reset_settings = migrate_settings(&tx, &m.id, &m.contributes.settings)?;
                    InstallOutcome::Updated
                }
            }
        };
        tx.execute(
            "INSERT OR REPLACE INTO version (extension_id, version, manifest_json, tree_hash, package_hash, installed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![m.id, m.version, json, tree_hash, package_hash, now()],
        )?;
        tx.commit()?;
        Ok(InstallResult { outcome, reset_settings })
    }

    /// The user approved the pending version: apply the grants they chose and make it current.
    pub fn approve_pending(&mut self, id: &str, grants: &[Grant]) -> ExtResult<Vec<String>> {
        let info = self.get(id)?;
        let pending = info.pending_version.ok_or_else(|| ExtError::new(ErrorCode::InvalidParams, "There is no update waiting for approval."))?;
        let m = self.manifest_of(id, &pending)?;
        check_grants_fit(&m, grants)?;
        let tx = self.conn.transaction()?;
        replace_grants(&tx, id, grants)?;
        tx.execute("UPDATE extension SET current_version = ?2, name = ?3, pending_version = NULL, last_error = NULL WHERE id = ?1", params![id, pending, m.name])?;
        let reset = migrate_settings(&tx, id, &m.contributes.settings)?;
        tx.commit()?;
        Ok(reset)
    }

    // ------------------------------------------------------------- reading

    fn manifest_of(&self, id: &str, version: &str) -> ExtResult<Manifest> {
        let json: String = self
            .conn
            .query_row("SELECT manifest_json FROM version WHERE extension_id = ?1 AND version = ?2", params![id, version], |r| r.get(0))
            .optional()?
            .ok_or_else(not_found)?;
        manifest_from_json(&json)
    }

    pub fn get(&self, id: &str) -> ExtResult<ExtensionInfo> {
        let row = self
            .conn
            .query_row(
                "SELECT name, current_version, pending_version, enabled, source, last_error FROM extension WHERE id = ?1",
                [id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, i64>(3)?, r.get::<_, String>(4)?, r.get::<_, Option<String>>(5)?)),
            )
            .optional()?
            .ok_or_else(not_found)?;
        let manifest = self.manifest_of(id, &row.1)?;
        Ok(ExtensionInfo { id: id.to_string(), name: row.0, version: row.1, pending_version: row.2, enabled: row.3 != 0, source: row.4, last_error: row.5, manifest, grants: self.grants(id)? })
    }

    pub fn list(&self) -> ExtResult<Vec<ExtensionInfo>> {
        let ids: Vec<String> = self.conn.prepare("SELECT id FROM extension ORDER BY name COLLATE NOCASE, id")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        ids.iter().map(|id| self.get(id)).collect()
    }

    #[cfg(test)]
    pub fn pending_manifest(&self, id: &str) -> ExtResult<Option<Manifest>> {
        match self.get(id)?.pending_version {
            Some(v) => Ok(Some(self.manifest_of(id, &v)?)),
            None => Ok(None),
        }
    }

    // -------------------------------------------------------------- grants

    pub fn grants(&self, id: &str) -> ExtResult<Vec<Grant>> {
        let mut st = self.conn.prepare("SELECT permission, scope_json FROM permission_grant WHERE extension_id = ?1 ORDER BY permission")?;
        let rows = st.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = Vec::new();
        for r in rows {
            let (p, s) = r?;
            // A row this version cannot read (a permission from a newer app) grants nothing.
            if let (Some(permission), Ok(scope)) = (Permission::parse(&p), serde_json::from_str::<Scope>(&s)) {
                out.push(Grant { permission, scope });
            }
        }
        Ok(out)
    }

    /// Replaces the extension's grants (the install prompt, or the user switching one off). Checked against what the
    /// current version asked for.
    pub fn set_grants(&mut self, id: &str, grants: &[Grant]) -> ExtResult<()> {
        let info = self.get(id)?;
        check_grants_fit(&info.manifest, grants)?;
        let tx = self.conn.transaction()?;
        replace_grants(&tx, id, grants)?;
        tx.commit()?;
        Ok(())
    }

    /// The scope granted for `permission` if the extension is installed, **enabled** and granted it.
    pub fn scope_for(&self, id: &str, permission: Permission) -> Option<Scope> {
        let enabled: i64 = self.conn.query_row("SELECT enabled FROM extension WHERE id = ?1", [id], |r| r.get(0)).optional().ok()??;
        if enabled == 0 {
            return None;
        }
        self.grants(id).ok()?.into_iter().find(|g| g.permission == permission).map(|g| g.scope)
    }

    // ------------------------------------------------------------ lifecycle

    pub fn set_enabled(&mut self, id: &str, enabled: bool, app_version: &str) -> ExtResult<()> {
        let info = self.get(id)?;
        if enabled {
            manifest::check_runnable(&info.manifest, app_version)?;
        }
        self.conn.execute("UPDATE extension SET enabled = ?2, last_error = NULL WHERE id = ?1", params![id, enabled as i64])?;
        Ok(())
    }

    pub fn set_error(&mut self, id: &str, message: &str) -> ExtResult<()> {
        self.conn.execute("UPDATE extension SET enabled = 0, last_error = ?2 WHERE id = ?1", params![id, message])?;
        Ok(())
    }

    /// Removes the extension, its grants and its files. Its stored data goes too unless `keep_data`.
    pub fn remove(&mut self, id: &str, keep_data: bool, root: &Path) -> ExtResult<()> {
        self.get(id)?;
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM extension WHERE id = ?1", [id])?; // cascades to versions and grants
        if !keep_data {
            tx.execute("DELETE FROM storage_kv WHERE extension_id = ?1", [id])?;
        }
        tx.commit()?;
        if manifest::valid_id(id) {
            let _ = std::fs::remove_dir_all(root.join(id));
        }
        Ok(())
    }

    /// Re-checks each enabled extension's files against the hash recorded at install. A mismatch switches it off.
    /// Returns the ids that failed. Called at startup.
    pub fn verify_installed(&mut self, root: &Path) -> Vec<String> {
        let mut failed = Vec::new();
        let Ok(list) = self.list() else { return failed };
        for e in list.into_iter().filter(|e| e.enabled) {
            let expected: Option<String> =
                self.conn.query_row("SELECT tree_hash FROM version WHERE extension_id = ?1 AND version = ?2", params![e.id, e.version], |r| r.get(0)).optional().ok().flatten();
            let actual = package::tree_hash(&package::version_dir(root, &e.id, &e.version)).ok();
            if expected.is_none() || expected != actual {
                let _ = self.set_error(&e.id, "This extension's files were changed or are missing, so it was switched off. Reinstall it to use it.");
                failed.push(e.id);
            }
        }
        failed
    }

    // -------------------------------------------------------------- storage

    #[cfg(test)]
    pub fn set_quota(&mut self, bytes: i64) {
        self.quota = bytes;
    }

    pub fn usage(&self, id: &str) -> ExtResult<i64> {
        Ok(self.conn.query_row("SELECT COALESCE(SUM(LENGTH(key) + LENGTH(value)), 0) FROM storage_kv WHERE extension_id = ?1", [id], |r| r.get(0))?)
    }

    pub fn kv_get(&self, id: &str, scope_key: &str, key: &str) -> ExtResult<Option<Vec<u8>>> {
        check_key(key)?;
        self.scope_ok(scope_key)?;
        Ok(self.conn.query_row("SELECT value FROM storage_kv WHERE extension_id = ?1 AND scope_key = ?2 AND key = ?3", params![id, scope_key, key], |r| r.get(0)).optional()?)
    }

    /// A slice of a stored value, read inside SQLite so a large value never has to be loaded whole.
    pub fn kv_get_range(&self, id: &str, scope_key: &str, key: &str, offset: usize, length: usize) -> ExtResult<Option<Vec<u8>>> {
        check_key(key)?;
        self.scope_ok(scope_key)?;
        let length = length.min(MAX_VALUE_BYTES);
        Ok(self
            .conn
            .query_row(
                "SELECT SUBSTR(value, ?4, ?5) FROM storage_kv WHERE extension_id = ?1 AND scope_key = ?2 AND key = ?3",
                params![id, scope_key, key, offset as i64 + 1, length as i64],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn kv_set(&mut self, id: &str, scope_key: &str, key: &str, value: &[u8]) -> ExtResult<()> {
        check_key(key)?;
        self.scope_ok(scope_key)?;
        if value.len() > MAX_VALUE_BYTES {
            return Err(ExtError::new(ErrorCode::TooLarge, "That value is too large to store (5 MB at most)."));
        }
        let old: i64 = self
            .conn
            .query_row("SELECT LENGTH(key) + LENGTH(value) FROM storage_kv WHERE extension_id = ?1 AND scope_key = ?2 AND key = ?3", params![id, scope_key, key], |r| r.get(0))
            .optional()?
            .unwrap_or(0);
        let after = self.usage(id)? - old + (key.len() + value.len()) as i64;
        if after > self.quota {
            return Err(ExtError::new(ErrorCode::QuotaExceeded, "This extension has used all of its storage space."));
        }
        self.conn.execute(
            "INSERT INTO storage_kv (extension_id, scope_key, key, value, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (extension_id, scope_key, key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![id, scope_key, key, value, now()],
        )?;
        Ok(())
    }

    pub fn kv_delete(&mut self, id: &str, scope_key: &str, key: &str) -> ExtResult<bool> {
        check_key(key)?;
        self.scope_ok(scope_key)?;
        Ok(self.conn.execute("DELETE FROM storage_kv WHERE extension_id = ?1 AND scope_key = ?2 AND key = ?3", params![id, scope_key, key])? > 0)
    }

    /// Keys with `prefix`, in order, after `cursor` (exclusive), at most `limit` (1..=1000).
    pub fn kv_list(&self, id: &str, scope_key: &str, prefix: &str, cursor: Option<&str>, limit: usize) -> ExtResult<Vec<String>> {
        self.scope_ok(scope_key)?;
        let limit = limit.clamp(1, 1000) as i64;
        // Compare as byte ranges rather than LIKE, so `%` and `_` in a prefix mean themselves.
        let mut upper = prefix.as_bytes().to_vec();
        let has_upper = upper.iter().rposition(|b| *b != 0xFF).map(|i| { upper.truncate(i + 1); upper[i] += 1; }).is_some();
        let lo = cursor.map(|c| c.to_string()).filter(|c| c.as_str() > prefix).unwrap_or_else(|| prefix.to_string());
        let after_cursor = cursor.is_some_and(|c| c > prefix);
        let upper_s = String::from_utf8_lossy(&upper).into_owned();
        let sql = format!(
            "SELECT key FROM storage_kv WHERE extension_id = ?1 AND scope_key = ?2 AND key {} ?3 {} ORDER BY key LIMIT ?4",
            if after_cursor { ">" } else { ">=" },
            if has_upper { "AND key < ?5" } else { "AND ?5 IS NOT NULL" }
        );
        let mut st = self.conn.prepare(&sql)?;
        let keys = st.query_map(params![id, scope_key, lo, limit, if has_upper { upper_s } else { String::new() }], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
        Ok(keys)
    }

    fn scope_ok(&self, scope_key: &str) -> ExtResult<()> {
        if valid_scope_key(scope_key) { Ok(()) } else { Err(ExtError::new(ErrorCode::InvalidParams, "That storage area name is not valid.")) }
    }
}

/// The stored text is the manifest exactly as shipped (it was validated on the way in); parsing it again goes through the
/// same validator, so there is one definition of "a valid manifest".
fn manifest_from_json(json: &str) -> ExtResult<Manifest> {
    manifest::parse(json.as_bytes()).map_err(|_| ExtError::new(ErrorCode::Internal, "A stored extension record is damaged."))
}

/// After an update: keep a stored value only if its key still exists, it still validates against the new field
/// (a changed type fails that check), and drop the rest back to the new default. Returns the keys that were reset.
fn migrate_settings(tx: &rusqlite::Transaction, id: &str, fields: &[SettingField]) -> ExtResult<Vec<String>> {
    let rows: Vec<(String, String)> = tx.prepare("SELECT key, value_json FROM setting_value WHERE extension_id = ?1")?.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let mut reset = Vec::new();
    for (key, json) in rows {
        let keep = fields.iter().find(|f| f.key == key).is_some_and(|f| serde_json::from_str::<serde_json::Value>(&json).ok().is_some_and(|v| f.check(&v).is_ok()));
        if !keep {
            tx.execute("DELETE FROM setting_value WHERE extension_id = ?1 AND key = ?2", params![id, key])?;
            reset.push(key);
        }
    }
    reset.sort();
    Ok(reset)
}

fn replace_grants(tx: &rusqlite::Transaction, id: &str, grants: &[Grant]) -> ExtResult<()> {
    tx.execute("DELETE FROM permission_grant WHERE extension_id = ?1", [id])?;
    for g in grants {
        let scope = serde_json::to_string(&g.scope).map_err(|_| ExtError::new(ErrorCode::Internal, "Could not save the permissions."))?;
        tx.execute("INSERT INTO permission_grant (extension_id, permission, scope_json, granted_at) VALUES (?1, ?2, ?3, ?4)", params![id, g.permission.name(), scope, now()])?;
    }
    Ok(())
}

/// Lets other modules (the local-model service now, the broker later) ask "may this caller use this permission?"
/// without holding the registry.
pub trait Grants: Send + Sync {
    fn allows(&self, caller: &str, permission: Permission) -> bool;
}

pub struct SharedRegistry(pub Arc<Mutex<Registry>>);

impl Grants for SharedRegistry {
    fn allows(&self, caller: &str, permission: Permission) -> bool {
        self.0.lock().map(|r| r.scope_for(caller, permission).is_some()).unwrap_or(false)
    }
}

impl Registry {
    /// Convenience for the install flow: record a staged package that has been committed.
    #[cfg(test)]
    pub fn record_staged(&mut self, staged: &Staged, source: &str) -> ExtResult<InstallResult> {
        self.record_install(&staged.manifest_json, &staged.tree_hash, &staged.package_hash, source)
    }

    // ------------------------------------------------------------- settings

    /// Every declared setting with its current value (the stored one, else the default).
    pub fn settings(&self, id: &str) -> ExtResult<std::collections::BTreeMap<String, serde_json::Value>> {
        let info = self.get(id)?;
        let mut out: std::collections::BTreeMap<_, _> = info.manifest.contributes.settings.iter().map(|f| (f.key.clone(), f.default_value())).collect();
        let mut st = self.conn.prepare("SELECT key, value_json FROM setting_value WHERE extension_id = ?1")?;
        for r in st.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (k, j) = r?;
            if let (Some(f), Ok(v)) = (info.manifest.contributes.settings.iter().find(|f| f.key == k), serde_json::from_str::<serde_json::Value>(&j))
                && f.check(&v).is_ok()
            {
                out.insert(k, v);
            }
        }
        Ok(out)
    }

    /// The user changed a setting. Validated here, in Rust, whatever the form already checked.
    pub fn set_setting(&mut self, id: &str, key: &str, value: &serde_json::Value) -> ExtResult<serde_json::Value> {
        let info = self.get(id)?;
        let f = info.manifest.contributes.settings.iter().find(|f| f.key == key).ok_or_else(|| ExtError::new(ErrorCode::InvalidParams, "That extension has no such setting."))?;
        let v = f.check(value).map_err(|why| ExtError::new(ErrorCode::InvalidParams, format!("\"{}\" {why}.", f.label)))?;
        if v == f.default_value() {
            self.conn.execute("DELETE FROM setting_value WHERE extension_id = ?1 AND key = ?2", params![id, key])?;
        } else {
            self.conn.execute(
                "INSERT INTO setting_value (extension_id, key, value_json, updated_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (extension_id, key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
                params![id, key, v.to_string(), now()],
            )?;
        }
        Ok(v)
    }

    /// Puts every setting of the extension back to its default.
    pub fn reset_settings(&mut self, id: &str) -> ExtResult<()> {
        self.get(id)?;
        self.conn.execute("DELETE FROM setting_value WHERE extension_id = ?1", [id])?;
        Ok(())
    }
}
