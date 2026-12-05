# Using Sonibar

Sonibar is an icon in the menu bar (macOS) or system tray (Windows, Linux).
Click it to show the popover; click away or press <kbd>Esc</kbd> to hide it.
Right-click the icon for a menu with **Quit Sonibar**.

The icon shows whether anything is playing: its outer arcs are faint while the
house is quiet. Rest the pointer on it to see what is playing and where. On
Linux desktops that pass the wheel on to tray icons, scrolling over it turns
the [default room](#shortcuts) up and down.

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
- A room playing a television's sound shows a television, with static on its
  screen while it plays.

A full card also has:

- **The place in the track**, for anything with a length: drag it to move
  within the track. Radio, line-in and television have no length, so no line.
- **Shuffle and repeat**, either side of that line. Repeat steps from off, to
  the whole queue, to the one track.
- **Queue** and **Sound** buttons beside the volume, which open the pages
  described below.

Along the bottom are actions for the whole house: **Pause all** while anything
is playing, **Group all** to bring every room into the first one listed, and
any [scenes](#scenes) you have saved.

The buttons at the top of the popover search the network for speakers again,
and open Media, Network and Settings.

### From the keyboard

With the popover open:

| Key | Does |
| --- | --- |
| <kbd>↑</kbd> <kbd>↓</kbd> | Move between rooms; the chosen one is outlined |
| <kbd>Space</kbd> | Play or pause |
| <kbd>←</kbd> <kbd>→</kbd> | Volume down and up |
| <kbd>M</kbd> | Mute or unmute |
| <kbd>N</kbd> <kbd>P</kbd> | Next and previous track |
| <kbd>Enter</kbd> | Open or close the room's controls |
| <kbd>Esc</kbd> | Back, then close |

Until you move with the arrows, the keys act on the first room listed, which
is whatever is playing.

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

### Scenes

A scene is a grouping worth keeping: which rooms play together, and how loud
each is. With rooms grouped the way you want them, open the group editor (the
link button) and choose **Save as a scene**. It is named after its rooms and
appears below the room list; click it to put the rooms back that way. Rooms
playing with the scene's first room that the scene does not include are sent
off on their own. Forget a scene from Settings.

A scene can also start something playing. In Settings, click the note beside
the scene and pick from what you have played from Sonibar lately and your
favourites, playlists and radio stations. The scene then sets up its rooms and
volumes and starts that, in one click. Pick **Leave the music alone** to go
back to a scene that only groups. Saving the same rooms again, at new volumes,
keeps what the scene plays.

## Queue

The queue button on a room's card lists what the room has lined up. Click a
track to play it. Each track has arrows to move it up or down and a cross to
remove it, and the bin at the top empties the queue. The track that is playing
is marked.

The playlist button at the top keeps the queue as a Sonos playlist. It is
named after the room unless you type something else; press Enter or **Save**.
The playlist then appears under Media, and in the Sonos app. Saving always
makes a new playlist, and never writes over one.

Queues longer than 500 tracks are shown cut short.

## Sound

The sound button on a room's card opens that speaker's settings. For a group,
pick which speaker at the top: each has a sound of its own.

- **Tone**: bass, treble and loudness.
- **Home theatre**, on soundbars and the Amp: night sound and speech
  enhancement, and the sub's level where the room has one.
- **Crossfade** and a **sleep timer**, which belong to whatever the speaker is
  playing with, so they are shared by a group.
- **Volume limit**: the loudest Sonibar will set this speaker. A group's slider
  stops at its most limited speaker. The limit holds Sonibar's own sliders,
  keys and shortcuts; the Sonos app and the speaker's buttons are not held
  to it.

## Media

Media lists what your Sonos system has saved, and what it can play from:

- **Recently played**: the last few things started from Sonibar;
- **Favourites**, including anything you have saved from a streaming service;
- **Sonos playlists**;
- **Radio**, for stations saved under My Radio Stations;
- **Music library**, if one is shared with your system: its artists, albums,
  genres, tracks and imported playlists. Click through to look inside; the
  play button on an album or artist plays all of it;
- **Line-in**, for each speaker that has a line-in socket;
- **Television**, for each soundbar. This switches that speaker to its TV
  input, whichever room is picked above.

Type in the **Filter** box to narrow the lists down.

Pick the room to play in at the top, then click an item. A single stream
replaces what the room is playing. An album or playlist is added to the room's
queue after the current track, and playback jumps to it; what was already
queued is kept.

The pin beside an item keeps it below the room list, next to Pause all and
your scenes, marked with a play arrow. Clicking it there plays it in the room
your shortcuts control: the one chosen in Settings, or else the first room
listed. Click the pin again to take it down.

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

## Alarms

Settings opens with **Alarms**: the alarms your system has, each with its
time, days, room and a switch to turn it on or off.

Click an alarm to change it: step the hour, the minute and the volume, pick
the days it goes off on and the room it plays in, then **Save**. **Remove**
deletes it from your system. **Add an alarm** starts a new one for seven in
the morning, every day, in the first room.

What an alarm plays is still chosen in the Sonos app. An alarm added here
plays the Sonos chime, and one changed here keeps what it played.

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

**Track notifications.** Shows a notification when a room moves on to another
track. Off unless you switch it on. What was already playing when Sonibar
started is not announced, and nor are line-in or television.

**Track in the menu bar.** On macOS, shows the title of what is playing beside
the menu bar icon. Off unless you switch it on. Windows and Linux trays have
no room for words, so the setting is not offered there; the icon's tooltip
says what is playing on every system.

### Shortcuts

**Global shortcuts** work whatever application is in front. Off unless you
switch them on. They act on the room chosen under **They control**: a
particular room, or whatever is playing.

| Shortcut | Does |
| --- | --- |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>Space</kbd> | Play or pause |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>→</kbd> | Next track |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>←</kbd> | Previous track |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>↑</kbd> | Volume up |
| <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>↓</kbd> | Volume down |

To change one, click it and press the new keys: a key with Control, Alt or
Command held, or a function key on its own. Escape keeps the old shortcut and
Backspace leaves the action with none. Keys that another action already had
are taken from it. While you are choosing, none of the shortcuts is active, so
pressing an existing one does nothing to the music.

They can also be edited under `[hotkeys]` in `config.toml` (below), with
Sonibar quit. Each is modifiers and a key joined by `+`: `ctrl`, `alt`,
`shift` and `cmd` (or `super`), then a key such as `Space`, `ArrowUp`, `KeyN`
or `F9`. Leave one empty to do without it. A media key such as
`MediaPlayPause` can only be set there, and only works where the system lets
an application claim it. A shortcut Sonibar cannot make sense of is shown in
red.

On Linux, global shortcuts need X11; under Wayland the compositor does not let
applications register them.

**About** has the version, a button to check for a newer one, and a button to
quit. The check asks GitHub for the latest release, and only when you click.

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
notifications = false
default_room = "RINCON_347E5C0CF1E201400"

[hotkeys]
enabled = true
play_pause = "ctrl+alt+Space"
next = "ctrl+alt+ArrowRight"
previous = "ctrl+alt+ArrowLeft"
volume_up = "ctrl+alt+ArrowUp"
volume_down = "ctrl+alt+ArrowDown"

[volume_limits]
RINCON_347E5C0CF1E201400 = 60

[[scenes]]
name = "Kitchen + Dining Room"

[[scenes.rooms]]
id = "RINCON_347E5C0CF1E201400"
volume = 25

[[scenes.rooms]]
id = "RINCON_949F3E1A2B3C01400"
volume = 18
```

Rooms are written as speaker IDs, so the default room, volume limits and
scenes are easier to set from the popover than by hand. What was recently
played is kept beside the settings, in `recents.toml`.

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
