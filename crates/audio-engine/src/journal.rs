//! Write-ahead journal for routing changes.
//!
//! Every routing change is appended and fsync'd to `journal.jsonl` before it is
//! applied. Each line is a complete JSON record. A partially written trailing
//! entry is discarded on read with a warning. State files use atomic writes
//! (temp file + rename).

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::log::now_ms;
use crate::model::AppIdentity;

/// Journal file name.
pub const JOURNAL_FILE: &str = "journal.jsonl";
/// Safe-mode state file name.
pub const STATE_FILE: &str = "state.json";

/// One journal record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JournalRecord {
    /// A session started.
    SessionStarted {
        /// Session ID.
        session_id: String,
        /// Main app process ID.
        pid: u32,
        /// Timestamp in milliseconds.
        timestamp_ms: u64,
    },
    /// A route change is about to be applied.
    RouteChange {
        /// Session ID.
        session_id: String,
        /// App identity.
        app: AppIdentity,
        /// Device the app was using before this change.
        prior_device_id: Option<String>,
        /// Device the app is being routed to.
        intended_device_id: String,
        /// Timestamp in milliseconds.
        timestamp_ms: u64,
    },
    /// A route is about to be cleared.
    RouteCleared {
        /// Session ID.
        session_id: String,
        /// App identity.
        app: AppIdentity,
        /// Device the app was using before the clear.
        prior_device_id: Option<String>,
        /// Timestamp in milliseconds.
        timestamp_ms: u64,
    },
    /// A recovery action was taken.
    Recovery {
        /// Session ID.
        session_id: String,
        /// App identity.
        app: AppIdentity,
        /// Device restored to (None means system default).
        restored_device_id: Option<String>,
        /// Why the recovery happened.
        reason: String,
        /// Timestamp in milliseconds.
        timestamp_ms: u64,
    },
    /// A session closed.
    SessionClosed {
        /// Session ID.
        session_id: String,
        /// True when the app closed the session itself.
        clean: bool,
        /// Timestamp in milliseconds.
        timestamp_ms: u64,
    },
}

impl JournalRecord {
    #[cfg(test)]
    fn session_id(&self) -> Option<&str> {
        match self {
            JournalRecord::SessionStarted { session_id, .. }
            | JournalRecord::RouteChange { session_id, .. }
            | JournalRecord::RouteCleared { session_id, .. }
            | JournalRecord::Recovery { session_id, .. }
            | JournalRecord::SessionClosed { session_id, .. } => Some(session_id),
        }
    }
}

/// Result of reading the journal.
#[derive(Debug, Clone, Default)]
pub struct JournalRead {
    /// Parsed records, oldest first.
    pub records: Vec<JournalRecord>,
    /// Number of unparseable lines that were discarded.
    pub discarded_entries: usize,
}

fn journal_path(dir: &Path) -> PathBuf {
    dir.join(JOURNAL_FILE)
}

/// Read all records from a journal folder. A partially written trailing line is
/// discarded and counted. Never fails on a corrupt trailing line.
pub fn read_records(dir: &Path) -> Result<JournalRead> {
    let path = journal_path(dir);
    if !path.exists() {
        return Ok(JournalRead::default());
    }
    let mut bytes = Vec::new();
    File::open(&path)?.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut records = Vec::new();
    let mut discarded = 0usize;
    let lines: Vec<&str> = text.split('\n').collect();
    let last_non_empty = lines.iter().rposition(|line| !line.trim().is_empty());
    for (index, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<JournalRecord>(line) {
            Ok(record) => records.push(record),
            Err(_) => {
                // Trailing partial entry from a crash mid-write: discard it.
                // Other unparseable lines are also discarded to keep recovery
                // moving, and counted.
                let _ = (index, last_non_empty);
                discarded += 1;
            }
        }
    }
    Ok(JournalRead {
        records,
        discarded_entries: discarded,
    })
}

/// Append records to the journal and fsync before returning.
pub fn append_records(dir: &Path, records: &[JournalRecord]) -> Result<()> {
    fs::create_dir_all(dir)?;
    let path = journal_path(dir);
    // If a previous crash left a partial trailing line without a newline, never
    // glue new records onto it.
    if let Ok(bytes) = fs::read(&path) {
        if !bytes.is_empty() && *bytes.last().unwrap_or(&b'\n') != b'\n' {
            let mut repair = OpenOptions::new().append(true).open(&path)?;
            repair.write_all(b"\n")?;
            repair.sync_data()?;
        }
    }
    let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
    for record in records {
        let line = serde_json::to_string(record)
            .map_err(|e| Error::Config(format!("serialize journal record: {e}")))?;
        file.write_all(line.as_bytes())?;
        file.write_all(b"\n")?;
    }
    file.sync_data()?;
    Ok(())
}

/// Session handle used to append journal records.
#[derive(Debug, Clone)]
pub struct JournalSession {
    dir: PathBuf,
    session_id: String,
}

static SESSION_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Generate a session ID from time, PID, and a counter.
pub fn new_session_id(pid: u32) -> String {
    let counter = SESSION_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{}-{}-{}", now_ms(), pid, counter)
}

impl JournalSession {
    /// Start a new session: ensures the folder exists, appends and fsyncs a
    /// `SessionStarted` record before returning.
    pub fn start(dir: impl Into<PathBuf>, pid: u32) -> Result<Self> {
        let dir = dir.into();
        let session_id = new_session_id(pid);
        append_records(
            &dir,
            &[JournalRecord::SessionStarted {
                session_id: session_id.clone(),
                pid,
                timestamp_ms: now_ms(),
            }],
        )?;
        Ok(Self { dir, session_id })
    }

    /// Journal folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Session ID.
    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// Append one record and fsync.
    pub fn append(&self, record: JournalRecord) -> Result<()> {
        append_records(&self.dir, &[record])
    }

    /// Append a route change record (call before applying the change).
    pub fn record_route_change(
        &self,
        app: &AppIdentity,
        prior_device_id: Option<String>,
        intended_device_id: &str,
    ) -> Result<()> {
        self.append(JournalRecord::RouteChange {
            session_id: self.session_id.clone(),
            app: app.clone(),
            prior_device_id,
            intended_device_id: intended_device_id.to_string(),
            timestamp_ms: now_ms(),
        })
    }

    /// Append a route-cleared record (call before clearing the route).
    pub fn record_route_cleared(
        &self,
        app: &AppIdentity,
        prior_device_id: Option<String>,
    ) -> Result<()> {
        self.append(JournalRecord::RouteCleared {
            session_id: self.session_id.clone(),
            app: app.clone(),
            prior_device_id,
            timestamp_ms: now_ms(),
        })
    }

    /// Append a recovery record.
    pub fn record_recovery(
        &self,
        app: &AppIdentity,
        restored_device_id: Option<String>,
        reason: &str,
    ) -> Result<()> {
        self.append(JournalRecord::Recovery {
            session_id: self.session_id.clone(),
            app: app.clone(),
            restored_device_id,
            reason: reason.to_string(),
            timestamp_ms: now_ms(),
        })
    }

    /// Close the session. `clean` is true only for a normal app exit.
    pub fn close(&self, clean: bool) -> Result<()> {
        self.append(JournalRecord::SessionClosed {
            session_id: self.session_id.clone(),
            clean,
            timestamp_ms: now_ms(),
        })
    }
}

/// Write bytes to `path` atomically: write to a temp file in the same folder,
/// fsync, then rename over the target.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::Config(format!("no parent folder for {}", path.display())))?;
    fs::create_dir_all(parent)?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("state");
    let temp_name = format!(
        "{}.tmp.{}.{}",
        file_name,
        std::process::id(),
        SESSION_COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let temp_path = parent.join(temp_name);
    {
        let mut file = File::create(&temp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&temp_path, path).map_err(|e| {
        let _ = fs::remove_file(&temp_path);
        Error::Io(e)
    })
}

/// Remove a trailing partial line from the journal if one exists, keeping the
/// journal in a parseable state. Returns true when bytes were removed.
pub fn repair_trailing_partial(dir: &Path) -> Result<bool> {
    let path = journal_path(dir);
    if !path.exists() {
        return Ok(false);
    }
    let mut bytes = Vec::new();
    File::open(&path)?.read_to_end(&mut bytes)?;
    let Some(last_newline) = bytes.iter().rposition(|b| *b == b'\n') else {
        // No complete line at all: the whole file is a partial entry.
        if bytes.is_empty() {
            return Ok(false);
        }
        atomic_write(&path, b"")?;
        return Ok(true);
    };
    if last_newline + 1 < bytes.len() {
        let file = OpenOptions::new().read(true).write(true).open(&path)?;
        file.set_len((last_newline + 1) as u64)?;
        file.sync_data()?;
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "audinium-journal-{}-{}-{}",
            name,
            std::process::id(),
            SESSION_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn session_records_round_trip() {
        let dir = temp_dir("roundtrip");
        let session = JournalSession::start(&dir, 123).expect("start");
        let app = AppIdentity::new("spotify.exe", Some("Spotify".into()));
        session
            .record_route_change(&app, Some("dev-a".into()), "dev-b")
            .expect("route");
        session
            .record_route_cleared(&app, Some("dev-b".into()))
            .expect("clear");
        session.close(true).expect("close");
        let read = read_records(&dir).expect("read");
        assert_eq!(read.discarded_entries, 0);
        assert_eq!(read.records.len(), 4);
        assert!(matches!(
            read.records[0],
            JournalRecord::SessionStarted { .. }
        ));
        assert!(matches!(
            read.records[3],
            JournalRecord::SessionClosed { clean: true, .. }
        ));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn trailing_partial_entry_is_discarded() {
        let dir = temp_dir("partial");
        let session = JournalSession::start(&dir, 7).expect("start");
        let path = dir.join(JOURNAL_FILE);
        // Simulate a crash mid-write.
        let mut file = OpenOptions::new().append(true).open(&path).expect("open");
        file.write_all(b"{\"type\":\"route_chang")
            .expect("partial write");
        drop(file);
        let read = read_records(&dir).expect("read");
        assert_eq!(read.discarded_entries, 1);
        assert_eq!(read.records.len(), 1);
        assert!(read.records[0].session_id().is_some());
        assert!(session.session_id().len() > 3);
        // After repair the journal is clean again.
        let second = read_records(&dir).expect("read again");
        assert_eq!(second.discarded_entries, 1);
        assert!(repair_trailing_partial(&dir).expect("repair"));
        let third = read_records(&dir).expect("read after repair");
        assert_eq!(third.discarded_entries, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_replaces_file() {
        let dir = temp_dir("atomic");
        let path = dir.join(STATE_FILE);
        atomic_write(&path, b"one").expect("first");
        atomic_write(&path, b"two").expect("second");
        assert_eq!(fs::read_to_string(&path).expect("read"), "two");
        let _ = fs::remove_dir_all(&dir);
    }
}
