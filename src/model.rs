//! Plain data describing what the UI shows. Nothing here touches the network
//! or GPUI, so it can be built on the Sonos worker thread and unit tested.

use std::fmt;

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

/// A speaker as the listener knows it: one named room.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub id: SpeakerId,
    pub name: String,
}

impl Member {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: SpeakerId(id.into()),
            name: name.into(),
        }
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

/// Finds the speakers a household hides from its room list, given the
/// response to a `GetZoneGroupState` request.
///
/// The second speaker of a stereo pair, and the surrounds and sub bonded to a
/// soundbar, are part of another speaker's room. Sonos marks them
/// `Invisible="1"` in the topology. They must not be offered for grouping:
/// they follow the speaker they are bonded to.
pub fn hidden_speakers(zone_group_state: &str) -> Vec<SpeakerId> {
    // The topology is an XML document escaped inside the SOAP response.
    let xml = zone_group_state
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&");

    fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
        let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
        let end = tag[start..].find('"')?;
        Some(&tag[start..start + end])
    }

    xml.split('<')
        .filter(|tag| tag.starts_with("ZoneGroupMember ") || tag.starts_with("Satellite "))
        .filter(|tag| attribute(tag, "Invisible") == Some("1"))
        .filter_map(|tag| attribute(tag, "UUID"))
        .map(|uuid| SpeakerId(uuid.to_owned()))
        .collect()
}

/// Orders a room's members for display: the coordinator, then the rest by name.
///
/// `sonos-sdk` tells speakers that share a name apart by appending the
/// speaker's UUID; that suffix is not part of the room's name, so it is
/// dropped.
pub fn members(coordinator: Member, others: impl IntoIterator<Item = Member>) -> Vec<Member> {
    fn tidy(mut member: Member) -> Member {
        if let Some((room, _)) = member.name.split_once(" (uuid:") {
            member.name = room.trim().to_owned();
        }
        member
    }

    let mut others: Vec<Member> = others.into_iter().map(tidy).collect();
    others.sort_by_key(|member| member.name.to_lowercase());

    let mut members = vec![tidy(coordinator)];
    members.extend(others);
    members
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
    fn hidden_speakers_are_read_from_escaped_topology() {
        let response = concat!(
            "<ZoneGroupState>&lt;ZoneGroupState&gt;&lt;ZoneGroups&gt;",
            "&lt;ZoneGroup Coordinator=&quot;RINCON_A&quot; ID=&quot;RINCON_A:1&quot;&gt;",
            "&lt;ZoneGroupMember UUID=&quot;RINCON_A&quot; ZoneName=&quot;Kitchen&quot;/&gt;",
            "&lt;ZoneGroupMember UUID=&quot;RINCON_B&quot; ZoneName=&quot;Kitchen&quot; Invisible=&quot;1&quot;/&gt;",
            "&lt;ZoneGroupMember UUID=&quot;RINCON_C&quot; ZoneName=&quot;Lounge&quot;&gt;",
            "&lt;Satellite UUID=&quot;RINCON_D&quot; Invisible=&quot;1&quot; ZoneName=&quot;Lounge&quot;/&gt;",
            "&lt;/ZoneGroupMember&gt;&lt;/ZoneGroup&gt;&lt;/ZoneGroups&gt;&lt;/ZoneGroupState&gt;",
            "</ZoneGroupState>",
        );
        assert_eq!(
            hidden_speakers(response),
            [SpeakerId("RINCON_B".into()), SpeakerId("RINCON_D".into())]
        );
        assert!(hidden_speakers("not xml at all").is_empty());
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
