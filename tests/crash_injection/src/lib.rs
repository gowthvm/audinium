//! File-backed simulated audio backend for the crash-injection harness.
//!
//! The state file stands in for Windows audio endpoint state: it survives hard
//! process kills so the harness can verify recovery after each kill.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use audio_engine::backend::{Backend, BackendCapabilities};
use audio_engine::{AudioSession, DeviceInfo, DeviceKind, DeviceState, Error, Result};
use audio_engine::model::{AppIdentity, SessionState};
use serde::{Deserialize, Serialize};

/// Simulated routing state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimState {
    /// Default device ID.
    pub default_device: String,
    /// All device IDs.
    pub devices: Vec<String>,
    /// App executable names that have an audio session.
    pub apps: Vec<String>,
    /// Explicit routes: executable -> device ID.
    pub routes: HashMap<String, String>,
}

impl SimState {
    /// Default state: three output devices and three apps, no routes.
    pub fn initial() -> Self {
        Self {
            default_device: "dev-default".to_string(),
            devices: vec![
                "dev-default".to_string(),
                "dev-usb".to_string(),
                "dev-hdmi".to_string(),
            ],
            apps: vec![
                "music.exe".to_string(),
                "browser.exe".to_string(),
                "game.exe".to_string(),
            ],
            routes: HashMap::new(),
        }
    }
}

/// Backend that stores state in a JSON file using atomic replace.
pub struct FileBackend {
    path: PathBuf,
    lock: Mutex<()>,
}

impl FileBackend {
    /// Create a backend for a state file.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            lock: Mutex::new(()),
        }
    }

    /// Write initial state.
    pub fn reset(&self) -> Result<()> {
        self.save(&SimState::initial())
    }

    /// Read state; when the file is missing return initial state.
    pub fn load(&self) -> Result<SimState> {
        let _guard = self
            .lock
            .lock()
            .map_err(|_| Error::Backend("file backend lock poisoned".into()))?;
        match std::fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| Error::Backend(format!("state parse: {e}"))),
            Err(_) => Ok(SimState::initial()),
        }
    }

    /// Write state atomically (temp file + rename).
    pub fn save(&self, state: &SimState) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(state)
            .map_err(|e| Error::Backend(format!("state serialize: {e}")))?;
        let parent = self
            .path
            .parent()
            .ok_or_else(|| Error::Backend("state path has no parent".into()))?;
        std::fs::create_dir_all(parent)?;
        let temp = parent.join(format!(
            "state.tmp.{}.{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::write(&temp, &bytes)?;
        std::fs::rename(&temp, &self.path)?;
        Ok(())
    }

    fn update(&self, change: impl FnOnce(&mut SimState) -> Result<()>) -> Result<()> {
        let _guard = self
            .lock
            .lock()
            .map_err(|_| Error::Backend("file backend lock poisoned".into()))?;
        let mut state = match std::fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str::<SimState>(&text)
                .map_err(|e| Error::Backend(format!("state parse: {e}")))?,
            Err(_) => SimState::initial(),
        };
        change(&mut state)?;
        let bytes = serde_json::to_vec_pretty(&state)
            .map_err(|e| Error::Backend(format!("state serialize: {e}")))?;
        let parent = self
            .path
            .parent()
            .ok_or_else(|| Error::Backend("state path has no parent".into()))?;
        std::fs::create_dir_all(parent)?;
        let temp = parent.join(format!(
            "state.tmp.{}.{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::write(&temp, &bytes)?;
        std::fs::rename(&temp, &self.path)?;
        Ok(())
    }
}

fn check_session(state: &SimState, app: &AppIdentity) -> Result<()> {
    if state
        .apps
        .iter()
        .any(|name| name.eq_ignore_ascii_case(&app.executable))
    {
        Ok(())
    } else {
        Err(Error::SessionNotFound(app.executable.clone()))
    }
}

impl Backend for FileBackend {
    fn name(&self) -> &'static str {
        "file_sim"
    }

    fn enumerate_output_devices(&self) -> Result<Vec<DeviceInfo>> {
        let state = self.load()?;
        Ok(state
            .devices
            .iter()
            .map(|id| DeviceInfo {
                id: id.clone(),
                name: id.clone(),
                is_default: *id == state.default_device,
                kind: DeviceKind::Output,
                state: DeviceState::Active,
            })
            .collect())
    }

    fn enumerate_app_sessions(&self) -> Result<Vec<AudioSession>> {
        let state = self.load()?;
        Ok(state
            .apps
            .iter()
            .enumerate()
            .map(|(i, name)| AudioSession {
                pid: 1000 + i as u32,
                identity: AppIdentity::new(name.clone(), None),
                device_id: Some(
                    state
                        .routes
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| state.default_device.clone()),
                ),
                state: SessionState::Active,
            })
            .collect())
    }

    fn get_app_output_device(&self, app: &AppIdentity) -> Result<Option<String>> {
        let state = self.load()?;
        check_session(&state, app)?;
        Ok(Some(
            state
                .routes
                .get(&app.executable)
                .cloned()
                .unwrap_or_else(|| state.default_device.clone()),
        ))
    }

    fn set_app_output_device(&self, app: &AppIdentity, device_id: &str) -> Result<()> {
        self.update(|state| {
            if !state.devices.iter().any(|d| d == device_id) {
                return Err(Error::DeviceNotFound(device_id.to_string()));
            }
            check_session(state, app)?;
            state.routes.insert(app.executable.clone(), device_id.to_string());
            Ok(())
        })
    }

    fn clear_app_output_device(&self, app: &AppIdentity) -> Result<()> {
        self.update(|state| {
            check_session(state, app)?;
            state.routes.remove(&app.executable);
            Ok(())
        })
    }

    fn supports_per_app_controls(&self) -> bool {
        false
    }

    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities {
            name: self.name().to_string(),
            supports_fan_out: false,
            supports_per_app_controls: false,
            reports_latency: false,
            latency_is_estimate: false,
        }
    }
}

/// State file path helper.
pub fn state_file(dir: &Path) -> PathBuf {
    dir.join("sim-state.json")
}
