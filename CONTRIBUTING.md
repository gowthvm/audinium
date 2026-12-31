# Contributing to Audinium

Thanks for your interest. Contributions are welcome.

## Development setup

Requirements:

- Windows 10 2004+ or Windows 11, x64.
- Rust stable with the MSVC toolchain.
- Node.js 20 and npm.
- Visual Studio C++ Build Tools.

Install and run:

```text
npm install
npm run dev
cargo tauri dev
```

Run checks:

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run lint
npm run check
npm test
```

## Guidelines

- Real-time audio code lives only in the Rust audio engine.
- Calls to the per-app endpoint API go through the backend trait.
- Public functions that touch the system return a typed `Result`.
- No `unwrap()` in non-test code.
- No network calls.
- Commit messages follow Conventional Commits.
- Do not include secrets, personal file paths, or device serial numbers in issues,
  logs, or pull requests.

## Release checklists

- Hardware test matrix: `docs/release/hardware-matrix.md`
- Windows update test: `docs/release/update-test.md`
- Soak test: `docs/release/soak-test.md`
- Latency measurement: `docs/release/latency-tool.md`
