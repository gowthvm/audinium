//! Crash recovery, safe mode, and panic restore.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::backend::Backend;
use crate::error::{Error, Result};
use crate::journal::{
    append_records, atomic_write, read_records, repair_trailing_partial, JournalRecord,
    JournalSession, STATE_FILE,
};
use crate::log::{now_ms, EventLog, LogLevel};
use crate::model::AppIdentity;

/// How an affected app is restored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreMode {
    /// Restore the app to the device it used before the session changed it.
    PriorState,
    /// Restore the app to the system default device.
    Default,
}

/// One restored app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RestoredApp {
    /// App identity.
    pub app: AppIdentity,
    /// Device restored to (None means system default).
    pub restored_device_id: Option<String>,
}

/// Recovery summary.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RecoveryReport {
    /// Apps that were restored.
    pub restored: Vec<RestoredApp>,
    /// Journal entries discarded as partial/corrupt.
    pub discarded_entries: usize,
    /// Sessions marked closed.
    pub sessions_closed: usize,
    /// Errors collected while restoring.
    pub errors: Vec<String>,
}

/// Persistent safe-mode and session state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PersistentState {
    /// True when safe mode is active.
    #[serde(default)]
    pub safe_mode: bool,
    /// Number of consecutive abnormal session exits.
    #[serde(default)]
    pub consecutive_abnormal_exits: u32,
}

/// Startup check result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartupReport {
    /// True when routing must stay disabled.
    pub safe_mode: bool,
    /// Consecutive abnormal exits observed.
    pub abnormal_exits: u32,
    /// Recovery actions performed at startup.
    pub recovery: RecoveryReport,
    /// True when a journal folder could not be created/read (startup continued
    /// without journaling).
    pub journal_error: Option<String>,
}

impl StartupReport {
    /// Check whether routing is disabled.
    pub fn is_safe_mode(&self) -> bool {
        self.safe_mode
    }
}

fn state_path(dir: &Path) -> std::path::PathBuf {
    dir.join(STATE_FILE)
}

/// Read persistent state (defaults when missing or unreadable).
pub fn read_state(dir: &Path) -> PersistentState {
    fs::read_to_string(state_path(dir))
        .ok()
        .and_then(|text| serde_json::from_str::<PersistentState>(&text).ok())
        .unwrap_or_default()
}

/// Write persistent state atomically.
pub fn write_state(dir: &Path, state: &PersistentState) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|e| Error::Config(format!("serialize state: {e}")))?;
    atomic_write(&state_path(dir), &bytes)
}

/// Compute the map of affected apps for every unfinished session, in record
/// order. The value is the earliest prior device seen for that app in that
/// session (None means it had no explicit route).
pub fn unfinished_sessions(
    records: &[JournalRecord],
) -> BTreeMap<String, BTreeMap<String, (AppIdentity, Option<String>)>> {
    let mut open: Vec<String> = Vec::new();
    let mut affected: BTreeMap<String, BTreeMap<String, (AppIdentity, Option<String>)>> =
        BTreeMap::new();
    for record in records {
        match record {
            JournalRecord::SessionStarted { session_id, .. } => {
                open.push(session_id.clone());
                affected.entry(session_id.clone()).or_default();
            }
            JournalRecord::SessionClosed { session_id, .. } => {
                open.retain(|id| id != session_id);
                affected.remove(session_id);
            }
            JournalRecord::RouteChange {
                session_id,
                app,
                prior_device_id,
                ..
            } => {
                if open.iter().any(|id| id == session_id) {
                    let entry = affected
                        .entry(session_id.clone())
                        .or_default()
                        .entry(app.key())
                        .or_insert_with(|| (app.clone(), prior_device_id.clone()));
                    // Remember the latest observed prior state only if the app
                    // had no explicit prior device yet.
                    if entry.1.is_none() && prior_device_id.is_some() {
                        entry.1 = prior_device_id.clone();
                    }
                }
            }
            JournalRecord::RouteCleared { .. } | JournalRecord::Recovery { .. } => {}
        }
    }
    affected
}

/// Count consecutive abnormal sessions at the end of the journal.
pub fn consecutive_abnormal_exits(records: &[JournalRecord]) -> u32 {
    let mut sessions: Vec<(String, Option<bool>)> = Vec::new();
    for record in records {
        match record {
            JournalRecord::SessionStarted { session_id, .. } => {
                sessions.push((session_id.clone(), None));
            }
            JournalRecord::SessionClosed {
                session_id, clean, ..
            } => {
                if let Some(entry) = sessions.iter_mut().rev().find(|(id, _)| id == session_id) {
                    entry.1 = Some(*clean);
                }
            }
            _ => {}
        }
    }
    let mut count = 0u32;
    for (_id, closed) in sessions.iter().rev() {
        match closed {
            Some(false) | None => count += 1,
            Some(true) => break,
        }
    }
    count
}

fn restore_app<B: Backend + ?Sized>(
    backend: &B,
    app: &AppIdentity,
    prior_device_id: Option<&str>,
    mode: RestoreMode,
    default_device: Option<&str>,
) -> (bool, Option<String>, Option<String>) {
    // Returns (ok, restored_device, error_message)
    match mode {
        RestoreMode::Default => match backend.clear_app_output_device(app) {
            Ok(()) => (true, None, None),
            Err(Error::SessionNotFound(_)) => (true, None, None),
            Err(error) => (false, None, Some(error.to_string())),
        },
        RestoreMode::PriorState => match prior_device_id {
            Some(device) if !device.is_empty() && Some(device) != default_device => {
                match backend.set_app_output_device(app, device) {
                    Ok(()) => (true, Some(device.to_string()), None),
                    Err(Error::SessionNotFound(_)) => (true, None, None),
                    Err(error) => (false, None, Some(error.to_string())),
                }
            }
            Some(device) if !device.is_empty() => match backend.clear_app_output_device(app) {
                Ok(()) => (true, Some(device.to_string()), None),
                Err(Error::SessionNotFound(_)) => (true, Some(device.to_string()), None),
                Err(error) => (false, None, Some(error.to_string())),
            },
            _ => match backend.clear_app_output_device(app) {
                Ok(()) => (true, None, None),
                Err(Error::SessionNotFound(_)) => (true, None, None),
                Err(error) => (false, None, Some(error.to_string())),
            },
        },
    }
}

/// True when the journal has no unfinished sessions.
pub fn empty_unfinished_check(records: &[JournalRecord]) -> bool {
    unfinished_sessions(records).is_empty()
}

/// Restore every app affected by unfinished sessions and mark those sessions
/// closed. Recovery actions are logged with timestamp and reason, and written
/// to the journal.
pub fn restore_unfinished_sessions<B: Backend + ?Sized>(
    backend: &B,
    journal_dir: &Path,
    log: &EventLog,
    mode: RestoreMode,
    reason: &str,
) -> Result<RecoveryReport> {
    let read = read_records(journal_dir)?;
    let mut report = RecoveryReport {
        discarded_entries: read.discarded_entries,
        ..Default::default()
    };
    if read.discarded_entries > 0 {
        let _ = log.append(
            LogLevel::Warn,
            "journal",
            &format!(
                "discarded {} partial journal entr{}",
                read.discarded_entries,
                if read.discarded_entries == 1 {
                    "y"
                } else {
                    "ies"
                }
            ),
        );
        let _ = repair_trailing_partial(journal_dir);
    }

    let unfinished = unfinished_sessions(&read.records);
    let default_device = backend.default_output_device_id().unwrap_or(None);
    let mut to_close: Vec<String> = Vec::new();
    let mut journal_records: Vec<JournalRecord> = Vec::new();

    for (session_id, apps) in &unfinished {
        to_close.push(session_id.clone());
        for (app, prior) in apps.values() {
            let (ok, restored_device, error) = restore_app(
                backend,
                app,
                prior.as_deref(),
                mode,
                default_device.as_deref(),
            );
            if ok {
                let message = format!(
                    "restored {} to {} ({reason})",
                    app.executable,
                    restored_device.as_deref().unwrap_or("system default")
                );
                let _ = log.append(LogLevel::Info, "recovery", &message);
                report.restored.push(RestoredApp {
                    app: app.clone(),
                    restored_device_id: restored_device.clone(),
                });
                journal_records.push(JournalRecord::Recovery {
                    session_id: session_id.clone(),
                    app: app.clone(),
                    restored_device_id: restored_device,
                    reason: reason.to_string(),
                    timestamp_ms: now_ms(),
                });
                journal_records.push(JournalRecord::RouteCleared {
                    session_id: session_id.clone(),
                    app: app.clone(),
                    prior_device_id: prior.clone(),
                    timestamp_ms: now_ms(),
                });
            } else if let Some(message) = error {
                let _ = log.append(
                    LogLevel::Error,
                    "recovery",
                    &format!("failed to restore {}: {message}", app.executable),
                );
                report.errors.push(format!("{}: {message}", app.executable));
            }
        }
    }

    for session_id in &to_close {
        journal_records.push(JournalRecord::SessionClosed {
            session_id: session_id.clone(),
            clean: false,
            timestamp_ms: now_ms(),
        });
        report.sessions_closed += 1;
    }
    if !journal_records.is_empty() {
        append_records(journal_dir, &journal_records)?;
    }

    // Persist consecutive abnormal count.
    if report.sessions_closed > 0 {
        let mut state = read_state(journal_dir);
        let read_after = read_records(journal_dir)?;
        state.consecutive_abnormal_exits = consecutive_abnormal_exits(&read_after.records);
        write_state(journal_dir, &state)?;
    }
    Ok(report)
}

/// Reset every app recorded in unfinished sessions to the system default.
/// Shared by the panic restore action and the watchdog.
pub fn restore_all_to_default<B: Backend + ?Sized>(
    backend: &B,
    journal_dir: &Path,
    log: &EventLog,
    reason: &str,
) -> Result<RecoveryReport> {
    let read = read_records(journal_dir)?;
    let mut report = RecoveryReport {
        discarded_entries: read.discarded_entries,
        ..Default::default()
    };
    if read.discarded_entries > 0 {
        let _ = log.append(
            LogLevel::Warn,
            "journal",
            &format!(
                "discarded {} partial journal entr{}",
                read.discarded_entries,
                if read.discarded_entries == 1 {
                    "y"
                } else {
                    "ies"
                }
            ),
        );
        let _ = repair_trailing_partial(journal_dir);
    }
    let unfinished = unfinished_sessions(&read.records);
    let mut records: Vec<JournalRecord> = Vec::new();
    for (session_id, apps) in &unfinished {
        for (app, prior) in apps.values() {
            match backend.clear_app_output_device(app) {
                Ok(()) | Err(Error::SessionNotFound(_)) => {
                    let _ = log.append(
                        LogLevel::Info,
                        "recovery",
                        &format!("reset {} to system default ({reason})", app.executable),
                    );
                    report.restored.push(RestoredApp {
                        app: app.clone(),
                        restored_device_id: None,
                    });
                    records.push(JournalRecord::Recovery {
                        session_id: session_id.clone(),
                        app: app.clone(),
                        restored_device_id: None,
                        reason: reason.to_string(),
                        timestamp_ms: now_ms(),
                    });
                    records.push(JournalRecord::RouteCleared {
                        session_id: session_id.clone(),
                        app: app.clone(),
                        prior_device_id: prior.clone(),
                        timestamp_ms: now_ms(),
                    });
                }
                Err(error) => {
                    let _ = log.append(
                        LogLevel::Error,
                        "recovery",
                        &format!("failed to reset {}: {error}", app.executable),
                    );
                    report.errors.push(format!("{}: {error}", app.executable));
                }
            }
        }
    }
    if !records.is_empty() {
        append_records(journal_dir, &records)?;
    }
    Ok(report)
}

/// Close all unfinished sessions in the journal (used by the watchdog after
/// restoring routing).
pub fn close_unfinished_sessions(journal_dir: &Path) -> Result<usize> {
    let read = read_records(journal_dir)?;
    if read.discarded_entries > 0 {
        let _ = repair_trailing_partial(journal_dir);
    }
    let mut records = Vec::new();
    let mut count = 0usize;
    for (session_id, _) in unfinished_sessions(&read.records) {
        records.push(JournalRecord::SessionClosed {
            session_id,
            clean: false,
            timestamp_ms: now_ms(),
        });
        count += 1;
    }
    if !records.is_empty() {
        append_records(journal_dir, &records)?;
    }
    Ok(count)
}

/// Run the startup check:
/// 1. Recover unfinished sessions (restore each affected app to its prior state).
/// 2. Count consecutive abnormal exits and enable safe mode when the threshold
///    is reached.
/// 3. Clear the count on a clean session start? No: the count is reset when a
///    session closes cleanly (see `finish_session`).
pub fn startup_check<B: Backend + ?Sized>(
    backend: &B,
    journal_dir: &Path,
    log: &EventLog,
    safe_mode_threshold: u32,
) -> StartupReport {
    let threshold = safe_mode_threshold.max(1);
    let mut report = StartupReport {
        safe_mode: false,
        abnormal_exits: 0,
        recovery: RecoveryReport::default(),
        journal_error: None,
    };
    match restore_unfinished_sessions(
        backend,
        journal_dir,
        log,
        RestoreMode::PriorState,
        "startup recovery: session ended unexpectedly",
    ) {
        Ok(recovery) => report.recovery = recovery,
        Err(error) => {
            report.journal_error = Some(error.to_string());
            let _ = log.append(
                LogLevel::Error,
                "recovery",
                &format!("startup recovery failed: {error}"),
            );
        }
    }
    let records = read_records(journal_dir)
        .map(|r| r.records)
        .unwrap_or_default();
    let abnormal = consecutive_abnormal_exits(&records);
    report.abnormal_exits = abnormal;
    let previous = read_state(journal_dir);
    let safe_mode = previous.safe_mode || abnormal >= threshold;
    report.safe_mode = safe_mode;
    let state = PersistentState {
        safe_mode,
        consecutive_abnormal_exits: abnormal,
    };
    if let Err(error) = write_state(journal_dir, &state) {
        let _ = log.append(
            LogLevel::Error,
            "recovery",
            &format!("failed to write state: {error}"),
        );
    }
    if safe_mode {
        let _ = log.append(
            LogLevel::Warn,
            "safe_mode",
            &format!(
                "safe mode active after {abnormal} abnormal exit(s); routing is disabled until cleared"
            ),
        );
    }
    report
}

/// Clear safe mode from the UI.
pub fn clear_safe_mode(journal_dir: &Path, log: &EventLog) -> Result<()> {
    let mut state = read_state(journal_dir);
    state.safe_mode = false;
    state.consecutive_abnormal_exits = 0;
    write_state(journal_dir, &state)?;
    let _ = log.append(LogLevel::Info, "safe_mode", "safe mode cleared by user");
    Ok(())
}

/// Mark a session as cleanly closed (called on normal app exit).
pub fn finish_session(session: &JournalSession, journal_dir: &Path, log: &EventLog) {
    let _ = session.close(true);
    let records = read_records(journal_dir)
        .map(|r| r.records)
        .unwrap_or_default();
    let mut state = read_state(journal_dir);
    state.consecutive_abnormal_exits = consecutive_abnormal_exits(&records);
    let _ = write_state(journal_dir, &state);
    let _ = log.append(LogLevel::Info, "session", "session closed cleanly");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::mock::MockBackend;
    use crate::journal::JournalSession;
    use crate::model::RouteConfig;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "audinium-recovery-{}-{}-{}",
            name,
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn setup() -> (MockBackend, EventLog, std::path::PathBuf) {
        let mock = MockBackend::new();
        mock.add_device("dev-a", "Speakers", true).expect("device");
        mock.add_device("dev-b", "Headphones", false)
            .expect("device");
        let app = AppIdentity::new("spotify.exe", None);
        mock.add_session(10, app, Some("dev-a".into()))
            .expect("session");
        let dir = temp_dir("setup");
        let log = EventLog::new(dir.join("audinium.log"));
        (mock, log, dir)
    }

    #[test]
    fn startup_recovers_prior_device_and_closes_session() {
        let (mock, log, dir) = setup();
        let app = AppIdentity::new("spotify.exe", None);
        let session = JournalSession::start(&dir, 5).expect("start session");
        session
            .record_route_change(&app, Some("dev-a".into()), "dev-b")
            .expect("journal");
        mock.set_app_output_device(&app, "dev-b").expect("apply");

        let report = startup_check(&mock, &dir, &log, 3);
        assert!(!report.safe_mode);
        assert_eq!(report.recovery.restored.len(), 1);
        assert_eq!(
            report.recovery.restored[0].restored_device_id.as_deref(),
            Some("dev-a")
        );
        assert_eq!(report.recovery.sessions_closed, 1);
        assert_eq!(
            mock.get_app_output_device(&app).expect("get"),
            Some("dev-a".to_string())
        );
        // Session is now closed; a second startup does nothing.
        let second = startup_check(&mock, &dir, &log, 3);
        assert!(second.recovery.restored.is_empty());
        let entries = log.read_all().expect("log");
        assert!(entries.iter().any(|e| e.source == "recovery"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_mode_triggers_after_threshold_abnormal_exits_and_clears() {
        let (mock, log, dir) = setup();
        let app = AppIdentity::new("spotify.exe", None);

        // Three abnormal sessions in a row.
        for _ in 0..3 {
            let session = JournalSession::start(&dir, 5).expect("start");
            session
                .record_route_change(&app, Some("dev-a".into()), "dev-b")
                .expect("journal");
            // Simulate crash: no session close; next startup recovers.
            let report = startup_check(&mock, &dir, &log, 3);
            assert!(!report.safe_mode || report.abnormal_exits >= 3);
        }
        let state = read_state(&dir);
        assert!(state.safe_mode);
        assert!(state.consecutive_abnormal_exits >= 3);

        clear_safe_mode(&dir, &log).expect("clear");
        let state = read_state(&dir);
        assert!(!state.safe_mode);
        assert_eq!(state.consecutive_abnormal_exits, 0);

        // A clean session does not trigger safe mode.
        let session = JournalSession::start(&dir, 5).expect("start");
        finish_session(&session, &dir, &log);
        let report = startup_check(&mock, &dir, &log, 3);
        assert!(!report.safe_mode);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn panic_restore_resets_all_apps_to_default() {
        let (mock, log, dir) = setup();
        let app = AppIdentity::new("spotify.exe", None);
        let session = JournalSession::start(&dir, 5).expect("start");
        session
            .record_route_change(&app, Some("dev-a".into()), "dev-b")
            .expect("journal");
        mock.set_app_output_device(&app, "dev-b").expect("apply");
        let report = restore_all_to_default(&mock, &dir, &log, "panic restore").expect("restore");
        assert_eq!(report.restored.len(), 1);
        assert_eq!(
            mock.get_app_output_device(&app).expect("get"),
            Some("dev-a".to_string())
        );
        let restored = close_unfinished_sessions(&dir).expect("close");
        assert_eq!(restored, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_trailing_entry_does_not_break_recovery() {
        let (mock, log, dir) = setup();
        let app = AppIdentity::new("spotify.exe", None);
        let session = JournalSession::start(&dir, 5).expect("start");
        session
            .record_route_change(&app, Some("dev-a".into()), "dev-b")
            .expect("journal");
        mock.set_app_output_device(&app, "dev-b").expect("apply");
        let path = dir.join(crate::journal::JOURNAL_FILE);
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("open");
        file.write_all(b"{\"type\":\"session_clo")
            .expect("write partial");
        drop(file);
        let report = startup_check(&mock, &dir, &log, 3);
        assert_eq!(report.recovery.discarded_entries, 1);
        assert_eq!(report.recovery.restored.len(), 1);
        assert_eq!(
            mock.get_app_output_device(&app).expect("get"),
            Some("dev-a".to_string())
        );
        let entries = log.read_all().expect("log");
        assert!(entries
            .iter()
            .any(|e| e.message.contains("partial journal")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn route_config_defaults_are_stable() {
        let app = AppIdentity::new("a.exe", None);
        let config = RouteConfig::new(app, "dev-b");
        assert_eq!(config.volume, 1.0);
        assert!(!config.muted);
    }
}
