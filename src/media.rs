//! Things a room can be asked to play: Sonos favourites, saved playlists, and
//! the line-in sockets on speakers that have one.
//!
//! These are all the household itself can list. The full catalogue of a
//! streaming service is only reachable through that service's own API with
//! the account's sign-in, which a speaker does not hand out; anything from a
//! service that has been saved as a Sonos favourite does appear here.

use crate::model::{self, Member};
use crate::xml;

/// Something that can be played, with what a speaker needs to play it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaItem {
    pub title: String,
    /// Where it comes from, such as the name of a streaming service.
    pub description: Option<String>,
    pub art_url: Option<String>,
    pub uri: String,
    /// The DIDL-Lite description the speaker wants alongside the URI.
    pub metadata: String,
    /// Whether this is a collection (an album, a playlist) that has to go
    /// through the queue, rather than a single stream.
    pub collection: bool,
}

/// Everything the household has saved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Library {
    pub favourites: Vec<MediaItem>,
    pub playlists: Vec<MediaItem>,
}

/// The ContentDirectory object holding Sonos favourites.
pub const FAVOURITES: &str = "FV:2";
/// The ContentDirectory object holding saved Sonos playlists.
pub const PLAYLISTS: &str = "SQ:";

/// Reads the playable entries from the response to a ContentDirectory
/// `Browse` request. `speaker_ip` is the speaker that was asked, against
/// which relative artwork paths are resolved.
pub fn items(browse_response: &str, speaker_ip: &str) -> Vec<MediaItem> {
    // The listing is a DIDL-Lite document escaped inside the SOAP response.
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

    let entries = xml::blocks(&didl, "item").map(|block| (block, false));
    let containers = xml::blocks(&didl, "container").map(|block| (block, true));

    entries
        .chain(containers)
        .filter_map(|(block, is_container)| {
            // A favourite with nothing to play is a shortcut into a service's
            // menus, which only the Sonos app can follow.
            let uri = text(block, "res")?;
            let metadata = text(block, "r:resMD").unwrap_or_default();
            let collection = is_container
                || uri.starts_with("x-rincon-cpcontainer:")
                || metadata.contains("<upnp:class>object.container");

            Some(MediaItem {
                title: text(block, "dc:title")?,
                description: text(block, "r:description"),
                art_url: model::art_url(speaker_ip, text(block, "upnp:albumArtURI").as_deref()),
                uri,
                metadata,
                collection,
            })
        })
        .collect()
}

/// Whether a speaker model has a line-in socket to play from.
pub fn has_line_in(model_name: &str) -> bool {
    let model = model_name.to_lowercase();
    [
        "port", "connect", "play:5", "five", "amp", "era 100", "era 300",
    ]
    .iter()
    .any(|name| model.contains(name))
}

/// The line-in of a speaker, as something any room can play.
pub fn line_in(speaker: &Member) -> MediaItem {
    MediaItem {
        title: speaker.name.clone(),
        description: Some("Line-in".to_owned()),
        art_url: None,
        uri: format!("x-rincon-stream:{}", speaker.id),
        metadata: String::new(),
        collection: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(didl: &str) -> String {
        let escaped = didl
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;");
        format!(
            "<s:Body><u:BrowseResponse><Result>{escaped}</Result><TotalMatches>3</TotalMatches></u:BrowseResponse></s:Body>"
        )
    }

    #[test]
    fn favourites_are_read_with_what_is_needed_to_play_them() {
        let didl = concat!(
            r#"<DIDL-Lite><item id="FV:2/1" parentID="FV:2">"#,
            "<dc:title>Rock &amp; Roll Radio</dc:title>",
            r#"<res protocolInfo="x-rincon-mp3radio:*:*:*">x-rincon-mp3radio://example.com/stream?a=1&amp;b=2</res>"#,
            "<upnp:albumArtURI>/getaa?s=1&amp;u=radio</upnp:albumArtURI>",
            "<r:description>TuneIn</r:description>",
            "<r:resMD>&lt;DIDL-Lite&gt;&lt;item&gt;&lt;upnp:class&gt;object.item.audioItem.audioBroadcast&lt;/upnp:class&gt;&lt;/item&gt;&lt;/DIDL-Lite&gt;</r:resMD>",
            "</item></DIDL-Lite>",
        );
        let items = items(&response(didl), "192.168.1.20");

        assert_eq!(
            items,
            [MediaItem {
                title: "Rock & Roll Radio".into(),
                description: Some("TuneIn".into()),
                art_url: Some("http://192.168.1.20:1400/getaa?s=1&u=radio".into()),
                uri: "x-rincon-mp3radio://example.com/stream?a=1&b=2".into(),
                metadata: "<DIDL-Lite><item><upnp:class>object.item.audioItem.audioBroadcast</upnp:class></item></DIDL-Lite>".into(),
                collection: false,
            }]
        );
    }

    #[test]
    fn albums_and_playlists_are_marked_as_collections() {
        let didl = concat!(
            r#"<DIDL-Lite><item id="FV:2/2"><dc:title>An Album</dc:title>"#,
            "<res>x-rincon-cpcontainer:1004206calbum%3a123</res>",
            "<r:resMD>&lt;DIDL-Lite&gt;&lt;item&gt;&lt;upnp:class&gt;object.container.album.musicAlbum&lt;/upnp:class&gt;&lt;/item&gt;&lt;/DIDL-Lite&gt;</r:resMD></item>",
            r#"<container id="SQ:3"><dc:title>Saved Queue</dc:title>"#,
            "<res>file:///jffs/settings/savedqueues.rsq#3</res></container></DIDL-Lite>",
        );
        let items = items(&response(didl), "192.168.1.20");

        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|item| item.collection));
        assert_eq!(items[1].title, "Saved Queue");
        assert_eq!(items[1].metadata, "");
    }

    #[test]
    fn shortcuts_with_nothing_to_play_are_left_out() {
        let didl = concat!(
            r#"<DIDL-Lite><item id="FV:2/3"><dc:title>Albums</dc:title><res></res>"#,
            "<r:type>shortcut</r:type></item></DIDL-Lite>",
        );
        assert!(items(&response(didl), "192.168.1.20").is_empty());
        assert!(items("<s:Fault/>", "192.168.1.20").is_empty());
    }

    #[test]
    fn line_in_is_offered_only_by_models_with_the_socket() {
        for model in [
            "Sonos Port",
            "Sonos Play:5",
            "Sonos Five",
            "Sonos Era 100",
            "Sonos Amp",
        ] {
            assert!(has_line_in(model), "{model}");
        }
        for model in ["Sonos One", "Sonos Arc", "Sonos Move", "Sonos Play:1", ""] {
            assert!(!has_line_in(model), "{model}");
        }

        let source = line_in(&Member::new("RINCON_P", "Record Player"));
        assert_eq!(source.uri, "x-rincon-stream:RINCON_P");
        assert_eq!(source.title, "Record Player");
        assert!(!source.collection);
    }
}
