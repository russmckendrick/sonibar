//! Plain data describing what the UI shows. Nothing here touches the network
//! or GPUI, so it can be built on the Sonos worker thread and unit tested.

use std::fmt;

/// Identifies a room by the ID of the speaker coordinating it.
///
/// Sonos group IDs change every time speakers are grouped or ungrouped, while
/// the coordinator's ID is stable, so it makes the better key for UI state.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RoomId(pub String);

impl fmt::Display for RoomId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Transport {
    Playing,
    Paused,
    #[default]
    Stopped,
    /// The speaker is buffering or switching tracks.
    Transitioning,
}

impl Transport {
    /// Whether the transport button should offer "pause" rather than "play".
    pub fn is_active(self) -> bool {
        matches!(self, Self::Playing | Self::Transitioning)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NowPlaying {
    pub title: String,
    pub subtitle: Option<String>,
}

impl NowPlaying {
    /// Builds the two lines shown under a room name.
    ///
    /// Streams such as TV audio and line-in carry no track metadata, so those
    /// are named after their source, which is recognisable from the URI scheme.
    pub fn from_metadata(
        title: Option<&str>,
        artist: Option<&str>,
        album: Option<&str>,
        uri: Option<&str>,
    ) -> Option<Self> {
        let clean = |value: Option<&str>| {
            value
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };

        if let Some(title) = clean(title) {
            return Some(Self {
                title,
                subtitle: clean(artist).or_else(|| clean(album)),
            });
        }

        let source = match uri?.split_once(':')?.0 {
            "x-sonos-htastream" => "TV",
            "x-rincon-stream" => "Line-In",
            "x-sonos-vli" => "AirPlay",
            _ => return None,
        };
        Some(Self {
            title: source.to_owned(),
            subtitle: None,
        })
    }
}

/// One independently controllable zone: a single speaker or a group of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    pub id: RoomId,
    /// Coordinator first, then the other members in name order.
    pub members: Vec<String>,
    pub transport: Transport,
    pub now_playing: Option<NowPlaying>,
    /// Group volume, 0–100.
    pub volume: u8,
    pub muted: bool,
}

impl Room {
    /// "Kitchen", or "Kitchen + 2" for a group.
    pub fn display_name(&self) -> String {
        match self.members.as_slice() {
            [] => "Unknown room".to_owned(),
            [only] => only.clone(),
            [first, rest @ ..] => format!("{first} + {}", rest.len()),
        }
    }

    /// The other speakers playing in sync with this room, if any.
    pub fn grouped_with(&self) -> Option<String> {
        match self.members.as_slice() {
            [_, rest @ ..] if !rest.is_empty() => Some(rest.join(", ")),
            _ => None,
        }
    }
}

/// Turns a coordinator and the rest of its group into the names to display.
///
/// Speakers bonded into one room (a stereo pair, or a soundbar with its
/// surrounds and sub) all report that room's name, and `sonos-sdk` tells them
/// apart by appending the speaker's UUID. To the listener that is one room, so
/// the suffix is dropped and repeats are removed. The coordinator stays first
/// and the others follow in name order.
pub fn member_names(coordinator: &str, others: impl IntoIterator<Item = String>) -> Vec<String> {
    fn room_name(name: &str) -> &str {
        name.split_once(" (uuid:")
            .map_or(name, |(room, _)| room)
            .trim()
    }

    let mut names = vec![room_name(coordinator).to_owned()];
    let mut others: Vec<String> = others
        .into_iter()
        .map(|name| room_name(&name).to_owned())
        .collect();
    others.sort_by_key(|name| name.to_lowercase());
    for name in others {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Whether a Sonos product is a speaker, as opposed to network equipment.
///
/// The Boost and Bridge only extend the Sonos network. They appear in the
/// topology like any other device but have nothing to play or turn up.
pub fn plays_audio(model_name: &str) -> bool {
    let model = model_name.to_lowercase();
    !(model.contains("boost") || model.contains("bridge"))
}

/// Where the connection to the Sonos household stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Connection {
    /// Discovery is running.
    #[default]
    Searching,
    Connected,
    /// Discovery failed or found nothing; the message is shown to the user.
    Unavailable(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(members: &[&str]) -> Room {
        Room {
            id: RoomId("RINCON_1".into()),
            members: members.iter().map(|name| name.to_string()).collect(),
            transport: Transport::Stopped,
            now_playing: None,
            volume: 20,
            muted: false,
        }
    }

    #[test]
    fn single_speaker_uses_its_own_name() {
        let room = room(&["Kitchen"]);
        assert_eq!(room.display_name(), "Kitchen");
        assert_eq!(room.grouped_with(), None);
    }

    #[test]
    fn group_counts_the_other_members() {
        let room = room(&["Kitchen", "Bedroom", "Office"]);
        assert_eq!(room.display_name(), "Kitchen + 2");
        assert_eq!(room.grouped_with().as_deref(), Some("Bedroom, Office"));
    }

    #[test]
    fn track_metadata_prefers_artist_over_album() {
        let playing =
            NowPlaying::from_metadata(Some(" Song "), Some("Artist"), Some("Album"), None);
        assert_eq!(
            playing,
            Some(NowPlaying {
                title: "Song".into(),
                subtitle: Some("Artist".into()),
            })
        );

        let playing = NowPlaying::from_metadata(Some("Song"), Some("  "), Some("Album"), None);
        assert_eq!(
            playing.and_then(|playing| playing.subtitle).as_deref(),
            Some("Album")
        );
    }

    #[test]
    fn untitled_streams_are_named_after_their_source() {
        let tv =
            NowPlaying::from_metadata(None, None, None, Some("x-sonos-htastream:RINCON_1:spdif"));
        assert_eq!(tv.map(|playing| playing.title).as_deref(), Some("TV"));

        let line_in =
            NowPlaying::from_metadata(Some(""), None, None, Some("x-rincon-stream:RINCON_1"));
        assert_eq!(
            line_in.map(|playing| playing.title).as_deref(),
            Some("Line-In")
        );
    }

    #[test]
    fn nothing_playing_without_title_or_known_source() {
        assert_eq!(NowPlaying::from_metadata(None, None, None, None), None);
        assert_eq!(
            NowPlaying::from_metadata(
                None,
                Some("Artist"),
                None,
                Some("x-rincon-queue:RINCON_1#0")
            ),
            None
        );
    }

    #[test]
    fn bonded_speakers_count_as_one_room() {
        let names = member_names(
            "Living Room",
            [
                "Living Room (uuid:RINCON_F0F6C1C15C6A01400)".to_owned(),
                "Living Room (uuid:RINCON_F0F6C1C15CB001400)".to_owned(),
            ],
        );
        assert_eq!(names, ["Living Room"]);
    }

    #[test]
    fn grouped_rooms_follow_the_coordinator_in_name_order() {
        let names = member_names(
            "Kitchen (uuid:RINCON_1)",
            [
                "office".to_owned(),
                "Kitchen".to_owned(),
                "Bedroom".to_owned(),
            ],
        );
        assert_eq!(names, ["Kitchen", "Bedroom", "office"]);
    }

    #[test]
    fn network_extenders_are_not_rooms() {
        assert!(plays_audio("Sonos One"));
        assert!(plays_audio("Sonos Move"));
        assert!(!plays_audio("Sonos Boost"));
        assert!(!plays_audio("Sonos BRIDGE"));
    }

    #[test]
    fn transitioning_counts_as_active() {
        assert!(Transport::Playing.is_active());
        assert!(Transport::Transitioning.is_active());
        assert!(!Transport::Paused.is_active());
        assert!(!Transport::Stopped.is_active());
    }
}
