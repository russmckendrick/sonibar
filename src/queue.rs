//! What a room has lined up to play.

use crate::model;
use crate::xml;

/// One track in a room's queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueTrack {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub art_url: Option<String>,
}

/// The ContentDirectory object holding a speaker's queue.
pub const QUEUE: &str = "Q:0";

/// The most tracks read from a queue. Longer ones are shown cut short.
pub const LIMIT: u32 = 500;

/// Reads the tracks from the response to browsing a queue. `speaker_ip` is
/// the speaker that was asked, against which artwork paths are resolved.
pub fn tracks(browse_response: &str, speaker_ip: &str) -> Vec<QueueTrack> {
    let Some(result) = xml::element(browse_response, "Result") else {
        return Vec::new();
    };
    let didl = xml::unescape(result);
    let text = |block: &str, name: &str| {
        xml::element(block, name)
            .map(xml::unescape)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    };

    xml::blocks(&didl, "item")
        .map(|block| QueueTrack {
            // A track with no title is still a place in the queue.
            title: text(block, "dc:title").unwrap_or_else(|| "Unknown track".to_owned()),
            artist: text(block, "dc:creator"),
            album: text(block, "upnp:album"),
            art_url: model::art_url(speaker_ip, text(block, "upnp:albumArtURI").as_deref()),
        })
        .collect()
}

/// The object ID of the track at a place in the queue, counting from one.
pub fn object_id(track: u32) -> String {
    format!("{QUEUE}/{track}")
}

/// Where `ReorderTracksInQueue` must be told to insert a track so that it
/// ends up at `to`. Both count from one. The speaker inserts before the
/// position given, counted while the track is still in its old place.
pub fn insert_before(from: u32, to: u32) -> u32 {
    if to > from { to + 1 } else { to }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_are_read_in_order() {
        let didl = concat!(
            r#"<DIDL-Lite><item id="Q:0/1" parentID="Q:0"><dc:title>One &amp; Only</dc:title>"#,
            "<dc:creator>Someone</dc:creator><upnp:album>An Album</upnp:album>",
            "<upnp:albumArtURI>/getaa?u=1</upnp:albumArtURI></item>",
            r#"<item id="Q:0/2" parentID="Q:0"><res>x-file-cifs://nas/two.mp3</res></item></DIDL-Lite>"#,
        );
        let escaped = didl
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;");
        let response = format!("<Result>{escaped}</Result>");
        let tracks = tracks(&response, "192.168.1.20");

        assert_eq!(
            tracks,
            [
                QueueTrack {
                    title: "One & Only".into(),
                    artist: Some("Someone".into()),
                    album: Some("An Album".into()),
                    art_url: Some("http://192.168.1.20:1400/getaa?u=1".into()),
                },
                QueueTrack {
                    title: "Unknown track".into(),
                    artist: None,
                    album: None,
                    art_url: None,
                },
            ]
        );
        assert!(super::tracks("<s:Fault/>", "192.168.1.20").is_empty());
    }

    #[test]
    fn moving_a_track_accounts_for_its_old_place() {
        assert_eq!(object_id(3), "Q:0/3");
        // Up the queue: insert before the destination.
        assert_eq!(insert_before(5, 4), 4);
        // Down the queue: the destination shifts once the track is lifted out.
        assert_eq!(insert_before(4, 5), 6);
    }
}
