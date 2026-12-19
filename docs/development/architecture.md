# Architecture

```text
tray icon ──click──▶ Shell ──opens──▶ PopoverView ──observes──▶ Household
                                           │                        ▲
                                        commands                 updates
                                           ▼                        │
                                      Sonos worker thread ◀──UPnP events── speakers
```

Sonibar is one Rust program: a tray icon, a popover window drawn with
[GPUI Kit](https://gpui-kit.com), and a worker thread that talks to the
speakers through [`sonos-sdk`](https://crates.io/crates/sonos-sdk).

## The worker and the UI

`sonos-sdk` is synchronous: discovery and every command block on the network.
All of it runs on one worker thread (`src/sonos.rs`). The UI sends it
`Command`s and receives `Update`s over channels, and never waits on a speaker.

`Household` (`src/household.rs`) is the UI's copy of the state. When the user
does something, it changes straight away, so the popover responds before the
speaker has confirmed; the worker's next update replaces the guess with what
actually happened.

Speakers push changes over UPnP event subscriptions. While the popover is
open, values are also re-read every ten seconds, in case those events cannot
reach this machine. A burst of queued commands is collapsed before it is acted
on: dragging a volume slider queues a command per step, and only the last one
for each room is sent.

A few things `sonos-sdk` does not expose are done over plain HTTP
(`src/http.rs`): album artwork, listings (favourites, playlists, the music
library, a room's queue), the raw topology, which is where bonded speakers and
network details come from, and a handful of UPnP actions with no SDK call:
home theatre settings, reordering a queue, and alarms.

Speakers do not announce everything. A room's play mode and its place in the
current track have to be asked for, so the worker keeps the last answer and
asks again when a refresh is due, when a command could have changed them, and,
for the place in the track, whenever the room is playing. The UI counts the
seconds forward itself between answers.

## Outside the popover

`Shell` keeps going while the popover is closed. It observes `Household` to
keep the tray icon's state and tooltip current and to raise a notification
when a room changes track, and it owns the global shortcuts, which act on the
default room. None of this exists in UI tests, which build a `PopoverView`
on a fixture household and never start a `Shell`.

## Volume in a group

Sonos's own group volume shifts every speaker by the same amount and keeps the
differences between them. Sonibar's group slider instead sets each speaker in
the group to the same level; the per-speaker sliders set them apart again.

## Modules

| Module | Responsibility |
| --- | --- |
| `tray/` | The tray icon: `tray-icon` on macOS and Windows, `ksni` on Linux. The icon itself is drawn in code. |
| `shell.rs` | Opens and closes the popover window in response to tray events, and runs what goes on while it is closed. |
| `hotkeys.rs` | Global keyboard shortcuts, registered with the system. |
| `announce.rs` | The tray icon's status, and notifications when a room changes track. |
| `placement.rs` | Decides where the popover goes on screen. |
| `ui/` | The popover's pages (rooms, queue, sound, media and the music library, alarms, network map, speaker, settings) and the glass styling they are built from. |
| `ui/player.rs` | The seven app styles' players, including Modern's backdrop and moving accent wash, the shared page header, style previews, playback animations and volume dial. |
| `ui/afterglow.rs` | The animated flock, reflections, sky and playback glow. |
| `ui/map.rs` | Orbit's paged radial layout, animated links, room selection and Room index. |
| `ui/network.rs` | Network navigation, channel filters, expandable device list and speaker details. |
| `theme.rs` | The colour themes: six colours each, from which everything else is derived. |
| `settings.rs` | The user's choices and the file they are saved in. |
| `autostart.rs` | Starting at login, per platform. |
| `assets.rs` | The embedded icons. |
| `household.rs` | UI-side state, updated optimistically and corrected by the worker. |
| `sonos.rs` | The worker thread owning all blocking network calls to the speakers. |
| `media.rs` | Favourites, playlists, radio stations, the music library and line-in sources, read from a speaker's listing. |
| `queue.rs` | A room's queue, read from the same kind of listing. |
| `sound.rs` | A speaker's tone and home theatre settings, crossfade and sleep timer. |
| `alarms.rs` | The household's alarms: reading, changing, adding and removing them. |
| `recents.rs` | What was played from Sonibar lately, and the file it is kept in. |
| `update.rs` | Asking GitHub for the latest release, when the user asks. |
| `network.rs` | Each speaker's network details, read from the household topology. |
| `diagram.rs` | The room inventory, ordered bonded speakers and Mermaid export. |
| `xml.rs` | The little XML reading the modules above need. |
| `http.rs` | Plain HTTP for artwork and the UPnP calls `sonos-sdk` does not expose. |
| `model.rs` | Plain data shared by the above. |
| `lib.rs` / `main.rs` | Start-up. The binary is a thin wrapper so tests can use the library. |

## The tray

GPUI has no tray API, so each platform uses what is native to it:
`NSStatusItem` on macOS and the notification area on Windows, both through
`tray-icon`, and the StatusNotifierItem D-Bus protocol on Linux through `ksni`.
`tray-icon`'s Linux backend would need a GTK main loop, which GPUI does not
run.

## Network views

Opening Network from Rooms selects Orbit. Returning from a speaker keeps
the current view. Orbit follows the selected speaker ID across topology
updates and shows eight nodes per page. Room index reads the live playback
groups separately from the bonds in the topology. Channels uses
`NetworkNode::channel` to put each device in exactly one bucket. Missing
devices take precedence over Ethernet, which takes precedence over radio
data. A band and channel number together identify a radio channel.

The website demo derives the same views from its sample devices and
playback groups in `site/app.js`.

## The glass

The popover's window is transparent, with the system's blur behind it where
there is one. Every colour is derived in `src/ui/glass.rs` from the six a theme
supplies.

The `layout` preference in `settings.rs` defaults to Modern. Every layout
uses the keyboard cursor (a coordinator ID) as the selected room, shown on
its player above a row for each other room. They share the transport
commands, grouping editor and slider states. The dial uses the same volume
limits as the sliders. Seeking sends a command only on release. Older
settings containing `classic` load as Modern, and `club-mix` or `vinyl` as
Afterglow; either way they keep their other preferences.

Modern is the one layout drawn wholly in the theme's palette: `Glass::styled`
returns the theme's own glass for it rather than blending it with a fixed
style palette.

The style palettes live in `theme.rs`. `Glass::of` combines the app style,
theme and backdrop for all pages. `Glass::display` resolves an opaque
display. The player shares its top edge with the toolbar. Other pages
reuse the style's navigation, control shapes and colours. The illustrations live
in `site/players/`. The binary
embeds those files and decodes each once in `assets.rs`. The interactive
site uses them directly, with its preview styling in `site/players.css`.
The cassette hubs, perspective grid and meters animate during playback.
Afterglow paints its moving sky and reflections on a single canvas above
the cached sunset, including when idle. Aurora draws moving light above its
abstract waves. Blue Hour uses the room's playback position to blend two
colour variants of the same curves. The snapshot tests advance GPUI's
clock past the page entrance and check the idle sky and each playing style
for motion.

Two things there are easy to get wrong:

- GPUI Kit's `Root`, which every window's content is wrapped in, fills the
  window with the component theme's opaque background. Under a translucent view
  that fill is all that shows through. `ui::open_window` clears it.
- On clear glass, text is read against the tint mixed with the desktop, not
  against the theme's own background. Each weight of text is strengthened only
  as far as it takes to reach a minimum contrast, and a test checks every theme
  on every background level.

## What Sonibar relies on

The local control interface speakers expose is not a documented, supported
API. A speaker software update could change it.
