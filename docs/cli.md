# Command-line reference

Audinium includes a native CLI for Windows. The PyPI package, when published,
provides the same commands through a small Python launcher and bundles the
native CLI executable. It requires Python 3.9+ on Windows x64 and does not
install the desktop interface.

```powershell
python -m pip install audinium
audinium --help
```

The CLI can also be run from the desktop app's `audinium.exe` or the portable
release. The PyPI wheel's native executable is unsigned, so Windows may show
a SmartScreen warning when it is first run.

## Global options

Options can appear before or after a command.

| Option | Meaning |
|---|---|
| `-h`, `--help` | Print usage and command list without loading configuration |
| `-V`, `--version` | Print the Audinium version |
| `--json` | Emit machine-readable JSON |
| `--data-dir <path>` | Use a custom configuration, journal, and log directory |
| `--backend <name>` | Override the configured backend: `capture_render` or `policy_config` |

`--data-dir` defaults to `%LOCALAPPDATA%\Audinium`; `AUDINIUM_DATA_DIR` can
provide a default path. `--backend` takes precedence over `AUDINIUM_BACKEND`,
which takes precedence over the configured backend. The `mock` backend is
reserved for tests and development.

## Commands

| Command | Description |
|---|---|
| `list [devices\|sessions\|routes\|all]` | List output devices, active app sessions, saved routes, or all three. Defaults to `all`. |
| `route <app.exe> <device-name-or-id>` | Route an app to a device and save the route in the active profile or ad-hoc routes. |
| `unroute <app.exe>` | Restore an app to the system default and remove its saved route. |
| `profile list` | List profiles and the active profile. |
| `profile create <name>` | Create a profile. |
| `profile rename <old> <new>` | Rename a profile. |
| `profile duplicate <source> <target>` | Copy a profile. |
| `profile delete <name>` | Delete a profile. |
| `profile switch <name>` | Activate a profile. |
| `panic` | Restore every app recorded in the recovery journal to the system default. |
| `status` | Show backend, active profile, device/session counts, and safe-mode state. |
| `config show` | Print the complete validated configuration. |
| `config export <file>` | Export configuration as JSON. |
| `config import <file>` | Validate and import a JSON configuration. |
| `config reset` | Restore configuration defaults. |

## Examples

```powershell
audinium list devices
audinium list all --json
audinium route spotify.exe "USB Headset"
audinium unroute spotify.exe
audinium profile create Gaming
audinium profile switch Gaming
audinium status --json
audinium config export "$env:TEMP\audinium.json"
audinium --data-dir "$env:LOCALAPPDATA\Audinium-Test" config show
```

The executable name must match the app's process name (for example
`spotify.exe`). Device selection accepts an exact device ID or a
case-insensitive device name.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Command completed successfully |
| `1` | Runtime, configuration, or backend error |
| `2` | Invalid option, command, or command arguments |

With `--json`, successful commands write their result to standard output.
Errors are written to standard error. The PyPI launcher preserves the native
CLI's standard streams and exit code.
