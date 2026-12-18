<p align="center">
  <img src="assets/logo.png" width="128" height="128" alt="Sonibar logo">
</p>

<h1 align="center">Sonibar</h1>

<p align="center">
  Your Sonos speakers, one click away in the menu bar.
</p>

<p align="center">
  <img src="docs/images/sonibar-light.webp" alt="Sonibar's popover: the room list with a group opened, the network map, and the media page" width="900">
</p>

Sonibar lives in the menu bar on macOS and in the system tray on Windows and
Linux. There is no window to keep open and nothing in the Dock: click the icon,
and every room is there to play, pause, skip, turn up or group.

It talks to your speakers directly over your own network. There is no account
to sign in to, and nothing leaves your home.

> [!IMPORTANT]
> **Sonibar is an unofficial, independent project. It is not affiliated with,
> endorsed by, sponsored by, or in any way officially connected to Sonos, Inc.**
> See [Disclaimer](#disclaimer).

## What it does

- **Seven app styles.** Watch Blue Hour change colour with the track or
  follow the moving ribbons in Aurora. Choose from Classic, Afterglow,
  Tape Deck, Skin ’98 and Synthwave too.
- **Volume the way you want it.** One slider brings a whole group to the same
  level. Open the group to set each speaker on its own.
- **Grouping.** Tick the rooms that should play together; untick to send one
  back on its own.
- **Your favourites.** Start any Sonos favourite, saved playlist, radio
  station, line-in or TV input in the room you choose, or look through a music
  library shared on your network.
- **The whole track.** See how far through it is and drag to move, shuffle and
  repeat, and open the queue to reorder or clear it.
- **Scenes.** Save a grouping with its volumes, and optionally what to play, and put it back in one click.
  Pause or group the whole house just as quickly.
- **Shortcuts.** Global shortcuts for play, skip and volume that work from any
  application, and keys for everything in the popover.
- **Sound.** Bass, treble and loudness for every speaker; night sound, speech
  enhancement and sub level for home theatre; a sleep timer; and a volume
  limit per speaker.
- **Alarms.** Switch your Sonos alarms on and off, change when and where they
  go off, and add or remove them.
- **Network.** See your rooms around the hub in Orbit, find groups in
  Room index or use Channels to see which speakers share a Wi-Fi channel.
  Open a speaker for its connection and device details.
- **Twelve themes.** A neutral one that follows your system's light or dark
  mode, and eleven borrowed from popular code editors, all on a glass
  background that lets your desktop show through as much as you like.

<p align="center">
  <img src="docs/images/sonibar-dark.webp" alt="Sonibar in a dark theme: a group opened in the room list, the network map, and the settings page" width="900">
</p>

## Install

Downloads are on the [Releases page](../../releases/latest). Sonibar can also
be [built from source](docs/development/local-development.md).

### macOS

With [Homebrew](https://brew.sh):

```bash
brew install --cask russmckendrick/tap/sonibar
```

Or download `sonibar-macos-arm64.dmg`, open it, and drag Sonibar to
Applications. It needs a Mac with Apple silicon.

The first time it runs, macOS asks whether Sonibar may find devices on your
local network. Say yes: that is how it finds your speakers.

### Windows

Download `sonibar-windows-amd64.exe` and run it. Sonibar appears in the system
tray, which may be behind the **^** arrow at first.

### Linux

Download `sonibar-linux-amd64` or `sonibar-linux-arm64`, make it executable,
and run it:

```bash
chmod +x sonibar-linux-amd64
```

```bash
./sonibar-linux-amd64
```

The tray icon needs a desktop that shows them. KDE does. GNOME needs the
*AppIndicator and KStatusNotifierItem Support* extension.

## Using it

| Do this | To |
| --- | --- |
| Click the icon | Show or hide Sonibar |
| Right-click the icon | Quit |
| Click away, or press <kbd>Esc</kbd> | Hide it |
| Click a room's name | Open its full controls, or a group's speakers |
| Click the link button on a room | Choose which rooms play with it |

The four buttons at the top search for speakers again, and open **Media**,
**Network** and **Settings**.

The [usage guide](docs/guides/usage.md) covers each page in detail.

## Settings

- **App style.** Pick a thumbnail to change the player and every page,
  including the network map. Sonibar remembers your choice. Classic is
  the default.
- **Theme.** Pick the colours for Classic or tint the glass of another style.
- **Background.** *Clear* shows your desktop through a light tint, *Frosted*
  leaves a hint of it, and *Solid* shows none.
- **Start at login.** Opens Sonibar whenever you log in.

## If something is not working

**No speakers found.** Sonibar and your speakers must be on the same network.
On macOS, check that Sonibar is allowed under System Settings → Privacy &
Security → Local Network. A VPN or a guest Wi-Fi network will often hide
speakers. Then use the refresh button to search again.

**Changes made elsewhere take a while to show.** Speakers tell Sonibar about
changes as they happen, but a firewall can block those messages. Sonibar also
re-reads everything every ten seconds while it is open.

**I can't browse Spotify or Apple Music.** Sonibar shows what your Sonos system
has saved, not a streaming service's whole catalogue. Save an album, playlist
or station as a Sonos favourite in the Sonos app and it will appear under
Media.

**A speaker shows as "Not on the network".** Its room is set up to include it,
but it is not answering. It is usually switched off or unplugged.

**The text is hard to read over my wallpaper.** Switch Background to *Frosted*
or *Solid* in Settings.

**No tray icon on Linux.** See the note under [Linux](#linux).

## Privacy

Sonibar talks only to the speakers on your network, and fetches album artwork
from the addresses they supply. It has no account, no analytics, and sends
nothing about you anywhere.

## For developers

Sonibar is written in Rust with [GPUI Kit](https://gpui-kit.com) and
[`sonos-sdk`](https://crates.io/crates/sonos-sdk).

- [Building and testing](docs/development/local-development.md)
- [How it is put together](docs/development/architecture.md)
- [Releases and deployment](docs/development/deployments.md)
- [Notes for AI coding agents](AGENTS.md)

## Credits

Interface icons are from [Phosphor](https://phosphoricons.com) (MIT). The
Sonibar mark is this project's own.

The drawings of speaker models are from
[custom-brand-icons](https://github.com/elax46/custom-brand-icons) by elax46
and contributors (MIT). They are community-made illustrations, not artwork
supplied by Sonos; some include the Sonos wordmark as it appears on the
product. The product designs and that wordmark belong to Sonos, Inc.

The named themes use the colour palettes published by their authors:
[Catppuccin](https://github.com/catppuccin/catppuccin),
[Dracula](https://draculatheme.com),
[Gruvbox](https://github.com/morhetz/gruvbox),
[Nord](https://www.nordtheme.com),
[One Dark](https://github.com/atom/one-dark-syntax),
[Rosé Pine](https://rosepinetheme.com),
[Solarized](https://ethanschoonover.com/solarized/) and
[Tokyo Night](https://github.com/enkia/tokyo-night-vscode-theme).

## Disclaimer

Sonibar is an unofficial, independent, open-source project. It is **not
affiliated with, endorsed by, sponsored by, or in any way officially connected
to Sonos, Inc.** or any of its subsidiaries or affiliates.

"Sonos" and the names of Sonos products are trademarks or registered trademarks
of Sonos, Inc. They are used here only to say what this software works with.
The Sonibar name and logo are this project's own and are not Sonos marks.

Sonibar talks to speakers on your own network using the local control
interface they expose. That interface is not a documented, supported API: a
speaker software update could change or remove it, and stop Sonibar working,
at any time.

The software is provided "as is", without warranty of any kind. You use it at
your own risk.

## Licence

MIT or Apache-2.0, at your option.
