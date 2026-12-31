# Changelog

All notable changes to Audinium are recorded in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
