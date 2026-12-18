# Local development

## Requirements

- Rust 1.98 or newer.
- **Linux**: the libraries GPUI links against. On Debian or Ubuntu:

  ```bash
  sudo apt install libasound2-dev libfontconfig1-dev libwayland-dev libx11-xcb-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libssl-dev libzstd-dev pkg-config
  ```

  Rendering goes through Vulkan, which must be present at run time
  (`libvulkan1`).

Development so far has all been on macOS. The Windows and Linux code has not
been built or run yet; CI is where it will first be compiled.

## Running

```bash
cargo run --release
```

| Variable | Effect |
| --- | --- |
| `SONIBAR_SHOW=1` | Open the popover on launch, without clicking the tray icon |
| `RUST_LOG=sonibar=debug` | Log what the Sonos worker is doing |

### macOS app bundle

A bare binary works, but a bundle is what gives no Dock icon from the first
frame and the local-network permission prompt macOS requires:

```bash
./scripts/bundle-macos.sh
```

This writes `target/release/Sonibar.app`, ad-hoc signed for use on the Mac that
built it. Pass `debug` for a debug build. To wrap it in a disk image:

```bash
./scripts/package-macos.sh target/release/Sonibar.app Sonibar.dmg
```

Both scripts sign and notarize when given credentials; see
[Deployments](deployments.md).

## Checks

The same pass as CI, from the repository root:

```bash
cargo fmt --check
```

```bash
cargo check
```

```bash
cargo clippy --all-targets --all-features -- -D warnings
```

```bash
cargo test
```

And for dependency changes, with cargo-audit 0.22.2:

```bash
cargo audit --file Cargo.lock
```

## Tests

`cargo test` runs unit tests and headless UI tests. The UI tests render the
real views in a window that is never shown, click their controls, and check the
commands that would be sent to the speakers. They touch neither the network nor
the system: no speaker is contacted, no settings file is written, and no login
item is registered.

### Looking at the UI

To see every page without clicking through the app, render them to PNG files:

```bash
SONIBAR_SNAPSHOT_DIR=/tmp/sonibar-shots cargo test --features test-support --test snapshots
```

This draws the popover in every theme, and its other pages in a couple, over a
made-up wallpaper standing in for a blurred desktop. It needs a GPU (Metal on
macOS, WGPU on Linux). It also asserts the one thing only pixels can show: that
the popover is see-through.

The images in `docs/images/` are made from these.

## Icons

The logo is `assets/logo.svg` (the app icon) and `assets/icons/sonibar.svg`
(the single-colour mark used in the popover). The tray icon draws the same
shape in code, in `src/tray/icon.rs`. After changing the logo, regenerate the
raster icons, on macOS and with Pillow installed:

```bash
./scripts/make-icons.sh
```

Interface icons are a handful of [Phosphor](https://phosphoricons.com) SVGs in
`assets/icons/`; speaker drawings are in `assets/speakers/`. Both are embedded
in the binary through `src/assets.rs`. To add one, drop the SVG in and add a
line to the list there.

## The web page

`site/` is the project's web page. The app shares the illustrations in
`site/players/` with the interactive preview. Run a local HTTP server
from `site/` to test style changes, including the album picker.

`site/theme.css` and `site/theme.js` are
written from the app's own themes and are not committed:

```bash
cargo run --example site-styles
```
