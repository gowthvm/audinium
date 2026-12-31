//! Audinium audio engine.
//!
//! All real-time audio code and all calls to Windows audio APIs live here.
//! The UI layer never calls audio APIs directly.

pub mod automation;
pub mod backend;
pub mod config;
pub mod diagnostics;
pub mod dsp;
pub mod error;
#[cfg(windows)]
pub mod hotplug;
pub mod journal;
pub mod log;
pub mod model;
pub mod profiles;
pub mod recovery;
pub mod routing;
pub mod system;
pub mod updater;

pub use backend::{Backend, BackendCapabilities, BackendHandle};
pub use error::{Error, Result};
pub use hotplug::DeviceWatcher;
pub use model::*;
pub use routing::{RouteEvent, RouteManager, RouteManagerConfig};

/// Engine crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Environment variable that selects the backend at startup.
pub const BACKEND_ENV: &str = "AUDINIUM_BACKEND";

/// Default backend choice for v1: capture-and-re-render (ADR 0002).
pub fn default_backend_choice() -> BackendChoice {
    std::env::var(BACKEND_ENV)
        .ok()
        .and_then(|value| BackendChoice::parse(&value))
        .unwrap_or(BackendChoice::CaptureRender)
}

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
        BackendChoice::CaptureRender => {
            #[cfg(windows)]
            {
                Ok(Box::new(
                    backend::capture_render::CaptureRenderBackend::new()?,
                ))
            }
            #[cfg(not(windows))]
            {
                Err(Error::Platform(
                    "capture_render backend is only available on Windows".to_string(),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_not_empty() {
        assert!(!VERSION.is_empty());
    }

    #[test]
    fn default_backend_is_capture_render() {
        assert_eq!(BackendChoice::default(), BackendChoice::CaptureRender);
    }
}
