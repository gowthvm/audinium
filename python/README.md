# Audinium CLI

The Audinium CLI controls per-app audio routing on Windows. The PyPI wheel
bundles the same native command-line engine used by Audinium; Python is only
the launcher, so the CLI has no runtime Python dependencies.

## Install

```powershell
python -m pip install audinium
```

The package requires Python 3.9+ on Windows x64. It does not install the
desktop interface.
The bundled native executable is unsigned; Windows SmartScreen may display a
warning when it is first run.
The wheel includes the full OFL-1.1 license texts for its bundled fonts.

## Usage

```powershell
audinium --help
audinium --version
audinium list all
audinium route spotify.exe "USB Headset"
audinium unroute spotify.exe
audinium profile create Gaming
audinium profile switch Gaming
audinium status --json
audinium config export "$env:TEMP\audinium.json"
```

The launcher forwards all arguments, standard input/output, and the native
process exit code. See the [CLI reference](https://github.com/gowthvm/audinium/blob/main/docs/cli.md) for all commands,
options, JSON output, configuration, and exit codes.

## Build the wheel

Build from the repository root on Windows x64 after installing Node.js 20+,
Rust stable (MSVC), and WebView2:

```powershell
npm ci
npm run build
cargo build --locked --release --bin audinium
python -m pip install build==1.6.1
python -m build --wheel
```

The wheel is platform-tagged `win_amd64` and includes `target\release\audinium.exe`.

PyPI publishing uses the repository's manually triggered
`publish-pypi.yml` workflow and PyPI Trusted Publishing. Configure the
`pypi` environment and a trusted publisher for the `gowthvm/audinium`
repository and that workflow before the first upload.
