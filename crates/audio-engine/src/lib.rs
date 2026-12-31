//! Audinium audio engine.
//!
//! All real-time audio code and all calls to Windows audio APIs live here.
//! The UI layer never calls audio APIs directly.

pub mod backend;
pub mod error;
pub mod model;
pub mod system;

pub use backend::Backend;
pub use error::{Error, Result};
pub use model::*;

/// Engine crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Create a backend for the given choice.
pub fn create_backend(choice: BackendChoice) -> Result<Box<dyn Backend>> {
    match choice {
        BackendChoice::PolicyConfig => {
            #[cfg(windows)]
            {
                Ok(Box::new(backend::policy_config::PolicyConfigBackend::new()))
            }
            #[cfg(not(windows))]
            {
                Err(Error::Platform(
                    "policy_config backend is only available on Windows".to_string(),
                ))
            }
        }
        BackendChoice::CaptureRender => Err(Error::NotSupportedByBackend(
            "capture_render backend is not available yet",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_not_empty() {
        assert!(!VERSION.is_empty());
    }
}
