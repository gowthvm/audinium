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

No analytics, telemetry, or network libraries are approved.
