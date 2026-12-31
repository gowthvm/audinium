//! Redirection spike CLI.
//!
//! Usage:
//!   spike list-devices
//!   spike list-sessions
//!   spike route <process.exe> <device-name-or-id>
//!   spike clear <process.exe>

use std::process::ExitCode;

use audio_engine::backend::Backend;
use audio_engine::model::{AppIdentity, BackendChoice};
use audio_engine::{create_backend, Error};

fn find_device(backend: &dyn Backend, query: &str) -> Result<String, Error> {
    let devices = backend.enumerate_output_devices()?;
    let lower = query.to_ascii_lowercase();
    devices
        .iter()
        .find(|d| d.id == query)
        .or_else(|| {
            devices
                .iter()
                .find(|d| d.name.to_ascii_lowercase().contains(&lower))
        })
        .map(|d| d.id.clone())
        .ok_or_else(|| Error::DeviceNotFound(query.to_string()))
}

fn run() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let choice = match std::env::var("AUDINIUM_BACKEND") {
        Ok(value) => BackendChoice::parse(&value).unwrap_or(BackendChoice::PolicyConfig),
        Err(_) => BackendChoice::PolicyConfig,
    };
    let backend = create_backend(choice)?;
    println!("backend: {}", backend.name());

    match args.first().map(String::as_str) {
        Some("list-devices") | None => {
            let devices = backend.enumerate_output_devices()?;
            if devices.is_empty() {
                println!("no output devices found");
            }
            for device in devices {
                println!(
                    "{}{} [{}] ({:?})",
                    if device.is_default { "* " } else { "  " },
                    device.name,
                    device.id,
                    device.state
                );
            }
            Ok(())
        }
        Some("list-sessions") => {
            let sessions = backend.enumerate_app_sessions()?;
            if sessions.is_empty() {
                println!("no app sessions found");
            }
            for session in sessions {
                println!(
                    "pid {} {}{} state={:?} device={}",
                    session.pid,
                    session.identity.executable,
                    session
                        .identity
                        .publisher
                        .as_deref()
                        .map(|p| format!(" ({p})"))
                        .unwrap_or_default(),
                    session.state,
                    session.device_id.as_deref().unwrap_or("?")
                );
            }
            Ok(())
        }
        Some("route") => {
            let app_name = args
                .get(1)
                .ok_or_else(|| Error::Config("usage: route <process.exe> <device>".into()))?;
            let device_query = args
                .get(2)
                .ok_or_else(|| Error::Config("usage: route <process.exe> <device>".into()))?;
            let app = AppIdentity::new(app_name.clone(), None);
            let device_id = find_device(backend.as_ref(), device_query)?;
            backend.set_app_output_device(&app, &device_id)?;
            println!("routed {} to {}", app.executable, device_id);
            Ok(())
        }
        Some("clear") => {
            let app_name = args
                .get(1)
                .ok_or_else(|| Error::Config("usage: clear <process.exe>".into()))?;
            let app = AppIdentity::new(app_name.clone(), None);
            backend.clear_app_output_device(&app)?;
            println!("cleared route for {}", app.executable);
            Ok(())
        }
        Some(other) => Err(Error::Config(format!("unknown command: {other}"))),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(1)
        }
    }
}
