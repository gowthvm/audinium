# Updates

Audinium v1.0 makes **no network calls**. There is no telemetry, no account, and
no update check.

The update client lives in `crates/audio-engine/src/updater.rs` behind the
`updater` Cargo feature, which is **off by default**:

```toml
# crates/audio-engine/Cargo.toml
[features]
default = []
updater = []
```

Even when built with `--features updater`, `check_for_update` returns a typed
error because this tree ships no network client. To enable real updates:

1. Add an HTTP client dependency, record it in `sot/dependencies.md` and
   `ARCHITECTURE.md`, and confirm its license is MIT-compatible.
2. Implement `check_for_update` behind `#[cfg(feature = "updater")]`.
3. Set `config.updates_enabled = true` (default is `false`).
4. Update `docs/privacy` and the website to match the new behavior.

The default build is guarded by `crates/audio-engine/tests/no_network.rs`,
which fails if network API names appear in app sources or if the default flags
turn updates on.
