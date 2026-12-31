# Hardware matrix

Fill in pass/fail for each release. "Pending" means no human has verified it yet.

| Area | Device / app | v1.0.0 |
|---|---|---|
| Output: onboard speakers/headphones | High Definition Audio | Pending human verification |
| Output: USB DAC or USB headset | USB audio class device | Pending human verification |
| Output: HDMI / DisplayPort monitor | Monitor audio endpoint | Pending human verification |
| Output: Bluetooth headset (A2DP) | Bluetooth audio | Pending human verification |
| App: music player (Spotify or similar) | routed to second device | Pending human verification |
| App: browser with one active tab | routed to second device | Pending human verification |
| App: game or voice chat | routed to headset | Pending human verification |
| Call mode | Zoom, Teams, Discord, Google Meet in browser | Pending human verification |
| Hot-plug | unplug and reconnect USB/Bluetooth device | Pending human verification |
| Crash safety | kill app while routed; watchdog restore | Verified in test environment (simulated backend); hardware pending |
| Panic restore | global hotkey and tray action | Pending human verification |
| Latency | capture-and-re-render round trip | Pending human verification |
| Installer | NSIS install and uninstall on clean VM | Pending human verification |
| Windows builds | Windows 10 2004+, Windows 11 23H2/24H2 | List pending; see `src-tauri/resources/tested-builds.json` |
