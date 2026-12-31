//! Audinium desktop host.

use std::sync::Arc;

use audio_engine::backend::Backend;
use audio_engine::model::{AppIdentity, AudioSession, DeviceInfo, RouteConfig, RouteState};
use audio_engine::routing::{RouteEvent, RouteManager, RouteManagerConfig};
use audio_engine::{BackendCapabilities, DeviceWatcher};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, State};

/// Shared application state.
struct AppState {
    routes: Arc<RouteManager>,
}

impl AppState {
    fn routes(&self) -> Arc<RouteManager> {
        Arc::clone(&self.routes)
    }
}

/// System appearance snapshot sent to the frontend.
#[derive(Debug, Serialize)]
pub struct SystemAppearance {
    /// "dark" or "light" from the Windows app theme.
    pub theme: String,
    /// True when the Windows "Show animations" setting is off.
    pub reduced_motion: bool,
}

#[tauri::command]
fn get_system_appearance() -> SystemAppearance {
    let theme = match audio_engine::system::windows_app_theme() {
        Ok(audio_engine::system::AppTheme::Light) => "light",
        Ok(audio_engine::system::AppTheme::Dark) | Err(_) => "dark",
    };
    let reduced_motion = match audio_engine::system::windows_animations_enabled() {
        Ok(enabled) => !enabled,
        Err(_) => false,
    };
    SystemAppearance {
        theme: theme.to_string(),
        reduced_motion,
    }
}

#[tauri::command]
fn list_devices(state: State<'_, AppState>) -> Result<Vec<DeviceInfo>, String> {
    state.routes().list_devices().map_err(|e| e.to_string())
}

#[tauri::command]
fn list_sessions(state: State<'_, AppState>) -> Result<Vec<AudioSession>, String> {
    state.routes().list_sessions().map_err(|e| e.to_string())
}

#[tauri::command]
fn list_routes(state: State<'_, AppState>) -> Result<Vec<RouteState>, String> {
    state.routes().list_routes().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_route(state: State<'_, AppState>, app: AppIdentity) -> Result<Option<RouteState>, String> {
    state.routes().get_route(&app).map_err(|e| e.to_string())
}

/// Typed payload for creating or updating a route.
#[derive(Debug, Deserialize)]
struct RouteRequest {
    route: RouteConfig,
    #[serde(default)]
    extra_device_ids: Vec<String>,
}

#[tauri::command]
fn route_app(state: State<'_, AppState>, request: RouteRequest) -> Result<RouteState, String> {
    state
        .routes()
        .apply_route_to_devices(request.route, &request.extra_device_ids)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn remove_route(state: State<'_, AppState>, app: AppIdentity) -> Result<(), String> {
    state.routes().remove_route(&app).map_err(|e| e.to_string())
}

/// Typed payload for setting the fallback device.
#[derive(Debug, Deserialize)]
struct FallbackRequest {
    device_id: Option<String>,
}

#[tauri::command]
fn set_fallback_device(state: State<'_, AppState>, request: FallbackRequest) -> Result<(), String> {
    state
        .routes()
        .set_fallback_device(request.device_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_backend_capabilities(state: State<'_, AppState>) -> BackendCapabilities {
    state.routes().capabilities()
}

#[tauri::command]
fn get_backend_name(state: State<'_, AppState>) -> String {
    state.routes().backend_name().to_string()
}

fn handle_device_event(
    routes: &RouteManager,
    event: audio_engine::hotplug::DeviceEvent,
) -> Vec<RouteEvent> {
    match event {
        audio_engine::hotplug::DeviceEvent::Removed(id) => {
            routes.handle_device_removed(&id).unwrap_or_default()
        }
        audio_engine::hotplug::DeviceEvent::Added(id) => {
            routes.handle_device_added(&id).unwrap_or_default()
        }
        audio_engine::hotplug::DeviceEvent::StateChanged { id, state } => {
            // DEVICE_STATE_ACTIVE = 1.
            if state == 1 {
                routes.handle_device_added(&id).unwrap_or_default()
            } else {
                routes.handle_device_removed(&id).unwrap_or_default()
            }
        }
    }
}

pub fn run() {
    let backend = audio_engine::create_backend(audio_engine::default_backend_choice())
        .map(Arc::<dyn Backend>::from);
    let routes = match backend {
        Ok(backend) => Arc::new(RouteManager::new(backend, RouteManagerConfig::default())),
        Err(error) => {
            eprintln!("failed to create audio backend: {error}");
            // Fall back to the mock backend so the window still opens and can
            // report the failure state instead of crashing.
            let mock: Arc<dyn Backend> = Arc::new(audio_engine::backend::mock::MockBackend::new());
            Arc::new(RouteManager::new(mock, RouteManagerConfig::default()))
        }
    };

    tauri::Builder::default()
        .manage(AppState {
            routes: Arc::clone(&routes),
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let watcher_routes = Arc::clone(&routes);
            match DeviceWatcher::start(move |event| {
                let events = handle_device_event(&watcher_routes, event);
                if !events.is_empty() {
                    let _ = handle.emit("route-event", events);
                }
            }) {
                Ok(watcher) => {
                    // Keep the watcher alive for the app lifetime.
                    app.manage(watcher);
                }
                Err(error) => {
                    eprintln!("device watcher failed to start: {error}");
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_system_appearance,
            list_devices,
            list_sessions,
            list_routes,
            get_route,
            route_app,
            remove_route,
            set_fallback_device,
            get_backend_capabilities,
            get_backend_name,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Audinium");
}
