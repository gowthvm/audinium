# Audinium architecture

This document describes the high-level architecture and lists the approved dependencies.
For the full module map and data flow, see the design notes in `docs/`.

## Layers

- **UI (`src/`)**: Svelte frontend running inside Tauri's WebView2. It never calls audio APIs.
- **Host (`src-tauri/`)**: Tauri commands and windows/tray setup. All system access goes through the audio engine.
- **Audio engine (`crates/audio-engine/`)**: real-time audio code, backend implementations, routing, journal, config, profiles.
- **Watchdog (`crates/watchdog/`)**: separate process that restores default routing if the main app exits unexpectedly.

## Approved dependencies

New dependencies must be recorded here and in `sot/dependencies.md` before use.
All dependencies must be compatible with the MIT license.

### Rust
| Crate | Version | License | Why |
|---|---|---|---|
| `serde` | 1.x | MIT OR Apache-2.0 | Serialize/deserialize config, journal, CLI JSON |
| `serde_json` | 1.x | MIT OR Apache-2.0 | JSON format for config and journal |
| `thiserror` | 2.x | MIT OR Apache-2.0 | Typed error enums |
| `windows` | 0.58.x | MIT OR Apache-2.0 | Windows COM/WASAPI/registry APIs |
| `tauri` | 2.x | MIT OR Apache-2.0 | Desktop shell |
| `tauri-build` | 2.x | MIT OR Apache-2.0 | Tauri build script |
| `zip` | 2.x | MIT | Diagnostic bundle archive |
| `base64` | 0.23.x | MIT OR Apache-2.0 | Encode extracted app icons as data URLs for the UI |
| `image` | 0.25.x | MIT OR Apache-2.0 | Decode/re-encode extracted executable icons to PNG |

### Frontend / tooling
| Package | Version | License | Why |
|---|---|---|---|
| `svelte` | 5.x | MIT | UI framework |
| `@sveltejs/vite-plugin-svelte` | 5.x | MIT | Svelte support for Vite |
| `vite` | 6.x | MIT | Frontend dev server and build |
| `typescript` | 5.x | Apache-2.0 | Type checking |
| `svelte-check` | 4.x | MIT | Svelte type checks |
| `vitest` | 3.x | MIT | Frontend unit tests |
| `eslint` | 9.x | MIT | Frontend lint |
| `eslint-plugin-svelte` | 3.x | MIT | Svelte lint rules |
| `typescript-eslint` | 8.x | MIT | TypeScript lint rules |
| `@eslint/js` | 9.x | MIT | ESLint base config |
| `globals` | 15.x | MIT | Browser globals for ESLint |
| `@tauri-apps/api` | 2.x | MIT OR Apache-2.0 | Tauri frontend API |
| `@tauri-apps/cli` | 2.x | MIT OR Apache-2.0 | Tauri dev/build commands |
| `@fontsource-variable/geist` | 6.x | SIL OFL-1.1 | Locally bundled interface, body, and heading font |
| `@fontsource/jetbrains-mono` | 6.x | SIL OFL-1.1 | Locally bundled code and technical-data font |

### Python packaging (build time only)
| Package | Version | License | Why |
|---|---|---|---|
| `build` | 1.6.1 | MIT | Build the Windows x64 wheel in CI and local packaging |
| `setuptools` | >=75 | MIT | PEP 517 build backend and Python package metadata |
| `wheel` | >=0.45 | MIT | Build the Windows x64 wheel containing the native CLI |

No analytics, telemetry, or network libraries are approved.
