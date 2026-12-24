//! The service: status, guided setup (pull), and the three calls extensions get (`status`, `embed`, `chat`).

use super::client::{ChatEvent, ChatMessage, ChatParams, Endpoint, InstalledModel, OllamaClient, Probe, PullLine};
use super::config;
use super::models::{self, Plan, DEFAULT_OUTPUT_TOKENS, MAX_OUTPUT_TOKENS};
use super::{AiError, ErrorCode};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const DOWNLOAD_URL: &str = "https://ollama.com/download";
/// The app itself; always allowed (see `authorize`). Extension ids are reverse-DNS with a dot, so none can equal this.
pub const HOST_CALLER: &str = "host";

pub const MAX_EMBED_TEXTS: usize = 64;
pub const MAX_EMBED_CHARS_PER_TEXT: usize = 20_000;
pub const MAX_EMBED_CHARS_TOTAL: usize = 200_000;
pub const MAX_CHAT_MESSAGES: usize = 64;
const MAX_CONCURRENT_EMBEDS: u32 = 2;

/// What the service needs to know about the machine, behind a trait so tests can say "a 4 GB laptop" or "Ollama is
/// installed but not running" without being one.
pub trait Machine: Send + Sync {
    fn total_ram_bytes(&self) -> u64;
    /// Free space on the disk that holds Ollama's models, when it can be found.
    fn free_disk_bytes(&self) -> Option<u64>;
    /// Whether an Ollama install is present (so "not running" can be told apart from "not installed").
    fn ollama_installed(&self) -> bool;
    /// Starts Ollama where the platform allows. Returns whether a start was attempted.
    fn start_ollama(&self) -> bool;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Embedding,
    Chat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelNeed {
    pub role: Role,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum SetupStep {
    InstallOllama { download_url: String },
    StartOllama { can_auto_start: bool },
    UpdateOllama { found: String, download_url: String },
    DownloadModels { models: Vec<ModelNeed>, total_bytes: u64, free_disk_bytes: Option<u64> },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum Unavailable {
    TooLittleMemory { ram_gb: f64, needed_gb: f64 },
    /// `OLLAMA_HOST` names another computer.
    RemoteEndpoint,
    /// Something that is not Ollama answers on Ollama's port.
    PortInUse,
}

/// What an extension sees from `ai.status()` is `Ready`/not, plus the opaque id; the richer shape is for the app's own
/// setup screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AiStatus {
    /// `embedding_id` is opaque and changes whenever the embedding model's files do (a re-pull, an update), so an index
    /// built under an older id is known to be stale. It is not the model's name.
    Ready { embedding_id: String },
    NeedsSetup { #[serde(flatten)] step: SetupStep },
    Unavailable { #[serde(flatten)] why: Unavailable },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Preparing,
    Downloading,
    Verifying,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PullEvent {
    /// `overall_*` span every model still to download, so the UI can show one bar.
    Progress { role: Role, phase: Phase, completed: u64, total: u64, overall_completed: u64, overall_total: u64 },
    ModelDone { role: Role },
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChatModelInfo {
    pub tag: String,
    pub size_bytes: u64,
    pub recommended: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChatChoices {
    pub models: Vec<ChatModelInfo>,
    /// The tag in use; empty when there is no plan.
    pub selected: String,
    pub custom: bool,
    pub fell_back_from: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbedKind {
    Query,
    Document,
}

#[derive(Debug, Clone, Default)]
pub struct ChatOptions {
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChatDone {
    pub prompt_tokens: u64,
    pub output_tokens: u64,
    /// The prompt came close enough to the context window that the model may have dropped the start of it.
    pub truncated: bool,
}

#[derive(Default)]
struct Usage {
    chat: bool,
    embeds: u32,
}

type Limits = Arc<Mutex<HashMap<String, Usage>>>;

/// Held for the length of a request; dropping it (finished, failed, or the task aborted) frees the caller's slot.
pub(crate) struct Slot {
    limits: Limits,
    caller: String,
    chat: bool,
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Ok(mut m) = self.limits.lock()
            && let Some(u) = m.get_mut(&self.caller)
        {
            if self.chat {
                u.chat = false;
            } else {
                u.embeds = u.embeds.saturating_sub(1);
            }
        }
    }
}

pub struct LocalAi {
    endpoint: Result<Endpoint, AiError>,
    client: Option<OllamaClient>,
    dir: PathBuf,
    machine: Box<dyn Machine>,
    limits: Limits,
    /// Who may call besides the app itself. `None` (tests, or before the registry exists) means nobody.
    grants: Option<Arc<dyn crate::extensions::registry::Grants>>,
}

pub fn embedding_id(tag: &str, digest: &str) -> String {
    let h = Sha256::digest(format!("inkally-embedding-v1|{tag}|{digest}").as_bytes());
    h.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

fn gb(bytes: u64) -> f64 {
    ((bytes as f64 / models::GIB as f64) * 10.0).round() / 10.0
}

impl LocalAi {
    pub fn new(dir: PathBuf, endpoint: Result<Endpoint, AiError>, machine: Box<dyn Machine>) -> LocalAi {
        let client = endpoint.as_ref().ok().map(OllamaClient::new);
        LocalAi { endpoint, client, dir, machine, limits: Arc::default(), grants: None }
    }

    /// Lets extensions the user has enabled and granted `ai` use the service.
    pub fn with_grants(mut self, grants: Arc<dyn crate::extensions::registry::Grants>) -> LocalAi {
        self.grants = Some(grants);
        self
    }

    fn client(&self) -> Result<&OllamaClient, AiError> {
        self.client.as_ref().ok_or_else(|| self.endpoint.clone().unwrap_err())
    }

    /// The models in use: the user's own chat choice if they made one, else the stored choice if it is still in the
    /// table, else the best fit for this machine's RAM.
    pub fn plan(&self) -> Option<Plan> {
        let cfg = config::load(&self.dir);
        if cfg.chat_custom
            && let (Some(tag), Some(num_ctx)) = (&cfg.chat, cfg.chat_num_ctx)
        {
            return Some(Plan { embed: &models::EMBED, chat: models::ChatPlan { tag: tag.clone(), num_ctx, size_bytes: None } });
        }
        if let (Some(e), Some(c)) = (&cfg.embed, &cfg.chat)
            && let Some(p) = models::plan_for_tags(e, c)
        {
            return Some(p);
        }
        models::choose(self.machine.total_ram_bytes())
    }

    pub async fn status(&self) -> AiStatus {
        let client = match self.client() {
            Ok(c) => c,
            Err(_) => return AiStatus::Unavailable { why: Unavailable::RemoteEndpoint },
        };
        let Some(mut plan) = self.plan() else {
            return too_little_memory(self.machine.total_ram_bytes());
        };
        match client.probe().await {
            Probe::Down => {
                if self.machine.ollama_installed() {
                    AiStatus::NeedsSetup { step: SetupStep::StartOllama { can_auto_start: true } }
                } else {
                    AiStatus::NeedsSetup { step: SetupStep::InstallOllama { download_url: DOWNLOAD_URL.into() } }
                }
            }
            Probe::NotOllama => AiStatus::Unavailable { why: Unavailable::PortInUse },
            Probe::Up { version } => {
                if !super::client::version_supported(&version) {
                    return AiStatus::NeedsSetup { step: SetupStep::UpdateOllama { found: version, download_url: DOWNLOAD_URL.into() } };
                }
                let installed = match client.list_models().await {
                    Ok(m) => m,
                    // Ollama answered the version probe a moment ago; if the list fails it is restarting. Treat as not running yet.
                    Err(_) => return AiStatus::NeedsSetup { step: SetupStep::StartOllama { can_auto_start: false } },
                };
                // A custom chat model that has been removed from Ollama: go back to the recommendation and remember why.
                let cfg = config::load(&self.dir);
                if cfg.chat_custom && cfg.chat.as_deref() == Some(plan.chat.tag.as_str()) && plan.chat.size_bytes.is_none() && !installed.iter().any(|m| m.name == plan.chat.tag) {
                    let next = config::Config { chat: None, chat_custom: false, chat_num_ctx: None, fell_back_from: Some(plan.chat.tag.clone()), ..cfg };
                    let _ = config::save(&self.dir, &next);
                    plan = match self.plan() {
                        Some(p) => p,
                        None => return too_little_memory(self.machine.total_ram_bytes()),
                    };
                }
                let missing = missing_models(&plan, &installed);
                if !missing.is_empty() {
                    let total_bytes = missing.iter().map(|m| m.size_bytes).sum();
                    return AiStatus::NeedsSetup {
                        step: SetupStep::DownloadModels { models: missing, total_bytes, free_disk_bytes: self.machine.free_disk_bytes() },
                    };
                }
                let digest = installed.iter().find(|m| m.name == plan.embed.tag).map(|m| m.digest.as_str()).unwrap_or("");
                AiStatus::Ready { embedding_id: embedding_id(plan.embed.tag, digest) }
            }
        }
    }

    /// The installed models that can chat (other than the embedding model), the one in use, and whether it was chosen by
    /// the user. The recommendation for this machine, if installed, comes first; the rest are by name.
    pub async fn chat_choices(&self) -> Result<ChatChoices, AiError> {
        let client = self.client()?;
        let installed = client.list_models().await?;
        let recommended = models::choose(self.machine.total_ram_bytes()).map(|p| p.chat.tag);
        let mut out = Vec::new();
        for m in installed.iter().filter(|m| m.name != models::EMBED.tag) {
            // A model whose details cannot be read is left out rather than offered.
            if client.show(&m.name).await.is_ok_and(|f| f.can_chat && models::custom_window(f.context_length) >= models::CUSTOM_MIN_CTX) {
                out.push(ChatModelInfo { tag: m.name.clone(), size_bytes: m.size, recommended: recommended.as_deref() == Some(m.name.as_str()) });
            }
        }
        out.sort_by(|a, b| b.recommended.cmp(&a.recommended).then_with(|| a.tag.cmp(&b.tag)));
        let cfg = config::load(&self.dir);
        let plan = self.plan();
        Ok(ChatChoices {
            models: out,
            selected: plan.as_ref().map(|p| p.chat.tag.clone()).unwrap_or_default(),
            custom: plan.as_ref().is_some_and(|p| p.chat.size_bytes.is_none()),
            fell_back_from: cfg.fell_back_from,
        })
    }

    /// Chooses the chat model from those installed (`Some`), or goes back to the recommendation (`None`). The embedding
    /// model is never changed. Nothing is stored unless the choice is valid.
    pub async fn set_chat_model(&self, tag: Option<String>) -> Result<(), AiError> {
        let mut cfg = config::load(&self.dir);
        // Choosing the model the table recommends for this machine is the same as having no choice: keep the table's window.
        let recommended = models::choose(self.machine.total_ram_bytes()).map(|p| p.chat.tag);
        let tag = tag.filter(|t| recommended.as_deref() != Some(t.as_str()));
        match tag {
            None => {
                cfg.chat = None;
                cfg.chat_custom = false;
                cfg.chat_num_ctx = None;
                cfg.fell_back_from = None;
            }
            Some(tag) => {
                let client = self.client()?;
                let installed = client.list_models().await?;
                if tag == models::EMBED.tag || !installed.iter().any(|m| m.name == tag) {
                    return Err(AiError::new(ErrorCode::ModelUnavailable, "That model isn't installed in Ollama."));
                }
                let facts = client.show(&tag).await?;
                if !facts.can_chat {
                    return Err(AiError::new(ErrorCode::InvalidParams, "That model can't chat."));
                }
                let ctx = models::custom_window(facts.context_length);
                if ctx < models::CUSTOM_MIN_CTX {
                    return Err(AiError::new(ErrorCode::InvalidParams, "That model can only read a little text at once."));
                }
                cfg.chat = Some(tag);
                cfg.chat_custom = true;
                cfg.chat_num_ctx = Some(ctx);
                cfg.fell_back_from = None;
            }
        }
        config::save(&self.dir, &cfg).map_err(|e| AiError::new(ErrorCode::Internal, format!("Couldn't save the choice: {e}")))
    }

    /// Tries to start Ollama; the caller then polls `status`. Returns whether a start was attempted.
    pub fn start_ollama(&self) -> bool {
        self.machine.start_ollama()
    }

    /// Downloads whatever the plan is missing, one model at a time, reporting progress. Safe to cancel by dropping the
    /// future and to run again: Ollama resumes partial layers.
    pub async fn pull_missing(&self, on_event: &mut (dyn FnMut(PullEvent) + Send)) -> Result<(), AiError> {
        let client = self.client()?;
        let plan = self.plan().ok_or_else(|| AiError::new(ErrorCode::Unavailable, "This computer doesn't have enough memory for the local AI."))?;
        if !matches!(client.probe().await, Probe::Up { .. }) {
            return Err(AiError::new(ErrorCode::OllamaStopped, "Ollama isn't running. Open it, then try again."));
        }
        let installed = client.list_models().await?;
        let missing = missing_models(&plan, &installed);
        let overall_total: u64 = missing.iter().map(|m| m.size_bytes).sum();
        if overall_total > 0
            && let Some(free) = self.machine.free_disk_bytes()
        {
            // 10% headroom plus 1 GiB for the working space Ollama uses while verifying.
            let need = overall_total + overall_total / 10 + models::GIB;
            if free < need {
                return Err(AiError::new(
                    ErrorCode::DiskFull,
                    format!("The download needs about {} GB of free disk space, and only {} GB is free.", gb(need), gb(free)),
                ));
            }
        }
        // Remember the choice now, so a later start on a bigger or smaller machine keeps the models the user has.
        let mut cfg = config::load(&self.dir);
        cfg.embed = Some(plan.embed.tag.into());
        if plan.chat.size_bytes.is_some() {
            cfg.chat = Some(plan.chat.tag.clone());
        }
        let _ = config::save(&self.dir, &cfg);

        let mut done_bytes = 0u64;
        for need in &missing {
            let tag = match need.role {
                Role::Embedding => plan.embed.tag,
                Role::Chat => &plan.chat.tag,
            };
            let role = need.role;
            let mut layers: HashMap<String, (u64, u64)> = HashMap::new();
            let mut last: Option<Instant> = None;
            let mut last_phase = Phase::Preparing;
            let base = done_bytes;
            let mut report = |line: PullLine| {
                let phase = phase_of(&line.status);
                if let (Some(d), Some(t)) = (&line.digest, line.total) {
                    layers.insert(d.clone(), (t, line.completed.unwrap_or(0)));
                }
                let (total, completed) = layers.values().fold((0, 0), |a, (t, c)| (a.0 + t, a.1 + c));
                // Throttled: Ollama sends many lines a second. A change of phase always goes through.
                if phase != last_phase || last.is_none_or(|t| t.elapsed() >= Duration::from_millis(150)) {
                    last = Some(Instant::now());
                    last_phase = phase;
                    let inner = completed.min(need.size_bytes);
                    on_event(PullEvent::Progress {
                        role,
                        phase,
                        completed,
                        total: total.max(need.size_bytes),
                        overall_completed: (base + inner).min(overall_total),
                        overall_total,
                    });
                }
            };
            client.pull(tag, &mut report).await?;
            done_bytes += need.size_bytes;
            on_event(PullEvent::ModelDone { role });
        }
        // Trust but verify: the pull said success, so the model must now be listed.
        let after = client.list_models().await?;
        if !missing_models(&plan, &after).is_empty() {
            return Err(AiError::new(ErrorCode::PullFailed, "The download finished but the model isn't available. Please try again."));
        }
        on_event(PullEvent::Done);
        Ok(())
    }

    /// The app itself may always call. Anyone else needs the user's `ai` grant, checked against the registry on every call
    /// (so switching an extension off or revoking the grant takes effect at once).
    fn authorize(&self, caller: &str) -> Result<(), AiError> {
        let granted = caller != HOST_CALLER && self.grants.as_ref().is_some_and(|g| g.allows(caller, crate::extensions::manifest::Permission::Ai));
        if caller == HOST_CALLER || granted {
            Ok(())
        } else {
            Err(AiError::new(ErrorCode::PermissionDenied, "This extension doesn't have permission to use the local AI."))
        }
    }

    pub(crate) fn acquire(&self, caller: &str, chat: bool) -> Result<Slot, AiError> {
        let mut m = self.limits.lock().unwrap();
        let u = m.entry(caller.to_string()).or_default();
        if chat {
            if u.chat {
                return Err(AiError::new(ErrorCode::RateLimited, "Another question is already being answered. Wait for it to finish or cancel it."));
            }
            u.chat = true;
        } else {
            if u.embeds >= MAX_CONCURRENT_EMBEDS {
                return Err(AiError::new(ErrorCode::RateLimited, "Too many requests at once. Try again in a moment."));
            }
            u.embeds += 1;
        }
        Ok(Slot { limits: self.limits.clone(), caller: caller.to_string(), chat })
    }

    pub async fn embed(&self, caller: &str, texts: Vec<String>, kind: EmbedKind) -> Result<Vec<Vec<f32>>, AiError> {
        self.authorize(caller)?;
        if texts.is_empty() || texts.len() > MAX_EMBED_TEXTS {
            return Err(AiError::new(ErrorCode::InvalidParams, format!("Send between 1 and {MAX_EMBED_TEXTS} texts at a time.")));
        }
        let total: usize = texts.iter().map(|t| t.chars().count()).sum();
        if texts.iter().any(|t| t.chars().count() > MAX_EMBED_CHARS_PER_TEXT) || total > MAX_EMBED_CHARS_TOTAL {
            return Err(AiError::new(ErrorCode::TooLarge, "That text is too long to process at once. Send smaller pieces."));
        }
        let plan = self.plan().ok_or_else(not_available)?;
        let prefix = match kind {
            EmbedKind::Query => plan.embed.query_prefix,
            EmbedKind::Document => plan.embed.document_prefix,
        };
        let inputs: Vec<String> = texts.iter().map(|t| format!("{prefix}{t}")).collect();
        let _slot = self.acquire(caller, false)?;
        self.client()?.embed(plan.embed.tag, &inputs, plan.embed.num_ctx).await.map_err(unavailable_if_missing)
    }

    pub async fn chat(
        &self,
        caller: &str,
        messages: Vec<ChatMessage>,
        options: ChatOptions,
        on_text: &mut (dyn FnMut(String) + Send),
    ) -> Result<ChatDone, AiError> {
        self.authorize(caller)?;
        let plan = self.plan().ok_or_else(not_available)?;
        if messages.is_empty() || messages.len() > MAX_CHAT_MESSAGES {
            return Err(AiError::new(ErrorCode::InvalidParams, format!("Send between 1 and {MAX_CHAT_MESSAGES} messages.")));
        }
        if messages.iter().any(|m| !matches!(m.role.as_str(), "system" | "user" | "assistant")) {
            return Err(AiError::new(ErrorCode::InvalidParams, "Each message must come from \"system\", \"user\" or \"assistant\"."));
        }
        if let Some(t) = options.temperature
            && !(0.0..=2.0).contains(&t)
        {
            return Err(AiError::new(ErrorCode::InvalidParams, "Temperature must be between 0 and 2."));
        }
        let chars: usize = messages.iter().map(|m| m.content.chars().count()).sum();
        if chars > plan.chat.max_input_chars() {
            return Err(AiError::new(ErrorCode::TooLarge, "That is more text than the local AI can read at once. Send fewer or shorter passages."));
        }
        let _slot = self.acquire(caller, true)?;
        let params = ChatParams {
            temperature: options.temperature,
            num_predict: options.max_tokens.unwrap_or(DEFAULT_OUTPUT_TOKENS).clamp(1, MAX_OUTPUT_TOKENS),
            num_ctx: plan.chat.num_ctx,
        };
        let mut done = None;
        let mut sink = |e: ChatEvent| match e {
            ChatEvent::Text(t) => on_text(t),
            ChatEvent::Done { prompt_tokens, output_tokens, .. } => {
                done = Some(ChatDone { prompt_tokens, output_tokens, truncated: prompt_tokens + 16 >= plan.chat.num_ctx as u64 });
            }
        };
        self.client()?.chat(&plan.chat.tag, &messages, &params, &mut sink).await.map_err(unavailable_if_missing)?;
        done.ok_or_else(|| AiError::new(ErrorCode::OllamaStopped, "The local AI stopped before it finished."))
    }
}

fn too_little_memory(ram: u64) -> AiStatus {
    AiStatus::Unavailable { why: Unavailable::TooLittleMemory { ram_gb: gb(ram), needed_gb: gb(models::min_ram_bytes()) } }
}

fn not_available() -> AiError {
    AiError::new(ErrorCode::Unavailable, "This computer doesn't have enough memory for the local AI.")
}

/// A model that is not installed is, to an extension, simply "local AI isn't ready": it must not learn model names.
fn unavailable_if_missing(e: AiError) -> AiError {
    if e.code == ErrorCode::ModelUnavailable {
        AiError::new(ErrorCode::Unavailable, "The local AI isn't set up yet.")
    } else {
        e
    }
}

fn missing_models(plan: &Plan, installed: &[InstalledModel]) -> Vec<ModelNeed> {
    let has = |tag: &str| installed.iter().any(|m| m.name == tag);
    let mut out = Vec::new();
    if !has(plan.embed.tag) {
        out.push(ModelNeed { role: Role::Embedding, size_bytes: plan.embed.size_bytes });
    }
    if let Some(size_bytes) = plan.chat.size_bytes
        && !has(&plan.chat.tag)
    {
        out.push(ModelNeed { role: Role::Chat, size_bytes });
    }
    out
}

fn phase_of(status: &str) -> Phase {
    let s = status.to_lowercase();
    if s.starts_with("pulling manifest") {
        Phase::Preparing
    } else if s.starts_with("pulling") {
        Phase::Downloading
    } else {
        Phase::Verifying // "verifying sha256 digest", "writing manifest", "removing unused layers", "success"
    }
}

/// The real machine.
pub struct RealMachine;

impl RealMachine {
    fn models_dir() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("OLLAMA_MODELS")
            && !p.trim().is_empty()
        {
            return Some(PathBuf::from(p));
        }
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
        Some(PathBuf::from(home).join(".ollama"))
    }

    fn candidate_paths() -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = Vec::new();
        if cfg!(target_os = "macos") {
            v.push("/Applications/Ollama.app".into());
            v.push("/usr/local/bin/ollama".into());
            v.push("/opt/homebrew/bin/ollama".into());
        } else if cfg!(target_os = "windows") {
            if let Some(l) = std::env::var_os("LOCALAPPDATA") {
                v.push(PathBuf::from(&l).join("Programs").join("Ollama").join("ollama.exe"));
                v.push(PathBuf::from(&l).join("Programs").join("Ollama").join("ollama app.exe"));
            }
        } else {
            v.push("/usr/local/bin/ollama".into());
            v.push("/usr/bin/ollama".into());
        }
        v
    }
}

impl Machine for RealMachine {
    fn total_ram_bytes(&self) -> u64 {
        // If the memory size cannot be read, assume the smallest supported machine: the smallest model runs everywhere
        // the feature is offered at all, and the user is not told "unavailable" over a failed read.
        match sysinfo::System::new() {
            Ok(mut s) => {
                s.refresh_memory();
                s.total_memory()
            }
            Err(_) => models::min_ram_bytes(),
        }
    }

    fn free_disk_bytes(&self) -> Option<u64> {
        let mut dir = Self::models_dir()?;
        while !dir.exists() {
            dir = dir.parent()?.to_path_buf();
        }
        // `statvfs`/`GetDiskFreeSpaceEx` numbers, the same ones `df` shows. Not the "purgeable" figure some libraries add
        // on macOS: space the OS may or may not free in time is not space a 9 GB download can count on.
        fs4::available_space(&dir).ok()
    }

    fn ollama_installed(&self) -> bool {
        Self::candidate_paths().iter().any(|p| p.exists())
            || std::env::var_os("PATH").is_some_and(|paths| {
                std::env::split_paths(&paths).any(|d| d.join(if cfg!(windows) { "ollama.exe" } else { "ollama" }).exists())
            })
    }

    fn start_ollama(&self) -> bool {
        use std::process::{Command, Stdio};
        let quiet = |c: &mut Command| c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok();
        if cfg!(target_os = "macos") && std::path::Path::new("/Applications/Ollama.app").exists() {
            return quiet(Command::new("open").args(["-a", "Ollama"]));
        }
        if cfg!(target_os = "windows")
            && let Some(l) = std::env::var_os("LOCALAPPDATA")
        {
            let app = PathBuf::from(l).join("Programs").join("Ollama").join("ollama app.exe");
            if app.exists() {
                return quiet(&mut Command::new(app));
            }
        }
        // `ollama serve` keeps running after this app closes, which is what the user wants from a background service.
        quiet(Command::new("ollama").arg("serve"))
    }
}
