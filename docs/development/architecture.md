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
| `diagram.rs` | The network map's layout, and the same map as Mermaid text. |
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

## The glass

The popover's window is transparent, with the system's blur behind it where
there is one. Every colour is derived in `src/ui/glass.rs` from the six a theme
supplies.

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
