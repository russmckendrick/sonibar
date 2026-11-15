# Using Sonibar

Sonibar is an icon in the menu bar (macOS) or system tray (Windows, Linux).
Click it to show the popover; click away or press <kbd>Esc</kbd> to hide it.
Right-click the icon for a menu with **Quit Sonibar**.

## Rooms

The popover opens on your rooms. Each entry is one room, or one group of rooms
playing in sync.

- **Whatever is playing is listed first**, as a full card: artwork, what is
  playing, previous / play-pause / next, a volume slider and a mute button. A
  long title scrolls.
- **Idle rooms take one line**: a volume slider and a play button. Click the
  room's name to open its full controls; click it again to close them.
- Speakers bonded into a single room, such as a stereo pair or a soundbar with
  surrounds, appear as that one room.
- A room playing from a line-in shows a record, which turns while it plays.

The buttons at the top of the popover search the network for speakers again,
and open Media, Network and Settings.

## Groups

**To group rooms**, click the link button on a room. Its group editor lists
every other room: tick one to have it play in sync with this room, untick it to
send it back to playing on its own. Speakers take a second or so to agree on a
new grouping, and a spinner shows until they have.

**To see inside a group**, click its name. Beneath the group's own volume
slider it lists each speaker in the group with:

- a slider and mute button of its own, so one room can be turned down without
  touching the others;
- a button to take that speaker out of the group.

The group's slider sets every speaker in it to the same level, which is the way
to even them out. The speakers' own sliders are for setting them apart again.

## Media

Media lists what your Sonos system has saved:

- **Favourites**, including anything you have saved from a streaming service;
- **Sonos playlists**;
- **Line-in**, for each speaker that has a line-in socket.

Pick the room to play in at the top, then click an item. A single stream
replaces what the room is playing. An album or playlist is added to the room's
queue after the current track, and playback jumps to it; what was already
queued is kept.

Sonibar cannot browse a streaming service's full catalogue. That needs the
service's own sign-in, which speakers do not share. Save what you want as a
Sonos favourite in the Sonos app and it will appear here.

## Network

Network opens on a **map** of your system.

- Each room is a card, joined to your network by a solid line if it has an
  Ethernet link, or a dashed one if it is wireless.
- A room made of several speakers shows them inside its card: the left and
  right of a stereo pair side by side, likewise a pair of surrounds, with a
  soundbar above and a subwoofer beneath.
- A speaker the room is set up with but which is not answering is drawn as a
  dashed outline marked *Not on the network*.
- Rooms playing together carry a tag saying so, and pulses run along the links
  to whatever is playing.

Click a speaker to open a page of its own: how it is connected, its IP and MAC
addresses, model and serial numbers, software version, battery level for
portable speakers, and more. Click a room's name to see every speaker in that
room on one page.

**Copy as Mermaid** puts the same diagram on the clipboard as
[Mermaid](https://mermaid.js.org) text, ready to paste into Obsidian, GitHub or
anything else that draws Mermaid.

Switch to **List** for the same speakers as a plain list; click one to expand
its details in place.

The map shows what your system reports. It does not show which wireless speaker
relays through which, because speakers do not say.

## Settings

**Theme.** A neutral *System* theme follows your operating system's light or
dark mode. The other eleven come from code editors: Catppuccin (Latte, Mocha),
Dracula, Gruvbox (Dark, Light), Nord, One Dark, Rosé Pine, Solarized (Dark,
Light) and Tokyo Night. Solarized Light uses a darker text colour than the
original so that it stays readable on glass.

**Background.** How much of your desktop shows through, in any theme: *Clear*
lets its colours and shapes through a light tint, *Frosted* leaves only a hint
of its colour for steadier contrast, and *Solid* shows none of it.

**Start at login.** Opens Sonibar when you log in. It points at wherever
Sonibar is running from when you switch it on, so move the app to where you
want to keep it first. It is refreshed each time Sonibar starts, so if you do
move the app later, opening it once puts things right.

**About** has the version, and a button to quit.

### Where settings are kept

Your choices are saved to `config.toml`:

| Platform | Location |
| --- | --- |
| macOS | `~/Library/Application Support/sonibar/` |
| Windows | `%APPDATA%\sonibar\` |
| Linux | `~/.config/sonibar/` |

```toml
theme = "tokyo-night"
backdrop = "clear"
start_at_login = true
```

Start at login is a Launch Agent on macOS
(`~/Library/LaunchAgents/Sonibar.plist`), a value under the current user's
`Run` registry key on Windows, and an autostart entry on Linux
(`~/.config/autostart/`). None needs administrator rights.

## Where the popover appears

- **macOS**: directly under the menu bar icon.
- **Windows**: above the tray icon, on whichever monitor the taskbar is on.
- **Linux, X11**: at the position the tray reports for the click.
- **Linux, Wayland**: wherever the compositor puts it. Applications there are
  not told where the tray icon is and cannot position their own windows.

Many Linux compositors do not blur what is behind a window, so the popover is
drawn nearly opaque there to stay readable.
