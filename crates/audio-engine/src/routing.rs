//! Route manager: applies routes through the backend and tracks their state.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::backend::{Backend, BackendCapabilities};
use crate::error::{Error, Result};
use crate::journal::JournalSession;
use crate::model::{AppIdentity, RouteConfig, RouteState};

/// Route manager configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RouteManagerConfig {
    /// User-chosen fallback device used when a route's device is removed.
    #[serde(default)]
    pub fallback_device_id: Option<String>,
}

/// Events produced when routes change because of device hot-plug or manual
/// actions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RouteEvent {
    /// A route was applied.
    Routed {
        /// App executable.
        executable: String,
        /// Target device.
        device_id: String,
    },
    /// A route was removed.
    Removed {
        /// App executable.
        executable: String,
    },
    /// A route was moved to the fallback device after device removal.
    Fallback {
        /// App executable.
        executable: String,
        /// Removed device.
        from_device_id: String,
        /// Fallback device now used (None when no fallback was available).
        to_device_id: Option<String>,
    },
    /// A route was restored after its device came back.
    Restored {
        /// App executable.
        executable: String,
        /// Restored target device.
        device_id: String,
    },
    /// A route failed and was left on the system default.
    Failed {
        /// App executable.
        executable: String,
        /// Error message.
        message: String,
    },
}

#[derive(Debug, Clone)]
struct TrackedRoute {
    config: RouteConfig,
    original_device_id: Option<String>,
    current_device_id: Option<String>,
    active: bool,
    /// Device ID the route was moved away from after a device removal.
    rerouted_from: Option<String>,
    /// Extra devices for fan-out.
    fan_out_device_ids: Vec<String>,
}

impl TrackedRoute {
    fn to_state(&self, latency_ms: Option<f32>) -> RouteState {
        RouteState {
            app: self.config.app.clone(),
            device_id: self.current_device_id.clone().unwrap_or_default(),
            original_device_id: self.original_device_id.clone(),
            active: self.active,
            latency_ms,
            fan_out_device_ids: self.fan_out_device_ids.clone(),
        }
    }
}

struct ManagerState {
    routes: HashMap<String, TrackedRoute>,
}

/// Route manager. Thread-safe.
pub struct RouteManager {
    backend: Arc<dyn Backend>,
    state: Mutex<ManagerState>,
    config: Mutex<RouteManagerConfig>,
    journal: Option<JournalSession>,
    safe_mode: AtomicBool,
}

impl RouteManager {
    /// Create a route manager for a backend.
    pub fn new(backend: Arc<dyn Backend>, config: RouteManagerConfig) -> Self {
        Self {
            backend,
            state: Mutex::new(ManagerState {
                routes: HashMap::new(),
            }),
            config: Mutex::new(config),
            journal: None,
            safe_mode: AtomicBool::new(false),
        }
    }

    /// Attach a write-ahead journal session.
    pub fn with_journal(mut self, journal: JournalSession) -> Self {
        self.journal = Some(journal);
        self
    }

    /// Enable or disable safe mode (routing disabled while true).
    pub fn set_safe_mode(&self, enabled: bool) {
        self.safe_mode.store(enabled, Ordering::SeqCst);
    }

    /// True when safe mode is active.
    pub fn is_safe_mode(&self) -> bool {
        self.safe_mode.load(Ordering::SeqCst)
    }

    /// Underlying backend handle (for shared recovery functions).
    pub fn backend(&self) -> &Arc<dyn Backend> {
        &self.backend
    }

    fn journal_change(
        &self,
        app: &AppIdentity,
        prior: Option<String>,
        intended: &str,
    ) -> Result<()> {
        if let Some(journal) = &self.journal {
            journal.record_route_change(app, prior, intended)?;
        }
        Ok(())
    }

    fn journal_cleared(&self, app: &AppIdentity, prior: Option<String>) -> Result<()> {
        if let Some(journal) = &self.journal {
            journal.record_route_cleared(app, prior)?;
        }
        Ok(())
    }

    /// Active backend capabilities.
    pub fn capabilities(&self) -> BackendCapabilities {
        self.backend.capabilities()
    }

    /// Backend name.
    pub fn backend_name(&self) -> &'static str {
        self.backend.name()
    }

    fn lock_state(&self) -> Result<std::sync::MutexGuard<'_, ManagerState>> {
        self.state
            .lock()
            .map_err(|_| Error::Backend("route manager lock poisoned".into()))
    }

    fn fallback_device(&self) -> Option<String> {
        let configured = self
            .config
            .lock()
            .ok()
            .and_then(|config| config.fallback_device_id.clone());
        if let Some(id) = configured {
            if let Ok(devices) = self.backend.enumerate_output_devices() {
                if devices.iter().any(|d| d.id == id) {
                    return Some(id);
                }
            }
        }
        self.backend
            .enumerate_output_devices()
            .ok()
            .and_then(|devices| devices.into_iter().find(|d| d.is_default).map(|d| d.id))
    }

    /// Set the user-chosen fallback device for device removal.
    pub fn set_fallback_device(&self, device_id: Option<String>) -> Result<()> {
        let mut config = self
            .config
            .lock()
            .map_err(|_| Error::Backend("route manager config lock poisoned".into()))?;
        config.fallback_device_id = device_id;
        Ok(())
    }

    /// Current fallback device preference.
    pub fn fallback_device_id(&self) -> Option<String> {
        self.config
            .lock()
            .ok()
            .and_then(|config| config.fallback_device_id.clone())
    }

    /// Apply (or update) a route for one app and one device.
    pub fn apply_route(&self, config: RouteConfig) -> Result<RouteState> {
        self.apply_route_to_devices(config, &[])
    }

    /// Apply a route for one app with optional fan-out to extra devices.
    ///
    /// Returns `NotSupportedByBackend` when more than one device is requested
    /// and the active backend does not support fan-out.
    pub fn apply_route_to_devices(
        &self,
        config: RouteConfig,
        extra_device_ids: &[String],
    ) -> Result<RouteState> {
        if self.safe_mode.load(Ordering::SeqCst) {
            return Err(Error::SafeMode("routing is disabled in safe mode".into()));
        }
        if !extra_device_ids.is_empty() && !self.backend.supports_fan_out() {
            return Err(Error::NotSupportedByBackend("fan-out"));
        }
        let devices = self.backend.enumerate_output_devices()?;
        if !devices.iter().any(|d| d.id == config.device_id) {
            return Err(Error::DeviceNotFound(config.device_id.clone()));
        }
        for extra in extra_device_ids {
            if !devices.iter().any(|d| d.id == *extra) {
                return Err(Error::DeviceNotFound(extra.clone()));
            }
        }
        let key = config.app.key();
        let mut state = self.lock_state()?;

        let original = match state.routes.get(&key) {
            Some(existing) => existing.original_device_id.clone(),
            None => self
                .backend
                .get_app_output_device(&config.app)
                .unwrap_or(None),
        };

        let prior_for_journal = state
            .routes
            .get(&key)
            .and_then(|route| route.current_device_id.clone())
            .or_else(|| original.clone());
        self.journal_change(&config.app, prior_for_journal, &config.device_id)?;
        self.backend
            .set_app_output_device(&config.app, &config.device_id)?;
        for extra in extra_device_ids {
            self.backend.set_app_output_device(&config.app, extra)?;
        }

        if self.backend.supports_per_app_controls() {
            let _ = self.backend.set_app_volume(&config.app, config.volume);
            let _ = self.backend.set_app_muted(&config.app, config.muted);
            let _ = self
                .backend
                .set_app_paused(&config.app, config.paused || config.muted);
            let _ = self.backend.set_app_gain(&config.app, config.gain_db);
        }

        let latency_ms = self.backend.route_latency_ms(&config.app).unwrap_or(None);

        let tracked = state.routes.entry(key).or_insert(TrackedRoute {
            config: config.clone(),
            original_device_id: original,
            current_device_id: None,
            active: false,
            rerouted_from: None,
            fan_out_device_ids: Vec::new(),
        });
        tracked.config = config;
        tracked.current_device_id = Some(tracked.config.device_id.clone());
        tracked.active = true;
        tracked.rerouted_from = None;
        tracked.fan_out_device_ids = extra_device_ids.to_vec();

        Ok(tracked.to_state(latency_ms))
    }

    /// Remove a route and restore the app's default output.
    pub fn remove_route(&self, app: &AppIdentity) -> Result<()> {
        let key = app.key();
        let mut state = self.lock_state()?;
        if let Some(existing) = state.routes.remove(&key) {
            let prior = existing.current_device_id.clone();
            self.journal_cleared(app, prior)?;
            match self.backend.clear_app_output_device(app) {
                Ok(()) => Ok(()),
                Err(Error::SessionNotFound(_)) => Ok(()),
                Err(error) => {
                    // Put the route back so state matches reality.
                    state.routes.insert(key, existing);
                    Err(error)
                }
            }
        } else {
            Ok(())
        }
    }

    /// List active output devices from the backend.
    pub fn list_devices(&self) -> Result<Vec<crate::model::DeviceInfo>> {
        self.backend.enumerate_output_devices()
    }

    /// List app audio sessions from the backend.
    pub fn list_sessions(&self) -> Result<Vec<crate::model::AudioSession>> {
        self.backend.enumerate_app_sessions()
    }

    /// List all tracked routes with current state and latency.
    pub fn list_routes(&self) -> Result<Vec<RouteState>> {
        let state = self.lock_state()?;
        let mut routes: Vec<RouteState> = state
            .routes
            .values()
            .map(|route| {
                let latency = self
                    .backend
                    .route_latency_ms(&route.config.app)
                    .unwrap_or(None);
                route.to_state(latency)
            })
            .collect();
        routes.sort_by(|a, b| a.app.executable.cmp(&b.app.executable));
        Ok(routes)
    }

    /// Get a single route state.
    pub fn get_route(&self, app: &AppIdentity) -> Result<Option<RouteState>> {
        let state = self.lock_state()?;
        Ok(state.routes.get(&app.key()).map(|route| {
            let latency = self
                .backend
                .route_latency_ms(&route.config.app)
                .unwrap_or(None);
            route.to_state(latency)
        }))
    }

    /// Handle a removed device: reroute affected apps to the fallback device
    /// and remember the original target for restoration.
    pub fn handle_device_removed(&self, device_id: &str) -> Result<Vec<RouteEvent>> {
        let fallback = self.fallback_device().filter(|id| id != device_id);
        let mut state = self.lock_state()?;
        let mut events = Vec::new();
        let keys: Vec<String> = state
            .routes
            .iter()
            .filter(|(_, route)| {
                route.current_device_id.as_deref() == Some(device_id)
                    || route.config.device_id == device_id
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in keys {
            let Some(route) = state.routes.get_mut(&key) else {
                continue;
            };
            route.rerouted_from = Some(device_id.to_string());
            let executable = route.config.app.executable.clone();
            match fallback.as_deref() {
                Some(fallback_id) => {
                    let prior = route.current_device_id.clone();
                    if let Err(error) = self.journal_change(&route.config.app, prior, fallback_id) {
                        route.current_device_id = None;
                        route.active = false;
                        events.push(RouteEvent::Failed {
                            executable,
                            message: error.to_string(),
                        });
                        continue;
                    }
                    match self
                        .backend
                        .set_app_output_device(&route.config.app, fallback_id)
                    {
                        Ok(()) => {
                            route.current_device_id = Some(fallback_id.to_string());
                            route.active = true;
                            events.push(RouteEvent::Fallback {
                                executable,
                                from_device_id: device_id.to_string(),
                                to_device_id: Some(fallback_id.to_string()),
                            });
                        }
                        Err(error) => {
                            route.current_device_id = None;
                            route.active = false;
                            events.push(RouteEvent::Failed {
                                executable,
                                message: error.to_string(),
                            });
                        }
                    }
                }
                None => {
                    let prior = route.current_device_id.clone();
                    let _ = self.journal_cleared(&route.config.app, prior);
                    let _ = self.backend.clear_app_output_device(&route.config.app);
                    route.current_device_id = None;
                    route.active = false;
                    events.push(RouteEvent::Fallback {
                        executable,
                        from_device_id: device_id.to_string(),
                        to_device_id: None,
                    });
                }
            }
        }
        Ok(events)
    }

    /// Handle a reconnected device: restore routes that were moved away from
    /// it by a removal.
    pub fn handle_device_added(&self, device_id: &str) -> Result<Vec<RouteEvent>> {
        let devices = self.backend.enumerate_output_devices()?;
        if !devices.iter().any(|d| d.id == device_id) {
            return Ok(Vec::new());
        }
        let mut state = self.lock_state()?;
        let mut events = Vec::new();
        let keys: Vec<String> = state
            .routes
            .iter()
            .filter(|(_, route)| route.rerouted_from.as_deref() == Some(device_id))
            .map(|(key, _)| key.clone())
            .collect();
        for key in keys {
            let Some(route) = state.routes.get_mut(&key) else {
                continue;
            };
            let executable = route.config.app.executable.clone();
            let target = route.config.device_id.clone();
            let prior = route.current_device_id.clone();
            if let Err(error) = self.journal_change(&route.config.app, prior, &target) {
                events.push(RouteEvent::Failed {
                    executable,
                    message: error.to_string(),
                });
                continue;
            }
            match self
                .backend
                .set_app_output_device(&route.config.app, &target)
            {
                Ok(()) => {
                    route.current_device_id = Some(target.clone());
                    route.active = true;
                    route.rerouted_from = None;
                    events.push(RouteEvent::Restored {
                        executable,
                        device_id: target,
                    });
                }
                Err(error) => {
                    events.push(RouteEvent::Failed {
                        executable,
                        message: error.to_string(),
                    });
                }
            }
        }
        Ok(events)
    }

    /// Reset every app to the system default (used by panic restore and
    /// safe mode). Keeps the saved route definitions, clears active routes.
    pub fn panic_restore_all(&self) -> Result<usize> {
        let state = self.lock_state()?;
        let mut count = 0;
        for route in state.routes.values() {
            let _ = self.journal_cleared(&route.config.app, route.current_device_id.clone());
            if self
                .backend
                .clear_app_output_device(&route.config.app)
                .is_ok()
            {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Clear all tracked routes without calling the backend (used by safe mode
    /// when routing is disabled).
    pub fn clear_tracked_routes(&self) -> Result<()> {
        let mut state = self.lock_state()?;
        state.routes.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::mock::MockBackend;
    use crate::model::BackendChoice;

    fn setup(fan_out: bool) -> (Arc<MockBackend>, RouteManager) {
        let mock = Arc::new(MockBackend::with_fan_out(fan_out));
        mock.add_device("dev-a", "Speakers", true).expect("device");
        mock.add_device("dev-b", "Headphones", false)
            .expect("device");
        mock.add_device("dev-c", "HDMI", false).expect("device");
        let backend: Arc<dyn Backend> = mock.clone();
        let manager = RouteManager::new(backend, RouteManagerConfig::default());
        (mock, manager)
    }

    fn app(name: &str) -> AppIdentity {
        AppIdentity::new(name, None)
    }

    #[test]
    fn apply_route_tracks_original_and_current_device() {
        let (mock, manager) = setup(false);
        let spotify = app("spotify.exe");
        mock.add_session(10, spotify.clone(), Some("dev-a".into()))
            .expect("session");
        let state = manager
            .apply_route(RouteConfig::new(spotify.clone(), "dev-b"))
            .expect("route");
        assert_eq!(state.device_id, "dev-b");
        assert_eq!(state.original_device_id.as_deref(), Some("dev-a"));
        assert!(state.active);
        assert_eq!(
            mock.get_app_output_device(&spotify).expect("get"),
            Some("dev-b".to_string())
        );
        let routes = manager.list_routes().expect("list");
        assert_eq!(routes.len(), 1);
    }

    #[test]
    fn multiple_apps_to_one_device() {
        let (mock, manager) = setup(false);
        let a = app("spotify.exe");
        let b = app("game.exe");
        mock.add_session(1, a.clone(), Some("dev-a".into()))
            .expect("session");
        mock.add_session(2, b.clone(), Some("dev-a".into()))
            .expect("session");
        manager
            .apply_route(RouteConfig::new(a.clone(), "dev-b"))
            .expect("route a");
        manager
            .apply_route(RouteConfig::new(b.clone(), "dev-b"))
            .expect("route b");
        assert_eq!(
            mock.get_app_output_device(&a).expect("get a"),
            Some("dev-b".to_string())
        );
        assert_eq!(
            mock.get_app_output_device(&b).expect("get b"),
            Some("dev-b".to_string())
        );
        assert_eq!(manager.list_routes().expect("list").len(), 2);
    }

    #[test]
    fn fan_out_requires_backend_support() {
        let (mock, manager) = setup(false);
        let spotify = app("spotify.exe");
        mock.add_session(1, spotify.clone(), Some("dev-a".into()))
            .expect("session");
        let result = manager.apply_route_to_devices(
            RouteConfig::new(spotify.clone(), "dev-b"),
            &["dev-c".to_string()],
        );
        assert!(matches!(
            result,
            Err(Error::NotSupportedByBackend("fan-out"))
        ));

        let (mock2, manager2) = setup(true);
        mock2
            .add_session(1, spotify.clone(), Some("dev-a".into()))
            .expect("session");
        let state = manager2
            .apply_route_to_devices(
                RouteConfig::new(spotify.clone(), "dev-b"),
                &["dev-c".to_string()],
            )
            .expect("fan out");
        assert_eq!(state.fan_out_device_ids, vec!["dev-c".to_string()]);
    }

    #[test]
    fn device_removal_uses_fallback_and_readd_restores() {
        let (mock, manager) = setup(false);
        manager
            .set_fallback_device(Some("dev-c".into()))
            .expect("fallback");
        let spotify = app("spotify.exe");
        mock.add_session(1, spotify.clone(), Some("dev-a".into()))
            .expect("session");
        manager
            .apply_route(RouteConfig::new(spotify.clone(), "dev-b"))
            .expect("route");

        mock.remove_device("dev-b").expect("remove device");
        let events = manager.handle_device_removed("dev-b").expect("handle");
        assert_eq!(
            events,
            vec![RouteEvent::Fallback {
                executable: "spotify.exe".into(),
                from_device_id: "dev-b".into(),
                to_device_id: Some("dev-c".into()),
            }]
        );
        let state = manager
            .get_route(&spotify)
            .expect("get")
            .expect("route exists");
        assert_eq!(state.device_id, "dev-c");
        assert_eq!(
            mock.get_app_output_device(&spotify).expect("get"),
            Some("dev-c".to_string())
        );

        mock.add_device("dev-b", "Headphones", false)
            .expect("re-add device");
        let events = manager.handle_device_added("dev-b").expect("added");
        assert_eq!(
            events,
            vec![RouteEvent::Restored {
                executable: "spotify.exe".into(),
                device_id: "dev-b".into(),
            }]
        );
        let state = manager
            .get_route(&spotify)
            .expect("get")
            .expect("route exists");
        assert_eq!(state.device_id, "dev-b");
        assert_eq!(
            mock.get_app_output_device(&spotify).expect("get"),
            Some("dev-b".to_string())
        );
    }

    #[test]
    fn device_removal_without_user_fallback_uses_default_device() {
        let (mock, manager) = setup(false);
        let spotify = app("spotify.exe");
        mock.add_session(1, spotify.clone(), Some("dev-a".into()))
            .expect("session");
        manager
            .apply_route(RouteConfig::new(spotify.clone(), "dev-b"))
            .expect("route");
        mock.remove_device("dev-b").expect("remove");
        let events = manager.handle_device_removed("dev-b").expect("handle");
        assert_eq!(
            events,
            vec![RouteEvent::Fallback {
                executable: "spotify.exe".into(),
                from_device_id: "dev-b".into(),
                to_device_id: Some("dev-a".into()),
            }]
        );
        let state = manager.get_route(&spotify).expect("get").expect("route");
        assert_eq!(state.device_id, "dev-a");
        assert!(state.active);
    }

    #[test]
    fn device_removal_with_no_device_at_all_marks_route_inactive() {
        let (mock, manager) = setup(false);
        let spotify = app("spotify.exe");
        mock.add_session(1, spotify.clone(), Some("dev-a".into()))
            .expect("session");
        manager
            .apply_route(RouteConfig::new(spotify.clone(), "dev-b"))
            .expect("route");
        mock.remove_device("dev-b").expect("remove");
        mock.remove_device("dev-a").expect("remove default");
        mock.remove_device("dev-c").expect("remove");
        let events = manager.handle_device_removed("dev-b").expect("handle");
        assert_eq!(
            events,
            vec![RouteEvent::Fallback {
                executable: "spotify.exe".into(),
                from_device_id: "dev-b".into(),
                to_device_id: None,
            }]
        );
        let state = manager.get_route(&spotify).expect("get").expect("route");
        assert!(!state.active);
        assert_eq!(state.device_id, "");
    }

    #[test]
    fn remove_route_clears_backend_and_state() {
        let (mock, manager) = setup(false);
        let spotify = app("spotify.exe");
        mock.add_session(1, spotify.clone(), Some("dev-a".into()))
            .expect("session");
        manager
            .apply_route(RouteConfig::new(spotify.clone(), "dev-b"))
            .expect("route");
        manager.remove_route(&spotify).expect("remove");
        assert!(manager.list_routes().expect("list").is_empty());
        assert_eq!(
            mock.get_app_output_device(&spotify).expect("get"),
            Some("dev-a".to_string())
        );
    }

    #[test]
    fn latency_from_backend_is_shown_per_route() {
        let (mock, manager) = setup(false);
        let spotify = app("spotify.exe");
        mock.add_session(1, spotify.clone(), Some("dev-a".into()))
            .expect("session");
        mock.set_latency(&spotify, 12.5).expect("latency");
        let state = manager
            .apply_route(RouteConfig::new(spotify.clone(), "dev-b"))
            .expect("route");
        assert_eq!(state.latency_ms, Some(12.5));
    }

    #[test]
    fn missing_device_or_app_is_an_error() {
        let (mock, manager) = setup(false);
        let spotify = app("spotify.exe");
        mock.add_session(1, spotify.clone(), Some("dev-a".into()))
            .expect("session");
        assert!(matches!(
            manager.apply_route(RouteConfig::new(spotify.clone(), "missing")),
            Err(Error::DeviceNotFound(_))
        ));
        let other = app("other.exe");
        assert!(matches!(
            manager.apply_route(RouteConfig::new(other, "dev-b")),
            Err(Error::SessionNotFound(_))
        ));
    }

    #[test]
    fn backend_name_and_capabilities_exposed() {
        let (_mock, manager) = setup(false);
        assert_eq!(manager.backend_name(), "mock");
        let caps = manager.capabilities();
        assert_eq!(caps.name, "mock");
        assert_eq!(BackendChoice::default(), BackendChoice::CaptureRender);
    }
}
