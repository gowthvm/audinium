# Audinium

Audinium is an open-source Windows desktop utility that routes each app's audio
to the output device you choose, and recovers audio routing after crashes.

> **Project status:** early development. Features listed below are being built.
> Anything not marked as available is not yet shipped.

## What Audinium does

- Sends each app's sound to a chosen output device.
- Recovers routing after an unexpected exit: on next launch, apps go back to
  their previous output device.
- Keeps the routing journal on disk, written before changes are applied.

## Requirements

- Windows 10 version 2004 or later, or Windows 11, x64.
- WebView2 Runtime (included with Windows 11 and current Windows 10).
- Building from source: Rust (stable, MSVC toolchain), Node.js 20+, and the
  Visual Studio C++ Build Tools.

## Installation

Installer and portable builds are produced by the release workflow. Unsigned
builds can show a SmartScreen warning. Check the release notes for the signing
status of each build.

## Building from source

```text
npm install
npm run build
cargo build --release -p audinium
```

To run the development app:

```text
npm run dev
cargo tauri dev
```

## Supported Windows builds

The tested Windows builds are listed in `src-tauri/resources/tested-builds.json`.
A build that is not listed triggers a warning in the app.

## Configuration and CLI

Configuration is stored as a human-readable JSON file in the local app data
folder. The CLI reference is documented in `docs/`.

## License

Audinium is licensed under the MIT License. See `LICENSE`.

## Contributing

See `CONTRIBUTING.md`.
