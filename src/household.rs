//! The UI's view of the Sonos household: the single source of truth that
//! views observe, fed by the worker thread.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use gpui_kit::{App, AppContext as _, Context, Entity, Image, ImageFormat};

use crate::http;
use crate::model::{Connection, Member, Room, SpeakerId, Transport};
use crate::sonos::{self, Command, SonosHandle, Update};

pub struct Household {
    connection: Connection,
    rooms: Vec<Room>,
    /// The most recent command failure, shown until the next command.
    notice: Option<String>,
    /// Speakers that have been asked to join or leave a group and have not
    /// yet been seen in their new place.
    regrouping: HashSet<SpeakerId>,
    /// Album artwork by URL, kept for as long as some room is showing it.
    artwork: HashMap<String, Artwork>,
    sonos: SonosHandle,
}

enum Artwork {
    Loading,
    Ready(Arc<Image>),
    /// The download failed or was not an image; do not ask again.
    Unavailable,
}

impl Household {
    /// Starts the Sonos worker and returns the model its updates flow into.
    pub fn start(cx: &mut App) -> Result<Entity<Self>> {
        let (sonos, updates) = sonos::spawn()?;
        let household = cx.new(|_| Self {
            connection: Connection::Searching,
            rooms: Vec::new(),
            notice: None,
            regrouping: HashSet::new(),
            artwork: HashMap::new(),
            sonos,
        });

        let weak = household.downgrade();
        cx.spawn(async move |cx| {
            while let Ok(update) = updates.recv().await {
                let applied = weak.update(cx, |household, cx| household.apply(update, cx));
                if applied.is_err() {
                    break;
                }
            }
        })
        .detach();

        Ok(household)
    }

    /// A household in a fixed state with no worker, for UI tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture(
        connection: Connection,
        rooms: Vec<Room>,
        cx: &mut App,
    ) -> (Entity<Self>, sonos::CommandLog) {
        let (sonos, log) = sonos::CommandLog::handle();
        let household = cx.new(|_| Self {
            connection,
            rooms,
            notice: None,
            regrouping: HashSet::new(),
            artwork: HashMap::new(),
            sonos,
        });
        (household, log)
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    pub fn rooms(&self) -> &[Room] {
        &self.rooms
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    /// Every speaker in the household, in name order: the candidates for
    /// grouping with a room.
    pub fn speakers(&self) -> Vec<Member> {
        let mut speakers: Vec<Member> = self
            .rooms
            .iter()
            .flat_map(|room| room.members.iter().cloned())
            .collect();
        speakers.sort_by_key(|speaker| speaker.name.to_lowercase());
        speakers
    }

    /// Whether a join or leave for this speaker is still in flight.
    pub fn is_regrouping(&self, speaker: &SpeakerId) -> bool {
        self.regrouping.contains(speaker)
    }

    /// The artwork for a room's current track, once it has downloaded.
    pub fn artwork(&self, room: &Room) -> Option<Arc<Image>> {
        match self.artwork.get(room.art_url.as_deref()?)? {
            Artwork::Ready(image) => Some(image.clone()),
            Artwork::Loading | Artwork::Unavailable => None,
        }
    }

    /// Sends a command to the speakers, updating local state straight away so
    /// the UI responds before the speaker confirms. The worker's next update
    /// replaces the guess with what actually happened.
    pub fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        if !matches!(command, Command::Refresh) {
            self.notice = None;
        }

        match &command {
            Command::Rediscover => {
                self.connection = Connection::Searching;
                self.rooms.clear();
            }
            Command::TogglePlayback(id) => {
                if let Some(room) = self.room_mut(id) {
                    room.transport = if room.transport.is_active() {
                        Transport::Paused
                    } else {
                        Transport::Playing
                    };
                }
            }
            Command::SetVolume(id, volume) => {
                if let Some(room) = self.room_mut(id) {
                    room.volume = *volume;
                }
            }
            Command::SetMuted(id, muted) => {
                if let Some(room) = self.room_mut(id) {
                    room.muted = *muted;
                }
            }
            // Regrouping changes which rooms exist, which only the speakers
            // can report; until they do, the speaker is shown as busy.
            Command::Join { speaker, .. } | Command::Leave(speaker) => {
                self.regrouping.insert(speaker.clone());
            }
            Command::Refresh | Command::Next(_) | Command::Previous(_) => {}
        }

        self.sonos.send(command);
        cx.notify();
    }

    fn apply(&mut self, update: Update, cx: &mut Context<Self>) {
        match update {
            Update::Searching => {
                self.connection = Connection::Searching;
                self.rooms.clear();
            }
            Update::Rooms(rooms) => {
                self.connection = Connection::Connected;
                self.rooms = rooms;
                self.regrouping.clear();
                self.load_artwork(cx);
            }
            Update::Unavailable(message) => {
                self.connection = Connection::Unavailable(message);
                self.rooms.clear();
            }
            Update::CommandFailed(message) => {
                self.notice = Some(message);
                self.regrouping.clear();
            }
        }
        cx.notify();
    }

    /// Starts downloading artwork for tracks not seen before, and forgets
    /// artwork no room is showing any more.
    fn load_artwork(&mut self, cx: &mut Context<Self>) {
        let wanted: HashSet<&str> = self
            .rooms
            .iter()
            .filter_map(|room| room.art_url.as_deref())
            .collect();
        self.artwork.retain(|url, _| wanted.contains(url.as_str()));

        let missing: Vec<String> = wanted
            .into_iter()
            .filter(|url| !self.artwork.contains_key(*url))
            .map(str::to_owned)
            .collect();

        for url in missing {
            self.artwork.insert(url.clone(), Artwork::Loading);
            cx.spawn(async move |this, cx| {
                let download = cx.background_executor().spawn({
                    let url = url.clone();
                    async move { http::get(&url) }
                });
                let artwork = match download.await {
                    Ok(bytes) => match image_format(&bytes) {
                        Some(format) => Artwork::Ready(Arc::new(Image::from_bytes(format, bytes))),
                        None => Artwork::Unavailable,
                    },
                    Err(error) => {
                        tracing::debug!("artwork download failed: {error:#}");
                        Artwork::Unavailable
                    }
                };
                // Only fill the slot if the track is still showing.
                let _ = this.update(cx, |this, cx| {
                    if let Some(slot) = this.artwork.get_mut(&url) {
                        *slot = artwork;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn room_mut(&mut self, id: &SpeakerId) -> Option<&mut Room> {
        self.rooms.iter_mut().find(|room| &room.id == id)
    }
}

/// Identifies an image by its leading bytes; speakers do not always send a
/// trustworthy content type.
fn image_format(bytes: &[u8]) -> Option<ImageFormat> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some(ImageFormat::Jpeg),
        [0x89, b'P', b'N', b'G', ..] => Some(ImageFormat::Png),
        [b'G', b'I', b'F', b'8', ..] => Some(ImageFormat::Gif),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some(ImageFormat::Webp),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::image_format;
    use gpui_kit::ImageFormat;

    #[test]
    fn images_are_recognised_by_their_signature() {
        assert_eq!(
            image_format(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00]),
            Some(ImageFormat::Jpeg)
        );
        assert_eq!(image_format(b"\x89PNG\r\n\x1a\n"), Some(ImageFormat::Png));
        assert_eq!(image_format(b"GIF89a"), Some(ImageFormat::Gif));
        assert_eq!(
            image_format(b"RIFF\x00\x00\x00\x00WEBPVP8 "),
            Some(ImageFormat::Webp)
        );
        assert_eq!(image_format(b"<html>404</html>"), None);
        assert_eq!(image_format(b""), None);
    }
}
