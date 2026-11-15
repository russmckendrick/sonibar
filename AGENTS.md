# AGENTS.md

## Tooling

- Before finishing code changes, run the same local pass as the CI check job from the repo root: `cargo fmt --check`, `cargo check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test`.
- For dependency changes and every release, audit the lockfile with `cargo audit --file Cargo.lock`. Use cargo-audit 0.22.2 to match CI and fetch current advisory data. Audit service or network failures are failed checks, not clean results. Review and report advisory warnings as well as vulnerabilities; do not add ignores just to publish. The two that exist are in `.cargo/audit.toml`, each with its reason and the condition for removing it; when updating `sonos-sdk`, check whether they still apply.
- If a required dependency or check command fails because the sandbox blocks registry or network access, rerun the same command with network approval instead of retrying in the sandbox.
- To review the UI without clicking through it, render it to PNG files: `SONIBAR_SNAPSHOT_DIR=/tmp/sonibar-shots cargo test --features test-support --test snapshots`.

## Non-obvious rules

- Sonibar is unofficial. Keep the statement that it is not affiliated with Sonos, Inc. in the README, the Settings page, and the macOS bundle. Do not add the Sonos logo.
- Every blocking network call to a speaker belongs on the worker thread in `src/sonos.rs`. The UI sends it commands and never waits on a speaker.
- Colours are derived from a theme's six in `src/ui/glass.rs`. Do not hard-code a colour in a view; add to `Glass` instead. A test checks text contrast for every theme on every background level.
- UI tests must not reach the network or the system: `Household::fixture` downloads nothing, and `Appearance::install` with no path neither saves settings nor registers a login item.
- GPUI Kit's `Root` paints an opaque background. Windows that should be see-through are opened with `ui::open_window`, not `gpui_kit::open_window`.

## Documentation

- Add user-visible changes that affect shipped behaviour or documented workflows to `docs/releases/unreleased.md`.
- Do not bump the version in `Cargo.toml`, edit `Cargo.lock` just for a version change, or create a numbered `docs/releases/<version>.md` unless Russ explicitly asks to prep a release.
- When Russ asks to prep a release, choose a short human-readable release name, move the relevant `unreleased.md` notes into `docs/releases/<version>.md` using that name in the title and intro, then bump `Cargo.toml` and let Cargo update `Cargo.lock` in the same change.
- Before tagging a release, run all the checks above, even for a small release, plus the audit. Confirm the final commit passes the CI matrix and the audit job before pushing its tag. The release workflow publishes the checked-in release title and notes. Verify the published assets and the Homebrew job after the tag finishes.
- Keep `README.md` and `docs/development/deployments.md` in sync with the code and workflows they describe.
