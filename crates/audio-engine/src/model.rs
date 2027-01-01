//! Shared data model for devices, app sessions, and routes.

use serde::{Deserialize, Serialize};

/// App identity: executable file name plus optional signing publisher.
///
/// Routes are keyed by identity, never by process ID, so they survive app
/// restarts and updates.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AppIdentity {
    /// Executable file name, for example `spotify.exe` (lower-cased).
    pub executable: String,
    /// Signing publisher from the file version information, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
}

impl AppIdentity {
    /// Create a normalized identity.
    pub fn new(executable: impl Into<String>, publisher: Option<String>) -> Self {
        let executable = executable.into().trim().to_ascii_lowercase();
        let publisher = publisher
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty());
        Self {
            executable,
            publisher,
        }
    }

    /// Two identities match when the executable names match and publishers do
    /// not contradict each other. A missing publisher matches by executable.
    pub fn matches(&self, other: &AppIdentity) -> bool {
        if !self.executable.eq_ignore_ascii_case(&other.executable) {
            return false;
        }
        match (&self.publisher, &other.publisher) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            _ => true,
        }
    }

    /// Stable storage key (not shown to users).
    pub fn key(&self) -> String {
        let publisher = self
            .publisher
            .as_deref()
            .map(|p| p.to_ascii_lowercase())
            .unwrap_or_default();
        format!("{}|{}", self.executable, publisher)
    }

    /// Friendly name for display: executable name without extension.
    pub fn display_name(&self) -> String {
        let name = self.executable.trim_end_matches(".exe");
        let mut chars = name.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().chain(chars).collect(),
            None => name.to_string(),
        }
    }
}

/// Audio endpoint kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    /// Playback device (render).
    Output,
    /// Recording device (capture).
    Input,
}

/// Endpoint state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceState {
    /// Device is active and usable.
    Active,
    /// Device is disabled.
    Disabled,
    /// Device is not present.
    NotPresent,
    /// Device is unplugged.
    Unplugged,
    /// Unknown state.
    Unknown,
}

/// Output device information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// WASAPI endpoint ID.
    pub id: String,
    /// Friendly name.
    pub name: String,
    /// True when this is the current system default output device.
    pub is_default: bool,
    /// Device kind (output for v1 routing).
    pub kind: DeviceKind,
    /// Current state.
    pub state: DeviceState,
}

/// State of an audio session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// Session is active (audible).
    Active,
    /// Session exists but is not playing.
    Inactive,
    /// Session has expired.
    Expired,
}

/// One app audio session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioSession {
    /// Process ID owning the session.
    pub pid: u32,
    /// App identity derived from the process.
    pub identity: AppIdentity,
    /// Current output device, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    /// Session state.
    pub state: SessionState,
}

/// A saved route for one app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteConfig {
    /// App identity.
    pub app: AppIdentity,
    /// Target output device ID.
    pub device_id: String,
    /// Per-app volume, 0.0 to 1.0.
    #[serde(default = "default_volume")]
    pub volume: f32,
    /// Per-app mute.
    #[serde(default)]
    pub muted: bool,
    /// Per-app pause (silence without removing the route).
    #[serde(default)]
    pub paused: bool,
    /// Per-app gain trim in dB.
    #[serde(default)]
    pub gain_db: f32,
    /// Latency compensation in milliseconds where routes diverge.
    #[serde(default)]
    pub latency_compensation_ms: f32,
}

fn default_volume() -> f32 {
    1.0
}

impl RouteConfig {
    /// Create a route with default per-app controls.
    pub fn new(app: AppIdentity, device_id: impl Into<String>) -> Self {
        Self {
            app,
            device_id: device_id.into(),
            volume: default_volume(),
            muted: false,
            paused: false,
            gain_db: 0.0,
            latency_compensation_ms: 0.0,
        }
    }
}

/// Runtime state of an applied route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteState {
    /// App identity.
    pub app: AppIdentity,
    /// Current target device.
    pub device_id: String,
    /// Device the app was routed to before this route was applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_device_id: Option<String>,
    /// True when the route is currently applied.
    pub active: bool,
    /// Estimated or backend-reported latency in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<f32>,
    /// Extra devices used when a route fans out to more than one device.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fan_out_device_ids: Vec<String>,
}

/// Backend selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendChoice {
    /// Capture the process audio and re-render it to the target device.
    #[default]
    CaptureRender,
    /// Use the per-app endpoint interface.
    PolicyConfig,
}

impl BackendChoice {
    /// Parse a backend name from config or CLI.
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "capture_render" | "capture-render" | "capture" | "fallback" => {
                Some(Self::CaptureRender)
            }
            "policy_config" | "policy-config" | "policy" | "endpoint" => Some(Self::PolicyConfig),
            _ => None,
        }
    }

    /// Config/CLI name.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::CaptureRender => "capture_render",
            Self::PolicyConfig => "policy_config",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_normalizes_executable_and_publisher() {
        let id = AppIdentity::new("  Spotify.EXE ", Some("  Spotify AB ".into()));
        assert_eq!(id.executable, "spotify.exe");
        assert_eq!(id.publisher.as_deref(), Some("Spotify AB"));
        assert_eq!(id.display_name(), "Spotify");
    }

    #[test]
    fn identity_matches_by_executable_and_publisher() {
        let a = AppIdentity::new("spotify.exe", Some("Spotify AB".into()));
        let b = AppIdentity::new("SPOTIFY.EXE", Some("spotify ab".into()));
        let c = AppIdentity::new("spotify.exe", Some("Other Corp".into()));
        let d = AppIdentity::new("spotify.exe", None);
        assert!(a.matches(&b));
        assert!(!a.matches(&c));
        assert!(a.matches(&d));
        assert!(!a.matches(&AppIdentity::new("other.exe", None)));
    }

    #[test]
    fn backend_choice_parses_names() {
        assert_eq!(
            BackendChoice::parse("capture-render"),
            Some(BackendChoice::CaptureRender)
        );
        assert_eq!(
            BackendChoice::parse("policy"),
            Some(BackendChoice::PolicyConfig)
        );
        assert_eq!(BackendChoice::parse("nope"), None);
    }
}
