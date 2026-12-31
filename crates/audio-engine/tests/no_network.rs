#![allow(clippy::assertions_on_constants)]
//! Guard test: the app code must not contain outbound network calls.
//! Fails if a network API appears in non-test library source or if the
//! updater feature is on by default.

use std::path::Path;

fn scan(dir: &Path, hits: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().and_then(|n| n.to_str()) == Some("tests") {
                continue;
            }
            if path.file_name().and_then(|n| n.to_str()) == Some("examples") {
                continue;
            }
            scan(&path, hits);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        // Skip unit test modules at the bottom of files.
        let code = text.split("#[cfg(test)]").next().unwrap_or("").to_string();
        let in_tests = path.to_string_lossy().contains("\\tests\\")
            || path.to_string_lossy().contains("/tests/");
        if in_tests {
            continue;
        }
        for needle in [
            "std::net::",
            "TcpStream",
            "UdpSocket",
            "reqwest",
            "ureq::",
            "hyper::",
            "WinHttp",
            "WinInet",
            "InternetOpen",
        ] {
            if code.contains(needle) {
                hits.push(format!("{}: {needle}", path.display()));
            }
        }
    }
}

#[test]
fn no_outbound_network_code_in_app_sources() {
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut hits = Vec::new();
    scan(&engine, &mut hits);
    let tauri_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/src");
    scan(&tauri_src, &mut hits);
    assert!(hits.is_empty(), "network code found: {hits:?}");
}

#[test]
fn updates_flag_defaults_off() {
    let config = audio_engine::config::AppConfig::default();
    assert!(!config.updates_enabled);
    assert!(!audio_engine::updater::UPDATER_FEATURE);
}
