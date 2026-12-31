//! Audinium audio engine.
//!
//! All real-time audio code and all calls to Windows audio APIs live here.
//! The UI layer never calls audio APIs directly.

pub mod error;
pub mod system;

pub use error::{Error, Result};

/// Engine crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_not_empty() {
        assert!(!VERSION.is_empty());
    }
}
