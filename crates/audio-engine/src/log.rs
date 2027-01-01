//! In-app event log. Every routing and recovery action is appended with a
//! timestamp and reason.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Log severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// Normal informational entry.
    Info,
    /// Warning.
    Warn,
    /// Error.
    Error,
}

/// One log entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    /// Milliseconds since the Unix epoch.
    pub timestamp_ms: u64,
    /// Severity.
    pub level: LogLevel,
    /// Source module (for example `recovery`, `routing`, `journal`).
    pub source: String,
    /// Human-readable message.
    pub message: String,
    /// Structured context for filtering and correlation.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub details: BTreeMap<String, String>,
}

/// Current time in milliseconds since the Unix epoch.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Append-only JSON-lines event log.
#[derive(Debug, Clone)]
pub struct EventLog {
    path: PathBuf,
    lock: std::sync::Arc<Mutex<()>>,
}

impl EventLog {
    /// Create a log backed by a file path. The parent folder is created on
    /// first write.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            lock: std::sync::Arc::new(Mutex::new(())),
        }
    }

    /// Log file path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Append an entry.
    pub fn append(&self, level: LogLevel, source: &str, message: &str) -> Result<LogEntry> {
        self.append_with_details(level, source, message, BTreeMap::new())
    }

    /// Append an entry with structured context fields.
    pub fn append_with_details(
        &self,
        level: LogLevel,
        source: &str,
        message: &str,
        details: BTreeMap<String, String>,
    ) -> Result<LogEntry> {
        let entry = LogEntry {
            timestamp_ms: now_ms(),
            level,
            source: source.to_string(),
            message: message.to_string(),
            details,
        };
        let _guard = self
            .lock
            .lock()
            .map_err(|_| Error::Config("log lock poisoned".into()))?;
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let line = serde_json::to_string(&entry)
            .map_err(|e| Error::Config(format!("serialize log entry: {e}")))?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        writeln!(file, "{line}")?;
        file.flush()?;
        Ok(entry)
    }

    /// Read every parseable entry, oldest first. Unparseable lines are skipped.
    pub fn read_all(&self) -> Result<Vec<LogEntry>> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let content = fs::read_to_string(&self.path)?;
        let entries = content
            .lines()
            .filter(|line| !line.trim().is_empty())
            .filter_map(|line| serde_json::from_str::<LogEntry>(line).ok())
            .collect();
        Ok(entries)
    }

    /// Read the newest `limit` entries, oldest first.
    pub fn recent(&self, limit: usize) -> Result<Vec<LogEntry>> {
        let mut entries = self.read_all()?;
        if entries.len() > limit {
            entries.drain(0..entries.len() - limit);
        }
        Ok(entries)
    }

    /// Remove entries older than `days` days (0 keeps all). Returns entries removed.
    pub fn prune_older_than_days(&self, days: u32) -> Result<usize> {
        if days == 0 {
            return Ok(0);
        }
        let cutoff = now_ms().saturating_sub(u64::from(days) * 86_400_000);
        let entries = self.read_all()?;
        let kept: Vec<&LogEntry> = entries
            .iter()
            .filter(|e| e.timestamp_ms >= cutoff)
            .collect();
        let removed = entries.len() - kept.len();
        if removed > 0 {
            let mut text = String::new();
            for entry in kept {
                let line = serde_json::to_string(entry)
                    .map_err(|e| crate::Error::Platform(e.to_string()))?;
                text.push_str(&line);
                text.push('\n');
            }
            crate::journal::atomic_write(self.path(), text.as_bytes())?;
        }
        Ok(removed)
    }

    /// Delete the log file if it is larger than `max_bytes`. Returns true when
    /// it was rotated.
    pub fn rotate_if_larger_than(&self, max_bytes: u64) -> Result<bool> {
        let _guard = self
            .lock
            .lock()
            .map_err(|_| Error::Config("log lock poisoned".into()))?;
        if let Ok(metadata) = fs::metadata(&self.path) {
            if metadata.len() > max_bytes {
                fs::remove_file(&self.path)?;
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_and_read_round_trip() {
        let dir = std::env::temp_dir().join(format!("audinium-log-test-{}", std::process::id()));
        let path = dir.join("audinium.log");
        let _ = fs::remove_dir_all(&dir);
        let log = EventLog::new(&path);
        log.append(LogLevel::Info, "test", "first").expect("append");
        log.append(LogLevel::Warn, "recovery", "second")
            .expect("append");
        let mut details = BTreeMap::new();
        details.insert("app".into(), "music.exe".into());
        log.append_with_details(LogLevel::Info, "routing", "route applied", details)
            .expect("append with details");
        let entries = log.read_all().expect("read");
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].message, "first");
        assert_eq!(entries[1].level, LogLevel::Warn);
        assert!(entries[0].timestamp_ms > 0);
        assert_eq!(
            entries[2].details.get("app").map(String::as_str),
            Some("music.exe")
        );
        let recent = log.recent(1).expect("recent");
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].message, "route applied");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_entries_without_details_still_load() {
        let entry: LogEntry = serde_json::from_str(
            r#"{"timestamp_ms":1,"level":"info","source":"routing","message":"legacy"}"#,
        )
        .expect("legacy log entry");
        assert!(entry.details.is_empty());
    }
}
