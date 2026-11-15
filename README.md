<p align="center">
  <img src="assets/logo.png" width="128" height="128" alt="Sonibar logo">
</p>

# Sonibar

Controls for your Sonos speakers in the menu bar (macOS) or system tray
(Windows, Linux). There is no main window and no Dock or taskbar entry: click
the icon and a glass popover lists every room with play/pause, skip, volume,
mute and grouping, in a choice of colour themes.

Written in Rust with [GPUI Kit](https://gpui-kit.com). Speakers are found and
controlled over the local network with [`sonos-sdk`](https://crates.io/crates/sonos-sdk);
no account or cloud API is involved.

> [!IMPORTANT]
> **Sonibar is an unofficial, independent project. It is not affiliated with,
> endorsed by, sponsored by, or in any way officially connected to Sonos, Inc.**
> See [Disclaimer](#disclaimer).

## Using it

| Action | Result |
| --- | --- |
| Left-click the icon | Show or hide the popover |
| Right-click the icon | Menu with **Quit Sonibar** |
| Click outside the popover, or press <kbd>Esc</kbd> | Hide the popover |
| Link button on a room | Choose which rooms play together with it |
| An idle room's name | Open its full controls (skip, mute) |
| A group's name | Show the speakers in it, each with its own volume |
| Refresh button in the popover header | Search the network for speakers again |
| Playlist button in the popover header | Media: favourites, playlists and line-in sources |
| Wi-Fi button in the popover header | Network: every speaker and how it is connected |
| Gear button in the popover header | Settings: theme, background, quit |

Each entry is one room, or one group of rooms playing in sync. Whatever is
playing is listed first as a full card with its artwork; idle rooms take a
single row with a volume slider and a play button. The volume slider and mute
button act on the whole group. Speakers bonded into a single room (a stereo pair, a
soundbar with surrounds) appear as that one room.

### Inside a group

Click a group's name to open it up. Beneath the group's own volume slider it
lists each speaker in the group with a slider and mute button of its own, so
one room can be turned down without touching the others, and a button to take
that speaker out of the group. The group's slider sets every speaker in it to
the same level, which is the way to even them out; the speakers' own sliders
are for setting them apart again. Click the name again to close it.

### Grouping rooms

Click the link button on a room's card to open its group editor, which lists
every other room. Tick a room to have it play in sync with this one; untick it
to send it back to playing on its own. Speakers take a second or so to agree on
a new grouping, and the room shows a spinner until they have.

### Media

The Media page lists what your Sonos system has saved: **favourites**, **Sonos
playlists**, and the **line-in** socket of any speaker that has one. Pick the
room to play in at the top, then click an item. A single stream replaces what
the room is playing; an album or playlist is added to the room's queue after
the current track, and playback jumps to it.

Sonibar cannot browse a streaming service's full catalogue. That needs the
service's own API and your sign-in to it, which speakers do not share. Anything
you save from a service as a Sonos favourite does appear.

A room playing from a line-in shows a record, which turns while it plays.

### Network

The Network page opens on a **map** of the household. Each room is a card,
joined to your network by a solid line if it has an Ethernet link or a dashed
one if it is wireless. A room made of several speakers shows them inside its
card: the left and right of a stereo pair side by side, likewise a pair of
surrounds, with a soundbar above and a subwoofer beneath. A speaker the room is
set up with but which is not answering (switched off, say) is drawn as a dashed
outline marked *Not on the network*. Rooms playing together carry a tag saying
so, and pulses run along the links to whatever is playing.
Click a speaker to open a page of its own, with everything it reports grouped
under Network, Speaker, Software and Features. Click a room's name to see every
speaker in that room on one page. Back returns to the map. **Copy as Mermaid** puts the
same diagram on the clipboard as [Mermaid](https://mermaid.js.org) text, ready
to paste into Obsidian, GitHub or any other Mermaid renderer.

The map shows what the household reports. It does not show which wireless
speaker relays through which, because speakers do not say.

Switch to **List** for the same speakers as a list, including ones bonded into another
speaker's room (stereo pairs, surrounds, subs) and network extenders: model, IP
address, software version, whether it has an Ethernet link, and the radio band
and channel it is on. Click a speaker for the rest: its role in a stereo pair
or home theatre, battery level, MAC address, serial number, Sonos version,
hardware revision and whether AirPlay and its microphone are on. The refresh
button searches the network for speakers again.

### Themes

Settings offers a neutral **System** theme, which follows the operating
system's light or dark mode, and eleven themes borrowed from code editors:
Catppuccin (Latte, Mocha), Dracula, Gruvbox (Dark, Light), Nord, One Dark,
Rosé Pine, Solarized (Dark, Light) and Tokyo Night.

**Background** sets how much of the desktop shows through, in any theme:
*Clear* lets its colours and shapes through a light tint, *Frosted* leaves only
a hint of its colour for steadier contrast, and *Solid* shows none of it.

Your choices are saved to `config.toml` in the platform's configuration
directory (`~/Library/Application Support/sonibar/` on macOS,
`%APPDATA%\sonibar\` on Windows, `~/.config/sonibar/` on Linux):

```toml
theme = "tokyo-night"
backdrop = "clear"
start_at_login = true
```

**Start at login** opens Sonibar when you log in. It registers a Launch Agent
on macOS (`~/Library/LaunchAgents/Sonibar.plist`), a value under the current
user's `Run` registry key on Windows, and an autostart entry on Linux
(`~/.config/autostart/`); none needs administrator rights. It points at
wherever Sonibar is running from when you switch it on, and is refreshed each
time Sonibar starts, so move the app first and then launch it once.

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
built it. To wrap it in a disk image:

```bash
./scripts/package-macos.sh target/release/Sonibar.app Sonibar.dmg
```

Distributing it to others needs a Developer ID signature and notarisation,
which both scripts do when given the credentials; the release pipeline uses
them that way. See [docs/development/deployments.md](docs/development/deployments.md).

### Linux

Install the libraries GPUI needs (Vulkan, Wayland/X11, fontconfig, xkbcommon);
on Debian/Ubuntu:

```bash
sudo apt install libvulkan1 libwayland-dev libxkbcommon-x11-dev libfontconfig-dev libxcb1-dev libx11-xcb-dev
```

The tray icon uses the StatusNotifierItem protocol. KDE supports it natively;
GNOME needs the *AppIndicator and KStatusNotifierItem Support* extension.

## Platform notes

- **macOS** — the popover opens directly under the menu bar icon, over a blur
  of whatever is behind it.
- **Windows** — the popover opens above the tray icon, on whichever monitor the
  taskbar is on.
- **Linux, X11** — the popover opens at the click position reported by the tray.
- **Linux, Wayland** — applications are not told where the tray icon is and
  cannot position their own windows, so the compositor decides where the
  popover appears.
- **Linux generally** — many compositors do not blur behind windows, so the
  popover is drawn nearly opaque there to stay readable.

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
| `ui/` | The popover's views (rooms, settings), and the glass styling they are built from. |
| `theme.rs` | The colour themes: six colours each, from which everything else is derived. |
| `settings.rs` | The user's choices and the file they are saved in. |
| `assets.rs` | The embedded icons. |
| `household.rs` | UI-side state, updated optimistically and corrected by the worker. |
| `sonos.rs` | A worker thread owning all blocking network calls to the speakers. |
| `media.rs` | Favourites, playlists and line-in sources, read from a speaker's listing. |
| `network.rs` | Each speaker's network details, read from the household topology. |
| `diagram.rs` | The network map's layout, and the same map as Mermaid text. |
| `xml.rs` | The little XML reading the two modules above need. |
| `http.rs` | Plain HTTP for artwork, and for the UPnP calls `sonos-sdk` does not expose. |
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

To review the UI without clicking through it, render the popover in every
theme, and its other pages, to PNG files:

```bash
SONIBAR_SNAPSHOT_DIR=/tmp/sonibar-shots cargo test --features test-support --test snapshots
```

The logo lives in `assets/logo.svg` (app icon) and `assets/icons/sonibar.svg`
(the single-colour mark used in the popover; the tray icon draws the same shape
in code). After changing the logo, regenerate the raster icons on macOS with:

```bash
./scripts/make-icons.sh
```

## Credits

Interface icons are from [Phosphor](https://phosphoricons.com) (MIT; see
`assets/icons/LICENSE-PHOSPHOR`). The Sonibar mark is this project's own.

The drawings of speaker models are from
[custom-brand-icons](https://github.com/elax46/custom-brand-icons) by elax46
and contributors (MIT; see `assets/speakers/LICENSE-CUSTOM-BRAND-ICONS`). They
are community-made illustrations, not artwork supplied by Sonos; some include
the Sonos wordmark as it appears on the product. The product designs and that
wordmark belong to Sonos, Inc.

The named themes use the colour palettes published by their authors:
[Catppuccin](https://github.com/catppuccin/catppuccin),
[Dracula](https://draculatheme.com),
[Gruvbox](https://github.com/morhetz/gruvbox),
[Nord](https://www.nordtheme.com),
[One Dark](https://github.com/atom/one-dark-syntax),
[Rosé Pine](https://rosepinetheme.com),
[Solarized](https://ethanschoonover.com/solarized/) and
[Tokyo Night](https://github.com/enkia/tokyo-night-vscode-theme). Solarized
Light uses a darker text colour than the original so that it stays readable on
translucent panels.

## Disclaimer

Sonibar is an unofficial, independent, open-source project. It is **not
affiliated with, endorsed by, sponsored by, or in any way officially connected
to Sonos, Inc.** or any of its subsidiaries or affiliates.

"Sonos" and the names of Sonos products are trademarks or registered trademarks
of Sonos, Inc. They are used here only to say what this software works with.
The Sonibar name and logo are this project's own and are not Sonos marks.

Sonibar talks to speakers on your own network using the local UPnP control
interface they expose. That interface is not a documented, supported API: a
speaker firmware update could change or remove it, and stop Sonibar working,
at any time. Sonibar does not use Sonos's cloud services and does not collect
or send any data off your network.

The software is provided "as is", without warranty of any kind. You use it at
your own risk.

## Licence

MIT or Apache-2.0, at your option.
