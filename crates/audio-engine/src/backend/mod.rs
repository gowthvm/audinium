//! Backend trait and implementations. All calls to Windows audio endpoints go
//! through this trait.

#[cfg(windows)]
pub mod capture_render;
pub mod mock;
#[cfg(windows)]
pub mod policy_config;
#[cfg(windows)]
pub mod wasapi;

use std::sync::RwLock;

use crate::error::{Error, Result};
use crate::model::{AppIdentity, AudioSession, BackendChoice, DeviceInfo};

/// Capabilities reported by a backend.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BackendCapabilities {
    /// Backend name.
    pub name: String,
    /// True when one app can play to more than one device at once.
    pub supports_fan_out: bool,
    /// True when per-app volume/mute/gain can be set through the backend.
    pub supports_per_app_controls: bool,
    /// True when the backend reports its own latency.
    pub reports_latency: bool,
    /// True when the reported value estimates buffered latency rather than
    /// measuring acoustic end-to-end latency.
    pub latency_is_estimate: bool,
}

/// Audio routing backend.
///
/// Implementations isolate all Windows audio API calls. Nothing outside the
/// backend modules may reference the undocumented endpoint interface.
pub trait Backend: Send + Sync {
    /// Backend identifier (`policy_config`, `capture_render`, `mock`).
    fn name(&self) -> &'static str;

    /// List active output devices.
    fn enumerate_output_devices(&self) -> Result<Vec<DeviceInfo>>;

    /// List active app audio sessions.
    fn enumerate_app_sessions(&self) -> Result<Vec<AudioSession>>;

    /// Get the explicit output device for an app, if one is set.
    fn get_app_output_device(&self, app: &AppIdentity) -> Result<Option<String>>;

    /// Route an app to a device.
    fn set_app_output_device(&self, app: &AppIdentity, device_id: &str) -> Result<()>;

    /// Clear the explicit route and restore the app's default output.
    fn clear_app_output_device(&self, app: &AppIdentity) -> Result<()>;

    /// True when the backend can send one app to multiple devices.
    fn supports_fan_out(&self) -> bool {
        false
    }

    /// True when the backend supports per-app volume, mute, and gain.
    fn supports_per_app_controls(&self) -> bool {
        false
    }

    /// Set the system default output device.
    fn set_default_output_device(&self, _device_id: &str) -> Result<()> {
        Err(Error::NotSupportedByBackend("set_default_output_device"))
    }

    /// Get the system default output device ID.
    fn default_output_device_id(&self) -> Result<Option<String>> {
        Ok(self
            .enumerate_output_devices()?
            .into_iter()
            .find(|d| d.is_default)
            .map(|d| d.id))
    }

    /// Set per-app volume (0.0 - 1.0).
    fn set_app_volume(&self, _app: &AppIdentity, _volume: f32) -> Result<()> {
        Err(Error::NotSupportedByBackend("set_app_volume"))
    }

    /// Mute or unmute an app.
    fn set_app_muted(&self, _app: &AppIdentity, _muted: bool) -> Result<()> {
        Err(Error::NotSupportedByBackend("set_app_muted"))
    }

    /// Pause or resume an app (silence without removing the route).
    fn set_app_paused(&self, _app: &AppIdentity, _paused: bool) -> Result<()> {
        Err(Error::NotSupportedByBackend("set_app_paused"))
    }

    /// Set per-app gain trim in dB.
    fn set_app_gain(&self, _app: &AppIdentity, _gain_db: f32) -> Result<()> {
        Err(Error::NotSupportedByBackend("set_app_gain"))
    }

    /// Latency in milliseconds for a routed app, when known.
    fn route_latency_ms(&self, _app: &AppIdentity) -> Result<Option<f32>> {
        Ok(None)
    }

    /// Capabilities snapshot.
    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            name: self.name().to_string(),
            supports_fan_out: self.supports_fan_out(),
            supports_per_app_controls: self.supports_per_app_controls(),
            reports_latency: false,
            latency_is_estimate: false,
        }
    }
}

/// Holds the active backend and allows switching it at runtime without
/// restarting the process.
pub struct BackendHandle {
    current: RwLock<Box<dyn Backend>>,
}

impl BackendHandle {
    /// Create a handle for a backend choice.
    pub fn new(choice: BackendChoice) -> Result<Self> {
        Ok(Self {
            current: RwLock::new(crate::create_backend(choice)?),
        })
    }

    /// Create a handle around an existing backend (tests, mock).
    pub fn from_boxed(backend: Box<dyn Backend>) -> Self {
        Self {
            current: RwLock::new(backend),
        }
    }

    /// Switch the active backend at runtime.
    pub fn switch(&self, choice: BackendChoice) -> Result<()> {
        let backend = crate::create_backend(choice)?;
        let mut guard = self
            .current
            .write()
            .map_err(|_| Error::Backend("backend lock poisoned".into()))?;
        *guard = backend;
        Ok(())
    }

    /// Name of the active backend.
    pub fn name(&self) -> String {
        self.current
            .read()
            .map(|guard| guard.name().to_string())
            .unwrap_or_else(|_| "unknown".to_string())
    }

    /// Run an operation against the active backend.
    pub fn with<T>(&self, op: impl FnOnce(&dyn Backend) -> Result<T>) -> Result<T> {
        let guard = self
            .current
            .read()
            .map_err(|_| Error::Backend("backend lock poisoned".into()))?;
        op(guard.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::mock::MockBackend;
    use super::*;
    use crate::model::DeviceKind;

    #[test]
    fn trait_works_with_mock_backend_as_dyn_backend() {
        let mock = MockBackend::new();
        mock.add_device("dev-a", "Speakers", true)
            .expect("add device");
        mock.add_device("dev-b", "Headphones", false)
            .expect("add device");
        let backend: &dyn Backend = &mock;

        let devices = backend.enumerate_output_devices().expect("devices");
        assert_eq!(devices.len(), 2);
        assert!(devices.iter().all(|d| d.kind == DeviceKind::Output));
        assert_eq!(
            backend.default_output_device_id().expect("default"),
            Some("dev-a".to_string())
        );

        let app = AppIdentity::new("music.exe", Some("Music Co".into()));
        mock.add_session(42, app.clone(), Some("dev-a".into()))
            .expect("add session");
        let sessions = backend.enumerate_app_sessions().expect("sessions");
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].pid, 42);

        backend
            .set_app_output_device(&app, "dev-b")
            .expect("set route");
        assert_eq!(
            backend.get_app_output_device(&app).expect("get route"),
            Some("dev-b".to_string())
        );
        backend.clear_app_output_device(&app).expect("clear route");
        assert_eq!(
            backend.get_app_output_device(&app).expect("get route"),
            Some("dev-a".to_string())
        );
    }

    #[test]
    fn unknown_app_matches_by_publisher_or_executable() {
        let mock = MockBackend::new();
        mock.add_device("dev-a", "Speakers", true).expect("device");
        mock.add_device("dev-b", "Headphones", false)
            .expect("device");
        let running = AppIdentity::new("music.exe", Some("Music Co".into()));
        mock.add_session(42, running, Some("dev-a".into()))
            .expect("session");
        // Same executable, publisher unknown (for example on a later run).
        let saved = AppIdentity::new("MUSIC.EXE", None);
        mock.set_app_output_device(&saved, "dev-b")
            .expect("route applies");
        assert_eq!(
            mock.get_app_output_device(&saved).expect("get"),
            Some("dev-b".to_string())
        );
    }

    #[test]
    fn capabilities_report_backend_name() {
        let caps = MockBackend::new().capabilities();
        assert_eq!(caps.name, "mock");
        assert!(caps.supports_per_app_controls);
    }

    #[test]
    fn backend_handle_switches_without_restart() {
        let handle = BackendHandle::from_boxed(Box::new(MockBackend::new()));
        assert_eq!(handle.name(), "mock");
        let devices = handle
            .with(|backend| backend.enumerate_output_devices())
            .expect("devices");
        assert!(devices.is_empty());
        handle
            .switch(BackendChoice::CaptureRender)
            .expect("switch to capture_render");
        assert_eq!(handle.name(), "capture_render");
        handle
            .switch(BackendChoice::PolicyConfig)
            .expect("switch to policy_config");
        assert_eq!(handle.name(), "policy_config");
    }
}
