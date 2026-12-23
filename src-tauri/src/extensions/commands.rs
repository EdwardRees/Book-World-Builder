//! Tauri commands for installing and managing extensions, and for the storage and settings calls the host makes on an
//! extension's behalf. Plain `#[tauri::command]` functions registered in `lib.rs`; **not** entries of `wf_commands!`.
//!
//! Only InkAlly's own interface calls these. An extension's frame has no way to reach Tauri's command channel (the
//! sandbox spike checked this on macOS, Windows and Linux); it talks to the host over a message port, and the
//! host's broker calls these with the extension id bound to that port. Rust still checks the grant on every storage call.

use super::manifest::{self, Manifest, Permission};
use super::package::{self, Staged};
use super::registry::{asks_for_more, check_grants_fit, ExtensionInfo, Grant, InstallOutcome, Registry};
use super::{ErrorCode, ExtError, ExtResult};
use base64::Engine;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::State;

/// Every command in this file, for the guard test in `dispatch.rs`. Kept here, not in the shared `DESKTOP_ONLY`, so no
/// extension name is compiled into the web build.
#[cfg(test)]
pub const COMMAND_NAMES: &[&str] = &[
    "ext_list",
    "ext_frame_url",
    "ext_stage_dir",
    "ext_stage_file",
    "ext_confirm_install",
    "ext_cancel_install",
    "ext_set_enabled",
    "ext_set_grants",
    "ext_remove",
    "ext_settings_get",
    "ext_setting_set",
    "ext_settings_reset",
    "ext_storage_get",
    "ext_storage_get_range",
    "ext_storage_set",
    "ext_storage_delete",
    "ext_storage_list",
    "ext_storage_usage",
];

/// How many packages can wait at the permission prompt at once; the oldest is thrown away past this.
const MAX_PENDING: usize = 4;

pub struct ExtState {
    pub root: PathBuf,
    pub registry: Arc<Mutex<Registry>>,
    app_version: String,
    pending: Mutex<Vec<(String, Staged)>>,
}

fn gone() -> ExtError {
    ExtError::new(ErrorCode::NotFound, "That install is no longer waiting. Choose the file again.")
}

impl ExtState {
    pub fn new(root: PathBuf, registry: Registry, app_version: &str) -> ExtState {
        ExtState { root, registry: Arc::new(Mutex::new(registry)), app_version: app_version.to_string(), pending: Mutex::new(Vec::new()) }
    }

    fn reg(&self) -> ExtResult<MutexGuard<'_, Registry>> {
        self.registry.lock().map_err(|_| ExtError::new(ErrorCode::Internal, "The extensions list is unavailable."))
    }

    fn waiting(&self) -> MutexGuard<'_, Vec<(String, Staged)>> {
        self.pending.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Start-up housekeeping: clear half-finished installs and switch off any extension whose files changed.
    pub fn startup(&self) -> Vec<String> {
        package::clean_staging(&self.root);
        self.registry.lock().map(|mut r| r.verify_installed(&self.root)).unwrap_or_default()
    }

    /// Validates and unpacks a package, and holds it under a token until the user decides. Nothing is installed yet.
    pub fn stage(&self, zip_path: &Path) -> ExtResult<StagePreview> {
        self.stage_package(package::stage(zip_path, &self.root)?)
    }

    /// "Load unpacked": packs a developer's folder and stages it like any package, marked as a developer extension.
    pub fn stage_dir(&self, dir: &Path) -> ExtResult<StagePreview> {
        package::clean_staging_packs(&self.root);
        let pack = package::staging_dir(&self.root).join(format!("pack-{}.zip", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(package::staging_dir(&self.root))?;
        let result = package::pack_dir(dir, &pack).and_then(|()| package::stage(&pack, &self.root));
        let _ = std::fs::remove_file(&pack);
        let mut staged = result?;
        staged.dev = true;
        self.stage_package(staged)
    }

    fn stage_package(&self, staged: package::Staged) -> ExtResult<StagePreview> {
        let m = staged.manifest.clone();
        let dev = staged.dev;
        let checked = (|| {
            manifest::check_runnable(&m, &self.app_version)?;
            let existing = self.reg()?.get(&m.id).ok();
            if let Some(e) = &existing {
                // A developer folder replaces an earlier developer load of the same id, even at the same version. It never
                // replaces an extension that was installed from a file: that would swap its code without a new version.
                if dev && e.source != "dev" {
                    return Err(ExtError::new(ErrorCode::AlreadyInstalled, "An extension with this id is already installed from a file. Remove it first to load your folder."));
                }
                if !dev && e.source == "dev" && e.version == m.version {
                    return Err(ExtError::new(ErrorCode::AlreadyInstalled, "A developer copy of this extension is loaded. Remove it first to install this file."));
                }
                if !dev && (e.version == m.version || e.pending_version.as_deref() == Some(m.version.as_str())) {
                    return Err(ExtError::new(ErrorCode::AlreadyInstalled, "This version of the extension is already installed."));
                }
                if dev && e.pending_version.as_deref() == Some(m.version.as_str()) && e.version != m.version {
                    return Err(ExtError::new(ErrorCode::AlreadyInstalled, "This version of the extension is already waiting for approval."));
                }
            }
            Ok(existing)
        })();
        let existing = match checked {
            Ok(e) => e,
            Err(e) => {
                package::discard(staged);
                return Err(e);
            }
        };
        let ask_more = existing.as_ref().is_some_and(|e| asks_for_more(&e.manifest, &m));
        let token = uuid::Uuid::now_v7().to_string();
        let mut waiting = self.waiting();
        while waiting.len() >= MAX_PENDING {
            package::discard(waiting.remove(0).1);
        }
        waiting.push((token.clone(), staged));
        Ok(StagePreview { token, manifest: m, installed_version: existing.map(|e| e.version), dev, asks_for_more: ask_more })
    }

    /// Installs the package waiting under `token` with the permissions the user approved. Grants that do not fit what
    /// the extension asked for are refused and the package keeps waiting, so nothing is installed on a bad request.
    pub fn confirm(&self, token: &str, grants: &[Grant], enable: bool) -> ExtResult<InstallReport> {
        let staged = {
            let mut waiting = self.waiting();
            let i = waiting.iter().position(|(t, _)| t == token).ok_or_else(gone)?;
            check_grants_fit(&waiting[i].1.manifest, grants)?;
            waiting.remove(i).1
        };
        let (id, version) = (staged.manifest.id.clone(), staged.manifest.version.clone());
        let (json, tree, pkg) = (staged.manifest_json.clone(), staged.tree_hash.clone(), staged.package_hash.clone());
        let dev = staged.dev;
        if dev {
            package::commit_replace(staged, &self.root)?;
        } else {
            package::commit(staged, &self.root)?;
        }
        let mut reg = self.reg()?;
        let recorded = match reg.record_install(&json, &tree, &pkg, if dev { "dev" } else { "file" }) {
            Ok(r) => r,
            Err(e) => {
                let _ = std::fs::remove_dir_all(package::version_dir(&self.root, &id, &version));
                return Err(e);
            }
        };
        let mut reset_settings = recorded.reset_settings.clone();
        match recorded.outcome {
            InstallOutcome::Installed => {
                reg.set_grants(&id, grants)?;
                if enable {
                    reg.set_enabled(&id, true, &self.app_version)?;
                }
            }
            // The user approved the new permissions in the same prompt, so the update can go live now.
            InstallOutcome::PendingApproval => reset_settings = reg.approve_pending(&id, grants)?,
            InstallOutcome::Updated => {}
        }
        Ok(InstallReport { info: reg.get(&id)?, outcome: recorded.outcome, reset_settings })
    }

    pub fn cancel(&self, token: &str) {
        let mut waiting = self.waiting();
        if let Some(i) = waiting.iter().position(|(t, _)| t == token) {
            package::discard(waiting.remove(i).1);
        }
    }

    /// The storage area for a call, after checking the grant. `world` selects a per-book area, which is allowed only for
    /// books the extension may read (`book.read` scope), since a book area is a book-shaped thing; `None` is the
    /// extension's global area. Storage itself has no book scope.
    #[cfg(test)]
    pub fn storage_scope_for_test(&self, id: &str, world: Option<&str>) -> ExtResult<String> {
        self.storage_scope(id, world)
    }

    fn storage_scope(&self, id: &str, world: Option<&str>) -> ExtResult<String> {
        let reg = self.reg()?;
        reg.scope_for(id, Permission::Storage).ok_or_else(|| ExtError::new(ErrorCode::PermissionDenied, "This extension doesn't have permission to store data."))?;
        match world {
            None => Ok(String::new()),
            Some(w) if reg.scope_for(id, Permission::BookRead).is_some_and(|s| s.permits_world(w)) => Ok(w.to_string()),
            Some(_) => Err(ExtError::new(ErrorCode::PermissionDenied, "This extension may not store data for that book.")),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct StagePreview {
    pub token: String,
    pub manifest: Manifest,
    /// The version already installed, if this is an update.
    pub installed_version: Option<String>,
    /// Loaded from a folder by a developer.
    pub dev: bool,
    /// An update that asks for something the installed version did not: show the prompt again.
    pub asks_for_more: bool,
}

#[derive(Debug, Serialize)]
pub struct InstallReport {
    pub info: ExtensionInfo,
    pub outcome: InstallOutcome,
    /// Settings an update could not carry over, so the user can be told.
    pub reset_settings: Vec<String>,
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn unb64(s: &str) -> ExtResult<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(s).map_err(|_| ExtError::new(ErrorCode::InvalidParams, "That value is not valid."))
}

#[tauri::command]
pub fn ext_list(state: State<'_, ExtState>) -> ExtResult<Vec<ExtensionInfo>> {
    state.reg()?.list()
}

/// The address of an enabled extension's entry page, for the host to put in its frame. Refused for anything else.
#[tauri::command]
pub fn ext_frame_url(state: State<'_, ExtState>, id: String) -> ExtResult<String> {
    let info = state.reg()?.get(&id)?;
    if !info.enabled {
        return Err(ExtError::new(ErrorCode::PermissionDenied, "That extension is switched off."));
    }
    Ok(format!("{}/{}/{}/", super::scheme::origin(), info.id, info.version))
}

#[tauri::command]
pub fn ext_stage_file(state: State<'_, ExtState>, path: String) -> ExtResult<StagePreview> {
    state.stage(Path::new(&path))
}

/// Developer install from a folder (shows the "developer extension" badge).
#[tauri::command]
pub fn ext_stage_dir(state: State<'_, ExtState>, path: String) -> ExtResult<StagePreview> {
    state.stage_dir(Path::new(&path))
}

#[tauri::command]
pub fn ext_confirm_install(state: State<'_, ExtState>, token: String, grants: Vec<Grant>, enable: bool) -> ExtResult<InstallReport> {
    state.confirm(&token, &grants, enable)
}

#[tauri::command]
pub fn ext_cancel_install(state: State<'_, ExtState>, token: String) {
    state.cancel(&token);
}

#[tauri::command]
pub fn ext_set_enabled(state: State<'_, ExtState>, id: String, enabled: bool) -> ExtResult<ExtensionInfo> {
    let mut r = state.reg()?;
    r.set_enabled(&id, enabled, &state.app_version)?;
    r.get(&id)
}

#[tauri::command]
pub fn ext_set_grants(state: State<'_, ExtState>, id: String, grants: Vec<Grant>) -> ExtResult<ExtensionInfo> {
    let mut r = state.reg()?;
    r.set_grants(&id, &grants)?;
    r.get(&id)
}

#[tauri::command]
pub fn ext_remove(state: State<'_, ExtState>, id: String, keep_data: bool) -> ExtResult<()> {
    state.reg()?.remove(&id, keep_data, &state.root)
}

#[tauri::command]
pub fn ext_settings_get(state: State<'_, ExtState>, id: String) -> ExtResult<std::collections::BTreeMap<String, serde_json::Value>> {
    state.reg()?.settings(&id)
}

#[tauri::command]
pub fn ext_setting_set(state: State<'_, ExtState>, id: String, key: String, value: serde_json::Value) -> ExtResult<serde_json::Value> {
    state.reg()?.set_setting(&id, &key, &value)
}

#[tauri::command]
pub fn ext_settings_reset(state: State<'_, ExtState>, id: String) -> ExtResult<()> {
    state.reg()?.reset_settings(&id)
}

// Storage values cross the channel as base64 text for now; large indexes read through `ext_storage_get_range`.

#[tauri::command]
pub fn ext_storage_get(state: State<'_, ExtState>, id: String, world: Option<String>, key: String) -> ExtResult<Option<String>> {
    let scope = state.storage_scope(&id, world.as_deref())?;
    Ok(state.reg()?.kv_get(&id, &scope, &key)?.map(|v| b64(&v)))
}

#[tauri::command]
pub fn ext_storage_get_range(state: State<'_, ExtState>, id: String, world: Option<String>, key: String, offset: usize, length: usize) -> ExtResult<Option<String>> {
    let scope = state.storage_scope(&id, world.as_deref())?;
    Ok(state.reg()?.kv_get_range(&id, &scope, &key, offset, length)?.map(|v| b64(&v)))
}

#[tauri::command]
pub fn ext_storage_set(state: State<'_, ExtState>, id: String, world: Option<String>, key: String, value: String) -> ExtResult<()> {
    let scope = state.storage_scope(&id, world.as_deref())?;
    let bytes = unb64(&value)?;
    state.reg()?.kv_set(&id, &scope, &key, &bytes)
}

#[tauri::command]
pub fn ext_storage_delete(state: State<'_, ExtState>, id: String, world: Option<String>, key: String) -> ExtResult<bool> {
    let scope = state.storage_scope(&id, world.as_deref())?;
    state.reg()?.kv_delete(&id, &scope, &key)
}

#[tauri::command]
pub fn ext_storage_list(state: State<'_, ExtState>, id: String, world: Option<String>, prefix: String, cursor: Option<String>, limit: usize) -> ExtResult<Vec<String>> {
    let scope = state.storage_scope(&id, world.as_deref())?;
    state.reg()?.kv_list(&id, &scope, &prefix, cursor.as_deref(), limit)
}

#[tauri::command]
pub fn ext_storage_usage(state: State<'_, ExtState>, id: String) -> ExtResult<i64> {
    state.storage_scope(&id, None)?;
    state.reg()?.usage(&id)
}
