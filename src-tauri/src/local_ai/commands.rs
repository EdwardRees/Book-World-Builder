//! Tauri commands for the local-model service. Plain `#[tauri::command]` functions registered in `lib.rs`; they are
//! **not** entries of `wf_commands!`, which would compile them into the web build.
//!
//! Long jobs (a download, a chat) run in a spawned task whose handle is kept, so cancelling aborts the network read at
//! once. Progress and text reach the UI through a `Channel`.

use super::client::ChatMessage;
use super::service::{AiStatus, ChatChoices, ChatDone, ChatOptions, EmbedKind, LocalAi, PullEvent};
use super::{AiError, ErrorCode};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::async_runtime::JoinHandle;
use tauri::ipc::Channel;
use tauri::State;

/// Every command in this file, for the guard test in `dispatch.rs` (which wants each registered command to be in the
/// web dispatch table or on a desktop-only list). Kept here rather than in the shared `DESKTOP_ONLY` so that no local-AI
/// name is compiled into the web build.
#[cfg(test)]
pub const COMMAND_NAMES: &[&str] = &[
    "local_ai_status",
    "local_ai_start_ollama",
    "local_ai_pull",
    "local_ai_cancel_pull",
    "ai_embed",
    "ai_chat",
    "ai_cancel_chat",
    "local_ai_chat_choices",
    "local_ai_set_chat_model",
];

pub struct AiState {
    pub ai: Arc<LocalAi>,
    pull: Mutex<Option<JoinHandle<()>>>,
    chats: Mutex<HashMap<u64, JoinHandle<()>>>,
}

impl AiState {
    pub fn new(ai: LocalAi) -> AiState {
        AiState { ai: Arc::new(ai), pull: Mutex::new(None), chats: Mutex::new(HashMap::new()) }
    }
}

/// Runs `job` as a task, hands its result back through a channel, and keeps the handle so it can be aborted. An
/// aborted task drops its sender, which is how the caller learns it was cancelled.
async fn run_cancellable<T: Send + 'static>(
    store: impl FnOnce(JoinHandle<()>),
    job: impl std::future::Future<Output = Result<T, AiError>> + Send + 'static,
) -> Result<T, AiError> {
    let (tx, mut rx) = tauri::async_runtime::channel::<Result<T, AiError>>(1);
    let handle = tauri::async_runtime::spawn(async move {
        let _ = tx.send(job.await).await;
    });
    store(handle);
    rx.recv().await.unwrap_or_else(|| Err(AiError::new(ErrorCode::Cancelled, "Cancelled.")))
}

#[tauri::command]
pub async fn local_ai_status(state: State<'_, AiState>) -> Result<AiStatus, AiError> {
    Ok(state.ai.status().await)
}

#[tauri::command]
pub async fn local_ai_chat_choices(state: State<'_, AiState>) -> Result<ChatChoices, AiError> {
    state.ai.chat_choices().await
}

/// `None` goes back to the model recommended for this computer.
#[tauri::command]
pub async fn local_ai_set_chat_model(state: State<'_, AiState>, tag: Option<String>) -> Result<(), AiError> {
    state.ai.set_chat_model(tag).await
}

#[tauri::command]
pub fn local_ai_start_ollama(state: State<'_, AiState>) -> bool {
    state.ai.start_ollama()
}

#[tauri::command]
pub async fn local_ai_pull(state: State<'_, AiState>, on_event: Channel<PullEvent>) -> Result<(), AiError> {
    let ai = state.ai.clone();
    let result = run_cancellable(
        |h| *state.pull.lock().unwrap() = Some(h),
        async move {
            let mut send = |e: PullEvent| {
                let _ = on_event.send(e);
            };
            ai.pull_missing(&mut send).await
        },
    )
    .await;
    *state.pull.lock().unwrap() = None;
    result
}

#[tauri::command]
pub fn local_ai_cancel_pull(state: State<'_, AiState>) {
    if let Some(h) = state.pull.lock().unwrap().take() {
        h.abort();
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbedKindArg {
    Query,
    Document,
}

/// Host-only entry (the broker will call it on behalf of extensions once the registry exists; see
/// `LocalAi::authorize`). `caller` is `"host"` for the app itself.
#[tauri::command]
pub async fn ai_embed(state: State<'_, AiState>, caller: String, texts: Vec<String>, kind: EmbedKindArg) -> Result<Vec<Vec<f32>>, AiError> {
    let kind = match kind {
        EmbedKindArg::Query => EmbedKind::Query,
        EmbedKindArg::Document => EmbedKind::Document,
    };
    state.ai.embed(&caller, texts, kind).await
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatStreamEvent {
    Text { text: String },
    Done(ChatDone),
}

#[derive(Debug, Deserialize, Default)]
pub struct ChatOptionsArg {
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
}

#[tauri::command]
pub async fn ai_chat(
    state: State<'_, AiState>,
    caller: String,
    request_id: u64,
    messages: Vec<ChatMessage>,
    options: Option<ChatOptionsArg>,
    on_event: Channel<ChatStreamEvent>,
) -> Result<(), AiError> {
    let ai = state.ai.clone();
    let o = options.unwrap_or_default();
    let options = ChatOptions { temperature: o.temperature, max_tokens: o.max_tokens };
    let events = on_event.clone();
    let result = run_cancellable(
        |h| {
            state.chats.lock().unwrap().insert(request_id, h);
        },
        async move {
            let mut text = |t: String| {
                let _ = events.send(ChatStreamEvent::Text { text: t });
            };
            ai.chat(&caller, messages, options, &mut text).await
        },
    )
    .await;
    state.chats.lock().unwrap().remove(&request_id);
    let done = result?;
    let _ = on_event.send(ChatStreamEvent::Done(done));
    Ok(())
}

#[tauri::command]
pub fn ai_cancel_chat(state: State<'_, AiState>, request_id: u64) {
    if let Some(h) = state.chats.lock().unwrap().remove(&request_id) {
        h.abort();
    }
}
