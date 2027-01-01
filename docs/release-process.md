# Release process

Tagged builds are created as GitHub prereleases. A prerelease is a staging
artifact, not evidence that the audio path has been hardware-validated.

## Before promotion

- Confirm CI is green, including the 500-iteration crash-recovery job.
- Review the release artifacts and checksum file; verify checksums after
  downloading the artifacts.
- Check the staged release notes accurately state whether binaries are signed.
- Complete the applicable entries in `release/hardware-matrix.md` on supported
  Windows builds and retain the results with the release evidence.
- Promote the prerelease to a full release only after required manual checks
  pass. Keep the hardware matrix marked pending when a check has not been run.

When `WINDOWS_CERTIFICATE_BASE64` is configured, the release workflow signs the
app, watchdog, and NSIS installer and verifies each signature before packaging.
Signing failures fail the release job. Without the secret, builds remain
unsigned; checksums provide integrity checks, not publisher identity.

## Rollback

If a promoted release has a routing or recovery regression, mark it as a
pre-release or remove it from the latest-release position, publish a corrected
build from the last known-good source revision, and update the release notes
with the affected versions. Do not ask users to delete their data directory:
configuration is separate from application binaries, and `config.json.bak`
holds the previous valid configuration after a successful replacement.
