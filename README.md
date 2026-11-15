# Sonibar

Sonos controls in your menu bar (macOS) or system tray (Windows, Linux). There
is no main window and no Dock or taskbar entry: click the icon and a popover
lists every room with play/pause, skip, volume and mute.

Written in Rust with [GPUI Kit](https://gpui-kit.com). Speakers are found and
controlled over the local network with [`sonos-sdk`](https://crates.io/crates/sonos-sdk);
no Sonos account or cloud API is involved.

## Using it

| Action | Result |
| --- | --- |
| Left-click the icon | Show or hide the popover |
| Right-click the icon | Menu with **Quit Sonibar** |
| Click outside the popover, or press <kbd>Esc</kbd> | Hide the popover |
| Refresh button in the popover header | Search the network for speakers again |

Each card is one room, or one group of rooms playing in sync. The volume slider
and mute button act on the whole group. Speakers bonded into a single room (a
stereo pair, a soundbar with surrounds) appear as that one room.

## Building

Requires Rust 1.98 or newer.

```bash
cargo run --release
```

### macOS

To get a proper app bundle (no Dock icon from the first frame, and the
local-network permission prompt macOS requires):

```bash
./scripts/bundle-macos.sh
```

This writes `target/release/Sonibar.app`, ad-hoc signed for use on the Mac that
built it. Distributing it to others needs a Developer ID signature and
notarisation.

### Linux

Install the libraries GPUI needs (Vulkan, Wayland/X11, fontconfig, xkbcommon);
on Debian/Ubuntu:

```bash
sudo apt install libvulkan1 libwayland-dev libxkbcommon-x11-dev libfontconfig-dev libxcb1-dev libx11-xcb-dev
```

The tray icon uses the StatusNotifierItem protocol. KDE supports it natively;
GNOME needs the *AppIndicator and KStatusNotifierItem Support* extension.

## Platform notes

- **macOS** — the popover opens directly under the menu bar icon.
- **Windows** — the popover opens above the tray icon, on whichever monitor the
  taskbar is on.
- **Linux, X11** — the popover opens at the click position reported by the tray.
- **Linux, Wayland** — applications are not told where the tray icon is and
  cannot position their own windows, so the compositor decides where the
  popover appears.

## How it works

```text
tray icon ──click──▶ Shell ──opens──▶ PopoverView ──observes──▶ Household
                                           │                        ▲
                                        commands                 updates
                                           ▼                        │
                                      Sonos worker thread ◀──UPnP events── speakers
```

| Module | Responsibility |
| --- | --- |
| `tray/` | The tray icon: `tray-icon` on macOS/Windows, `ksni` on Linux. The icon itself is drawn in code. |
| `shell.rs` | Opens and closes the popover window in response to tray events. |
| `placement.rs` | Decides where the popover goes on screen. |
| `ui.rs` | The popover's view. |
| `household.rs` | UI-side state, updated optimistically and corrected by the worker. |
| `sonos.rs` | A worker thread owning all blocking network calls to the speakers. |
| `model.rs` | Plain data shared by the above. |
| `lib.rs` / `main.rs` | Application start-up; the binary is a thin wrapper so tests can use the library. |

`sonos-sdk` is synchronous, so every network call happens on the worker thread
and the UI thread never waits on a speaker. Speakers push changes over UPnP
event subscriptions; while the popover is open, values are also re-read every
ten seconds in case those events cannot reach this machine (a firewall blocking
inbound connections, for example).

## Development

```bash
cargo test                     # unit tests and headless UI tests
cargo clippy --all-targets
SONIBAR_SHOW=1 cargo run       # open the popover on launch
RUST_LOG=sonibar=debug cargo run
```

To review the UI without clicking through it, render every popover state to
PNG files in light and dark themes:

```bash
SONIBAR_SNAPSHOT_DIR=/tmp/sonibar-shots cargo test --features test-support --test snapshots
```

## Licence

MIT or Apache-2.0, at your option.
