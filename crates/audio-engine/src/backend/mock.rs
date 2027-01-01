//! In-memory mock backend used by unit tests and the health check.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::backend::Backend;
use crate::error::{Error, Result};
use crate::model::{AppIdentity, AudioSession, DeviceInfo, DeviceKind, DeviceState, SessionState};

#[derive(Debug, Default)]
struct MockState {
    devices: Vec<DeviceInfo>,
    sessions: Vec<AudioSession>,
    routes: HashMap<String, String>,
    volumes: HashMap<String, f32>,
    muted: HashMap<String, bool>,
    paused: HashMap<String, bool>,
    gains: HashMap<String, f32>,
    latency: HashMap<String, f32>,
    default_device: Option<String>,
    fan_out: bool,
    fail_next_control: bool,
}

/// In-memory backend for tests. Thread-safe.
#[derive(Debug, Default)]
pub struct MockBackend {
    state: Mutex<MockState>,
}

impl MockBackend {
    /// Create an empty mock backend.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a mock backend with fan-out enabled.
    pub fn with_fan_out(fan_out: bool) -> Self {
        let backend = Self::new();
        if let Ok(mut state) = backend.state.lock() {
            state.fan_out = fan_out;
        }
        backend
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, MockState>> {
        self.state
            .lock()
            .map_err(|_| Error::Backend("mock state lock poisoned".into()))
    }

    /// Add (or replace) a device.
    pub fn add_device(&self, id: &str, name: &str, is_default: bool) -> Result<()> {
        let mut state = self.lock()?;
        state.devices.retain(|d| d.id != id);
        state.devices.push(DeviceInfo {
            id: id.to_string(),
            name: name.to_string(),
            is_default,
            kind: DeviceKind::Output,
            state: DeviceState::Active,
        });
        if is_default {
            for device in &mut state.devices {
                device.is_default = device.id == id;
            }
            state.default_device = Some(id.to_string());
        }
        Ok(())
    }

    /// Remove a device and clear any routes that pointed to it.
    pub fn remove_device(&self, id: &str) -> Result<()> {
        let mut state = self.lock()?;
        state.devices.retain(|d| d.id != id);
        state.routes.retain(|_, device| device != id);
        if state.default_device.as_deref() == Some(id) {
            state.default_device = None;
        }
        Ok(())
    }

    /// Add (or replace) an app session.
    pub fn add_session(
        &self,
        pid: u32,
        identity: AppIdentity,
        device_id: Option<String>,
    ) -> Result<()> {
        let mut state = self.lock()?;
        state.sessions.retain(|s| s.pid != pid);
        state.sessions.push(AudioSession {
            pid,
            identity,
            device_id,
            state: SessionState::Active,
        });
        Ok(())
    }

    /// Remove a session by PID.
    pub fn remove_session(&self, pid: u32) -> Result<()> {
        let mut state = self.lock()?;
        state.sessions.retain(|s| s.pid != pid);
        Ok(())
    }

    /// Set the reported latency for an app.
    pub fn set_latency(&self, app: &AppIdentity, latency_ms: f32) -> Result<()> {
        let mut state = self.lock()?;
        state.latency.insert(app.key(), latency_ms);
        Ok(())
    }

    /// Make the next per-app control operation fail (for rollback tests).
    pub fn fail_next_control(&self) -> Result<()> {
        self.lock()?.fail_next_control = true;
        Ok(())
    }

    /// Read the persisted volume for an app.
    pub fn volume(&self, app: &AppIdentity) -> Result<Option<f32>> {
        Ok(self.lock()?.volumes.get(&app.key()).copied())
    }

    /// Read the persisted mute state for an app.
    pub fn muted(&self, app: &AppIdentity) -> Result<Option<bool>> {
        Ok(self.lock()?.muted.get(&app.key()).copied())
    }

    /// Read the persisted pause state for an app.
    pub fn paused(&self, app: &AppIdentity) -> Result<Option<bool>> {
        Ok(self.lock()?.paused.get(&app.key()).copied())
    }

    /// Read the persisted gain for an app.
    pub fn gain(&self, app: &AppIdentity) -> Result<Option<f32>> {
        Ok(self.lock()?.gains.get(&app.key()).copied())
    }

    fn find_session(state: &MockState, app: &AppIdentity) -> Option<u32> {
        state
            .sessions
            .iter()
            .find(|s| s.identity.matches(app))
            .map(|s| s.pid)
    }
}

impl Backend for MockBackend {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn enumerate_output_devices(&self) -> Result<Vec<DeviceInfo>> {
        Ok(self.lock()?.devices.clone())
    }

    fn enumerate_app_sessions(&self) -> Result<Vec<AudioSession>> {
        Ok(self.lock()?.sessions.clone())
    }

    fn get_app_output_device(&self, app: &AppIdentity) -> Result<Option<String>> {
        let state = self.lock()?;
        if let Some(device) = state.routes.get(&app.key()) {
            return Ok(Some(device.clone()));
        }
        let Some(pid) = Self::find_session(&state, app) else {
            return Ok(None);
        };
        let session_device = state
            .sessions
            .iter()
            .find(|s| s.pid == pid)
            .and_then(|s| s.device_id.clone());
        Ok(Some(
            session_device
                .or_else(|| state.default_device.clone())
                .unwrap_or_default(),
        ))
    }

    fn set_app_output_device(&self, app: &AppIdentity, device_id: &str) -> Result<()> {
        let mut state = self.lock()?;
        if !state.devices.iter().any(|d| d.id == device_id) {
            return Err(Error::DeviceNotFound(device_id.to_string()));
        }
        if Self::find_session(&state, app).is_none() {
            return Err(Error::SessionNotFound(app.executable.clone()));
        }
        state.routes.insert(app.key(), device_id.to_string());
        // Update the session device for the first matching session.
        if let Some(idx) = state.sessions.iter().position(|s| s.identity.matches(app)) {
            state.sessions[idx].device_id = Some(device_id.to_string());
        }
        Ok(())
    }

    fn clear_app_output_device(&self, app: &AppIdentity) -> Result<()> {
        let mut state = self.lock()?;
        if Self::find_session(&state, app).is_none() {
            return Err(Error::SessionNotFound(app.executable.clone()));
        }
        state.routes.remove(&app.key());
        let default = state.default_device.clone();
        if let Some(idx) = state.sessions.iter().position(|s| s.identity.matches(app)) {
            state.sessions[idx].device_id = default;
        }
        Ok(())
    }

    fn supports_fan_out(&self) -> bool {
        self.state.lock().map(|s| s.fan_out).unwrap_or(false)
    }

    fn supports_per_app_controls(&self) -> bool {
        true
    }

    fn set_default_output_device(&self, device_id: &str) -> Result<()> {
        let mut state = self.lock()?;
        if !state.devices.iter().any(|d| d.id == device_id) {
            return Err(Error::DeviceNotFound(device_id.to_string()));
        }
        for device in &mut state.devices {
            device.is_default = device.id == device_id;
        }
        state.default_device = Some(device_id.to_string());
        Ok(())
    }

    fn set_app_volume(&self, app: &AppIdentity, volume: f32) -> Result<()> {
        let mut state = self.lock()?;
        if state.fail_next_control {
            state.fail_next_control = false;
            return Err(Error::Backend("injected control failure".into()));
        }
        if Self::find_session(&state, app).is_none() {
            return Err(Error::SessionNotFound(app.executable.clone()));
        }
        state.volumes.insert(app.key(), volume.clamp(0.0, 1.0));
        Ok(())
    }

    fn set_app_muted(&self, app: &AppIdentity, muted: bool) -> Result<()> {
        let mut state = self.lock()?;
        if state.fail_next_control {
            state.fail_next_control = false;
            return Err(Error::Backend("injected control failure".into()));
        }
        if Self::find_session(&state, app).is_none() {
            return Err(Error::SessionNotFound(app.executable.clone()));
        }
        state.muted.insert(app.key(), muted);
        Ok(())
    }

    fn set_app_paused(&self, app: &AppIdentity, paused: bool) -> Result<()> {
        let mut state = self.lock()?;
        if state.fail_next_control {
            state.fail_next_control = false;
            return Err(Error::Backend("injected control failure".into()));
        }
        if Self::find_session(&state, app).is_none() {
            return Err(Error::SessionNotFound(app.executable.clone()));
        }
        state.paused.insert(app.key(), paused);
        if paused {
            state.muted.insert(app.key(), true);
        } else {
            state.muted.insert(app.key(), false);
        }
        Ok(())
    }

    fn set_app_gain(&self, app: &AppIdentity, gain_db: f32) -> Result<()> {
        let mut state = self.lock()?;
        if state.fail_next_control {
            state.fail_next_control = false;
            return Err(Error::Backend("injected control failure".into()));
        }
        if Self::find_session(&state, app).is_none() {
            return Err(Error::SessionNotFound(app.executable.clone()));
        }
        state.gains.insert(app.key(), gain_db);
        Ok(())
    }

    fn route_latency_ms(&self, app: &AppIdentity) -> Result<Option<f32>> {
        Ok(self.lock()?.latency.get(&app.key()).copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> AppIdentity {
        AppIdentity::new(name, None)
    }

    #[test]
    fn mock_routes_and_clears() {
        let backend = MockBackend::new();
        backend
            .add_device("dev-a", "Speakers", true)
            .expect("device");
        backend
            .add_device("dev-b", "Headset", false)
            .expect("device");
        let spotify = app("spotify.exe");
        backend
            .add_session(100, spotify.clone(), Some("dev-a".into()))
            .expect("session");

        backend
            .set_app_output_device(&spotify, "dev-b")
            .expect("route");
        assert_eq!(
            backend.get_app_output_device(&spotify).expect("get"),
            Some("dev-b".to_string())
        );
        backend.clear_app_output_device(&spotify).expect("clear");
        assert_eq!(
            backend.get_app_output_device(&spotify).expect("get"),
            Some("dev-a".to_string())
        );
    }

    #[test]
    fn mock_reports_missing_device_and_session() {
        let backend = MockBackend::new();
        backend
            .add_device("dev-a", "Speakers", true)
            .expect("device");
        let app = app("game.exe");
        let result = backend.set_app_output_device(&app, "dev-a");
        assert!(matches!(result, Err(Error::SessionNotFound(_))));
        backend
            .add_session(7, app.clone(), Some("dev-a".into()))
            .expect("session");
        let result = backend.set_app_output_device(&app, "missing");
        assert!(matches!(result, Err(Error::DeviceNotFound(_))));
    }

    #[test]
    fn mock_controls_volume_mute_pause_gain() {
        let backend = MockBackend::new();
        backend
            .add_device("dev-a", "Speakers", true)
            .expect("device");
        let app = app("discord.exe");
        backend
            .add_session(200, app.clone(), Some("dev-a".into()))
            .expect("session");
        backend.set_app_volume(&app, 0.5).expect("volume");
        backend.set_app_muted(&app, true).expect("mute");
        backend.set_app_paused(&app, true).expect("pause");
        backend.set_app_gain(&app, 3.0).expect("gain");
        assert_eq!(backend.volume(&app).expect("v"), Some(0.5));
        assert_eq!(backend.muted(&app).expect("m"), Some(true));
        assert_eq!(backend.paused(&app).expect("p"), Some(true));
        assert_eq!(backend.gain(&app).expect("g"), Some(3.0));
    }

    #[test]
    fn mock_supports_fan_out_flag() {
        assert!(!MockBackend::new().supports_fan_out());
        assert!(MockBackend::with_fan_out(true).supports_fan_out());
    }
}
