# Windows feature update test checklist

Run on a VM before each release when a new Windows feature update is public.

1. Snapshot the VM with Audinium vX.Y.Z installed and two apps routed to two devices.
2. Confirm routing works before the update (`audinium status --json`, audible check).
3. Install the Windows feature update and restart.
4. After sign-in, confirm Audinium starts (or start it) and:
   - `audinium status --json` reports the expected backend.
   - Saved routes are restored for running apps.
   - Hot-plug removal and re-add of a device restores the fallback route.
   - The watchdog binary is present next to the app.
5. Check `%LOCALAPPDATA%\Audinium\logs\audinium.log` for recovery errors.
6. Run the crash test from `docs/manual-tests/m3.md`.
7. Record the new Windows build string in `src-tauri/resources/tested-builds.json`
   and `sot/tested-builds.md` with pass/fail.
8. If the build is not tested, the Diagnostics page must show the untested-build
   warning.
