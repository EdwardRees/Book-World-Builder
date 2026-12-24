//! The chosen models, kept in `local_ai.json` in the app-data folder. Deliberately not in the shared `settings` table
//! (it travels with backups and exports, and a model chosen for one machine's RAM must not follow a backup to another).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub embed: Option<String>,
    #[serde(default)]
    pub chat: Option<String>,
    /// True when `chat` is a model the user picked from those installed, not one from the curated table.
    #[serde(default)]
    pub chat_custom: bool,
    /// The context window (tokens) used for a custom chat model.
    #[serde(default)]
    pub chat_num_ctx: Option<u32>,
    /// The custom model that went missing, remembered so the UI can say why the plan fell back.
    #[serde(default)]
    pub fell_back_from: Option<String>,
}

pub fn path(dir: &Path) -> PathBuf {
    dir.join("local_ai.json")
}

/// A missing or unreadable file is the same as no choice yet: the plan is chosen afresh.
pub fn load(dir: &Path) -> Config {
    std::fs::read_to_string(path(dir)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Written to a temp file and renamed, so a crash mid-write cannot leave half a file.
pub fn save(dir: &Path, cfg: &Config) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join("local_ai.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(cfg).expect("config serialises"))?;
    std::fs::rename(tmp, path(dir))
}
