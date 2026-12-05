//! Plain data describing what the UI shows. Nothing here touches the network
//! or GPUI, so it can be built on the Sonos worker thread and unit tested.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::media::MediaItem;

/// A Sonos speaker's unique ID (its `RINCON_…` identifier).
///
/// Rooms are identified by the ID of the speaker coordinating them. Sonos
/// group IDs change every time speakers are grouped or ungrouped, while the
/// coordinator's ID is stable, so it makes the better key for UI state.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SpeakerId(pub String);

impl fmt::Display for SpeakerId {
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

/// Where a room's audio is coming from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// A track or stream: anything with a title of its own.
    #[default]
    Track,
    /// The line-in socket of the speaker with this ID.
    LineIn(SpeakerId),
    Tv,
    AirPlay,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NowPlaying {
    pub title: String,
    pub subtitle: Option<String>,
    pub source: Source,
}

impl NowPlaying {
    pub fn is_line_in(&self) -> bool {
        matches!(self.source, Source::LineIn(_))
    }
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

        // The URI says where the audio comes from, whatever it is called.
        let source = match uri.and_then(|uri| uri.split_once(':')) {
            Some(("x-sonos-htastream", _)) => Source::Tv,
            Some(("x-sonos-vli", _)) => Source::AirPlay,
            Some(("x-rincon-stream", rest)) => {
                // The speaker's ID, without the stream number some speakers
                // add after it ("RINCON_…:0").
                let id = rest
                    .split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
                    .next()
                    .unwrap_or(rest);
                Source::LineIn(SpeakerId(id.to_owned()))
            }
            _ => Source::Track,
        };

        // A line-in can be given a name in the Sonos app ("Turntable"), which
        // arrives as the title; other streams of this kind have none.
        if let Some(title) = clean(title) {
            return Some(Self {
                title,
                subtitle: clean(artist).or_else(|| clean(album)),
                source,
            });
        }
        let title = match source {
            Source::Tv => "TV",
            Source::LineIn(_) => GENERIC_LINE_IN,
            Source::AirPlay => "AirPlay",
            Source::Track => return None,
        };
        Some(Self {
            title: title.to_owned(),
            subtitle: None,
            source,
        })
    }

    /// Says which speaker a line-in is plugged into.
    ///
    /// An unnamed line-in takes the speaker's name ("Record Player"), which
    /// says more than "Line-In" does. One the user has named keeps its name,
    /// with the speaker's alongside.
    pub fn named_after(mut self, speaker_name: Option<&str>) -> Self {
        if let (Source::LineIn(_), Some(speaker)) = (&self.source, speaker_name) {
            if self.title == GENERIC_LINE_IN {
                self.title = speaker.to_owned();
                self.subtitle = Some("Line-in".to_owned());
            } else if self.subtitle.is_none() {
                self.subtitle = Some(format!("Line-in · {speaker}"));
            }
        }
        self
    }
}

/// What an unnamed line-in is called.
const GENERIC_LINE_IN: &str = "Line-In";

/// Whether a room goes back to the start of its queue, or of the track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    /// The next setting round the cycle the repeat button steps through.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

/// The order a room plays its queue in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayMode {
    pub shuffle: bool,
    pub repeat: Repeat,
}

impl PlayMode {
    /// Reads the name speakers use for a play mode. Anything unrecognised is
    /// taken as plain playback.
    pub fn from_upnp(name: &str) -> Self {
        let (shuffle, repeat) = match name.trim() {
            "REPEAT_ALL" => (false, Repeat::All),
            "REPEAT_ONE" => (false, Repeat::One),
            "SHUFFLE_NOREPEAT" => (true, Repeat::Off),
            // Confusingly, plain "SHUFFLE" is shuffle with repeat.
            "SHUFFLE" => (true, Repeat::All),
            "SHUFFLE_REPEAT_ONE" => (true, Repeat::One),
            _ => (false, Repeat::Off),
        };
        Self { shuffle, repeat }
    }

    pub fn as_upnp(self) -> &'static str {
        match (self.shuffle, self.repeat) {
            (false, Repeat::Off) => "NORMAL",
            (false, Repeat::All) => "REPEAT_ALL",
            (false, Repeat::One) => "REPEAT_ONE",
            (true, Repeat::Off) => "SHUFFLE_NOREPEAT",
            (true, Repeat::All) => "SHUFFLE",
            (true, Repeat::One) => "SHUFFLE_REPEAT_ONE",
        }
    }
}

/// How far through the current track a room is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Seconds played.
    pub elapsed: u32,
    /// The track's length in seconds. Zero for streams, which have no end.
    pub duration: u32,
    /// The track's place in the queue, counting from one. Zero when the room
    /// is not playing from its queue.
    pub track: u32,
}

impl Progress {
    /// Whether there is a length to show a position against.
    pub fn is_seekable(self) -> bool {
        self.duration > 0
    }
}

/// Reads a UPnP duration such as `0:03:45` as seconds. Speakers answer
/// `NOT_IMPLEMENTED` for streams, which is no duration at all.
pub fn parse_duration(text: &str) -> Option<u32> {
    let text = text.trim();
    let whole = text.split('.').next()?;
    let mut seconds = 0u32;
    let mut parts = 0;
    for part in whole.split(':') {
        seconds = seconds.checked_mul(60)?.checked_add(part.parse().ok()?)?;
        parts += 1;
    }
    (2..=3).contains(&parts).then_some(seconds)
}

/// Seconds as a UPnP duration: `0:03:45`.
pub fn upnp_duration(seconds: u32) -> String {
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// Seconds as a listener reads them: `3:45`, or `1:02:03` past the hour.
pub fn clock(seconds: u32) -> String {
    if seconds >= 3600 {
        upnp_duration(seconds)
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

/// A saved grouping: which rooms play together, how loud each is, and
/// optionally what to start playing in them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scene {
    pub name: String,
    /// The room the group is built around comes first.
    pub rooms: Vec<SceneRoom>,
    /// What the scene starts playing. Without it the rooms carry on with
    /// whatever the first of them had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plays: Option<MediaItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneRoom {
    /// The speaker's ID.
    pub id: String,
    pub volume: u8,
}

impl Scene {
    /// The scene that would put a room back as it is now.
    pub fn of(room: &Room) -> Self {
        Self {
            name: room
                .members
                .iter()
                .map(|member| member.name.as_str())
                .collect::<Vec<_>>()
                .join(" + "),
            rooms: room
                .members
                .iter()
                .map(|member| SceneRoom {
                    id: member.id.0.clone(),
                    // A room on its own keeps its volume on the room.
                    volume: if room.is_grouped() {
                        member.volume
                    } else {
                        room.volume
                    },
                })
                .collect(),
            plays: None,
        }
    }
}

/// A speaker as the listener knows it: one named room.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub id: SpeakerId,
    pub name: String,
    /// The model name as the speaker reports it, such as "Sonos Era 100".
    /// Empty when it is not known.
    pub model: String,
    /// The speaker's own volume, 0–100, as distinct from its group's.
    pub volume: u8,
    pub muted: bool,
}

impl Member {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: SpeakerId(id.into()),
            name: name.into(),
            model: String::new(),
            volume: 0,
            muted: false,
        }
    }

    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = model.into();
        self
    }

    pub fn with_volume(mut self, volume: u8, muted: bool) -> Self {
        self.volume = volume;
        self.muted = muted;
        self
    }
}

/// One independently controllable zone: a single speaker or a group of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    /// The coordinator's ID.
    pub id: SpeakerId,
    /// Coordinator first, then the other members in name order.
    pub members: Vec<Member>,
    pub transport: Transport,
    pub now_playing: Option<NowPlaying>,
    /// Where to download the current track's artwork from.
    pub art_url: Option<String>,
    /// Group volume, 0–100.
    pub volume: u8,
    pub muted: bool,
    pub mode: PlayMode,
    /// Where the current track has got to, when the speaker says.
    pub progress: Option<Progress>,
}

impl Room {
    /// "Kitchen", or "Kitchen + 2" for a group.
    pub fn display_name(&self) -> String {
        match self.members.as_slice() {
            [] => "Unknown room".to_owned(),
            [only] => only.name.clone(),
            [first, rest @ ..] => format!("{} + {}", first.name, rest.len()),
        }
    }

    /// The other speakers playing in sync with this room, if any.
    pub fn grouped_with(&self) -> Option<String> {
        match self.members.as_slice() {
            [_, rest @ ..] if !rest.is_empty() => Some(
                rest.iter()
                    .map(|member| member.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            _ => None,
        }
    }

    pub fn is_grouped(&self) -> bool {
        self.members.len() > 1
    }

    pub fn contains(&self, speaker: &SpeakerId) -> bool {
        self.members.iter().any(|member| &member.id == speaker)
    }
}

/// Puts rooms in display order: whatever is playing first, then by name.
pub fn sort_rooms(rooms: &mut [Room]) {
    rooms.sort_by_cached_key(|room| {
        (
            !room.transport.is_active(),
            room.display_name().to_lowercase(),
            room.id.clone(),
        )
    });
}

/// Resolves a track's artwork location against the speaker serving it.
///
/// Speakers usually report a path on themselves (`/getaa?…`); streaming
/// services sometimes give a complete URL instead.
pub fn art_url(speaker_ip: &str, album_art_uri: Option<&str>) -> Option<String> {
    let uri = album_art_uri.map(str::trim).filter(|uri| !uri.is_empty())?;
    if uri.starts_with("http://") || uri.starts_with("https://") {
        Some(uri.to_owned())
    } else if uri.starts_with('/') {
        Some(format!("http://{speaker_ip}:1400{uri}"))
    } else {
        None
    }
}

/// A speaker's room name, without the UUID `sonos-sdk` appends to tell apart
/// speakers that share one.
pub fn room_name(speaker_name: &str) -> &str {
    speaker_name
        .split_once(" (uuid:")
        .map_or(speaker_name, |(room, _)| room)
        .trim()
}

/// Orders a room's members for display: the coordinator, then the rest by name.
///
/// `sonos-sdk` tells speakers that share a name apart by appending the
/// speaker's UUID; that suffix is not part of the room's name, so it is
/// dropped.
pub fn members(coordinator: Member, others: impl IntoIterator<Item = Member>) -> Vec<Member> {
    fn tidy(mut member: Member) -> Member {
        member.name = room_name(&member.name).to_owned();
        member
    }

    let mut others: Vec<Member> = others.into_iter().map(tidy).collect();
    others.sort_by_key(|member| member.name.to_lowercase());

    let mut members = vec![tidy(coordinator)];
    members.extend(others);
    members
}

/// Whether a Sonos product takes a television's audio, and so has the night
/// mode and speech enhancement that go with it.
pub fn is_home_theatre(model_name: &str) -> bool {
    let model = model_name.to_lowercase();
    ["arc", "beam", "ray", "playbar", "playbase", "amp"]
        .iter()
        .any(|name| model.contains(name))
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
            id: SpeakerId("RINCON_0".into()),
            members: members
                .iter()
                .enumerate()
                .map(|(index, name)| Member::new(format!("RINCON_{index}"), *name))
                .collect(),
            transport: Transport::Stopped,
            now_playing: None,
            art_url: None,
            volume: 20,
            muted: false,
            mode: PlayMode::default(),
            progress: None,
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
                source: Source::Track,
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
    fn line_in_remembers_whose_socket_it_is() {
        let playing = NowPlaying::from_metadata(None, None, None, Some("x-rincon-stream:RINCON_P"))
            .expect("line-in is recognised");
        assert_eq!(playing.source, Source::LineIn(SpeakerId("RINCON_P".into())));
        assert!(playing.is_line_in());
        // Some speakers add a stream number after the ID.
        let numbered =
            NowPlaying::from_metadata(None, None, None, Some("x-rincon-stream:RINCON_P:0"))
                .expect("line-in is recognised");
        assert_eq!(numbered.source, playing.source);

        let named = playing.clone().named_after(Some("Record Player"));
        assert_eq!(named.title, "Record Player");
        assert_eq!(named.subtitle.as_deref(), Some("Line-in"));
        // An unknown speaker leaves the generic name in place.
        assert_eq!(playing.clone().named_after(None), playing);

        // A line-in named in the Sonos app keeps that name.
        let turntable = NowPlaying::from_metadata(
            Some("Turntable"),
            None,
            None,
            Some("x-rincon-stream:RINCON_P"),
        )
        .expect("line-in is recognised");
        assert!(turntable.is_line_in());
        let turntable = turntable.named_after(Some("Record Player"));
        assert_eq!(turntable.title, "Turntable");
        assert_eq!(
            turntable.subtitle.as_deref(),
            Some("Line-in · Record Player")
        );

        let track = NowPlaying::from_metadata(Some("Song"), None, None, None).expect("a track");
        assert_eq!(track.clone().named_after(Some("Record Player")), track);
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
    fn members_follow_the_coordinator_in_name_order() {
        let ordered = members(
            Member::new("RINCON_K", "Kitchen (uuid:RINCON_K)"),
            [
                Member::new("RINCON_O", "office"),
                Member::new("RINCON_B", "Bedroom"),
            ],
        );
        assert_eq!(
            ordered,
            [
                Member::new("RINCON_K", "Kitchen"),
                Member::new("RINCON_B", "Bedroom"),
                Member::new("RINCON_O", "office"),
            ]
        );
    }

    #[test]
    fn playing_rooms_are_listed_first() {
        let named = |name: &str, transport| {
            let mut room = room(&[name]);
            room.id = SpeakerId(name.to_owned());
            room.transport = transport;
            room
        };
        let mut rooms = vec![
            named("Bathroom", Transport::Stopped),
            named("office", Transport::Playing),
            named("Kitchen", Transport::Paused),
            named("Bedroom", Transport::Transitioning),
        ];
        sort_rooms(&mut rooms);

        let order: Vec<String> = rooms.iter().map(Room::display_name).collect();
        assert_eq!(order, ["Bedroom", "office", "Bathroom", "Kitchen"]);
    }

    #[test]
    fn membership_checks_use_speaker_ids() {
        let room = room(&["Kitchen", "Bedroom"]);
        assert!(room.is_grouped());
        assert!(room.contains(&SpeakerId("RINCON_1".into())));
        assert!(!room.contains(&SpeakerId("RINCON_9".into())));
    }

    #[test]
    fn artwork_paths_are_resolved_against_the_speaker() {
        assert_eq!(
            art_url("192.168.1.20", Some("/getaa?s=1&u=x-sonos-spotify")).as_deref(),
            Some("http://192.168.1.20:1400/getaa?s=1&u=x-sonos-spotify")
        );
        assert_eq!(
            art_url("192.168.1.20", Some("https://cdn.example/art.jpg")).as_deref(),
            Some("https://cdn.example/art.jpg")
        );
        assert_eq!(art_url("192.168.1.20", Some("  ")), None);
        assert_eq!(art_url("192.168.1.20", None), None);
    }

    #[test]
    fn network_extenders_are_not_rooms() {
        assert!(plays_audio("Sonos One"));
        assert!(plays_audio("Sonos Move"));
        assert!(!plays_audio("Sonos Boost"));
        assert!(!plays_audio("Sonos BRIDGE"));
    }

    #[test]
    fn play_modes_survive_the_trip_to_a_speaker_and_back() {
        for name in [
            "NORMAL",
            "REPEAT_ALL",
            "REPEAT_ONE",
            "SHUFFLE_NOREPEAT",
            "SHUFFLE",
            "SHUFFLE_REPEAT_ONE",
        ] {
            assert_eq!(PlayMode::from_upnp(name).as_upnp(), name);
        }
        assert_eq!(PlayMode::from_upnp("SOMETHING_NEW"), PlayMode::default());
        assert!(PlayMode::from_upnp("SHUFFLE").shuffle);
        assert_eq!(PlayMode::from_upnp("SHUFFLE").repeat, Repeat::All);
        assert_eq!(Repeat::Off.next().next().next(), Repeat::Off);
    }

    #[test]
    fn durations_are_read_and_written() {
        assert_eq!(parse_duration("0:03:45"), Some(225));
        assert_eq!(parse_duration("1:00:01.500"), Some(3601));
        assert_eq!(parse_duration("3:45"), Some(225));
        assert_eq!(parse_duration("NOT_IMPLEMENTED"), None);
        assert_eq!(parse_duration(""), None);
        assert_eq!(upnp_duration(225), "0:03:45");
        assert_eq!(clock(225), "3:45");
        assert_eq!(clock(5), "0:05");
        assert_eq!(clock(3723), "1:02:03");
    }

    #[test]
    fn a_scene_remembers_who_plays_together_and_how_loud() {
        let mut group = room(&["Kitchen", "Bedroom"]);
        group.members[0].volume = 30;
        group.members[1].volume = 12;
        let scene = Scene::of(&group);
        assert_eq!(scene.name, "Kitchen + Bedroom");
        assert_eq!(
            scene.rooms,
            [
                SceneRoom {
                    id: "RINCON_0".into(),
                    volume: 30
                },
                SceneRoom {
                    id: "RINCON_1".into(),
                    volume: 12
                },
            ]
        );
        // A room on its own has no per-speaker volume to read.
        assert_eq!(Scene::of(&room(&["Office"])).rooms[0].volume, 20);
    }

    #[test]
    fn soundbars_are_home_theatre() {
        assert!(is_home_theatre("Sonos Arc"));
        assert!(is_home_theatre("Sonos Beam"));
        assert!(!is_home_theatre("Sonos One"));
    }

    #[test]
    fn transitioning_counts_as_active() {
        assert!(Transport::Playing.is_active());
        assert!(Transport::Transitioning.is_active());
        assert!(!Transport::Paused.is_active());
        assert!(!Transport::Stopped.is_active());
    }
}
