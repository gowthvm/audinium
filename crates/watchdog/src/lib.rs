//! Watchdog library for Audinium.
//!
//! Watches the main app process and, if it exits while a journal session is
//! still open, restores every affected app to the system default device using
//! only the journal. It does not depend on the main app being alive.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use audio_engine::backend::Backend;
use audio_engine::journal::read_records;
use audio_engine::log::{EventLog, LogLevel};
use audio_engine::recovery::{
    close_unfinished_sessions, empty_unfinished_check, restore_all_to_default, RecoveryReport,
};

/// Watchdog configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchdogConfig {
    /// PID of the main app process.
    pub main_pid: u32,
    /// Journal folder.
    pub journal_dir: PathBuf,
    /// Event log file.
    pub log_path: PathBuf,
}

/// Result of a watchdog run.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WatchdogReport {
    /// True when the main process had exited before watching started.
    pub process_already_gone: bool,
    /// True when the main app exited while a session was still open.
    pub crash_detected: bool,
    /// Recovery details.
    pub recovery: RecoveryReport,
    /// Sessions marked closed by the watchdog.
    pub sessions_closed: usize,
}

/// Wait for the main process to exit.
#[cfg(windows)]
pub fn wait_for_process_exit(pid: u32, timeout_ms: u32) -> Option<bool> {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_ACCESS_RIGHTS,
    };
    unsafe {
        let handle = match OpenProcess(PROCESS_ACCESS_RIGHTS(0x0010_0000), false, pid) {
            Ok(handle) => handle,
            Err(_) => return Some(true), // already gone
        };
        let result = WaitForSingleObject(handle, timeout_ms);
        let _ = CloseHandle(handle);
        if result == WAIT_OBJECT_0 {
            Some(true)
        } else if result == WAIT_TIMEOUT {
            Some(false)
        } else {
            Some(true)
        }
    }
}

#[cfg(not(windows))]
pub fn wait_for_process_exit(_pid: u32, _timeout_ms: u32) -> Option<bool> {
    None
}

/// Restore routing after the main app exited unexpectedly. Uses only the
/// journal. Returns the report (empty when no session was unfinished).
pub fn restore_after_exit<B: Backend + ?Sized>(
    backend: &B,
    journal_dir: &Path,
    log: &EventLog,
) -> audio_engine::Result<WatchdogReport> {
    let read = read_records(journal_dir)?;
    if empty_unfinished_check(&read.records) {
        let _ = log.append(
            LogLevel::Info,
            "watchdog",
            "no unfinished session in journal; nothing to restore",
        );
        return Ok(WatchdogReport::default());
    }
    let recovery = restore_all_to_default(
        backend,
        journal_dir,
        log,
        "watchdog: main process exited unexpectedly",
    )?;
    let sessions_closed = close_unfinished_sessions(journal_dir)?;
    let _ = log.append(
        LogLevel::Warn,
        "watchdog",
        &format!(
            "restored {} app(s) to default and closed {} session(s) after main process exit",
            recovery.restored.len(),
            sessions_closed
        ),
    );
    Ok(WatchdogReport {
        process_already_gone: false,
        crash_detected: true,
        recovery,
        sessions_closed,
    })
}

/// Watch the main process until it exits, then restore routing if needed.
pub fn watch(
    config: &WatchdogConfig,
    backend: &dyn Backend,
) -> audio_engine::Result<WatchdogReport> {
    let log = EventLog::new(&config.log_path);
    let _ = log.append(
        LogLevel::Info,
        "watchdog",
        &format!("watching main process {}", config.main_pid),
    );
    let already_gone = match wait_for_process_exit(config.main_pid, u32::MAX) {
        Some(exited) => exited,
        None => {
            let _ = log.append(
                LogLevel::Error,
                "watchdog",
                "wait_for_process_exit unavailable on this platform",
            );
            return Ok(WatchdogReport::default());
        }
    };
    let mut report = restore_after_exit(backend, &config.journal_dir, &log)?;
    report.process_already_gone = already_gone;
    Ok(report)
}

/// Watchdog crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;
    use audio_engine::backend::mock::MockBackend;
    use audio_engine::journal::JournalSession;
    use audio_engine::model::AppIdentity;

    fn temp_dir(name: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "audinium-watchdog-{}-{}-{}",
            name,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn restores_apps_to_default_when_session_is_open() {
        let dir = temp_dir("restore");
        let log = EventLog::new(dir.join("audinium.log"));
        let mock = MockBackend::new();
        mock.add_device("dev-a", "Speakers", true).expect("device");
        mock.add_device("dev-b", "Headphones", false)
            .expect("device");
        let app = AppIdentity::new("spotify.exe", None);
        mock.add_session(10, app.clone(), Some("dev-a".into()))
            .expect("session");
        let session = JournalSession::start(&dir, 99).expect("start");
        session
            .record_route_change(&app, Some("dev-a".into()), "dev-b")
            .expect("journal");
        mock.set_app_output_device(&app, "dev-b").expect("apply");

        let report = restore_after_exit(&mock, &dir, &log).expect("restore");
        assert!(report.crash_detected);
        assert_eq!(report.recovery.restored.len(), 1);
        assert_eq!(report.sessions_closed, 1);
        assert_eq!(
            mock.get_app_output_device(&app).expect("get"),
            Some("dev-a".to_string())
        );
        // Second call does nothing.
        let second = restore_after_exit(&mock, &dir, &log).expect("second");
        assert!(!second.crash_detected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn does_nothing_after_clean_close() {
        let dir = temp_dir("clean");
        let log = EventLog::new(dir.join("audinium.log"));
        let mock = MockBackend::new();
        mock.add_device("dev-a", "Speakers", true).expect("device");
        let app = AppIdentity::new("spotify.exe", None);
        let session = JournalSession::start(&dir, 99).expect("start");
        session
            .record_route_change(&app, Some("dev-a".into()), "dev-b")
            .expect("journal");
        session.close(true).expect("close");
        let report = restore_after_exit(&mock, &dir, &log).expect("restore");
        assert!(!report.crash_detected);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
