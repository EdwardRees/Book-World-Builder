//! Extensions platform, Rust side (desktop only). See `docs/superpowers/specs/2026-12-22-extensions-platform-design.md`.
//!
//! This module owns what must not be trusted to JavaScript: reading and validating packages, the registry of what is
//! installed and what the user approved, each extension's private storage, and (later) serving extension frames. It lives
//! in its own SQLite file (`extensions.db`), never in the shared `MIGRATIONS`, so the web build and book data are untouched.

pub mod commands;
pub mod harden;
pub mod manifest;
pub mod package;
pub mod registry;
pub mod scheme;
#[cfg(test)]
mod tests;

use serde::Serialize;

/// The extension API versions this app can run. A manifest naming another is installable but cannot be enabled.
pub const SUPPORTED_API_VERSIONS: &[u32] = &[1];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidPackage,
    InvalidManifest,
    TooLarge,
    UnsupportedApi,
    AppTooOld,
    AlreadyInstalled,
    NotFound,
    PermissionDenied,
    QuotaExceeded,
    InvalidParams,
    Io,
    Internal,
}

/// A failure the UI can show: a stable `code` and a plain-language `message` (never a raw path or SQL text).
#[derive(Debug, Clone, Serialize, thiserror::Error)]
#[error("{message}")]
pub struct ExtError {
    pub code: ErrorCode,
    pub message: String,
}

impl ExtError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> ExtError {
        ExtError { code, message: message.into() }
    }
}

pub type ExtResult<T> = Result<T, ExtError>;

impl From<rusqlite::Error> for ExtError {
    fn from(_: rusqlite::Error) -> ExtError {
        ExtError::new(ErrorCode::Internal, "The extensions list could not be read or saved.")
    }
}

impl From<std::io::Error> for ExtError {
    fn from(_: std::io::Error) -> ExtError {
        ExtError::new(ErrorCode::Io, "The extension's files could not be read or written.")
    }
}
