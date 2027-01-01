# Third-party notices

Audinium is MIT licensed. Its direct dependencies are compatible with the MIT license.

## Rust crates

| Crate | Version | License | Use |
|---|---|---|---|
| serde | 1.x | MIT OR Apache-2.0 | Config, journal, protocol serialization |
| serde_json | 1.x | MIT OR Apache-2.0 | JSON config, journal, CLI output |
| thiserror | 2.x | MIT OR Apache-2.0 | Typed errors |
| windows | 0.58.x | MIT OR Apache-2.0 | Windows COM, WASAPI, registry APIs |
| tauri | 2.x | MIT OR Apache-2.0 | Desktop shell |
| tauri-build | 2.x | MIT OR Apache-2.0 | Tauri build script |
| zip | 2.x | MIT | Diagnostic bundle archive |

Transitive crates are listed in `Cargo.lock`; all are MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, MPL-2.0, Unicode-3.0, or Zlib licensed. CI checks licenses with `scripts/check-licenses.mjs`.

## JavaScript packages

| Package | Version | License | Use |
|---|---|---|---|
| svelte | 5.x | MIT | UI framework |
| vite | 6.x | MIT | Build tool |
| @sveltejs/vite-plugin-svelte | 5.x | MIT | Svelte plugin |
| typescript | 5.x | Apache-2.0 | Type checks |
| svelte-check | 4.x | MIT | Svelte checks |
| vitest | 3.x | MIT | Frontend tests |
| eslint and plugins | 9.x / 3.x / 8.x | MIT | Lint |
| @tauri-apps/api | 2.x | MIT OR Apache-2.0 | Tauri frontend API |
| @tauri-apps/cli | 2.x | MIT OR Apache-2.0 | Tauri CLI |
| @fontsource-variable/space-grotesk | 6.0.2 | OFL-1.1 | Interface, body, and heading font |
| @fontsource/jersey-15 | 6.0.1 | OFL-1.1 | Wordmark and large display font |
| @fontsource/jetbrains-mono | 6.0.1 | OFL-1.1 | Code and technical-data font |

## Fonts

- Space Grotesk (OFL-1.1) — bundled by `@fontsource-variable/space-grotesk`.
- Jersey 15 (OFL-1.1) — bundled by `@fontsource/jersey-15`.
- JetBrains Mono (OFL-1.1) — bundled by `@fontsource/jetbrains-mono`.

## Website (separate repository)

- Astro (MIT), Space Grotesk (OFL-1.1), Jersey 15 (OFL-1.1), JetBrains Mono (OFL-1.1).

## License texts

Full license texts are distributed with each dependency package and are
available from the package registries and the crates' repositories.
