# Changelog

## 1.0.0 — 2026-12-31

First release of Audinium.

### Highlights

- Per-app audio routing to any output device, with saved routes keyed by app identity and automatic re-binding when apps start.
- Crash safety: every routing change is written to a journal before it is applied. Startup recovery, a watchdog process, panic restore (hotkey and tray), and safe mode after repeated abnormal exits.
- Profiles with automatic and scheduled switching, and call mode with pluggable detection rules for Zoom, Teams, Discord, and browser meetings.
- Apps list, drag-and-drop node graph, command palette (Ctrl+K), tray menu, rebindable hotkeys, and notifications.
- Audio processing: 10-band parametric EQ, limiter, presets, Equalizer APO/AutoEq import and export, and A/B bypass.
- Diagnostics: log viewer, redacted diagnostic bundle shown for review before saving, per-route latency, health check, and an untested-Windows-build warning.
- Settings: theme, hotkeys, notifications, tray, backend, safe-mode threshold, log retention, start with Windows, and configuration export, import, and reset.
- Command-line interface with JSON output for scripting.
- NSIS installer and portable zip, SHA-256 checksums, and a tag-triggered release workflow.

### Known limitations

- The per-app endpoint backend uses an undocumented Windows API and can break in Windows updates. The default backend is capture-and-render (WASAPI process loopback).
- Audible routing, hot-plug events, real latency, call mode with real apps, and the watchdog restoring real apps are pending human verification on hardware.
- Google Meet call detection uses the browser audio session, not the tab title.
- Fan-out to multiple devices needs a backend that supports it.
- Windows 10 2004+ and Windows 11, x64 only.
- Builds are unsigned unless a signing certificate is configured. Unsigned builds can show a SmartScreen warning.
- The tested-Windows-builds list is updated only after a human hardware test passes; it may be empty at release.
- No network calls: updates are off in v1.0.

All notable changes to Audinium are recorded in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Reliability

- Route changes now roll back the prior route when a backend control or latency query fails, and route-removal failures no longer discard tracked state.
- Diagnostics health checks restore only the app they temporarily route, preserving all unrelated user routes.
- Health-check route changes are journaled for crash recovery.
- Valid configuration replacements preserve the previous config in `config.json.bak`; config and direct route requests reject duplicate routes/devices and non-finite values.
- Route status now reflects whether its app session still exists, and route-attempt logs include structured app, device, backend, outcome, duration, and latency context.
- Capture/render failures are surfaced through route diagnostics and restore the app's original mute state; displayed latency is explicitly a software-buffer estimate.
- CI now runs the existing 500-iteration crash-recovery injection suite.

### Release process

- Tag builds are staged as GitHub prereleases; configured Windows signing now covers and verifies the app, watchdog, and installer before checksums are generated.

### CLI and packaging

- The native CLI now supports `--help`/`--version`, validates list selectors, honors `AUDINIUM_BACKEND`, and reports route-save failures.
- Added a Windows x64 Python wheel that bundles the native CLI and a manually triggered PyPI Trusted Publishing workflow. The first PyPI upload is pending publisher configuration and release verification.

### UI

- Removed deprecated Svelte class/constant syntax and addressed the Diagnostics tablist focus warning.

### Added

- Crash safety: a write-ahead journal, a watchdog process, panic restore (hotkey and tray), a safe-mode banner, and startup recovery.
- Routing core: multiple apps to devices, device hot-plug fallback and restore, and per-route latency reporting.
- App shell with navigation for Apps, Devices, Profiles, Diagnostics, and Settings.
- Dark and light themes that follow the Windows app theme, with a manual override.
- Reduced-motion mode that follows the Windows "Show animations" setting.
- Design documentation and screenshots in `docs/`.

### Documentation

- Project structure, build docs, contribution guide, and code of conduct.

User-facing application features are added here as they are built and verified.

### Added

- Saved routes by app identity, with automatic re-binding when an app starts.
- Profiles (create, rename, duplicate, delete, switch), automatic profile switching, and scheduled profile changes.
- Call mode: route the call app to a headset and lower other apps while the call is active.
- Command-line interface: list, route, profile, panic restore, status, and config export/import/reset, with JSON output.
