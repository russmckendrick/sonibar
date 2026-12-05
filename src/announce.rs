//! Telling the user, away from the popover, what the household is doing:
//! the tray icon's tooltip, and a notification when a room moves on to
//! another track.

use std::collections::HashMap;

use crate::model::{Room, Source, SpeakerId};

/// What the tray icon shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrayStatus {
    pub playing: bool,
    pub tooltip: String,
    /// The track that is playing, cut short enough to sit beside the icon
    /// where the system has room for words there.
    pub title: Option<String>,
}

/// The longest title shown beside the icon.
const LONGEST_TITLE: usize = 32;

impl TrayStatus {
    /// Rooms are listed with whatever is playing first, so the first is the
    /// one worth naming.
    pub fn of(rooms: &[Room]) -> Self {
        let playing: Vec<&Room> = rooms
            .iter()
            .filter(|room| room.transport.is_active())
            .collect();
        let Some(first) = playing.first() else {
            return Self {
                playing: false,
                tooltip: "Sonibar".to_owned(),
                title: None,
            };
        };

        let what = first.now_playing.as_ref().map(|now| match &now.subtitle {
            Some(artist) => format!("{} · {artist}", now.title),
            None => now.title.clone(),
        });
        let mut tooltip = match what {
            Some(what) => format!("{what} — {}", first.display_name()),
            None => format!("Playing in {}", first.display_name()),
        };
        match playing.len() - 1 {
            0 => {}
            1 => tooltip.push_str(" (and 1 other room)"),
            others => tooltip.push_str(&format!(" (and {others} other rooms)")),
        }
        let title = first.now_playing.as_ref().map(|now| {
            if now.title.chars().count() <= LONGEST_TITLE {
                now.title.clone()
            } else {
                let kept: String = now.title.chars().take(LONGEST_TITLE - 1).collect();
                format!("{}…", kept.trim_end())
            }
        });
        Self {
            playing: true,
            tooltip,
            title,
        }
    }
}

/// A track a room has just moved on to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackChange {
    /// The track's title.
    pub summary: String,
    /// Its artist, where there is one, and the room.
    pub body: String,
}

/// Remembers what each room was last playing, to tell when that changes.
#[derive(Default)]
pub struct TrackWatcher {
    /// By room. `None` for a room with nothing on.
    last: HashMap<SpeakerId, Option<String>>,
}

impl TrackWatcher {
    /// Takes the household as it now is, and returns the tracks that have
    /// started since it was last given.
    ///
    /// A room seen for the first time is only remembered: what it was
    /// already playing when Sonibar found it is not news. Nor is a line-in
    /// or a television, which do not change track.
    pub fn changes(&mut self, rooms: &[Room]) -> Vec<TrackChange> {
        let mut changes = Vec::new();
        let mut seen = HashMap::with_capacity(rooms.len());

        for room in rooms {
            let track = room
                .now_playing
                .as_ref()
                .filter(|now| now.source == Source::Track);
            let signature = track
                .map(|now| format!("{}\n{}", now.title, now.subtitle.as_deref().unwrap_or("")));
            let known = self.last.get(&room.id);

            if let (Some(known), Some(now), true) = (known, track, room.transport.is_active())
                && known != &signature
            {
                changes.push(TrackChange {
                    summary: now.title.clone(),
                    body: match &now.subtitle {
                        Some(artist) => format!("{artist} · {}", room.display_name()),
                        None => room.display_name(),
                    },
                });
            }
            // A paused room keeps what it last announced, so that resuming
            // the same track says nothing and a different one does.
            let remembered = if room.transport.is_active() || known.is_none() {
                signature
            } else {
                known.cloned().flatten()
            };
            seen.insert(room.id.clone(), remembered);
        }

        self.last = seen;
        changes
    }
}

/// Shows a notification. Does not wait for it: the notification service is
/// asked from a thread of its own.
pub fn notify(change: TrackChange) {
    let shown = std::thread::Builder::new()
        .name("sonibar-notify".into())
        .spawn(move || {
            // On macOS a notification is shown as coming from an installed
            // application; without this it would be the terminal's.
            #[cfg(target_os = "macos")]
            let _ = notify_rust::set_application("app.sonibar.Sonibar");

            let result = notify_rust::Notification::new()
                .appname("Sonibar")
                .summary(&change.summary)
                .body(&change.body)
                .show();
            if let Err(error) = result {
                tracing::debug!("could not show a notification: {error}");
            }
        });
    if let Err(error) = shown {
        tracing::debug!("could not start a notification: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Member, NowPlaying, PlayMode, Transport};

    fn room(id: &str, name: &str, transport: Transport, title: Option<&str>) -> Room {
        Room {
            id: SpeakerId(id.to_owned()),
            members: vec![Member::new(id, name)],
            transport,
            now_playing: title.map(|title| NowPlaying {
                title: title.to_owned(),
                subtitle: Some("Artist".to_owned()),
                source: Source::Track,
            }),
            art_url: None,
            volume: 20,
            muted: false,
            mode: PlayMode::default(),
            progress: None,
        }
    }

    #[test]
    fn the_tooltip_names_what_is_playing_and_where() {
        assert_eq!(
            TrayStatus::of(&[room("A", "Kitchen", Transport::Paused, Some("Song"))]),
            TrayStatus {
                playing: false,
                tooltip: "Sonibar".into(),
                title: None,
            }
        );

        let rooms = [
            room("A", "Kitchen", Transport::Playing, Some("Song")),
            room("B", "Office", Transport::Playing, None),
            room("C", "Bedroom", Transport::Stopped, None),
        ];
        assert_eq!(
            TrayStatus::of(&rooms),
            TrayStatus {
                playing: true,
                tooltip: "Song · Artist — Kitchen (and 1 other room)".into(),
                title: Some("Song".into()),
            }
        );
        assert_eq!(TrayStatus::of(&rooms[1..]).tooltip, "Playing in Office");
        // With nothing to name, nothing is put beside the icon.
        assert_eq!(TrayStatus::of(&rooms[1..]).title, None);
        // A long title is cut to fit there.
        let long = "A Song Whose Title Goes On For Rather Longer Than Most";
        let title = TrayStatus::of(&[room("A", "Kitchen", Transport::Playing, Some(long))]).title;
        assert_eq!(title.as_deref(), Some("A Song Whose Title Goes On For…"));
    }

    #[test]
    fn only_a_new_track_in_a_known_room_is_news() {
        let mut watcher = TrackWatcher::default();
        let playing = |title| vec![room("A", "Kitchen", Transport::Playing, Some(title))];

        // What was already on when Sonibar started is not announced.
        assert_eq!(watcher.changes(&playing("One")), []);
        assert_eq!(watcher.changes(&playing("One")), []);
        assert_eq!(
            watcher.changes(&playing("Two")),
            [TrackChange {
                summary: "Two".into(),
                body: "Artist · Kitchen".into()
            }]
        );

        // Pausing and resuming the same track says nothing…
        let paused = vec![room("A", "Kitchen", Transport::Paused, Some("Two"))];
        assert_eq!(watcher.changes(&paused), []);
        assert_eq!(watcher.changes(&playing("Two")), []);
        // …nor does skipping while paused, until it plays.
        let skipped = vec![room("A", "Kitchen", Transport::Paused, Some("Three"))];
        assert_eq!(watcher.changes(&skipped), []);
        assert_eq!(watcher.changes(&playing("Three")).len(), 1);
    }

    #[test]
    fn a_room_starting_from_silence_is_announced_but_a_line_in_is_not() {
        let mut watcher = TrackWatcher::default();
        let idle = vec![room("A", "Kitchen", Transport::Stopped, None)];
        assert_eq!(watcher.changes(&idle), []);

        let started = vec![room("A", "Kitchen", Transport::Playing, Some("Song"))];
        assert_eq!(watcher.changes(&started).len(), 1);

        let mut line_in = started.clone();
        line_in[0].now_playing = Some(NowPlaying {
            title: "Record Player".into(),
            subtitle: None,
            source: Source::LineIn(SpeakerId("P".into())),
        });
        assert_eq!(watcher.changes(&line_in), []);
    }
}
