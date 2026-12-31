//! Typed errors for the audio engine.

use thiserror::Error;

/// Errors returned by the audio engine.
#[derive(Debug, Error)]
pub enum Error {
    /// A platform/system call failed.
    #[error("platform error: {0}")]
    Platform(String),
    /// A backend operation failed.
    #[error("backend error: {0}")]
    Backend(String),
    /// A device was not found.
    #[error("device not found: {0}")]
    DeviceNotFound(String),
    /// An app session was not found.
    #[error("app session not found: {0}")]
    SessionNotFound(String),
    /// The active backend does not support this operation.
    #[error("not supported by backend: {0}")]
    NotSupportedByBackend(&'static str),
    /// File or IO failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// Invalid or unreadable configuration.
    #[error("config error: {0}")]
    Config(String),
    /// Routing is disabled because safe mode is active.
    #[error("safe mode: {0}")]
    SafeMode(String),
}

/// Result type used by the audio engine.
pub type Result<T> = std::result::Result<T, Error>;
