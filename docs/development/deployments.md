# Deployments

Tagged releases run through `.github/workflows/ci.yml`. The pipeline follows the one [tokenuse](https://github.com/russmckendrick/tokenuse) uses, less the parts that only a Tauri app needs.

## Release checks

Pull requests, pushes to `main`, and release tags run a RustSec audit of `Cargo.lock`. The audit includes development dependencies and uses current advisory data. Vulnerabilities fail CI, and so does a failure of the advisory service. Maintenance and unsoundness warnings stay visible for review and are not silently ignored.

Two advisories are ignored, in `.cargo/audit.toml`: RUSTSEC-2026-0194 and RUSTSEC-2026-0195, both denial of service from crafted XML in `quick-xml` 0.31.0. It comes in through `sonos-sdk` 0.9.0, the latest release, which uses it to parse what speakers send. The fix is in `quick-xml` 0.41, whose API differs, so the upgrade has to be made in `sonos-sdk` and cannot be forced from this repository. The XML comes only from devices on the local network, and the worst outcome is Sonibar using a lot of memory or CPU. The ignore covers only those two advisories and is to be removed when `sonos-sdk` moves to a fixed `quick-xml`; check for that whenever `sonos-sdk` is updated.

The checks can also be started by hand from the Actions tab (**Run workflow** on the CI workflow), which is useful when a push touched only files CI ignores. A manual run does the audit and the check matrix; the release jobs still run only for a tag.

Every release must pass formatting, compilation, Clippy and the tests on Linux, macOS and Windows. Run the local equivalents in `AGENTS.md`, including the audit, then confirm the final commit's CI results before tagging. Every release build depends on the audit job, so a failed audit prevents publication.

The tag version must match the version in `Cargo.toml` and have a non-empty `docs/releases/<version>.md`. The GitHub Release uses that file's first heading as its title and its contents as the release notes. After publication, check the assets and the Homebrew job.

## Release assets

| Platform | Asset |
| --- | --- |
| macOS Apple Silicon | `sonibar-macos-arm64.dmg` |
| Windows AMD64 | `sonibar-windows-amd64.exe` |
| Linux AMD64 | `sonibar-linux-amd64` |
| Linux ARM64 | `sonibar-linux-arm64` |

Each asset has a matching `.sha256` checksum file.

The macOS job builds `Sonibar.app` for Apple Silicon, signs it with a Developer ID Application certificate and the hardened runtime, notarizes and staples it, then builds the disk image and signs, notarizes and staples that too. It then mounts the image and checks the app inside with `codesign`, `stapler` and `spctl` before uploading it. `scripts/bundle-macos.sh` and `scripts/package-macos.sh` do the work, and run the same way locally: without a signing identity they produce an ad-hoc signed app and an unsigned image.

The Windows executable is Authenticode-signed with a Certum code-signing certificate when the `CERTUM_*` secrets are set; see [Windows code signing](#windows-code-signing). The Linux binaries are not signed and should be verified with their checksum files. They are bare executables: there is no `.deb`, `.rpm` or AppImage yet.

## Required secrets

The macOS job requires:

| Secret | Purpose |
| --- | --- |
| `APPLE_CERTIFICATE` | Base64-encoded Developer ID Application `.p12` certificate |
| `APPLE_CERTIFICATE_PASSWORD` | Password for the exported certificate |
| `KEYCHAIN_PASSWORD` | Temporary CI keychain password |
| `APPLE_API_ISSUER` | App Store Connect issuer ID |
| `APPLE_API_KEY` | App Store Connect key ID |
| `APPLE_API_PRIVATE_KEY` | App Store Connect `.p8` private key contents |

The Homebrew job requires:

| Secret | Purpose |
| --- | --- |
| `HOMEBREW_TAP_TOKEN` | Token with push access to the `homebrew-tap` repository under the same owner |

The Windows job also reads these optional secrets; when all are set they turn on Authenticode signing:

| Secret | Purpose |
| --- | --- |
| `CERTUM_USERNAME` | The Certum SimplySign account email |
| `CERTUM_OTP_URI` | The complete `otpauth://totp/...` URI behind the SimplySign mobile app's QR code. As sensitive as the signing key |
| `CERTUM_CERT_SHA1` | SHA-1 thumbprint of the Certum code-signing certificate, hex without colons. Not secret |

These are the same secrets tokenuse uses, but GitHub keeps secrets per repository, so they have to be added to this one.

Use a Developer ID Application certificate for the disk image. Apple Distribution is for App Store distribution, and Developer ID Installer is for `.pkg` installers.

## Windows code signing

`.github/scripts/Connect-SimplySign.ps1`, taken unchanged from tokenuse, installs a pinned, hash-checked SimplySign Desktop on the runner, logs in with a TOTP code generated from `CERTUM_OTP_URI`, and waits for the certificate to appear in `Cert:\CurrentUser\My`; `signtool` then finds it by thumbprint. The Windows job signs and verifies `sonibar.exe` before renaming it.

A TOTP code is single-use, so two SimplySign logins must never overlap: the later one reads "invalid user name or token", and repeated failures lock the account. The Windows build and the manual signing check share the `certum-simplysign` concurrency group. Concurrency groups are per repository, so avoid tagging a Sonibar release while a tokenuse or azdocs release is signing with the same account. Do not rerun a failed login repeatedly; check the account in SimplySign first.

To prove the secrets work without a release, run the **Windows signing check** workflow (`.github/workflows/signing-check.yml`) by hand. It spends one login and signs a throwaway executable.

Without `CERTUM_OTP_URI` the Windows job builds an unsigned executable, says so in the run summary, and SmartScreen warns on first run.

## Homebrew tap

After the GitHub Release is created, `.github/workflows/update-tap.yml` writes `Casks/sonibar.rb` for the Apple Silicon disk image, taking the checksum from the newly published release. There is no formula: Sonibar has no command-line use. The workflow can be re-run for a given tag through `workflow_dispatch`.

## Not carried over from tokenuse

- **WinGet.** tokenuse submits an MSI. Sonibar ships a bare executable with no installer, and a WinGet package also has to be created by hand before a workflow can update it.
- **Linux packages and the in-app updater.** Both come from Tauri in tokenuse.
- **Website rebuild dispatch, and the pricing and currency refresh jobs.** These are specific to tokenuse.
- **A frontend audit and desktop checks.** Sonibar has no JavaScript and a single Cargo package, so there is one audit and one check matrix.
