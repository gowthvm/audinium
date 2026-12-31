//! Watchdog process for Audinium.
//!
//! Usage:
//!   audinium-watchdog --main-pid <pid> --journal-dir <dir> [--log <path>]
//!                     [--backend capture_render|policy_config]

use std::path::PathBuf;
use std::process::ExitCode;

use audio_engine::model::BackendChoice;
use watchdog::{watch, WatchdogConfig};

fn parse_args() -> Result<WatchdogConfig, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut main_pid: Option<u32> = None;
    let mut journal_dir: Option<PathBuf> = None;
    let mut log_path: Option<PathBuf> = None;
    let mut backend: Option<BackendChoice> = None;
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        let value = args.get(index + 1).cloned();
        match arg {
            "--main-pid" => {
                let value = value.ok_or("--main-pid needs a value")?;
                main_pid = Some(value.parse().map_err(|_| "--main-pid must be a number")?);
                index += 2;
            }
            "--journal-dir" => {
                journal_dir = Some(PathBuf::from(value.ok_or("--journal-dir needs a value")?));
                index += 2;
            }
            "--log" => {
                log_path = Some(PathBuf::from(value.ok_or("--log needs a value")?));
                index += 2;
            }
            "--backend" => {
                let value = value.ok_or("--backend needs a value")?;
                backend = Some(
                    BackendChoice::parse(&value)
                        .ok_or_else(|| format!("unknown backend: {value}"))?,
                );
                index += 2;
            }
            "--help" | "-h" => {
                println!("audinium-watchdog --main-pid <pid> --journal-dir <dir> [--log <path>] [--backend <name>]");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    let main_pid = main_pid.ok_or("--main-pid is required")?;
    let journal_dir = journal_dir.ok_or("--journal-dir is required")?;
    let log_path = log_path.unwrap_or_else(|| journal_dir.join("audinium-watchdog.log"));
    if let Some(choice) = backend {
        std::env::set_var(audio_engine::BACKEND_ENV, choice.as_str());
    }
    Ok(WatchdogConfig {
        main_pid,
        journal_dir,
        log_path,
    })
}

fn main() -> ExitCode {
    let config = match parse_args() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(2);
        }
    };
    let choice = audio_engine::default_backend_choice();
    let backend = match audio_engine::create_backend(choice) {
        Ok(backend) => backend,
        Err(error) => {
            eprintln!("error: failed to create backend: {error}");
            return ExitCode::from(1);
        }
    };
    match watch(&config, backend.as_ref()) {
        Ok(report) => {
            if report.crash_detected {
                println!(
                    "restored {} app(s), closed {} session(s)",
                    report.recovery.restored.len(),
                    report.sessions_closed
                );
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(1)
        }
    }
}
