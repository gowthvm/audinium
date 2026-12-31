# Contributing to Audinium

Thanks for helping. Audinium is MIT licensed and targets Windows 10 2004+ and Windows 11, x64 only.

## Ground rules

- Conventional Commits (`feat`, `fix`, `docs`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`). No tool trailers.
- No network calls in v1.0. No telemetry, accounts, or update checks.
- New dependencies need a recorded license in `ARCHITECTURE.md` (and in the local `sot/dependencies.md` for maintainers).
- No `unwrap()` in non-test code. Public functions that touch the system return a typed `Result`.
- Real-time audio code stays in the Rust engine. Never call audio APIs from the UI.
- All Windows API and endpoint calls go through the backend trait.

## Build and test

See README "Building from source". Before a pull request run:

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run lint && npm run check && npm test && npm run build
node scripts/check-i18n.mjs
```

## Manual and release checklists

- Manual test scripts: [docs/manual-tests/m2.md](docs/manual-tests/m2.md), [m3.md](docs/manual-tests/m3.md), [m4.md](docs/manual-tests/m4.md)
- Crash safety design: [docs/manual-tests/m3.md](docs/manual-tests/m3.md) and `sot/decisions/0003`
- Accessibility: [docs/accessibility.md](docs/accessibility.md)
- Performance: [docs/performance.md](docs/performance.md)
- Updates: [docs/updates.md](docs/updates.md)
- Hardware matrix: [docs/release/hardware-matrix.md](docs/release/hardware-matrix.md)
- Windows update test checklist: [docs/release/update-test.md](docs/release/update-test.md)
- Release checklist (maintainer, local): `sot/release-checklist.md`
- Public roadmap: [docs/roadmap.md](docs/roadmap.md)

## Pull requests

Use the pull request template. Describe the change and how you tested it. Mark anything that needs real audio hardware as pending human verification.

## Code of conduct

See [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
