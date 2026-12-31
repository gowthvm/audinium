//! Audinium desktop host.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use audio_engine::backend::Backend;
use audio_engine::journal::JournalSession;
use audio_engine::log::{EventLog, LogLevel};
use audio_engine::model::{AppIdentity, AudioSession, DeviceInfo, RouteConfig, RouteState};
use audio_engine::recovery;
use audio_engine::routing::{RouteEvent, RouteManager, RouteManagerConfig};
use audio_engine::{BackendCapabilities, DeviceWatcher};
use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager, State};

/// Safe-mode threshold (consecutive abnormal exits) until config lands.
const SAFE_MODE_THRESHOLD: u32 = 3;

/// Shared application state.
struct AppState {
    routes: Arc<RouteManager>,
    journal_dir: PathBuf,
    log: EventLog,
    session: Option<JournalSession>,
    startup: recovery::StartupReport,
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

#[tauri::command]
fn get_startup_state(state: State<'_, AppState>) -> recovery::StartupReport {
    state.startup.clone()
}

#[tauri::command]
fn clear_safe_mode_state(state: State<'_, AppState>) -> Result<(), String> {
    recovery::clear_safe_mode(&state.journal_dir, &state.log).map_err(|e| e.to_string())?;
    state.routes.set_safe_mode(false);
    Ok(())
}

#[tauri::command]
fn panic_restore(state: State<'_, AppState>) -> Result<usize, String> {
    panic_restore_now(&state.routes, &state.journal_dir, &state.log)
}

/// Reset every app tracked in the journal to the system default. Shared with
/// the watchdog through `recovery::restore_all_to_default`.
fn panic_restore_now(
    routes: &RouteManager,
    journal_dir: &Path,
    log: &EventLog,
) -> Result<usize, String> {
    let report = recovery::restore_all_to_default(
        routes.backend().as_ref(),
        journal_dir,
        log,
        "panic restore",
    )
    .map_err(|e| e.to_string())?;
    routes.clear_tracked_routes().map_err(|e| e.to_string())?;
    let _ = log.append(
        LogLevel::Info,
        "recovery",
        &format!(
            "panic restore reset {} app(s) to system default",
            report.restored.len()
        ),
    );
    Ok(report.restored.len())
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

fn local_app_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Audinium")
}

/// Spawn the watchdog binary next to the main executable.
fn spawn_watchdog(journal_dir: &Path, log_path: &Path, log: &EventLog) {
    let Ok(exe) = std::env::current_exe() else {
        let _ = log.append(
            LogLevel::Warn,
            "watchdog",
            "cannot locate current executable",
        );
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    let watchdog_name = if cfg!(windows) {
        "audinium-watchdog.exe"
    } else {
        "audinium-watchdog"
    };
    let watchdog_path = dir.join(watchdog_name);
    if !watchdog_path.exists() {
        let _ = log.append(
            LogLevel::Warn,
            "watchdog",
            &format!("watchdog binary not found at {}", watchdog_path.display()),
        );
        return;
    }
    let result = std::process::Command::new(&watchdog_path)
        .arg("--main-pid")
        .arg(std::process::id().to_string())
        .arg("--journal-dir")
        .arg(journal_dir)
        .arg("--log")
        .arg(log_path)
        .spawn();
    match result {
        Ok(_) => {
            let _ = log.append(LogLevel::Info, "watchdog", "watchdog started");
        }
        Err(error) => {
            let _ = log.append(
                LogLevel::Warn,
                "watchdog",
                &format!("failed to start watchdog: {error}"),
            );
        }
    }
}

#[cfg(windows)]
fn spawn_panic_hotkey(app: tauri::AppHandle) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

    std::thread::Builder::new()
        .name("audinium-hotkey".into())
        .spawn(move || unsafe {
            let modifiers = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_SHIFT.0);
            // Ctrl + Alt + Shift + R
            if RegisterHotKey(None, 1, modifiers, 0x52).is_err() {
                let state = app.state::<AppState>();
                let _ = state.log.append(
                    LogLevel::Warn,
                    "hotkey",
                    "panic restore hotkey Ctrl+Alt+Shift+R could not be registered",
                );
                return;
            }
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                if message.message == WM_HOTKEY {
                    let state = app.state::<AppState>();
                    match panic_restore_now(&state.routes, &state.journal_dir, &state.log) {
                        Ok(count) => {
                            let _ = app.emit("panic-restore", count);
                        }
                        Err(error) => {
                            let _ = state.log.append(LogLevel::Error, "recovery", &error);
                        }
                    }
                }
            }
        })
        .ok();
}

#[cfg(not(windows))]
fn spawn_panic_hotkey(_app: tauri::AppHandle) {}

pub fn run() {
    let data_dir = local_app_data_dir();
    let journal_dir = data_dir.join("journal");
    let log_path = data_dir.join("logs").join("audinium.log");
    let log = EventLog::new(&log_path);
    let _ = log.rotate_if_larger_than(5 * 1024 * 1024);

    let backend = audio_engine::create_backend(audio_engine::default_backend_choice())
        .map(Arc::<dyn Backend>::from)
        .unwrap_or_else(|error| {
            eprintln!("failed to create audio backend: {error}");
            let mock: Arc<dyn Backend> = Arc::new(audio_engine::backend::mock::MockBackend::new());
            mock
        });

    // Startup recovery and safe mode check before any routing starts.
    let startup =
        recovery::startup_check(backend.as_ref(), &journal_dir, &log, SAFE_MODE_THRESHOLD);
    let safe_mode = startup.safe_mode;

    let session = match JournalSession::start(&journal_dir, std::process::id()) {
        Ok(session) => Some(session),
        Err(error) => {
            let _ = log.append(
                LogLevel::Warn,
                "journal",
                &format!("journal unavailable: {error}"),
            );
            None
        }
    };
    let mut manager = RouteManager::new(backend, RouteManagerConfig::default());
    if let Some(session) = &session {
        manager = manager.with_journal(session.clone());
    }
    manager.set_safe_mode(safe_mode);
    let routes = Arc::new(manager);

    // Start the watchdog process (restores default routing if we crash).
    spawn_watchdog(&journal_dir, &log_path, &log);

    let state = AppState {
        routes: Arc::clone(&routes),
        journal_dir: journal_dir.clone(),
        log,
        session,
        startup,
    };

    let builder = tauri::Builder::default()
        .manage(state)
        .setup(move |app| {
            let handle = app.handle().clone();

            // Tray icon with panic restore and quit.
            if let Ok(panic_item) =
                MenuItem::with_id(app, "panic_restore", "Panic restore", true, None::<&str>)
            {
                if let Ok(open_item) =
                    MenuItem::with_id(app, "open", "Open Audinium", true, None::<&str>)
                {
                    if let Ok(quit_item) =
                        MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)
                    {
                        if let Ok(menu) =
                            Menu::with_items(app, &[&open_item, &panic_item, &quit_item])
                        {
                            let tray_builder = TrayIconBuilder::with_id("audinium-tray")
                                .menu(&menu)
                                .on_menu_event(|app, event| match event.id().as_ref() {
                                    "open" => {
                                        if let Some(window) = app.get_webview_window("main") {
                                            let _ = window.show();
                                            let _ = window.set_focus();
                                        }
                                    }
                                    "panic_restore" => {
                                        let state = app.state::<AppState>();
                                        match panic_restore_now(
                                            &state.routes,
                                            &state.journal_dir,
                                            &state.log,
                                        ) {
                                            Ok(count) => {
                                                let _ = app.emit("panic-restore", count);
                                            }
                                            Err(error) => {
                                                let _ = state.log.append(
                                                    LogLevel::Error,
                                                    "recovery",
                                                    &error,
                                                );
                                            }
                                        }
                                    }
                                    "quit" => {
                                        app.exit(0);
                                    }
                                    _ => {}
                                });
                            // Icon is optional; without one the tray still builds on some builds.
                            if let Some(icon) = app.default_window_icon() {
                                let _ = tray_builder.icon(icon.clone()).build(app);
                            } else {
                                let _ = tray_builder.build(app);
                            }
                        }
                    }
                }
            }

            // Device hot-plug watcher.
            let watcher_routes = Arc::clone(&routes);
            match DeviceWatcher::start(move |event| {
                let events = handle_device_event(&watcher_routes, event);
                if !events.is_empty() {
                    let _ = handle.emit("route-event", events);
                }
            }) {
                Ok(watcher) => {
                    app.manage(watcher);
                }
                Err(error) => {
                    eprintln!("device watcher failed to start: {error}");
                }
            }

            // Global panic restore hotkey.
            spawn_panic_hotkey(app.handle().clone());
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
            get_startup_state,
            clear_safe_mode_state,
            panic_restore,
        ]);

    let app = match builder.build(tauri::generate_context!()) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("failed to build application: {error}");
            return;
        }
    };

    app.run(|app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            let state = app_handle.state::<AppState>();
            if let Some(session) = &state.session {
                recovery::finish_session(session, &state.journal_dir, &state.log);
            }
        }
    });
}
