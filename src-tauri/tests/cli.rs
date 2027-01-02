//! Integration tests for the command-line interface.

use std::path::PathBuf;
use std::process::{Command, Output};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "audinium-cli-test-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn cli(dir: &PathBuf, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_audinium"))
        .arg("--data-dir")
        .arg(dir)
        .args(args)
        .output()
        .expect("run audinium")
}

fn stdout_json(output: &Output) -> serde_json::Value {
    assert!(
        output.status.success(),
        "command failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("json output")
}

#[test]
fn list_devices_sessions_routes_json() {
    let dir = temp_dir("list");
    let value = stdout_json(&cli(&dir, &["--json", "--backend", "mock", "list", "all"]));
    assert_eq!(value["devices"].as_array().expect("devices").len(), 3);
    assert_eq!(value["sessions"].as_array().expect("sessions").len(), 3);
    assert!(value["routes"].as_array().expect("routes").is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn route_and_unroute_app_with_json_output() {
    let dir = temp_dir("route");
    let value = stdout_json(&cli(
        &dir,
        &[
            "--json",
            "--backend",
            "mock",
            "route",
            "browser.exe",
            "USB Headset",
        ],
    ));
    assert_eq!(value["app"]["executable"], "browser.exe");
    assert_eq!(value["device_id"], "dev-usb");
    let listed = stdout_json(&cli(
        &dir,
        &["--json", "--backend", "mock", "list", "routes"],
    ));
    assert_eq!(listed["routes"].as_array().expect("routes").len(), 1);
    let cleared = cli(
        &dir,
        &["--json", "--backend", "mock", "unroute", "browser.exe"],
    );
    assert!(cleared.status.success());
    let listed = stdout_json(&cli(
        &dir,
        &["--json", "--backend", "mock", "list", "routes"],
    ));
    assert!(listed["routes"].as_array().expect("routes").is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn profile_commands_and_switch() {
    let dir = temp_dir("profiles");
    assert!(cli(&dir, &["profile", "create", "Gaming"]).status.success());
    assert!(cli(&dir, &["profile", "duplicate", "Gaming", "Gaming 2"])
        .status
        .success());
    assert!(cli(&dir, &["profile", "rename", "Gaming 2", "Work"])
        .status
        .success());
    let value = stdout_json(&cli(&dir, &["--json", "profile", "switch", "Work"]));
    assert_eq!(value["active"], "Work");
    let list = stdout_json(&cli(&dir, &["--json", "profile", "list"]));
    assert_eq!(list["profiles"].as_array().expect("profiles").len(), 2);
    assert!(cli(&dir, &["profile", "delete", "Gaming"]).status.success());
    let failed = cli(&dir, &["profile", "switch", "Missing"]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&failed.stderr).contains("does not exist"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn panic_restore_and_status() {
    let dir = temp_dir("panic");
    assert!(cli(
        &dir,
        &["--backend", "mock", "route", "browser.exe", "dev-usb"]
    )
    .status
    .success());
    let panic = stdout_json(&cli(&dir, &["--json", "--backend", "mock", "panic"]));
    assert!(panic["restored"].is_number());
    let status = stdout_json(&cli(&dir, &["--json", "--backend", "mock", "status"]));
    assert_eq!(status["backend"], "mock");
    assert_eq!(status["devices"], 3);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn config_export_import_reset_and_invalid_rejection() {
    let dir = temp_dir("config");
    assert!(cli(&dir, &["profile", "create", "Late Night"])
        .status
        .success());
    let export = dir.join("export.json");
    assert!(cli(
        &dir,
        &["config", "export", export.to_str().unwrap_or_default()]
    )
    .status
    .success());
    assert!(cli(&dir, &["config", "reset"]).status.success());
    let show = stdout_json(&cli(&dir, &["--json", "config", "show"]));
    assert!(show["profiles"].as_object().expect("profiles").is_empty());
    assert!(cli(
        &dir,
        &["config", "import", export.to_str().unwrap_or_default()]
    )
    .status
    .success());
    let show = stdout_json(&cli(&dir, &["--json", "config", "show"]));
    assert!(show["profiles"]
        .as_object()
        .expect("profiles")
        .contains_key("Late Night"));

    let bad = dir.join("bad.json");
    std::fs::write(&bad, r#"{"schema_version": 1, "active_profile": "nope"}"#).expect("write bad");
    let failed = cli(
        &dir,
        &["config", "import", bad.to_str().unwrap_or_default()],
    );
    assert_eq!(failed.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&failed.stderr).contains("active_profile"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn usage_errors_exit_with_code_two() {
    let dir = temp_dir("usage");
    let output = cli(&dir, &["route", "only-one-arg"]);
    assert_eq!(output.status.code(), Some(2));
    let output = cli(&dir, &["frobnicate"]);
    assert_eq!(output.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn help_and_version_flags_work_without_loading_config() {
    let root = temp_dir("help-version");
    let dir = root.join("not-a-directory");
    std::fs::write(&dir, "not a directory").expect("create invalid data-dir");

    for flag in ["--help", "-h"] {
        let output = Command::new(env!("CARGO_BIN_EXE_audinium"))
            .arg("--data-dir")
            .arg(&dir)
            .arg(flag)
            .output()
            .expect("run help");
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("Usage: audinium"));
    }

    let output = Command::new(env!("CARGO_BIN_EXE_audinium"))
        .arg("--data-dir")
        .arg(&dir)
        .arg("--version")
        .output()
        .expect("run version");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout)
        .contains(concat!("Audinium ", env!("CARGO_PKG_VERSION"))));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn invalid_list_selector_is_a_usage_error() {
    let root = temp_dir("invalid-list");
    let dir = root.join("not-a-directory");
    std::fs::write(&dir, "not a directory").expect("create invalid data-dir");
    let output = Command::new(env!("CARGO_BIN_EXE_audinium"))
        .arg("--data-dir")
        .arg(&dir)
        .args(["--backend", "mock", "list", "invalid"])
        .output()
        .expect("run invalid list command");
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("usage: audinium list"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn backend_environment_selects_cli_backend() {
    let dir = temp_dir("backend-env");
    let output = Command::new(env!("CARGO_BIN_EXE_audinium"))
        .arg("--data-dir")
        .arg(&dir)
        .args(["--json", "status"])
        .env("AUDINIUM_BACKEND", "mock")
        .output()
        .expect("run CLI with backend env");
    let value = stdout_json(&output);
    assert_eq!(value["backend"], "mock");
    let _ = std::fs::remove_dir_all(&dir);
}
