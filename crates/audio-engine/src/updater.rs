//! Update client behind a feature flag.
//!
//! v1.0 makes no network calls. The `updater` Cargo feature is off by default.
//! When it is off, or `config.updates_enabled` is false, `check_for_update`
//! returns `UpdateStatus::Disabled` without touching the network.

use serde::{Deserialize, Serialize};

use crate::config::AppConfig;
use crate::error::{Error, Result};

/// Whether this build was compiled with the `updater` feature.
pub const UPDATER_FEATURE: bool = cfg!(feature = "updater");

/// Result of an update check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum UpdateStatus {
    /// Updates are off (feature flag off or config flag off). No network access.
    Disabled,
    /// An update is available.
    Available {
        /// New version.
        version: String,
        /// Download page.
        url: String,
    },
    /// Already up to date.
    UpToDate,
}

/// Check for an update.
///
/// Network access is only possible when BOTH the `updater` Cargo feature and
/// `config.updates_enabled` are on. This v1.0 tree ships no network client, so
/// even then it returns a typed error instead of calling out.
pub fn check_for_update(config: &AppConfig, _current_version: &str) -> Result<UpdateStatus> {
    if !UPDATER_FEATURE || !config.updates_enabled {
        return Ok(UpdateStatus::Disabled);
    }
    Err(Error::NotSupportedByBackend(
        "update client is not included in this build; see docs/updates.md to enable it",
    ))
}

#[cfg(test)]
#[allow(clippy::assertions_on_constants, clippy::bool_assert_comparison)]
mod tests {
    use super::*;

    #[test]
    fn update_check_is_disabled_by_default() {
        let config = AppConfig::default();
        assert!(!config.updates_enabled);
        assert_eq!(
            check_for_update(&config, "1.0.0").expect("check"),
            UpdateStatus::Disabled
        );
    }

    #[test]
    fn feature_flag_is_off_by_default() {
        assert_eq!(UPDATER_FEATURE, false);
    }
}
