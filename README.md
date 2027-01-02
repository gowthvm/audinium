# Audinium

Audinium is an open-source Windows desktop utility that routes each app's audio to the output device you choose. It saves your routes, re-binds them when apps start, and recovers audio routing safely after a crash or forced exit.

## Requirements

- Windows 10 version 2004 or later, or Windows 11, x64.
- At least two output devices for routing away from the system default.
- Administrator rights are not required for normal use. Installing the per-user app does not need elevation.

## Installation

Download the latest release from [GitHub Releases](https://github.com/gowthvm/audinium/releases) and run either:

- **Installer (`Audinium_*_x64-setup.exe`)**: installs Audinium and the watchdog binary. Uninstall restores default audio routing before removing files.
- **Portable zip (`audinium-portable-x64.zip`)**: extract `audinium.exe` and `audinium-watchdog.exe` into one folder and run `audinium.exe`.

**SmartScreen notice:** builds are unsigned unless a signing certificate is configured. Windows SmartScreen can show a warning on unsigned builds. Release notes state whether a build is unsigned. Verify the SHA-256 checksum against the published `SHA256SUMS.txt`.

> Hardware verification status: v1.0 code and test suites pass, but audible routing, hot-plug, watchdog restore on real devices, and installer testing on a clean VM are pending human verification. See the release notes.

## First-run setup

1. Start Audinium. It has no account and no network access.
2. Open the **Apps** view. Running apps with audio sessions are listed.
3. Pick an output device for an app, or switch to **Node graph** and drag an app onto a device.
4. Open **Settings** to choose the backend, hotkeys, notifications, call mode, and start-with-Windows.

## Usage

- **Apps** (default view): flat list of active apps with current device, route control, and live level meter. Each row shows a status bar only while audio flows to a non-default device.
- **Node graph**: apps on the left, devices on the right. Drag an app onto a device to create a route.
- **Command palette**: press `Ctrl+K`. Every view and action is reachable from it.
- **Panic restore**: `Ctrl+Alt+Shift+R` or the tray item "Panic restore" resets every app to the system default.
- **Safe mode**: after three abnormal exits in a row, routing is disabled at launch and a banner offers "Clear safe mode".
- **Diagnostics**: log viewer, diagnostic bundle review and save, per-route latency, health check, and an untested-Windows-build warning.
- **Profiles**: named sets of routes and settings. Switch in one action, on device connect, on a set of running apps, or on a schedule.
- **Call mode**: detects Zoom, Teams, Discord, and browser audio sessions (Google Meet is detected as an active browser session, not by tab title). Routes the call app to a configured headset and lowers or mutes other apps until the call ends.

## Configuration summary

Config is human-readable JSON at `%LOCALAPPDATA%\Audinium\config.json`. Before replacing a valid config, Audinium preserves it at `%LOCALAPPDATA%\Audinium\config.json.bak`. Profiles live in `%LOCALAPPDATA%\Audinium\profiles\<name>.json`. The journal is in `%LOCALAPPDATA%\Audinium\journal\journal.jsonl` and the event log in `%LOCALAPPDATA%\Audinium\logs\audinium.log` (JSONL with structured route context).

Key settings: `theme`, `backend` (`capture_render` default, `policy_config` alternative), `safe_mode_threshold` (default 3), `log_retention_days` (default 14), `start_with_windows` (default false), `hotkeys`, `notifications`, `tray`, `call_mode`, `routes`, `profiles`, `schedules`.

Use `audinium config show`, `export`, `import`, or `reset` for the full file.

## CLI summary

`audinium.exe` works as a CLI when given arguments:

```
audinium list all --json
audinium route spotify.exe "USB Headset"
audinium unroute spotify.exe
audinium profile create Gaming
audinium profile switch Gaming
audinium panic
audinium status --json
audinium config export C:\Temp\audinium.json
```

Exit codes: 0 success, 1 error, 2 usage error. `--data-dir` chooses a different config folder, `--backend` overrides the backend.
Use `audinium --help` for all commands and `audinium --version` for the version.
The [full CLI reference](docs/cli.md) covers options, JSON output, and exit codes.

The standalone PyPI package is a Windows x64 launcher that bundles this same
native CLI. Once the first PyPI release is published, install it with
`python -m pip install audinium`; it has no runtime Python dependencies and
requires Python 3.9+ on Windows x64. It does not install the desktop
interface. The PyPI wheel's native CLI
executable is unsigned, so Windows may show a SmartScreen warning. Until
publication, use `audinium.exe` from the app installer or portable release.

## Building from source

Requires Node.js 20+, Rust stable (MSVC toolchain), and the WebView2 runtime.

```
npm install
cargo build --workspace --release
node scripts/prepare-sidecar.mjs
npx tauri build --bundles nsis
```

Run tests:

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run lint && npm run check && npm test && npm run build
node scripts/check-i18n.mjs
```

Crash injection suite (500 iterations):

```
cargo run --release --locked --manifest-path tests/crash_injection/Cargo.toml --bin crash-harness -- --iterations 500
```

Tagged builds are published as GitHub prereleases first. Follow the [release process](docs/release-process.md) before promoting a build to a full release.

## Supported Windows builds

Target: Windows 10 2004+ and Windows 11, x64. The app shows a warning when the current Windows build is not on the tested-builds list (`src-tauri/resources/tested-builds.json`). The list is updated only after a human hardware test passes; see the release notes for the current state.

## Known limitations

- The per-app endpoint backend (`policy_config`) uses an undocumented Windows API. It can change in any Windows update. The default backend is capture-and-re-render (`capture_render`).
- Capture-and-re-render adds latency; Diagnostics reports an estimated software-buffering value, not acoustic end-to-end latency. Audible output and real latency are pending human verification.
- Fan-out (one app to several devices) returns a typed error unless the backend supports it.
- Google Meet call detection uses the browser's active audio session, not the tab title.
- Start with Windows uses the current user's Run registry key.
- v1.0 makes no network calls; updates are off and the update client is behind a feature flag that is off by default.

## Troubleshooting

- **No devices listed**: check that Windows has an active output device and restart Audinium.
- **Route fails**: open Diagnostics and check the log. Run the health check; the failing step is named.
- **Safe mode banner**: open Diagnostics to review the recovery log, then click "Clear safe mode".
- **Audio routed but silent**: this build is pending hardware verification of the capture backend. Check the log for backend errors and try `--backend policy_config` to compare.
- **App crashed**: the watchdog restores apps to the default device. The next start shows recovery entries in the log.

## FAQ

**Does Audinium collect data?** No. v1.0 makes no network calls. Logs and diagnostic bundles stay local; bundles are redacted and reviewed before saving.

**Does it need admin rights?** Not for normal use. The Start with Windows option writes only the current user's Run key.

**Which backend is used?** Capture-and-re-render by default. The per-app endpoint backend is selectable by config or `AUDINIUM_BACKEND=policy_config`.

**Is it signed?** Only when a signing certificate is configured. Otherwise builds are unsigned and SmartScreen can warn.

**Why does Windows show an untested build warning?** The tested-builds list only contains builds that passed a human test.

## License

MIT. See [LICENSE](LICENSE) and [THIRD_PARTY.md](THIRD_PARTY.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).
