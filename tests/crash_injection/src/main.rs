//! Crash injection harness.
//!
//! Spawns the crash worker, kills it with a hard terminate at a random point
//! while it changes routes, runs the watchdog recovery, and verifies that every
//! app is back on the default device. Repeats for at least 500 iterations by
//! default.

use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use audio_engine::journal::read_records;
use audio_engine::log::EventLog;
use crash_injection::{state_file, FileBackend};
use serde::Serialize;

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
}

#[derive(Debug, Serialize)]
struct Failure {
    iteration: u32,
    reason: String,
}

#[derive(Debug, Serialize)]
struct Report {
    iterations: u32,
    passed: u32,
    failed: u32,
    avg_recovery_ms: f64,
    max_recovery_ms: f64,
    discarded_partial_entries_total: u64,
    failures: Vec<Failure>,
}

fn worker_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe
        .parent()
        .ok_or_else(|| "harness exe has no parent dir".to_string())?;
    let candidate = dir.join("crash-worker.exe");
    if candidate.exists() {
        return Ok(candidate);
    }
    let fallback = dir.join("crash-worker");
    if fallback.exists() {
        return Ok(fallback);
    }
    Err(format!(
        "crash-worker binary not found next to harness ({})",
        dir.display()
    ))
}

fn run(iterations: u32, report_path: Option<PathBuf>) -> Result<Report, String> {
    let worker = worker_path()?;
    let base = std::env::temp_dir().join(format!("audinium-crash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let state_path = state_file(&base);
    let journal_dir = base.join("journal");
    let log = EventLog::new(base.join("audinium.log"));

    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut failures = Vec::new();
    let mut passed = 0u32;
    let mut total_recovery_ms = 0f64;
    let mut max_recovery_ms = 0f64;
    let mut discarded_total = 0u64;

    for iteration in 0..iterations {
        // Fresh journal and state for each iteration.
        let _ = std::fs::remove_file(journal_dir.join("journal.jsonl"));
        let backend = FileBackend::new(&state_path);
        backend.reset().map_err(|e| e.to_string())?;

        let seed = rng.next() | 1;
        let mut child = Command::new(&worker)
            .arg(&state_path)
            .arg(&journal_dir)
            .arg(seed.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("spawn worker: {e}"))?;

        // Random delay so the kill lands at different points in the mutation window.
        let delay_ms = 4 + (rng.next() % 30);
        std::thread::sleep(Duration::from_millis(delay_ms));
        let _ = child.kill();
        let _ = child.wait();

        // Watchdog recovery using only the journal.
        let started = Instant::now();
        let report = watchdog::restore_after_exit(&backend, &journal_dir, &log);
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        total_recovery_ms += elapsed_ms;
        if elapsed_ms > max_recovery_ms {
            max_recovery_ms = elapsed_ms;
        }

        let mut failure_reason: Option<String> = None;
        if let Err(error) = &report {
            failure_reason = Some(format!("recovery error: {error}"));
        } else if elapsed_ms > 2000.0 {
            failure_reason = Some(format!("recovery took {elapsed_ms:.1} ms (over 2000 ms)"));
        }

        if failure_reason.is_none() {
            // Verify every app is on the default device.
            if let Ok(state) = backend.load() {
                for (app, device) in &state.routes {
                    if *device != state.default_device {
                        failure_reason = Some(format!(
                            "app {app} still routed to {device} after recovery"
                        ));
                        break;
                    }
                }
                if failure_reason.is_none() && !state.routes.is_empty() {
                    failure_reason = Some(format!(
                        "{} explicit route(s) left after recovery",
                        state.routes.len()
                    ));
                }
            } else {
                failure_reason = Some("state file unreadable after recovery".into());
            }
        }

        if failure_reason.is_none() {
            match read_records(&journal_dir) {
                Ok(read) if read.discarded_entries > 0 => {
                    discarded_total += read.discarded_entries as u64;
                    failure_reason = Some(format!(
                        "journal still has {} unparseable entries after recovery",
                        read.discarded_entries
                    ));
                }
                Ok(_) => {}
                Err(error) => failure_reason = Some(format!("journal unreadable: {error}")),
            }
        }

        match failure_reason {
            Some(reason) => failures.push(Failure { iteration, reason }),
            None => passed += 1,
        }
    }

    let report = Report {
        iterations,
        passed,
        failed: failures.len() as u32,
        avg_recovery_ms: if iterations > 0 {
            total_recovery_ms / iterations as f64
        } else {
            0.0
        },
        max_recovery_ms,
        discarded_partial_entries_total: discarded_total,
        failures,
    };
    if let Some(path) = report_path {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(
            &path,
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_dir_all(&base);
    Ok(report)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut iterations = 500u32;
    let mut report_path: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--iterations" => {
                let value = args.get(index + 1).cloned().unwrap_or_default();
                match value.parse() {
                    Ok(n) => iterations = n,
                    Err(_) => {
                        eprintln!("error: --iterations must be a number");
                        return ExitCode::from(2);
                    }
                }
                index += 2;
            }
            "--report" => {
                report_path = args.get(index + 1).map(PathBuf::from);
                index += 2;
            }
            other => {
                eprintln!("error: unknown argument: {other}");
                return ExitCode::from(2);
            }
        }
    }
    match run(iterations, report_path) {
        Ok(report) => {
            println!(
                "iterations={} passed={} failed={} avg_recovery_ms={:.2} max_recovery_ms={:.2}",
                report.iterations,
                report.passed,
                report.failed,
                report.avg_recovery_ms,
                report.max_recovery_ms
            );
            for failure in &report.failures {
                eprintln!("iteration {}: {}", failure.iteration, failure.reason);
            }
            if report.failed == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(1)
        }
    }
}
