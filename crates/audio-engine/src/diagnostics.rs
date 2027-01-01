//! Diagnostics: log viewer queries, diagnostic bundle with review step,
//! health check with named steps, and tested-build warning.

use std::io::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::backend::Backend;
use crate::error::{Error, Result};
use crate::journal::JournalSession;
use crate::log::{EventLog, LogEntry, LogLevel};
use crate::model::AppIdentity;

/// Log severity filter for the viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeverityFilter {
    /// All levels.
    All,
    /// Info and above.
    Info,
    /// Warning and above.
    Warn,
    /// Errors only.
    Error,
}

impl SeverityFilter {
    /// True when `level` passes the filter.
    pub fn accepts(&self, level: LogLevel) -> bool {
        match self {
            Self::All => true,
            Self::Info => true,
            Self::Warn => matches!(level, LogLevel::Warn | LogLevel::Error),
            Self::Error => matches!(level, LogLevel::Error),
        }
    }
}

/// Read log entries filtered by severity (and optional text search).
pub fn view_logs(
    log: &EventLog,
    filter: SeverityFilter,
    search: Option<&str>,
    limit: usize,
) -> Result<Vec<LogEntry>> {
    let needle = search.map(|s| s.to_ascii_lowercase());
    let mut entries: Vec<LogEntry> = log
        .read_all()?
        .into_iter()
        .filter(|entry| filter.accepts(entry.level))
        .filter(|entry| match &needle {
            Some(needle) => {
                entry.message.to_ascii_lowercase().contains(needle)
                    || entry.source.to_ascii_lowercase().contains(needle)
            }
            None => true,
        })
        .collect();
    if entries.len() > limit {
        entries.drain(0..entries.len() - limit);
    }
    Ok(entries)
}

/// Replace personal data in text: the user's profile path and user name.
pub fn redact(text: &str, data_dir: &Path, username: Option<&str>) -> String {
    let mut out = text.to_string();
    if let Some(dir) = data_dir.to_str() {
        if !dir.is_empty() {
            out = out.replace(dir, "%LOCALAPPDATA%\\Audinium");
        }
    }
    if let Some(name) = username {
        if !name.is_empty() {
            out = out.replace(name, "<user>");
        }
    }
    // Redact any remaining C:\Users\<name> paths.
    let mut result = String::new();
    let mut rest = out.as_str();
    while let Some(pos) = rest.find("C:\\Users\\") {
        result.push_str(&rest[..pos]);
        result.push_str("C:\\Users\\<user>");
        let tail = &rest[pos + "C:\\Users\\".len()..];
        match tail.find('\\') {
            Some(next) => rest = &tail[next..],
            None => {
                rest = "";
            }
        }
    }
    result.push_str(rest);
    result
}

/// One item that will go into a diagnostic bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleEntry {
    /// Name inside the zip.
    pub name: String,
    /// Review description shown to the user.
    pub description: String,
    /// Content bytes (already redacted).
    pub content: String,
}

/// Bundle as shown in the review step and written to disk unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticBundle {
    /// Every entry in the bundle, in order.
    pub entries: Vec<BundleEntry>,
}

impl DiagnosticBundle {
    /// Names of the entries, used to test that the zip matches the review list.
    pub fn review_list(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.name.clone()).collect()
    }

    /// Write the bundle as a zip archive containing exactly the reviewed entries.
    pub fn write_zip(&self, path: &Path) -> Result<()> {
        let file = std::fs::File::create(path)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for entry in &self.entries {
            zip.start_file(&entry.name, options)
                .map_err(|e| Error::Backend(format!("zip entry {}: {e}", entry.name)))?;
            zip.write_all(entry.content.as_bytes())?;
        }
        zip.finish()
            .map_err(|e| Error::Backend(format!("zip finish: {e}")))?;
        Ok(())
    }

    /// Read back the entry names from a zip file (for verification/tests).
    pub fn zip_names(path: &Path) -> Result<Vec<String>> {
        let file = std::fs::File::open(path)?;
        let mut zip =
            zip::ZipArchive::new(file).map_err(|e| Error::Backend(format!("zip open: {e}")))?;
        let mut names = Vec::new();
        for index in 0..zip.len() {
            let entry = zip
                .by_index(index)
                .map_err(|e| Error::Backend(format!("zip entry: {e}")))?;
            names.push(entry.name().to_string());
        }
        Ok(names)
    }
}

/// Build the diagnostic bundle:
/// logs, device list, Windows version/build, Audinium version, backend name.
pub fn build_bundle(
    log: &EventLog,
    backend: &dyn Backend,
    data_dir: &Path,
    username: Option<&str>,
    windows_version: &str,
) -> Result<DiagnosticBundle> {
    let log_entries = log.read_all()?;
    let log_text = log_entries
        .iter()
        .map(|e| {
            format!(
                "{} [{}] {}: {}",
                e.timestamp_ms,
                match e.level {
                    LogLevel::Info => "info",
                    LogLevel::Warn => "warn",
                    LogLevel::Error => "error",
                },
                e.source,
                e.message
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let devices = backend.enumerate_output_devices()?;
    let devices_json = serde_json::to_string_pretty(
        &devices
            .iter()
            .map(|d| {
                serde_json::json!({
                    "name": d.name,
                    "is_default": d.is_default,
                    "kind": d.kind,
                    "state": d.state,
                    // Endpoint ID contains a machine-specific GUID; keep only a short tag.
                    "id_suffix": d.id.chars().rev().take(6).collect::<String>().chars().rev().collect::<String>(),
                })
            })
            .collect::<Vec<_>>(),
    )
    .map_err(|e| Error::Backend(e.to_string()))?;
    let info = serde_json::to_string_pretty(&serde_json::json!({
        "audinium_version": crate::VERSION,
        "windows_version": windows_version,
        "backend": backend.name(),
    }))
    .map_err(|e| Error::Backend(e.to_string()))?;

    Ok(DiagnosticBundle {
        entries: vec![
            BundleEntry {
                name: "logs/audinium.log".into(),
                description: "Application event log (redacted)".into(),
                content: redact(&log_text, data_dir, username),
            },
            BundleEntry {
                name: "devices.json".into(),
                description: "Output devices (names and states; no serials or full endpoint IDs)"
                    .into(),
                content: redact(&devices_json, data_dir, username),
            },
            BundleEntry {
                name: "system.json".into(),
                description: "Audinium version, Windows version and build, backend in use".into(),
                content: redact(&info, data_dir, username),
            },
        ],
    })
}

/// One health check step result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthStep {
    /// Step name.
    pub name: String,
    /// Pass/fail.
    pub passed: bool,
    /// Detail, naming what failed.
    pub message: String,
}

/// Health check report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthReport {
    /// True when every step passed.
    pub passed: bool,
    /// Name of the first failing step, when any.
    pub failed_step: Option<String>,
    /// Step results in order.
    pub steps: Vec<HealthStep>,
}

/// Run the routing core self-test on the active backend (or a mock test
/// device). `forced_failure` names a step to fail (for tests).
#[allow(clippy::redundant_closure_call)]
pub fn run_health_check(
    backend: &dyn Backend,
    journal_dir: &Path,
    log: &EventLog,
    forced_failure: Option<&str>,
) -> HealthReport {
    let mut steps = Vec::new();
    let mut route_test: Option<(AppIdentity, Option<String>, String, JournalSession)> = None;
    macro_rules! step {
        ($name:expr, $body:block) => {{
            let name: &str = $name;
            let outcome: Result<String> = (|| $body)();
            if forced_failure == Some(name) {
                steps.push(HealthStep {
                    name: name.into(),
                    passed: false,
                    message: format!("step {name} failed (forced for test)"),
                });
            } else {
                match outcome {
                    Ok(message) => steps.push(HealthStep {
                        name: name.into(),
                        passed: true,
                        message,
                    }),
                    Err(error) => steps.push(HealthStep {
                        name: name.into(),
                        passed: false,
                        message: format!("step {name} failed: {error}"),
                    }),
                }
            }
        }};
    }

    step!("reader_backend", {
        Ok(format!("backend {}", backend.name()))
    });
    let devices = backend.enumerate_output_devices();
    step!("enumerate_devices", {
        let devices = devices
            .as_ref()
            .map_err(|e| Error::Backend(e.to_string()))?;
        Ok(format!("{} output device(s)", devices.len()))
    });
    let sessions = backend.enumerate_app_sessions();
    step!("enumerate_sessions", {
        let sessions = sessions
            .as_ref()
            .map_err(|e| Error::Backend(e.to_string()))?;
        Ok(format!("{} session(s)", sessions.len()))
    });
    step!("journal_writable", {
        std::fs::create_dir_all(journal_dir)?;
        crate::journal::atomic_write(&journal_dir.join("health.tmp"), b"ok")?;
        let _ = std::fs::remove_file(journal_dir.join("health.tmp"));
        Ok("journal folder writable".into())
    });
    step!("route_apply", {
        let devices = devices
            .as_ref()
            .map_err(|e| Error::Backend(e.to_string()))?;
        let sessions = sessions
            .as_ref()
            .map_err(|e| Error::Backend(e.to_string()))?;
        let device = devices
            .first()
            .ok_or_else(|| Error::Backend("no output device available".into()))?;
        let session = sessions
            .first()
            .ok_or_else(|| Error::Backend("no active app session available".into()))?;
        if session.pid == 0 {
            return Err(Error::Backend("test session not ready".into()));
        }
        let prior_device_id = backend.get_app_output_device(&session.identity)?;
        let journal = JournalSession::start(journal_dir, std::process::id())?;
        if let Err(error) =
            journal.record_route_change(&session.identity, prior_device_id.clone(), &device.id)
        {
            return match journal.close(true) {
                Ok(()) => Err(error),
                Err(close_error) => Err(Error::Backend(format!(
                    "{error}; failed to close diagnostic journal session: {close_error}"
                ))),
            };
        }
        route_test = Some((
            session.identity.clone(),
            prior_device_id,
            device.id.clone(),
            journal,
        ));
        backend.set_app_output_device(&session.identity, &device.id)?;
        Ok(format!(
            "routed {} to {}",
            session.identity.executable, device.name
        ))
    });
    step!("panic_restore", {
        let _read = crate::journal::read_records(journal_dir)?;
        if let Some((app, prior_device_id, test_device_id, journal)) = route_test.take() {
            let record_restore = if let Some(device_id) = prior_device_id.as_deref() {
                journal.record_route_change(&app, Some(test_device_id), device_id)
            } else {
                journal.record_route_cleared(&app, Some(test_device_id))
            };
            let restore = match prior_device_id {
                Some(device_id) => backend.set_app_output_device(&app, &device_id),
                None => backend.clear_app_output_device(&app),
            };
            if let Err(restore_error) = restore {
                return match record_restore {
                    Ok(()) => Err(restore_error),
                    Err(journal_error) => Err(Error::Backend(format!(
                        "route restore failed: {restore_error}; journal update failed: {journal_error}"
                    ))),
                };
            }
            journal.close(true)?;
            record_restore?;
            let _ = log.append(
                LogLevel::Info,
                "diagnostics",
                &format!("health check restored {}", app.executable),
            );
            Ok(format!("restored {} to its prior output", app.executable))
        } else {
            Ok("no route was changed".into())
        }
    });

    let failed_step = steps.iter().find(|s| !s.passed).map(|s| s.name.clone());
    HealthReport {
        passed: failed_step.is_none(),
        failed_step,
        steps,
    }
}

/// Tested Windows builds data committed at `src-tauri/resources/tested-builds.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TestedBuilds {
    /// Tested builds.
    #[serde(default)]
    pub builds: Vec<TestedBuild>,
}

/// One tested Windows build.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestedBuild {
    /// Build string, e.g. `10.0.22631`.
    pub build: String,
    /// Marketing name, e.g. `Windows 11 23H2`.
    #[serde(default)]
    pub name: String,
    /// Result notes.
    #[serde(default)]
    pub notes: String,
}

/// Load tested builds JSON.
pub fn load_tested_builds(json: &str) -> Result<TestedBuilds> {
    serde_json::from_str(json).map_err(|e| Error::Config(format!("tested-builds.json: {e}")))
}

/// True when `version` (e.g. `10.0.22631`) matches a tested build prefix.
pub fn is_build_tested(tested: &TestedBuilds, version: &str) -> bool {
    tested
        .builds
        .iter()
        .any(|build| version.starts_with(&build.build) || build.build == version)
}

/// Windows version and build string from the registry (e.g. `10.0.26300`).
pub fn windows_version_string() -> String {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
            REG_DWORD, REG_SZ,
        };
        unsafe {
            let subkey: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"
                .encode_utf16()
                .chain(Some(0))
                .collect();
            let mut key = HKEY::default();
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                PCWSTR(subkey.as_ptr()),
                0,
                KEY_READ,
                &mut key,
            )
            .is_err()
            {
                return "unknown".into();
            }
            let read = |name: &str| -> Option<String> {
                let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
                let mut kind = REG_SZ;
                let mut size: u32 = 0;
                if RegQueryValueExW(
                    key,
                    PCWSTR(wide.as_ptr()),
                    None,
                    Some(&mut kind),
                    None,
                    Some(&mut size),
                )
                .is_err()
                {
                    return None;
                }
                let mut buffer = vec![0u16; (size as usize / 2).max(1)];
                if RegQueryValueExW(
                    key,
                    PCWSTR(wide.as_ptr()),
                    None,
                    Some(&mut kind),
                    Some(buffer.as_mut_ptr() as *mut u8),
                    Some(&mut size),
                )
                .is_err()
                {
                    return None;
                }
                let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
                Some(String::from_utf16_lossy(&buffer[..end]))
            };
            // REG_DWORD values are stored as a 32-bit integer, not a string.
            let read_dword = |name: &str| -> Option<u32> {
                let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
                let mut kind = REG_DWORD;
                let mut value: u32 = 0;
                let mut size: u32 = std::mem::size_of::<u32>() as u32;
                if RegQueryValueExW(
                    key,
                    PCWSTR(wide.as_ptr()),
                    None,
                    Some(&mut kind),
                    Some((&mut value as *mut u32).cast::<u8>()),
                    Some(&mut size),
                )
                .is_err()
                {
                    return None;
                }
                Some(value)
            };
            let mut version = read("CurrentBuildNumber").unwrap_or_else(|| "unknown".into());
            if let Some(major) = read_dword("CurrentMajorVersionNumber") {
                version = format!("{major}.0.{version}");
            }
            let _ = RegCloseKey(key);
            version
        }
    }
    #[cfg(not(windows))]
    {
        "unknown".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::mock::MockBackend;

    fn mock() -> MockBackend {
        let backend = MockBackend::new();
        backend
            .add_device("dev-a", "Speakers", true)
            .expect("device");
        backend
            .add_session(
                42,
                AppIdentity::new("music.exe", None),
                Some("dev-a".into()),
            )
            .expect("session");
        backend
    }

    #[test]
    fn bundle_contents_match_review_list_exactly() {
        let dir = std::env::temp_dir().join(format!("audinium-bundle-test-{}", std::process::id()));
        let log = EventLog::new(dir.join("logs").join("audinium.log"));
        log.append(LogLevel::Info, "test", "hello").expect("log");
        let bundle = build_bundle(
            &log,
            &mock(),
            Path::new("C:\\Users\\alice\\AppData\\Local\\Audinium"),
            Some("alice"),
            "10.0.22631",
        )
        .expect("bundle");
        let zip_path = dir.join("bundle.zip");
        bundle.write_zip(&zip_path).expect("zip");
        let names = DiagnosticBundle::zip_names(&zip_path).expect("names");
        assert_eq!(names, bundle.review_list());
        assert_eq!(names.len(), 3);
        // Personal path never appears in bundle contents.
        for entry in &bundle.entries {
            assert!(
                !entry.content.contains("alice"),
                "{} leaked user",
                entry.name
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn health_check_passes_and_names_forced_failure() {
        let dir = std::env::temp_dir().join(format!("audinium-health-{}", std::process::id()));
        let log = EventLog::new(dir.join("audinium.log"));
        let backend = mock();
        backend
            .add_device("dev-b", "Headphones", false)
            .expect("device");
        let unrelated = AppIdentity::new("chat.exe", None);
        backend
            .add_session(43, unrelated.clone(), Some("dev-a".into()))
            .expect("session");
        backend
            .set_app_output_device(&unrelated, "dev-b")
            .expect("preexisting route");
        let report = run_health_check(&backend, &dir.join("journal"), &log, None);
        assert!(report.passed, "{:?}", report.steps);
        assert_eq!(report.failed_step, None);
        assert_eq!(
            backend
                .get_app_output_device(&unrelated)
                .expect("unrelated route"),
            Some("dev-b".into())
        );
        let forced = run_health_check(&backend, &dir.join("journal"), &log, Some("panic_restore"));
        assert!(!forced.passed);
        assert_eq!(forced.failed_step.as_deref(), Some("panic_restore"));
        assert!(forced
            .steps
            .iter()
            .any(|s| s.name == "panic_restore" && s.message.contains("forced")));
        assert_eq!(
            backend
                .get_app_output_device(&AppIdentity::new("music.exe", None))
                .expect("health test route restored"),
            Some("dev-a".into())
        );
        let forced_route =
            run_health_check(&backend, &dir.join("journal"), &log, Some("route_apply"));
        assert_eq!(forced_route.failed_step.as_deref(), Some("route_apply"));
        let journal = crate::journal::read_records(&dir.join("journal")).expect("journal");
        assert!(crate::recovery::empty_unfinished_check(&journal.records));
        assert_eq!(
            backend
                .get_app_output_device(&unrelated)
                .expect("unrelated route"),
            Some("dev-b".into())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn untested_build_warning_detects_unknown_builds() {
        let tested = load_tested_builds(
            r#"{"builds":[{"build":"10.0.22631","name":"Windows 11 23H2","notes":""}]}"#,
        )
        .expect("parse");
        assert!(is_build_tested(&tested, "10.0.22631.4169"));
        assert!(!is_build_tested(&tested, "10.0.99999"));
    }

    #[test]
    fn severity_filter_and_search() {
        let dir = std::env::temp_dir().join(format!("audinium-viewlogs-{}", std::process::id()));
        let log = EventLog::new(dir.join("audinium.log"));
        log.append(LogLevel::Info, "routing", "ok").expect("log");
        log.append(LogLevel::Error, "recovery", "boom")
            .expect("log");
        assert_eq!(
            view_logs(&log, SeverityFilter::All, None, 10)
                .expect("all")
                .len(),
            2
        );
        let errors = view_logs(&log, SeverityFilter::Error, None, 10).expect("errors");
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].source, "recovery");
        let found = view_logs(&log, SeverityFilter::All, Some("boom"), 10).expect("search");
        assert_eq!(found.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
