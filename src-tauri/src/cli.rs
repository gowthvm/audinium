//! Command-line interface: same actions as the UI, with `--json` output.
//!
//! Run `audinium --help` for the command list. Exit codes: 0 success,
//! 1 error, 2 usage error.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use audio_engine::backend::{mock::MockBackend, Backend};
use audio_engine::config::{default_data_dir, AppConfig};
use audio_engine::log::{EventLog, LogLevel};
use audio_engine::model::{AppIdentity, RouteConfig, RouteState};
use audio_engine::profiles;
use audio_engine::recovery;
use audio_engine::routing::{RouteManager, RouteManagerConfig};
use audio_engine::{BackendChoice, Error};
use serde_json::{json, Value};

struct Options {
    json: bool,
    help: bool,
    version: bool,
    data_dir: PathBuf,
    backend_override: Option<String>,
    positionals: Vec<String>,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut json = false;
    let mut help = false;
    let mut version = false;
    let mut data_dir = default_data_dir();
    let mut backend_override = None;
    let mut positionals = Vec::new();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--json" => json = true,
            "--help" | "-h" => help = true,
            "--version" | "-V" => version = true,
            "--data-dir" => {
                index += 1;
                data_dir = PathBuf::from(
                    args.get(index)
                        .ok_or_else(|| "--data-dir needs a path".to_string())?,
                );
            }
            "--backend" => {
                index += 1;
                backend_override = Some(
                    args.get(index)
                        .ok_or_else(|| "--backend needs a name".to_string())?
                        .clone(),
                );
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option: {other}"));
            }
            other => positionals.push(other.to_string()),
        }
        index += 1;
    }
    Ok(Options {
        json,
        help,
        version,
        data_dir,
        backend_override,
        positionals,
    })
}

fn make_backend(name: &str) -> Result<Arc<dyn Backend>, Error> {
    if name == "mock" {
        let mock = MockBackend::with_fan_out(true);
        mock.add_device("dev-default", "Speakers (Default)", true)?;
        mock.add_device("dev-usb", "USB Headset", false)?;
        mock.add_device("dev-hdmi", "HDMI Output", false)?;
        mock.add_session(
            1001,
            AppIdentity::new("music.exe", None),
            Some("dev-default".into()),
        )?;
        mock.add_session(
            1002,
            AppIdentity::new("browser.exe", None),
            Some("dev-default".into()),
        )?;
        mock.add_session(
            1003,
            AppIdentity::new("game.exe", None),
            Some("dev-default".into()),
        )?;
        return Ok(Arc::new(mock));
    }
    let choice = BackendChoice::parse(name)
        .ok_or_else(|| Error::Config(format!("unknown backend: {name}")))?;
    audio_engine::create_backend(choice).map(Arc::from)
}

fn output(json_mode: bool, value: Value, human: impl FnOnce(&Value) -> String) {
    if json_mode {
        println!(
            "{}",
            serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".into())
        );
    } else {
        println!("{}", human(&value));
    }
}

fn run_impl(options: Options) -> Result<(), String> {
    if options.help {
        println!("{HELP}");
        return Ok(());
    }
    if options.version {
        println!("Audinium {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let command = options
        .positionals
        .first()
        .map(|s| s.as_str())
        .unwrap_or("help");
    let rest = if options.positionals.len() > 1 {
        &options.positionals[1..]
    } else {
        &[]
    };

    if command == "help" {
        println!("{HELP}");
        return Ok(());
    }
    if command == "list"
        && !matches!(
            rest.first().map(|s| s.as_str()).unwrap_or("all"),
            "devices" | "sessions" | "apps" | "routes" | "all"
        )
    {
        return Err("usage: audinium list [devices|sessions|routes|all]".into());
    }

    let dir = &options.data_dir;
    let config = AppConfig::load(dir).map_err(|e| e.to_string())?;

    // Commands that do not need an audio backend.
    match command {
        "config" => return run_config(options.json, dir, rest),
        "profile" => return run_profile(options.json, dir, rest),
        _ => {}
    }

    let backend_name = options
        .backend_override
        .clone()
        .or_else(|| std::env::var(audio_engine::BACKEND_ENV).ok())
        .unwrap_or_else(|| config.backend.as_str().to_string());
    let backend = make_backend(&backend_name).map_err(|e| e.to_string())?;
    let journal_dir = dir.join("journal");
    let log = EventLog::new(dir.join("logs").join("audinium.log"));
    let manager = RouteManager::new(backend, RouteManagerConfig::default());

    match command {
        "list" => {
            let what = rest.first().map(|s| s.as_str()).unwrap_or("all");
            let devices = if matches!(what, "devices" | "all") {
                manager.list_devices().map_err(|e| e.to_string())?
            } else {
                Vec::new()
            };
            let sessions = if matches!(what, "sessions" | "apps" | "all") {
                manager.list_sessions().map_err(|e| e.to_string())?
            } else {
                Vec::new()
            };
            let routes: Vec<RouteState> = if matches!(what, "routes" | "all") {
                config
                    .effective_routes()
                    .into_iter()
                    .map(|route| RouteState {
                        app: route.app,
                        device_id: route.device_id,
                        original_device_id: None,
                        active: true,
                        latency_ms: None,
                        fan_out_device_ids: Vec::new(),
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let value = json!({ "devices": devices, "sessions": sessions, "routes": routes });
            output(options.json, value, |v| {
                let mut lines = Vec::new();
                if !v["devices"]
                    .as_array()
                    .map(|a| a.is_empty())
                    .unwrap_or(true)
                {
                    lines.push("Devices:".to_string());
                    for d in v["devices"].as_array().unwrap_or(&vec![]) {
                        lines.push(format!(
                            "  {}{}  {}",
                            d["name"].as_str().unwrap_or(""),
                            if d["is_default"].as_bool().unwrap_or(false) {
                                " [default]"
                            } else {
                                ""
                            },
                            d["id"].as_str().unwrap_or("")
                        ));
                    }
                }
                if !v["sessions"]
                    .as_array()
                    .map(|a| a.is_empty())
                    .unwrap_or(true)
                {
                    lines.push("Apps:".to_string());
                    for s in v["sessions"].as_array().unwrap_or(&vec![]) {
                        lines.push(format!(
                            "  {}  pid {}  {}",
                            s["identity"]["executable"].as_str().unwrap_or(""),
                            s["pid"],
                            s["state"].as_str().unwrap_or("")
                        ));
                    }
                }
                if !v["routes"].as_array().map(|a| a.is_empty()).unwrap_or(true) {
                    lines.push("Routes:".to_string());
                    for r in v["routes"].as_array().unwrap_or(&vec![]) {
                        lines.push(format!(
                            "  {} -> {}",
                            r["app"]["executable"].as_str().unwrap_or(""),
                            r["device_id"].as_str().unwrap_or("")
                        ));
                    }
                }
                lines.join("\n")
            });
        }
        "route" => {
            if rest.len() < 2 {
                return Err("usage: audinium route <app.exe> <device-name-or-id>".into());
            }
            let app = AppIdentity::new(rest[0].clone(), None);
            let target = &rest[1];
            let devices = manager.list_devices().map_err(|e| e.to_string())?;
            let device = devices
                .iter()
                .find(|d| d.id == *target)
                .or_else(|| devices.iter().find(|d| d.name.eq_ignore_ascii_case(target)))
                .ok_or_else(|| format!("device not found: {target}"))?;
            let mut route = RouteConfig::new(app, device.id.clone());
            // Merge saved route settings (volume, gain) when present.
            if let Some(saved) = config
                .effective_routes()
                .into_iter()
                .find(|r| r.app.matches(&route.app))
            {
                route.volume = saved.volume;
                route.muted = saved.muted;
                route.gain_db = saved.gain_db;
            }
            let state = manager
                .apply_route(route.clone())
                .map_err(|e| e.to_string())?;
            // Persist the route keyed by app identity for auto re-binding.
            let mut updated = config.clone();
            if let Some(active) = updated.active_profile.clone() {
                if let Some(profile) = updated.profiles.get_mut(&active) {
                    profile.routes.retain(|r| !r.app.matches(&route.app));
                    profile.routes.push(route);
                }
            } else {
                updated.routes.retain(|r| !r.app.matches(&route.app));
                updated.routes.push(route);
            }
            updated.save(dir).map_err(|e| e.to_string())?;
            let _ = log.append(
                LogLevel::Info,
                "cli",
                &format!("routed {} to {}", state.app.executable, state.device_id),
            );
            output(
                options.json,
                serde_json::to_value(state).unwrap_or(Value::Null),
                |v| {
                    format!(
                        "Routed {} -> {}",
                        v["app"]["executable"].as_str().unwrap_or(""),
                        v["device_id"].as_str().unwrap_or("")
                    )
                },
            );
        }
        "unroute" => {
            let exe = rest
                .first()
                .ok_or_else(|| "usage: audinium unroute <app.exe>".to_string())?;
            let app = AppIdentity::new(exe.clone(), None);
            manager.remove_route(&app).map_err(|e| e.to_string())?;
            let mut updated = config.clone();
            updated.routes.retain(|r| !r.app.matches(&app));
            if let Some(active) = updated.active_profile.clone() {
                if let Some(profile) = updated.profiles.get_mut(&active) {
                    profile.routes.retain(|r| !r.app.matches(&app));
                }
            }
            updated.save(dir).map_err(|e| e.to_string())?;
            output(options.json, json!({ "ok": true, "app": app }), |_| {
                format!("Cleared route for {exe}")
            });
        }
        "panic" | "panic-restore" => {
            let report = recovery::restore_all_to_default(
                manager.backend().as_ref(),
                &journal_dir,
                &log,
                "cli panic restore",
            )
            .map_err(|e| e.to_string())?;
            output(
                options.json,
                json!({ "restored": report.restored.len() }),
                |v| {
                    format!(
                        "Panic restore: {} app(s) reset to system default",
                        v["restored"]
                    )
                },
            );
        }
        "status" => {
            let read =
                audio_engine::journal::read_records(&journal_dir).map_err(|e| e.to_string())?;
            let startup_ok = recovery::empty_unfinished_check(&read.records);
            let value = json!({
                "backend": manager.backend_name(),
                "data_dir": dir,
                "safe_mode": manager.is_safe_mode() || !startup_ok,
                "config_path": AppConfig::path_in(dir),
                "active_profile": config.active_profile,
                "schema_version": config.schema_version,
                "routes": manager.list_routes().map_err(|e| e.to_string())?,
                "devices": manager.list_devices().map_err(|e| e.to_string())?.len(),
                "sessions": manager.list_sessions().map_err(|e| e.to_string())?.len(),
            });
            output(options.json, value, |v| {
                format!(
                    "Backend: {}\nActive profile: {}\nDevices: {}\nApps: {}\nSafe mode: {}",
                    v["backend"].as_str().unwrap_or(""),
                    v["active_profile"].as_str().unwrap_or("(ad-hoc routes)"),
                    v["devices"],
                    v["sessions"],
                    v["safe_mode"]
                )
            });
        }
        other => return Err(format!("unknown command: {other} (run audinium --help)")),
    }
    Ok(())
}

fn run_profile(json_mode: bool, dir: &Path, rest: &[String]) -> Result<(), String> {
    let sub = rest.first().map(|s| s.as_str()).unwrap_or("list");
    let args = if rest.len() > 1 { &rest[1..] } else { &[] };
    match sub {
        "list" => {
            let list = profiles::list(dir).map_err(|e| e.to_string())?;
            let config = AppConfig::load(dir).map_err(|e| e.to_string())?;
            let value = json!({
                "active": config.active_profile,
                "profiles": list.iter().map(|(name, routes)| json!({"name": name, "routes": routes})).collect::<Vec<_>>()
            });
            output(json_mode, value, |v| {
                let mut lines = vec![format!(
                    "Active profile: {}",
                    v["active"].as_str().unwrap_or("(ad-hoc routes)")
                )];
                for p in v["profiles"].as_array().unwrap_or(&vec![]) {
                    lines.push(format!(
                        "  {} ({} routes)",
                        p["name"].as_str().unwrap_or(""),
                        p["routes"]
                    ));
                }
                lines.join("\n")
            });
        }
        "create" => {
            let name = args
                .first()
                .ok_or_else(|| "usage: audinium profile create <name>".to_string())?;
            profiles::create(dir, name).map_err(|e| e.to_string())?;
            output(json_mode, json!({ "created": name }), |_| {
                format!("Created profile {name}")
            });
        }
        "rename" => {
            if args.len() < 2 {
                return Err("usage: audinium profile rename <old> <new>".into());
            }
            profiles::rename(dir, &args[0], &args[1]).map_err(|e| e.to_string())?;
            output(json_mode, json!({ "renamed": [args[0], args[1]] }), |_| {
                format!("Renamed {} to {}", args[0], args[1])
            });
        }
        "duplicate" => {
            if args.len() < 2 {
                return Err("usage: audinium profile duplicate <source> <target>".into());
            }
            profiles::duplicate(dir, &args[0], &args[1]).map_err(|e| e.to_string())?;
            output(
                json_mode,
                json!({ "duplicated": [args[0], args[1]] }),
                |_| format!("Duplicated {} as {}", args[0], args[1]),
            );
        }
        "delete" => {
            let name = args
                .first()
                .ok_or_else(|| "usage: audinium profile delete <name>".to_string())?;
            profiles::delete(dir, name).map_err(|e| e.to_string())?;
            output(json_mode, json!({ "deleted": name }), |_| {
                format!("Deleted profile {name}")
            });
        }
        "switch" => {
            let name = args
                .first()
                .ok_or_else(|| "usage: audinium profile switch <name>".to_string())?;
            let config = profiles::switch(dir, name).map_err(|e| e.to_string())?;
            output(
                json_mode,
                json!({ "active": config.active_profile }),
                |_| format!("Switched to profile {name}"),
            );
        }
        other => return Err(format!("unknown profile command: {other}")),
    }
    Ok(())
}

fn run_config(json_mode: bool, dir: &Path, rest: &[String]) -> Result<(), String> {
    let sub = rest.first().map(|s| s.as_str()).unwrap_or("show");
    let args = if rest.len() > 1 { &rest[1..] } else { &[] };
    match sub {
        "show" => {
            let config = AppConfig::load(dir).map_err(|e| e.to_string())?;
            let value = serde_json::to_value(&config).map_err(|e| e.to_string())?;
            output(json_mode, value, |v| {
                serde_json::to_string_pretty(v).unwrap_or_default()
            });
        }
        "export" => {
            let file = args
                .first()
                .ok_or_else(|| "usage: audinium config export <file>".to_string())?;
            let config = AppConfig::load(dir).map_err(|e| e.to_string())?;
            config
                .export_to(Path::new(file))
                .map_err(|e| e.to_string())?;
            output(json_mode, json!({ "exported": file }), |_| {
                format!("Exported config to {file}")
            });
        }
        "import" => {
            let file = args
                .first()
                .ok_or_else(|| "usage: audinium config import <file>".to_string())?;
            let config = AppConfig::import_from(Path::new(file), dir).map_err(|e| e.to_string())?;
            output(
                json_mode,
                json!({ "imported": file, "profiles": config.profiles.len() }),
                |_| format!("Imported config from {file}"),
            );
        }
        "reset" => {
            AppConfig::reset(dir).map_err(|e| e.to_string())?;
            output(json_mode, json!({ "reset": true }), |_| {
                "Config reset to defaults".to_string()
            });
        }
        other => return Err(format!("unknown config command: {other}")),
    }
    Ok(())
}

const HELP: &str = "\
Audinium CLI

Usage: audinium [-h|--help] [-V|--version] [--json] [--data-dir <dir>] [--backend <name>] <command> [args]

Commands:
  list [devices|sessions|routes|all]   List devices, app sessions, and active routes
  route <app.exe> <device>             Route an app to a device (name or ID)
  unroute <app.exe>                    Clear an app route
  profile list                         List profiles
  profile create <name>                Create a profile
  profile rename <old> <new>           Rename a profile
  profile duplicate <src> <dst>        Duplicate a profile
  profile delete <name>                Delete a profile
  profile switch <name>                Switch active profile
  panic                                Reset every app to the system default
  status                               Show backend, profile, and safe mode
  config show                          Print config JSON
  config export <file>                 Export full config to a file
  config import <file>                 Validate and import a config file
  config reset                         Reset config to defaults
  help                                 Show this help

Options:
  -h, --help        Show this help
  -V, --version     Show version
  --json            Machine-readable output
  --data-dir <dir>  Data folder (default %LOCALAPPDATA%\\Audinium; env AUDINIUM_DATA_DIR)
  --backend <name>  Override backend: capture_render, policy_config, mock (env AUDINIUM_BACKEND)

Exit codes: 0 success, 1 error, 2 usage error";

/// Entry point for CLI mode. Returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    let options = match parse(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("error: {message}");
            return 2;
        }
    };
    match run_impl(options) {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("error: {message}");
            if message.starts_with("usage:") || message.starts_with("unknown") {
                2
            } else {
                1
            }
        }
    }
}
