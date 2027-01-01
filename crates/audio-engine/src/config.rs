//! Persistent configuration: routes, profiles, call mode, schedules, settings.
//!
//! The config file is human-readable JSON (`config.json`) in the config folder
//! (`%LOCALAPPDATA%\Audinium` by default). Every load validates the schema and
//! returns a clear, typed error for invalid files.

use std::collections::BTreeMap;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::journal::atomic_write;
use crate::model::{BackendChoice, RouteConfig};

/// Current config schema version.
pub const CONFIG_SCHEMA_VERSION: u32 = 1;

/// Theme override stored in config.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeSetting {
    /// Follow the Windows app theme.
    #[default]
    System,
    /// Always dark.
    Dark,
    /// Always light.
    Light,
}

/// Hotkey binding (e.g. for panic restore).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyBinding {
    /// Modifiers: ctrl, alt, shift, win.
    #[serde(default)]
    pub modifiers: Vec<String>,
    /// Key name, for example "R" or "Space".
    pub key: String,
}

impl HotkeyBinding {
    /// Validate that the binding names at least one modifier and a key.
    pub fn validate(&self) -> Result<()> {
        const MODIFIERS: [&str; 4] = ["ctrl", "alt", "shift", "win"];
        if self.key.trim().is_empty() {
            return Err(Error::Config("hotkey key cannot be empty".into()));
        }
        for modifier in &self.modifiers {
            if !MODIFIERS.contains(&modifier.to_ascii_lowercase().as_str()) {
                return Err(Error::Config(format!(
                    "unknown hotkey modifier: {modifier}"
                )));
            }
        }
        if self.modifiers.is_empty() {
            return Err(Error::Config(
                "hotkey needs at least one modifier (ctrl, alt, shift, win)".into(),
            ));
        }
        Ok(())
    }

    /// Human-readable form, e.g. `Ctrl+Alt+Shift+R`.
    pub fn display(&self) -> String {
        let mut parts: Vec<String> = self
            .modifiers
            .iter()
            .map(|m| match m.to_ascii_lowercase().as_str() {
                "ctrl" => "Ctrl".to_string(),
                "alt" => "Alt".to_string(),
                "shift" => "Shift".to_string(),
                "win" => "Win".to_string(),
                other => other.to_string(),
            })
            .collect();
        parts.push(self.key.to_ascii_uppercase());
        parts.join("+")
    }
}

/// All rebindable hotkeys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeysConfig {
    /// Global panic restore.
    pub panic_restore: HotkeyBinding,
    /// Open command palette.
    pub command_palette: HotkeyBinding,
    /// Cycle profiles.
    pub next_profile: HotkeyBinding,
}

impl Default for HotkeysConfig {
    fn default() -> Self {
        Self {
            panic_restore: HotkeyBinding {
                modifiers: vec!["ctrl".into(), "alt".into(), "shift".into()],
                key: "R".into(),
            },
            command_palette: HotkeyBinding {
                modifiers: vec!["ctrl".into()],
                key: "K".into(),
            },
            next_profile: HotkeyBinding {
                modifiers: vec!["ctrl".into(), "alt".into()],
                key: "P".into(),
            },
        }
    }
}

impl HotkeysConfig {
    /// Return pairs of (name, binding) for every hotkey.
    pub fn entries(&self) -> Vec<(&'static str, &HotkeyBinding)> {
        vec![
            ("panic_restore", &self.panic_restore),
            ("command_palette", &self.command_palette),
            ("next_profile", &self.next_profile),
        ]
    }

    /// Find a hotkey conflict: two actions bound to the same combination.
    pub fn find_conflict(&self) -> Option<(&'static str, &'static str)> {
        let entries = self.entries();
        for i in 0..entries.len() {
            for j in (i + 1)..entries.len() {
                let a = entries[i].1;
                let b = entries[j].1;
                if normalize_binding(a) == normalize_binding(b) {
                    return Some((entries[i].0, entries[j].0));
                }
            }
        }
        None
    }

    /// Validate every binding and check for conflicts.
    pub fn validate(&self) -> Result<()> {
        for (_, binding) in self.entries() {
            binding.validate()?;
        }
        if let Some((a, b)) = self.find_conflict() {
            return Err(Error::Config(format!(
                "hotkey conflict: {a} and {b} use the same combination"
            )));
        }
        Ok(())
    }
}

fn normalize_binding(binding: &HotkeyBinding) -> String {
    let mut modifiers: Vec<String> = binding
        .modifiers
        .iter()
        .map(|m| m.to_ascii_lowercase())
        .collect();
    modifiers.sort();
    modifiers.dedup();
    format!(
        "{}+{}",
        modifiers.join("+"),
        binding.key.to_ascii_uppercase()
    )
}

/// Notification toggles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationConfig {
    /// Notify on device changes.
    pub device_changes: bool,
    /// Notify on route failures.
    pub route_failures: bool,
    /// Notify on recovery actions.
    pub recovery_actions: bool,
}

impl Default for NotificationConfig {
    fn default() -> Self {
        Self {
            device_changes: true,
            route_failures: true,
            recovery_actions: true,
        }
    }
}

/// Tray behavior.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrayConfig {
    /// Close the window to the tray instead of quitting.
    pub close_to_tray: bool,
    /// Show live activity state in the tray tooltip.
    pub show_activity: bool,
}

impl Default for TrayConfig {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            show_activity: true,
        }
    }
}

/// A call mode detection rule for one app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallRule {
    /// Process executable to watch (e.g. `zoom.exe`, `teams.exe`, `discord.exe`).
    pub executable: String,
    /// Optional publisher filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    /// Rule kind: `active_session` (session state Active), `process_only`.
    /// Browser tab calls (Google Meet) use `active_session` on the browser.
    pub kind: String,
    /// When true this rule takes priority (e.g. Discord priority speaker).
    #[serde(default)]
    pub priority: bool,
}

/// Call mode configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CallModeConfig {
    /// Master switch.
    pub enabled: bool,
    /// Headset device ID to route the call app to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headset_device_id: Option<String>,
    /// Lower other apps by this volume factor (0.0..1.0, 1.0 = no change).
    pub lower_others_to: f32,
    /// Mute other apps instead of lowering.
    pub mute_others: bool,
    /// Pluggable detection rules.
    pub rules: Vec<CallRule>,
}

impl Default for CallModeConfig {
    fn default() -> Self {
        let active = |exe: &str| CallRule {
            executable: exe.into(),
            publisher: None,
            kind: "active_session".into(),
            priority: false,
        };
        Self {
            enabled: false,
            headset_device_id: None,
            lower_others_to: 0.4,
            mute_others: false,
            rules: vec![
                active("zoom.exe"),
                active("teams.exe"),
                active("ms-teams.exe"),
                active("discord.exe"),
                active("brave.exe"),
                active("chrome.exe"),
                active("msedge.exe"),
                active("firefox.exe"),
            ],
        }
    }
}

/// Automatic profile switch trigger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutoSwitch {
    /// Profile to switch to.
    pub profile: String,
    /// Device ID whose connection triggers the switch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_device_connect: Option<String>,
    /// Apps whose start triggers the switch (all must be running).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_apps_running: Vec<String>,
}

/// Scheduled profile change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    /// Minute of day (0..1439).
    pub minute_of_day: u16,
    /// Days of week (0 = Sunday .. 6 = Saturday); empty = every day.
    #[serde(default)]
    pub days: Vec<u8>,
    /// Profile to activate.
    pub profile: String,
}

/// A named set of routes and settings.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Profile {
    /// Human-readable description.
    #[serde(default)]
    pub description: String,
    /// Routes in this profile.
    #[serde(default)]
    pub routes: Vec<RouteConfig>,
    /// Optional fallback device override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_device_id: Option<String>,
    /// Optional call mode override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_mode: Option<CallModeConfig>,
}

/// Top-level application configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// Schema version; unknown newer versions are rejected.
    pub schema_version: u32,
    /// Theme override.
    pub theme: ThemeSetting,
    /// Backend selection.
    pub backend: BackendChoice,
    /// Consecutive abnormal exits needed for safe mode.
    pub safe_mode_threshold: u32,
    /// Log retention in days (0 = keep forever).
    pub log_retention_days: u32,
    /// Start with Windows (current user Run key).
    pub start_with_windows: bool,
    /// Hotkeys.
    pub hotkeys: HotkeysConfig,
    /// Notifications.
    pub notifications: NotificationConfig,
    /// Tray behavior.
    pub tray: TrayConfig,
    /// Update client flag (off by default; v1.0 makes no network calls).
    pub updates_enabled: bool,
    /// Saved routes keyed by app identity.
    pub routes: Vec<RouteConfig>,
    /// Saved profiles.
    pub profiles: BTreeMap<String, Profile>,
    /// Active/default profile name (`None` = ad-hoc routes).
    pub active_profile: Option<String>,
    /// Fallback device on removal.
    pub fallback_device_id: Option<String>,
    /// Call mode settings.
    pub call_mode: CallModeConfig,
    /// Automatic profile triggers.
    pub auto_switches: Vec<AutoSwitch>,
    /// Scheduled profile changes.
    pub schedules: Vec<Schedule>,
    /// Last applied schedule key to avoid repeat switches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_schedule_key: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            theme: ThemeSetting::System,
            backend: BackendChoice::CaptureRender,
            safe_mode_threshold: 3,
            log_retention_days: 14,
            start_with_windows: false,
            hotkeys: HotkeysConfig::default(),
            notifications: NotificationConfig::default(),
            tray: TrayConfig::default(),
            updates_enabled: false,
            routes: Vec::new(),
            profiles: BTreeMap::new(),
            active_profile: None,
            fallback_device_id: None,
            call_mode: CallModeConfig::default(),
            auto_switches: Vec::new(),
            schedules: Vec::new(),
            last_schedule_key: None,
        }
    }
}

impl AppConfig {
    /// Parse and validate config from JSON text.
    pub fn from_json(text: &str) -> Result<Self> {
        let config: AppConfig = serde_json::from_str(text)
            .map_err(|e| Error::Config(format!("invalid config JSON: {e}")))?;
        config.validate()?;
        Ok(config)
    }

    /// Validate config values and produce clear error messages.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version == 0 || self.schema_version > CONFIG_SCHEMA_VERSION {
            return Err(Error::Config(format!(
                "unsupported schema_version {} (this build supports up to {})",
                self.schema_version, CONFIG_SCHEMA_VERSION
            )));
        }
        if self.safe_mode_threshold == 0 || self.safe_mode_threshold > 100 {
            return Err(Error::Config(
                "safe_mode_threshold must be between 1 and 100".into(),
            ));
        }
        self.hotkeys.validate()?;
        validate_call_mode(&self.call_mode, "call_mode")?;
        validate_routes(&self.routes, "routes")?;
        for (name, profile) in &self.profiles {
            if name.trim().is_empty() {
                return Err(Error::Config("profile name cannot be empty".into()));
            }
            validate_routes(&profile.routes, &format!("profile '{name}' routes"))?;
            if let Some(call) = &profile.call_mode {
                validate_call_mode(call, &format!("profile '{name}' call_mode"))?;
            }
            if profile
                .fallback_device_id
                .as_deref()
                .is_some_and(|id| id.trim().is_empty())
            {
                return Err(Error::Config(format!(
                    "profile '{name}': fallback_device_id cannot be empty"
                )));
            }
        }
        if let Some(active) = &self.active_profile {
            if !self.profiles.contains_key(active) {
                return Err(Error::Config(format!(
                    "active_profile '{active}' does not exist"
                )));
            }
        }
        for schedule in &self.schedules {
            if schedule.minute_of_day >= 1440 {
                return Err(Error::Config(format!(
                    "schedule minute_of_day {} is out of range (0..1439)",
                    schedule.minute_of_day
                )));
            }
            if !self.profiles.contains_key(&schedule.profile) {
                return Err(Error::Config(format!(
                    "schedule references unknown profile '{}'",
                    schedule.profile
                )));
            }
            for day in &schedule.days {
                if *day > 6 {
                    return Err(Error::Config(format!(
                        "schedule day {day} is out of range (0..6)"
                    )));
                }
            }
        }
        for switch in &self.auto_switches {
            if !self.profiles.contains_key(&switch.profile) {
                return Err(Error::Config(format!(
                    "auto switch references unknown profile '{}'",
                    switch.profile
                )));
            }
        }
        Ok(())
    }

    /// Serialize pretty JSON.
    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self)
            .map_err(|e| Error::Config(format!("cannot serialize config: {e}")))
    }

    /// Config file path inside a config folder.
    pub fn path_in(dir: &Path) -> PathBuf {
        dir.join("config.json")
    }

    /// Path to the previous valid config snapshot.
    pub fn backup_path_in(dir: &Path) -> PathBuf {
        dir.join("config.json.bak")
    }

    /// Load from `dir/config.json`; a missing file yields defaults.
    pub fn load(dir: &Path) -> Result<Self> {
        let path = Self::path_in(dir);
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::from_json(&text)
                .map_err(|e| Error::Config(format!("{}: {e}", path.display()))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(Error::Io(error)),
        }
    }

    /// Save atomically to `dir/config.json`.
    pub fn save(&self, dir: &Path) -> Result<()> {
        self.validate()?;
        std::fs::create_dir_all(dir)?;
        let current_path = Self::path_in(dir);
        if let Ok(previous) = std::fs::read(&current_path) {
            if std::str::from_utf8(&previous)
                .ok()
                .and_then(|text| Self::from_json(text).ok())
                .is_some()
            {
                atomic_write(&Self::backup_path_in(dir), &previous)?;
            }
        }
        atomic_write(&current_path, self.to_json()?.as_bytes())
    }

    /// Export the full config to a chosen file.
    pub fn export_to(&self, file: &Path) -> Result<()> {
        self.validate()?;
        if let Some(parent) = file.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        atomic_write(file, self.to_json()?.as_bytes())
    }

    /// Import config from a file, validating before replacing the stored file.
    pub fn import_from(file: &Path, dir: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(file)
            .map_err(|e| Error::Config(format!("cannot read {}: {e}", file.display())))?;
        let config = Self::from_json(&text)?;
        config.save(dir)?;
        Ok(config)
    }

    /// Reset the stored config to defaults.
    pub fn reset(dir: &Path) -> Result<Self> {
        let config = Self::default();
        config.save(dir)?;
        Ok(config)
    }

    /// Active routes: active profile's routes when set, otherwise ad-hoc routes.
    pub fn effective_routes(&self) -> Vec<RouteConfig> {
        match &self.active_profile {
            Some(name) => self
                .profiles
                .get(name)
                .map(|p| p.routes.clone())
                .unwrap_or_default(),
            None => self.routes.clone(),
        }
    }
}

fn validate_routes(routes: &[RouteConfig], field: &str) -> Result<()> {
    let mut identities = HashSet::with_capacity(routes.len());
    for route in routes {
        validate_route(route)?;
        if !identities.insert(route.app.key()) {
            return Err(Error::Config(format!(
                "{field} contains duplicate route for {}",
                route.app.executable
            )));
        }
    }
    Ok(())
}

fn validate_call_mode(call_mode: &CallModeConfig, field: &str) -> Result<()> {
    if !call_mode.lower_others_to.is_finite() || !(0.0..=1.0).contains(&call_mode.lower_others_to) {
        return Err(Error::Config(format!(
            "{field}.lower_others_to must be between 0 and 1"
        )));
    }
    for rule in &call_mode.rules {
        if rule.executable.trim().is_empty() {
            return Err(Error::Config(format!(
                "{field} rule executable cannot be empty"
            )));
        }
        if rule
            .publisher
            .as_deref()
            .is_some_and(|publisher| publisher.trim().is_empty())
        {
            return Err(Error::Config(format!(
                "{field} rule publisher cannot be empty"
            )));
        }
        if !matches!(rule.kind.as_str(), "active_session" | "process_only") {
            return Err(Error::Config(format!(
                "{field} rule for {} has unknown kind '{}' (use active_session or process_only)",
                rule.executable, rule.kind
            )));
        }
    }
    Ok(())
}

/// Validate a single route independently of its containing config.
pub fn validate_route(route: &RouteConfig) -> Result<()> {
    if route.app.executable.trim().is_empty() {
        return Err(Error::Config("route app executable cannot be empty".into()));
    }
    if route.device_id.trim().is_empty() {
        return Err(Error::Config(format!(
            "route for {} has an empty device_id",
            route.app.executable
        )));
    }
    if !route.volume.is_finite() || !(0.0..=1.0).contains(&route.volume) {
        return Err(Error::Config(format!(
            "route for {}: volume must be between 0 and 1",
            route.app.executable
        )));
    }
    if !route.gain_db.is_finite() || route.gain_db < -60.0 || route.gain_db > 24.0 {
        return Err(Error::Config(format!(
            "route for {}: gain_db must be between -60 and 24",
            route.app.executable
        )));
    }
    if !route.latency_compensation_ms.is_finite() {
        return Err(Error::Config(format!(
            "route for {}: latency_compensation_ms must be finite",
            route.app.executable
        )));
    }
    Ok(())
}

/// Config folder from `AUDINIUM_DATA_DIR` or `%LOCALAPPDATA%\Audinium`.
pub fn default_data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("AUDINIUM_DATA_DIR") {
        return PathBuf::from(dir);
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Audinium")
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::model::AppIdentity;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "audinium-config-test-{name}-{}-{}",
            std::process::id(),
            crate::log::now_ms()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn round_trip_export_import_reset() {
        let dir = temp_dir("roundtrip");
        let export = dir.join("export.json");
        let mut config = AppConfig::default();
        config.theme = ThemeSetting::Dark;
        config.routes.push(RouteConfig::new(
            AppIdentity::new("spotify.exe", Some("Spotify AB".into())),
            "dev-usb",
        ));
        config.export_to(&export).expect("export");
        AppConfig::reset(&dir).expect("reset");
        assert_eq!(AppConfig::load(&dir).expect("load").routes.len(), 0);
        let imported = AppConfig::import_from(&export, &dir).expect("import");
        let loaded = AppConfig::load(&dir).expect("load");
        assert_eq!(imported, loaded);
        assert_eq!(loaded.theme, ThemeSetting::Dark);
        assert_eq!(loaded.routes.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_config_is_rejected_with_message() {
        let err = AppConfig::from_json("{ not json").expect_err("reject");
        assert!(err.to_string().contains("invalid config JSON"));
        let mut config = AppConfig::default();
        config.safe_mode_threshold = 0;
        assert!(config
            .validate()
            .expect_err("threshold")
            .to_string()
            .contains("safe_mode_threshold"));
        let mut config = AppConfig::default();
        config.schema_version = 99;
        assert!(config
            .validate()
            .expect_err("schema")
            .to_string()
            .contains("schema_version"));
        let mut config = AppConfig::default();
        config.hotkeys.next_profile = config.hotkeys.panic_restore.clone();
        assert!(config
            .validate()
            .expect_err("conflict")
            .to_string()
            .contains("hotkey conflict"));
    }

    #[test]
    fn invalid_import_leaves_existing_config() {
        let dir = temp_dir("badimport");
        let mut config = AppConfig::default();
        config.theme = ThemeSetting::Light;
        config.save(&dir).expect("save");
        let bad = dir.join("bad.json");
        std::fs::write(
            &bad,
            r#"{"schema_version": 1, "active_profile": "missing"}"#,
        )
        .expect("write");
        assert!(AppConfig::import_from(&bad, &dir).is_err());
        assert_eq!(
            AppConfig::load(&dir).expect("load").theme,
            ThemeSetting::Light
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_preserves_the_previous_valid_config() {
        let dir = temp_dir("backup");
        let mut previous = AppConfig::default();
        previous.theme = ThemeSetting::Dark;
        previous.save(&dir).expect("save initial config");

        let mut next = AppConfig::default();
        next.theme = ThemeSetting::Light;
        next.save(&dir).expect("save updated config");

        let backup_text =
            std::fs::read_to_string(AppConfig::backup_path_in(&dir)).expect("read backup");
        let backup = AppConfig::from_json(&backup_text).expect("valid backup config");
        assert_eq!(backup.theme, ThemeSetting::Dark);
        assert_eq!(
            AppConfig::load(&dir).expect("load current").theme,
            ThemeSetting::Light
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validation_rejects_duplicate_routes_and_non_finite_values() {
        let app = AppIdentity::new("spotify.exe", None);
        let mut config = AppConfig::default();
        config.routes.push(RouteConfig::new(app.clone(), "dev-a"));
        config.routes.push(RouteConfig::new(app, "dev-b"));
        assert!(config
            .validate()
            .expect_err("duplicate route")
            .to_string()
            .contains("duplicate route"));

        let mut route = RouteConfig::new(AppIdentity::new("music.exe", None), "dev-a");
        route.latency_compensation_ms = f32::NAN;
        let mut config = AppConfig::default();
        config.routes.push(route);
        assert!(config
            .validate()
            .expect_err("non-finite latency")
            .to_string()
            .contains("must be finite"));
    }
}
