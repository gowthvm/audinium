# Roadmap

## v1.0

- Per-app audio routing with saved routes and auto re-binding.
- Crash safety: write-ahead journal, startup recovery, watchdog, panic restore, safe mode.
- Profiles, automatic and scheduled switching, call mode.
- Apps list, drag-and-drop node graph, command palette, tray menu, rebindable hotkeys, notifications.
- Parametric EQ (10 bands), limiter, presets, Equalizer APO/AutoEq import/export, A/B bypass.
- Diagnostics: log viewer, reviewed diagnostic bundle, latency, health check, untested-build warning.
- Settings: theme, hotkeys, notifications, tray, backend, safe-mode threshold, log retention, start with Windows, export/import/reset.
- CLI with JSON output, installer and portable build, checksums, release workflow.

## Post-1.0

- **Linux (PipeWire) backend**: a new implementation behind the existing backend trait. Windows remains the v1.0 target.
- **Opt-in signed updates**: the update client module exists behind the `updater` feature flag (off by default). Enabling it needs a documented network client, a real endpoint, and updated privacy text.
- **Call detection by window/tab title** where the OS exposes it, alongside the current audio-session rules.
- **Backend fan-out** improvements where the backend supports multiple devices per app.
- **Broader hardware verification** for Bluetooth and USB devices, recorded in the hardware matrix.
