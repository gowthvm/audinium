//! Crash worker: makes routing changes until it is killed.
//!
//! Args: <state-file> <journal-dir> <seed>

use std::path::PathBuf;
use std::process::ExitCode;

use audio_engine::journal::JournalSession;
use audio_engine::model::{AppIdentity, RouteConfig};
use audio_engine::routing::{RouteManager, RouteManagerConfig};
use crash_injection::FileBackend;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        return Err("usage: crash-worker <state-file> <journal-dir> <seed>".into());
    }
    let state_file = PathBuf::from(&args[0]);
    let journal_dir = PathBuf::from(&args[1]);
    let seed: u64 = args[2].parse().map_err(|_| "seed must be a number")?;
    let mut rng = Rng(seed.max(1));

    let backend = FileBackend::new(&state_file);
    backend.reset().map_err(|e| e.to_string())?;
    let session = JournalSession::start(&journal_dir, std::process::id())
        .map_err(|e| e.to_string())?;
    let manager = RouteManager::new(std::sync::Arc::new(backend), RouteManagerConfig::default())
        .with_journal(session);

    let apps = ["music.exe", "browser.exe", "game.exe"];
    let devices = ["dev-default", "dev-usb", "dev-hdmi"];
    loop {
        let app = AppIdentity::new(apps[rng.below(apps.len() as u64) as usize], None);
        let device = devices[rng.below(devices.len() as u64) as usize];
        if rng.below(3) == 0 {
            let _ = manager.remove_route(&app);
        } else {
            let mut config = RouteConfig::new(app, device);
            config.volume = ((rng.below(101)) as f32) / 100.0;
            let _ = manager.apply_route(config);
        }
        // Small pause to spread kill points across the mutation window.
        if rng.below(4) == 0 {
            std::thread::sleep(std::time::Duration::from_millis(rng.below(3)));
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("worker error: {message}");
            ExitCode::from(1)
        }
    }
}
