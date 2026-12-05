//! The UI's view of the Sonos household: the single source of truth that
//! views observe, fed by the worker thread.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use anyhow::Result;
use gpui_kit::{App, AppContext as _, Context, Entity, Image, ImageFormat};

use crate::alarms::Alarm;
use crate::http;
use crate::media::{Library, MediaItem};
use crate::model::{Connection, Member, Progress, Room, SpeakerId, Transport};
use crate::network::{self, DeviceDetails, NetworkNode};
use crate::queue::QueueTrack;
use crate::recents::Recents;
use crate::settings::Appearance;
use crate::sonos::{self, Command, SonosHandle, Update};
use crate::sound::SoundSettings;

/// How far one press of a volume key moves a room.
pub const VOLUME_STEP: i16 = 2;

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
    /// The queue of the room last asked for one.
    queue: Option<(SpeakerId, Vec<QueueTrack>)>,
    /// Sound settings, for the speakers that have been asked.
    sound: HashMap<SpeakerId, SoundSettings>,
    /// Listings from inside the music library, by container.
    browsed: HashMap<String, Vec<MediaItem>>,
    /// The household's alarms, once they have been asked for.
    alarms: Option<Vec<Alarm>>,
    /// What has been played from here lately.
    recents: Recents,
    /// When each room's place in its track was last known, which is what
    /// the time since is added to.
    progress_at: HashMap<SpeakerId, Instant>,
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
            online: true,
            recents: Recents::load(Recents::path()),
            ..Self::empty(sonos)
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
        let household = cx.new(|_| {
            let mut household = Self {
                connection,
                ..Self::empty(sonos)
            };
            household.set_rooms(rooms);
            household
        });
        (household, log)
    }

    /// A household that knows nothing yet, downloads nothing and saves
    /// nothing.
    fn empty(sonos: SonosHandle) -> Self {
        Self {
            connection: Connection::Searching,
            rooms: Vec::new(),
            notice: None,
            regrouping: HashSet::new(),
            library: None,
            network: Vec::new(),
            devices: HashMap::new(),
            queue: None,
            sound: HashMap::new(),
            browsed: HashMap::new(),
            alarms: None,
            recents: Recents::default(),
            progress_at: HashMap::new(),
            artwork: HashMap::new(),
            online: false,
            sonos,
        }
    }

    /// Whether anything may be downloaded. Not in UI tests.
    pub fn is_online(&self) -> bool {
        self.online
    }

    fn set_rooms(&mut self, rooms: Vec<Room>) {
        let now = Instant::now();
        self.progress_at = rooms.iter().map(|room| (room.id.clone(), now)).collect();
        self.rooms = rooms;
    }

    /// Where a room has got to in its track: what the speaker last said,
    /// plus the time that has passed since if it is playing.
    pub fn progress(&self, room: &Room) -> Option<Progress> {
        let mut progress = room.progress?;
        if room.transport == Transport::Playing
            && let Some(known) = self.progress_at.get(&room.id)
        {
            let elapsed = progress
                .elapsed
                .saturating_add(known.elapsed().as_secs() as u32);
            progress.elapsed = if progress.is_seekable() {
                elapsed.min(progress.duration)
            } else {
                elapsed
            };
        }
        Some(progress)
    }

    /// The room that shortcuts act on: the one chosen in Settings while it
    /// exists, else the first listed, which is whatever is playing.
    pub fn default_room(&self, cx: &App) -> Option<&Room> {
        let chosen = Appearance::settings(cx).default_room.map(SpeakerId);
        chosen
            .and_then(|chosen| self.rooms.iter().find(|room| room.contains(&chosen)))
            .or_else(|| self.rooms.first())
    }

    /// Turns a room up or down by a number of steps.
    pub fn nudge_volume(&mut self, room: &SpeakerId, steps: i16, cx: &mut Context<Self>) {
        let Some(current) = self.rooms.iter().find(|candidate| &candidate.id == room) else {
            return;
        };
        let volume = (i16::from(current.volume) + steps * VOLUME_STEP).clamp(0, 100) as u8;
        self.send(Command::SetVolume(room.clone(), volume), cx);
    }

    /// The queue of a room, if it is the one last asked for.
    pub fn queue(&self, room: &SpeakerId) -> Option<&[QueueTrack]> {
        self.queue
            .as_ref()
            .filter(|(owner, _)| owner == room)
            .map(|(_, tracks)| tracks.as_slice())
    }

    pub fn sound(&self, speaker: &SpeakerId) -> Option<&SoundSettings> {
        self.sound.get(speaker)
    }

    /// What is inside a music library container, once it has been listed.
    pub fn browsed(&self, id: &str) -> Option<&[MediaItem]> {
        self.browsed.get(id).map(Vec::as_slice)
    }

    pub fn alarms(&self) -> Option<&[Alarm]> {
        self.alarms.as_deref()
    }

    pub fn recents(&self) -> &[MediaItem] {
        self.recents.items()
    }

    /// Puts a queue in place without asking any speaker, for UI tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_queue(&mut self, room: SpeakerId, tracks: Vec<QueueTrack>) {
        self.queue = Some((room, tracks));
    }

    /// Puts sound settings in place without asking any speaker, for UI tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_sound(&mut self, speaker: SpeakerId, settings: SoundSettings) {
        self.sound.insert(speaker, settings);
    }

    /// Puts a library listing in place without asking any speaker, for UI
    /// tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_browsed(&mut self, id: &str, items: Vec<MediaItem>) {
        self.browsed.insert(id.to_owned(), items);
    }

    /// Puts alarms in place without asking any speaker, for UI tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_alarms(&mut self, alarms: Vec<Alarm>) {
        self.alarms = Some(alarms);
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
            Command::Refresh
                | Command::LoadMedia
                | Command::LoadNetwork
                | Command::LoadQueue(_)
                | Command::LoadSound(_)
                | Command::Browse(_)
                | Command::LoadAlarms
        );
        if !background {
            self.notice = None;
        }
        let command = self.within_limits(command, cx);

        match &command {
            Command::Rediscover => {
                self.connection = Connection::Searching;
                self.rooms.clear();
                // A new search may find a different household.
                self.library = None;
                self.network.clear();
                self.devices.clear();
                self.queue = None;
                self.sound.clear();
                self.browsed.clear();
                self.alarms = None;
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
            Command::GroupAll(room) => {
                let outside: Vec<SpeakerId> = self
                    .rooms
                    .iter()
                    .filter(|other| &other.id != room)
                    .flat_map(|other| other.members.iter().map(|member| member.id.clone()))
                    .collect();
                self.regrouping.extend(outside);
            }
            Command::ApplyScene(scene) => {
                self.regrouping
                    .extend(scene.rooms.iter().map(|room| SpeakerId(room.id.clone())));
                if let Some(item) = &scene.plays {
                    self.recents.record(item);
                }
            }
            Command::PauseAll => {
                for room in &mut self.rooms {
                    if room.transport.is_active() {
                        room.transport = Transport::Paused;
                    }
                }
            }
            Command::Seek(id, seconds) => {
                if let Some(progress) = self.room_mut(id).and_then(|room| room.progress.as_mut()) {
                    progress.elapsed = *seconds;
                }
                self.progress_at.insert(id.clone(), Instant::now());
            }
            Command::SetPlayMode(id, mode) => {
                if let Some(room) = self.room_mut(id) {
                    room.mode = *mode;
                }
            }
            Command::PlayMedia { item, .. } => self.recents.record(item),
            Command::RemoveQueueTrack(room, track) => {
                if let Some(tracks) = self.queue_mut(room)
                    && (1..=tracks.len() as u32).contains(track)
                {
                    tracks.remove(*track as usize - 1);
                }
            }
            Command::MoveQueueTrack { room, from, to } => {
                if let Some(tracks) = self.queue_mut(room) {
                    let places = 1..=tracks.len() as u32;
                    if places.contains(from) && places.contains(to) {
                        let track = tracks.remove(*from as usize - 1);
                        tracks.insert(*to as usize - 1, track);
                    }
                }
            }
            Command::ClearQueue(room) => {
                if let Some(tracks) = self.queue_mut(room) {
                    tracks.clear();
                }
            }
            Command::SetSound(speaker, change) => {
                if let Some(settings) = self.sound.get_mut(speaker) {
                    change.apply(settings);
                }
            }
            Command::SetCrossfade(speaker, on) => {
                for settings in self.sound_of_room_mut(speaker) {
                    settings.crossfade = *on;
                }
            }
            Command::SetSleepTimer(speaker, minutes) => {
                for settings in self.sound_of_room_mut(speaker) {
                    settings.sleep_minutes = (*minutes > 0).then_some(*minutes);
                }
            }
            Command::SetAlarmEnabled(alarm, enabled) => {
                if let Some(saved) = self
                    .alarms
                    .iter_mut()
                    .flatten()
                    .find(|saved| saved.id == alarm.id)
                {
                    saved.enabled = *enabled;
                }
            }
            Command::SaveAlarm(alarm) => {
                // A new one is not listed until a speaker has given it an ID.
                if let Some(alarms) = &mut self.alarms
                    && let Some(saved) = alarms.iter_mut().find(|saved| saved.id == alarm.id)
                {
                    *saved = (**alarm).clone();
                    alarms.sort_by(|a, b| (&a.start_time, &a.id).cmp(&(&b.start_time, &b.id)));
                }
            }
            Command::RemoveAlarm(id) => {
                if let Some(alarms) = &mut self.alarms {
                    alarms.retain(|saved| &saved.id != id);
                }
            }
            Command::Refresh
            | Command::Next(_)
            | Command::Previous(_)
            | Command::LoadMedia
            | Command::LoadNetwork
            | Command::LoadQueue(_)
            | Command::SaveQueue { .. }
            | Command::PlayQueueTrack(..)
            | Command::LoadSound(_)
            | Command::PlayTv(_)
            | Command::Browse(_)
            | Command::LoadAlarms => {}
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
                self.set_rooms(rooms);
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
            Update::Queue { room, tracks } => self.queue = Some((room, tracks)),
            Update::Sound { speaker, settings } => {
                self.sound.insert(speaker, settings);
            }
            Update::Browsed { id, items } => {
                self.browsed.insert(id, items);
                self.load_artwork(cx);
            }
            Update::Alarms(alarms) => self.alarms = Some(alarms),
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
        let library = self
            .library
            .iter()
            .flat_map(|library| {
                library
                    .favourites
                    .iter()
                    .chain(&library.playlists)
                    .chain(&library.radio)
            })
            .chain(self.browsed.values().flatten())
            .chain(self.recents.items())
            .filter_map(|item| item.art_url.as_deref());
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

    /// Holds a volume command to the limits set for the speakers it is for.
    ///
    /// A room's slider sets every speaker in it to the same level, so the
    /// room goes no louder than its most limited speaker.
    fn within_limits(&self, command: Command, cx: &App) -> Command {
        let settings = Appearance::settings(cx);
        if settings.volume_limits.is_empty() {
            return command;
        }
        match command {
            Command::SetVolume(room, volume) => {
                let limit = self
                    .rooms
                    .iter()
                    .find(|candidate| candidate.id == room)
                    .into_iter()
                    .flat_map(|room| &room.members)
                    .map(|member| settings.volume_limit(&member.id))
                    .min()
                    .unwrap_or(100);
                Command::SetVolume(room, volume.min(limit))
            }
            Command::SetSpeakerVolume(speaker, volume) => {
                let limit = settings.volume_limit(&speaker);
                Command::SetSpeakerVolume(speaker, volume.min(limit))
            }
            other => other,
        }
    }

    fn queue_mut(&mut self, room: &SpeakerId) -> Option<&mut Vec<QueueTrack>> {
        self.queue
            .as_mut()
            .filter(|(owner, _)| owner == room)
            .map(|(_, tracks)| tracks)
    }

    /// The sound settings held for every speaker playing with this one:
    /// crossfade and the sleep timer belong to the group.
    fn sound_of_room_mut(
        &mut self,
        speaker: &SpeakerId,
    ) -> impl Iterator<Item = &mut SoundSettings> {
        let together: HashSet<SpeakerId> = self
            .rooms
            .iter()
            .find(|room| room.contains(speaker))
            .map(|room| {
                room.members
                    .iter()
                    .map(|member| member.id.clone())
                    .collect()
            })
            .unwrap_or_else(|| HashSet::from([speaker.clone()]));
        self.sound
            .iter_mut()
            .filter(move |(id, _)| together.contains(*id))
            .map(|(_, settings)| settings)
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
