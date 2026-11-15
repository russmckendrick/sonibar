//! The UI's view of the Sonos household: the single source of truth that
//! views observe, fed by the worker thread.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use anyhow::Result;
use gpui_kit::{App, AppContext as _, Context, Entity, Image, ImageFormat};

use crate::http;
use crate::media::Library;
use crate::model::{Connection, Member, Room, SpeakerId, Transport};
use crate::network::{self, DeviceDetails, NetworkNode};
use crate::sonos::{self, Command, SonosHandle, Update};

pub struct Household {
    connection: Connection,
    rooms: Vec<Room>,
    /// The most recent command failure, shown until the next command.
    notice: Option<String>,
    /// Speakers that have been asked to join or leave a group and have not
    /// yet been seen in their new place.
    regrouping: HashSet<SpeakerId>,
    /// Favourites and playlists, once they have been asked for.
    library: Option<Library>,
    /// How each speaker is connected.
    network: Vec<NetworkNode>,
    /// What each speaker says about itself, for those that have been asked.
    devices: HashMap<SpeakerId, Device>,
    /// Artwork by URL, kept for as long as something is showing it.
    artwork: HashMap<String, Artwork>,
    /// Whether to download anything. Off in UI tests, whose made-up
    /// addresses must not be contacted.
    online: bool,
    sonos: SonosHandle,
}

/// A speaker's own details, which are only fetched when asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Device {
    Loading,
    Ready(DeviceDetails),
    /// The speaker did not answer.
    Unavailable,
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
            library: None,
            network: Vec::new(),
            devices: HashMap::new(),
            artwork: HashMap::new(),
            online: true,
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
            library: None,
            network: Vec::new(),
            devices: HashMap::new(),
            artwork: HashMap::new(),
            online: false,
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

    /// The household's favourites and playlists; `None` until they have
    /// been loaded.
    pub fn library(&self) -> Option<&Library> {
        self.library.as_ref()
    }

    /// Every speaker and how it is connected, ordered by room.
    pub fn network(&self) -> &[NetworkNode] {
        &self.network
    }

    /// What a speaker has said about itself, if it has been asked.
    pub fn device(&self, speaker: &SpeakerId) -> Option<&Device> {
        self.devices.get(speaker)
    }

    /// Asks a speaker for its own details, unless it has already answered.
    pub fn load_device(&mut self, speaker: &SpeakerId, cx: &mut Context<Self>) {
        if matches!(
            self.devices.get(speaker),
            Some(Device::Loading | Device::Ready(_))
        ) {
            return;
        }
        let address = self
            .network
            .iter()
            .find(|node| &node.id == speaker)
            .and_then(|node| node.ip.clone());
        let (Some(address), true) = (address, self.online) else {
            self.devices.insert(speaker.clone(), Device::Unavailable);
            cx.notify();
            return;
        };

        self.devices.insert(speaker.clone(), Device::Loading);
        cx.notify();
        let speaker = speaker.clone();
        cx.spawn(async move |this, cx| {
            let download = cx
                .background_executor()
                .spawn(async move { http::get(&network::device_description_url(&address)) });
            let device = match download.await {
                Ok(bytes) => {
                    Device::Ready(network::device_details(&String::from_utf8_lossy(&bytes)))
                }
                Err(error) => {
                    tracing::debug!("could not read a device description: {error:#}");
                    Device::Unavailable
                }
            };
            let _ = this.update(cx, |this, cx| {
                this.devices.insert(speaker, device);
                cx.notify();
            });
        })
        .detach();
    }

    /// Puts a speaker's details in place without asking it, for UI tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_device(&mut self, speaker: SpeakerId, details: DeviceDetails) {
        self.devices.insert(speaker, Device::Ready(details));
    }

    /// The artwork for a room's current track, once it has downloaded.
    pub fn artwork(&self, room: &Room) -> Option<Arc<Image>> {
        self.image(room.art_url.as_deref())
    }

    /// The image at a URL the household knows about, once it has downloaded.
    pub fn image(&self, url: Option<&str>) -> Option<Arc<Image>> {
        match self.artwork.get(url?)? {
            Artwork::Ready(image) => Some(image.clone()),
            Artwork::Loading | Artwork::Unavailable => None,
        }
    }

    /// Puts a library in place without asking any speaker, for UI tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_library(&mut self, library: Library) {
        self.library = Some(library);
    }

    /// Puts network details in place without asking any speaker, for UI tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_network(&mut self, network: Vec<NetworkNode>) {
        self.network = network;
    }

    /// Sends a command to the speakers, updating local state straight away so
    /// the UI responds before the speaker confirms. The worker's next update
    /// replaces the guess with what actually happened.
    pub fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        // Background reads say nothing about whether the last action worked.
        let background = matches!(
            command,
            Command::Refresh | Command::LoadMedia | Command::LoadNetwork
        );
        if !background {
            self.notice = None;
        }

        match &command {
            Command::Rediscover => {
                self.connection = Connection::Searching;
                self.rooms.clear();
                // A new search may find a different household.
                self.library = None;
                self.network.clear();
                self.devices.clear();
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
                    // The room's slider brings every speaker in it level.
                    for member in &mut room.members {
                        member.volume = *volume;
                    }
                }
            }
            Command::SetMuted(id, muted) => {
                if let Some(room) = self.room_mut(id) {
                    room.muted = *muted;
                    // Muting a group mutes every speaker in it.
                    for member in &mut room.members {
                        member.muted = *muted;
                    }
                }
            }
            Command::SetSpeakerVolume(id, volume) => {
                if let Some(member) = self.member_mut(id) {
                    member.volume = *volume;
                }
                // A group's volume is the average of its speakers'.
                if let Some(room) = self.rooms.iter_mut().find(|room| room.contains(id)) {
                    let total: u32 = room
                        .members
                        .iter()
                        .map(|member| u32::from(member.volume))
                        .sum();
                    let count = room.members.len().max(1) as u32;
                    room.volume = ((total + count / 2) / count) as u8;
                }
            }
            Command::SetSpeakerMuted(id, muted) => {
                if let Some(member) = self.member_mut(id) {
                    member.muted = *muted;
                }
            }
            // Regrouping changes which rooms exist, which only the speakers
            // can report; until they do, the speaker is shown as busy.
            Command::Join { speaker, .. } | Command::Leave(speaker) => {
                self.regrouping.insert(speaker.clone());
            }
            Command::Refresh
            | Command::Next(_)
            | Command::Previous(_)
            | Command::PlayMedia { .. }
            | Command::LoadMedia
            | Command::LoadNetwork => {}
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
            Update::Media(library) => {
                self.library = Some(library);
                self.load_artwork(cx);
            }
            Update::Network(network) => self.network = network,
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
        let library = self.library.iter().flat_map(|library| {
            library
                .favourites
                .iter()
                .chain(&library.playlists)
                .filter_map(|item| item.art_url.as_deref())
        });
        let wanted: HashSet<&str> = self
            .rooms
            .iter()
            .filter_map(|room| room.art_url.as_deref())
            .chain(library)
            .collect();
        self.artwork.retain(|url, _| wanted.contains(url.as_str()));

        let missing: Vec<String> = wanted
            .into_iter()
            .filter(|url| !self.artwork.contains_key(*url))
            .map(str::to_owned)
            .collect();

        if !self.online {
            return;
        }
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

    fn member_mut(&mut self, id: &SpeakerId) -> Option<&mut Member> {
        self.rooms
            .iter_mut()
            .flat_map(|room| room.members.iter_mut())
            .find(|member| &member.id == id)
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
