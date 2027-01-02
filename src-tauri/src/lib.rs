//! Audinium desktop host.

mod app_icons;
pub mod cli;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use audio_engine::automation::{self, AutomationAction};
use audio_engine::backend::Backend;
use audio_engine::config::{default_data_dir, AppConfig};
use audio_engine::diagnostics::{self, DiagnosticBundle, HealthReport, SeverityFilter};
use audio_engine::journal::JournalSession;
use audio_engine::log::{EventLog, LogLevel};
use audio_engine::model::{
    AppIdentity, AudioSession, BackendChoice, DeviceInfo, RouteConfig, RouteState,
};
use audio_engine::profiles;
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
    config: std::sync::Mutex<AppConfig>,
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
fn get_app_icon(pid: u32) -> Result<Option<String>, String> {
    app_icons::get_app_icon(pid)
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
    let routes = state.routes();
    apply_route_with_log(
        &routes,
        &state.log,
        request.route,
        &request.extra_device_ids,
    )
    .map_err(|e| e.to_string())
}

fn apply_route_with_log(
    routes: &RouteManager,
    log: &EventLog,
    route: RouteConfig,
    extra_device_ids: &[String],
) -> audio_engine::Result<audio_engine::model::RouteState> {
    let app = route.app.clone();
    let device_id = route.device_id.clone();
    let backend = routes.backend_name().to_string();
    let started = Instant::now();
    let result = routes.apply_route_to_devices(route, extra_device_ids);
    let mut details = BTreeMap::from([
        ("app".to_string(), app.executable.clone()),
        ("backend".to_string(), backend),
        ("device_id".to_string(), device_id.clone()),
        (
            "duration_ms".to_string(),
            started.elapsed().as_millis().to_string(),
        ),
    ]);
    let (level, message) = match &result {
        Ok(state) => {
            details.insert("outcome".into(), "success".into());
            if let Some(latency) = state.latency_ms {
                details.insert("latency_ms".into(), format!("{latency:.2}"));
            }
            (
                LogLevel::Info,
                format!("routed {} to {device_id}", app.executable),
            )
        }
        Err(error) => {
            details.insert("outcome".into(), "failure".into());
            details.insert("error".into(), error.to_string());
            (
                LogLevel::Error,
                format!("could not route {} to {device_id}: {error}", app.executable),
            )
        }
    };
    if let Err(error) = log.append_with_details(level, "routing", &message, details) {
        eprintln!(
            "failed to log route attempt for {}: {error}",
            app.executable
        );
    }
    result
}

fn log_backend_operation_error(
    log: &EventLog,
    backend: &str,
    operation: &str,
    app: Option<&AppIdentity>,
    error: &audio_engine::Error,
) {
    let mut details = BTreeMap::from([
        ("backend".to_string(), backend.to_string()),
        ("operation".to_string(), operation.to_string()),
        ("outcome".to_string(), "failure".to_string()),
        ("error".to_string(), error.to_string()),
    ]);
    if let Some(app) = app {
        details.insert("app".into(), app.executable.clone());
    }
    if let Err(log_error) = log.append_with_details(
        LogLevel::Error,
        "automation",
        &format!("{operation} failed: {error}"),
        details,
    ) {
        eprintln!("failed to log {operation} error: {log_error}");
    }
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
    // Safe mode can be cleared from the UI after startup; report the live
    // state so a reload does not show a stale banner.
    let mut report = state.startup.clone();
    report.safe_mode = state.routes.is_safe_mode();
    report
}

fn build_bundle_for(state: &AppState) -> Result<DiagnosticBundle, String> {
    let username = std::env::var("USERNAME").ok();
    diagnostics::build_bundle(
        &state.log,
        state.routes.backend().as_ref(),
        &state.data_dir(),
        username.as_deref(),
        &diagnostics::windows_version_string(),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn review_diagnostics_bundle(state: State<'_, AppState>) -> Result<DiagnosticBundle, String> {
    build_bundle_for(&state)
}

#[tauri::command]
fn save_diagnostics_bundle(
    state: State<'_, AppState>,
    path: String,
) -> Result<Vec<String>, String> {
    let bundle = build_bundle_for(&state)?;
    bundle
        .write_zip(Path::new(&path))
        .map_err(|e| e.to_string())?;
    Ok(bundle.review_list())
}

#[tauri::command]
fn get_logs(
    state: State<'_, AppState>,
    filter: Option<String>,
    search: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<audio_engine::log::LogEntry>, String> {
    let filter = match filter.as_deref() {
        Some("warn") => SeverityFilter::Warn,
        Some("error") => SeverityFilter::Error,
        Some("info") => SeverityFilter::Info,
        _ => SeverityFilter::All,
    };
    diagnostics::view_logs(&state.log, filter, search.as_deref(), limit.unwrap_or(500))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn run_diagnostics_health(state: State<'_, AppState>) -> HealthReport {
    diagnostics::run_health_check(
        state.routes.backend().as_ref(),
        &state.journal_dir,
        &state.log,
        None,
    )
}

#[tauri::command]
fn get_system_info() -> serde_json::Value {
    let version = diagnostics::windows_version_string();
    let tested_json = include_str!("../resources/tested-builds.json");
    let tested = diagnostics::load_tested_builds(tested_json).unwrap_or_default();
    let build_tested = diagnostics::is_build_tested(&tested, &version);
    serde_json::json!({
        "audinium_version": audio_engine::VERSION,
        "windows_version": version,
        "build_tested": build_tested,
        "tested_builds": tested.builds,
        "updater_feature": audio_engine::updater::UPDATER_FEATURE,
    })
}

#[tauri::command]
fn get_start_with_windows() -> bool {
    registry_start_with_windows_enabled()
}

#[tauri::command]
fn set_start_with_windows(enabled: bool) -> Result<(), String> {
    registry_set_start_with_windows(enabled)
}

#[cfg(windows)]
fn registry_set_start_with_windows(enabled: bool) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };
    unsafe {
        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let mut key = HKEY::default();
        let opened = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut key,
        );
        if opened.0 != 0 {
            return Err(format!("cannot open Run registry key: error {}", opened.0));
        }
        let name: Vec<u16> = "Audinium".encode_utf16().chain(Some(0)).collect();
        let result = if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let command = format!("\"{}\"", exe.display());
            let wide: Vec<u16> = command.encode_utf16().chain(Some(0)).collect();
            let written = RegSetValueExW(
                key,
                PCWSTR(name.as_ptr()),
                0,
                REG_SZ,
                Some(std::slice::from_raw_parts(
                    wide.as_ptr() as *const u8,
                    wide.len() * 2,
                )),
            );
            if written.0 == 0 {
                Ok(())
            } else {
                Err(format!("cannot write Run value: error {}", written.0))
            }
        } else {
            // Value already absent is a clean disabled state.
            let _ = RegDeleteValueW(key, PCWSTR(name.as_ptr()));
            Ok(())
        };
        let _ = RegCloseKey(key);
        result
    }
}

#[cfg(not(windows))]
fn registry_set_start_with_windows(_enabled: bool) -> Result<(), String> {
    Err("start with Windows is only supported on Windows".into())
}

#[cfg(windows)]
fn registry_start_with_windows_enabled() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ,
    };
    unsafe {
        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut key,
        )
        .is_err()
        {
            return false;
        }
        let name: Vec<u16> = "Audinium".encode_utf16().chain(Some(0)).collect();
        let mut kind = REG_SZ;
        let mut size: u32 = 0;
        let queried = RegQueryValueExW(
            key,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut kind),
            None,
            Some(&mut size),
        );
        let exists = queried.0 == 0;
        let _ = RegCloseKey(key);
        exists
    }
}

#[cfg(not(windows))]
fn registry_start_with_windows_enabled() -> bool {
    false
}

fn swap_config(state: &State<'_, AppState>, config: AppConfig) -> Result<AppConfig, String> {
    let mut guard = state
        .config
        .lock()
        .map_err(|_| "config lock poisoned".to_string())?;
    *guard = config.clone();
    Ok(config)
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    state
        .config
        .lock()
        .map(|config| config.clone())
        .map_err(|_| "config lock poisoned".to_string())
}

#[tauri::command]
fn set_config(state: State<'_, AppState>, config: AppConfig) -> Result<AppConfig, String> {
    config.save(&state.data_dir()).map_err(|e| e.to_string())?;
    swap_config(&state, config)
}

#[tauri::command]
fn export_config(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let config = state
        .config
        .lock()
        .map_err(|_| "config lock poisoned".to_string())?
        .clone();
    config
        .export_to(Path::new(&path))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn import_config(state: State<'_, AppState>, path: String) -> Result<AppConfig, String> {
    let config =
        AppConfig::import_from(Path::new(&path), &state.data_dir()).map_err(|e| e.to_string())?;
    swap_config(&state, config)
}

#[tauri::command]
fn reset_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    let config = AppConfig::reset(&state.data_dir()).map_err(|e| e.to_string())?;
    swap_config(&state, config)
}

#[tauri::command]
fn list_profiles(state: State<'_, AppState>) -> Result<Vec<(String, usize)>, String> {
    profiles::list(&state.data_dir()).map_err(|e| e.to_string())
}

#[tauri::command]
fn create_profile(state: State<'_, AppState>, name: String) -> Result<AppConfig, String> {
    let config = profiles::create(&state.data_dir(), &name).map_err(|e| e.to_string())?;
    swap_config(&state, config)
}

#[tauri::command]
fn rename_profile(
    state: State<'_, AppState>,
    old: String,
    new: String,
) -> Result<AppConfig, String> {
    let config = profiles::rename(&state.data_dir(), &old, &new).map_err(|e| e.to_string())?;
    swap_config(&state, config)
}

#[tauri::command]
fn duplicate_profile(
    state: State<'_, AppState>,
    source: String,
    target: String,
) -> Result<AppConfig, String> {
    let config =
        profiles::duplicate(&state.data_dir(), &source, &target).map_err(|e| e.to_string())?;
    swap_config(&state, config)
}

#[tauri::command]
fn delete_profile(state: State<'_, AppState>, name: String) -> Result<AppConfig, String> {
    let config = profiles::delete(&state.data_dir(), &name).map_err(|e| e.to_string())?;
    swap_config(&state, config)
}

#[tauri::command]
fn switch_profile(state: State<'_, AppState>, name: Option<String>) -> Result<AppConfig, String> {
    let config =
        profiles::switch_optional(&state.data_dir(), name.as_deref()).map_err(|e| e.to_string())?;
    apply_effective_routes(&state.routes, &config, &state.log);
    swap_config(&state, config)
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
) -> audio_engine::Result<Vec<RouteEvent>> {
    match event {
        audio_engine::hotplug::DeviceEvent::Removed(id) => routes.handle_device_removed(&id),
        audio_engine::hotplug::DeviceEvent::Added(id) => routes.handle_device_added(&id),
        audio_engine::hotplug::DeviceEvent::StateChanged { id, state } => {
            // DEVICE_STATE_ACTIVE = 1.
            if state == 1 {
                routes.handle_device_added(&id)
            } else {
                routes.handle_device_removed(&id)
            }
        }
    }
}

fn local_app_data_dir() -> PathBuf {
    default_data_dir()
}

fn load_config(dir: &Path) -> AppConfig {
    match AppConfig::load(dir) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("config error, using defaults: {error}");
            AppConfig::default()
        }
    }
}

impl AppState {
    fn data_dir(&self) -> PathBuf {
        self.journal_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(local_app_data_dir)
    }
}

/// Apply the routes from the active profile or ad-hoc config.
fn apply_effective_routes(routes: &RouteManager, config: &AppConfig, log: &EventLog) {
    if routes.is_safe_mode() {
        return;
    }
    for route in config.effective_routes() {
        let _ = apply_route_with_log(routes, log, route, &[]);
    }
}

/// Background automation loop: session polling with debounce, auto re-binding,
/// auto profile switching, call mode, and schedule checks.
fn spawn_automation(
    app: tauri::AppHandle,
    routes: Arc<RouteManager>,
    log: EventLog,
    call_active: Arc<std::sync::Mutex<bool>>,
) {
    let _ = std::thread::Builder::new()
        .name("audinium-automation".into())
        .spawn(move || {
            let mut debouncer = automation::Debouncer::new();
            let mut last_minute_key = String::new();
            loop {
                std::thread::sleep(std::time::Duration::from_secs(2));
                let state = app.state::<AppState>();
                let config = match state.config.lock() {
                    Ok(guard) => guard.clone(),
                    Err(error) => {
                        eprintln!("automation config lock failed: {error}");
                        continue;
                    }
                };
                let sessions = match routes.list_sessions() {
                    Ok(sessions) => sessions,
                    Err(error) => {
                        log_backend_operation_error(
                            &log,
                            routes.backend_name(),
                            "enumerate app sessions",
                            None,
                            &error,
                        );
                        continue;
                    }
                };
                let devices: Vec<String> = match routes.list_devices() {
                    Ok(list) => list.into_iter().map(|device| device.id).collect(),
                    Err(error) => {
                        log_backend_operation_error(
                            &log,
                            routes.backend_name(),
                            "enumerate output devices",
                            None,
                            &error,
                        );
                        continue;
                    }
                };
                let now_ms = audio_engine::log::now_ms();
                let minute_of_day = ((now_ms / 60_000) % 1440) as u16;
                // 1970-01-01 was a Thursday (4).
                let weekday = (((now_ms / 86_400_000) + 4) % 7) as u8;
                let minute_key = format!("{weekday}-{minute_of_day}");
                let minute_changed = last_minute_key != minute_key;
                if minute_changed {
                    last_minute_key = minute_key;
                }
                // Debounce auto re-binding so repeated session events collapse.
                for session in &sessions {
                    if debouncer.should_bind(&session.identity, now_ms, 1_500) {
                        if let Some(route) = config
                            .effective_routes()
                            .into_iter()
                            .find(|r| r.app.matches(&session.identity))
                        {
                            let _ = apply_route_with_log(&routes, &log, route, &[]);
                        }
                    }
                }
                let mut call_flag = match call_active.lock() {
                    Ok(guard) => *guard,
                    Err(error) => {
                        eprintln!("automation call-mode lock failed: {error}");
                        continue;
                    }
                };
                let actions = automation::evaluate(
                    &config,
                    &sessions,
                    &devices,
                    if minute_changed { minute_of_day } else { 1440 },
                    weekday,
                    &mut call_flag,
                );
                match call_active.lock() {
                    Ok(mut guard) => *guard = call_flag,
                    Err(error) => {
                        eprintln!("automation call-mode lock failed: {error}");
                        continue;
                    }
                }
                for action in actions {
                    match action {
                        AutomationAction::ApplyRoute(route) => {
                            let _ = apply_route_with_log(&routes, &log, route, &[]);
                        }
                        AutomationAction::SwitchProfile { name, reason } => {
                            match profiles::switch(&state.data_dir(), &name) {
                                Ok(updated) => match state.config.lock() {
                                    Ok(mut guard) => {
                                        *guard = updated;
                                        let _ = log.append(
                                            LogLevel::Info,
                                            "automation",
                                            &format!("switched profile to {name}: {reason}"),
                                        );
                                        let _ = app.emit("profile-switched", name);
                                    }
                                    Err(error) => {
                                        eprintln!("automation config lock failed: {error}");
                                    }
                                },
                                Err(error) => {
                                    if let Err(log_error) = log.append_with_details(
                                        LogLevel::Error,
                                        "automation",
                                        &format!("profile switch to {name} failed: {error}"),
                                        BTreeMap::from([
                                            ("profile".into(), name),
                                            ("reason".into(), reason),
                                            ("error".into(), error.to_string()),
                                        ]),
                                    ) {
                                        eprintln!(
                                            "failed to log profile switch error: {log_error}"
                                        );
                                    }
                                }
                            }
                        }
                        AutomationAction::CallStarted {
                            app: call_app,
                            headset_device_id,
                        } => {
                            let _ = log.append(
                                LogLevel::Info,
                                "call-mode",
                                &format!("call detected in {}", call_app.executable),
                            );
                            if let Some(device) = &headset_device_id {
                                let mut route = RouteConfig::new(call_app.clone(), device.clone());
                                route.muted = false;
                                let _ = apply_route_with_log(&routes, &log, route, &[]);
                            }
                            for (other, volume, mute) in
                                automation::call_mode_volume_targets(&config, &sessions, &call_app)
                            {
                                let backend = routes.backend();
                                let result = if mute {
                                    backend.set_app_muted(&other, true)
                                } else {
                                    backend.set_app_volume(&other, volume)
                                };
                                if let Err(error) = result {
                                    log_backend_operation_error(
                                        &log,
                                        routes.backend_name(),
                                        if mute {
                                            "mute other call-mode app"
                                        } else {
                                            "lower other call-mode app"
                                        },
                                        Some(&other),
                                        &error,
                                    );
                                }
                            }
                        }
                        AutomationAction::CallEnded => {
                            let _ = log.append(
                                LogLevel::Info,
                                "call-mode",
                                "call ended; restoring routes",
                            );
                            for session in &sessions {
                                let backend = routes.backend();
                                if let Err(error) = backend.set_app_volume(&session.identity, 1.0) {
                                    log_backend_operation_error(
                                        &log,
                                        routes.backend_name(),
                                        "restore call-mode app volume",
                                        Some(&session.identity),
                                        &error,
                                    );
                                }
                                if let Err(error) = backend.set_app_muted(&session.identity, false)
                                {
                                    log_backend_operation_error(
                                        &log,
                                        routes.backend_name(),
                                        "restore call-mode app mute state",
                                        Some(&session.identity),
                                        &error,
                                    );
                                }
                            }
                            apply_effective_routes(&routes, &config, &log);
                        }
                    }
                }
            }
        });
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

pub fn run_cli(args: &[String]) -> i32 {
    cli::run(args)
}

pub fn run() {
    let data_dir = local_app_data_dir();
    let journal_dir = data_dir.join("journal");
    let log_path = data_dir.join("logs").join("audinium.log");
    let log = EventLog::new(&log_path);
    let _ = log.rotate_if_larger_than(5 * 1024 * 1024);
    let config = load_config(&data_dir);
    if config.log_retention_days > 0 {
        let _ = log.prune_older_than_days(config.log_retention_days);
    }

    let backend_choice = std::env::var(audio_engine::BACKEND_ENV)
        .ok()
        .and_then(|value| BackendChoice::parse(&value))
        .unwrap_or(config.backend);
    let backend = match audio_engine::create_backend(backend_choice) {
        Ok(backend) => Arc::<dyn Backend>::from(backend),
        Err(error) => {
            eprintln!("failed to create audio backend: {error}");
            return;
        }
    };

    // Startup recovery and safe mode check before any routing starts.
    let threshold = if config.safe_mode_threshold == 0 {
        SAFE_MODE_THRESHOLD
    } else {
        config.safe_mode_threshold
    };
    let startup = recovery::startup_check(backend.as_ref(), &journal_dir, &log, threshold);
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
    apply_effective_routes(&routes, &config, &log);

    // Start the watchdog process (restores default routing if we crash).
    spawn_watchdog(&journal_dir, &log_path, &log);

    let call_active = Arc::new(std::sync::Mutex::new(false));
    let state = AppState {
        routes: Arc::clone(&routes),
        journal_dir: journal_dir.clone(),
        log: log.clone(),
        session,
        startup,
        config: std::sync::Mutex::new(config),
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
            let watcher_log = log.clone();
            match DeviceWatcher::start(move |event| {
                let (event_name, device_id) = match &event {
                    audio_engine::hotplug::DeviceEvent::Removed(id) => ("removed", id.clone()),
                    audio_engine::hotplug::DeviceEvent::Added(id) => ("added", id.clone()),
                    audio_engine::hotplug::DeviceEvent::StateChanged { id, state } => {
                        (if *state == 1 { "added" } else { "removed" }, id.clone())
                    }
                };
                match handle_device_event(&watcher_routes, event) {
                    Ok(events) if !events.is_empty() => {
                        let _ = handle.emit("route-event", events);
                    }
                    Ok(_) => {}
                    Err(error) => {
                        let mut details = BTreeMap::new();
                        details.insert("device_id".into(), device_id.clone());
                        details.insert("event".into(), event_name.into());
                        details.insert("backend".into(), watcher_routes.backend_name().into());
                        if let Err(log_error) = watcher_log.append_with_details(
                            LogLevel::Error,
                            "device-watcher",
                            &format!("failed to handle {event_name} device {device_id}: {error}"),
                            details,
                        ) {
                            eprintln!("failed to log device event error: {log_error}");
                        }
                    }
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

            // Background automation (auto re-binding, profiles, call mode, scheduler).
            spawn_automation(
                app.handle().clone(),
                Arc::clone(&routes),
                log.clone(),
                Arc::clone(&call_active),
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_system_appearance,
            list_devices,
            list_sessions,
            get_app_icon,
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
            get_config,
            set_config,
            export_config,
            import_config,
            reset_config,
            list_profiles,
            create_profile,
            rename_profile,
            duplicate_profile,
            delete_profile,
            switch_profile,
            review_diagnostics_bundle,
            save_diagnostics_bundle,
            get_logs,
            run_diagnostics_health,
            get_system_info,
            get_start_with_windows,
            set_start_with_windows,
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
