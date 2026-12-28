//! Local-model service (desktop only). See `docs/superpowers/specs/2026-12-22-extensions-design.md` §5.2.
//!
//! Owns all communication with the user's Ollama, and offers extensions only `status`, `embed` and `chat`. Nothing here
//! is reachable from the web build: the module is `cfg(feature = "desktop")` and its commands are plain
//! `#[tauri::command]`s, never entries of `wf_commands!`.

pub mod client;
pub mod commands;
pub mod config;
pub mod models;
pub mod ndjson;
pub mod service;
#[cfg(test)]
mod tests;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    PermissionDenied,
    InvalidParams,
    TooLarge,
    RateLimited,
    Unavailable,
    Cancelled,
    Internal,
    /// Ollama is not reachable (closed, or the stream was cut).
    OllamaStopped,
    Offline,
    DiskFull,
    ModelUnavailable,
    PullFailed,
    /// The configured address is not this computer.
    RemoteEndpoint,
}

/// An error the UI and the extension API can show: a stable `code`, a plain-language `message`, and an optional raw
/// `detail` for a "details" disclosure (never shown by default).
#[derive(Debug, Clone, Serialize, thiserror::Error)]
#[error("{message}")]
pub struct AiError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl AiError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> AiError {
        AiError { code, message: message.into(), detail: None }
    }
    pub fn with_detail(mut self, detail: impl Into<String>) -> AiError {
        self.detail = Some(detail.into());
        self
    }
}
