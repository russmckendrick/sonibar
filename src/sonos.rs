//! The Sonos worker.
//!
//! `sonos-sdk` is synchronous: discovery and every command block on the
//! network. All of it therefore runs on one dedicated thread, which the UI
//! talks to over channels. The UI sends [`Command`]s and receives [`Update`]s;
//! it never blocks on a speaker.

use std::any::Any;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow};
use sonos_sdk::{Group, PlaybackState, SeekTarget, SonosSystem, SpeakerId as SdkSpeakerId};

use crate::alarms::{self, Alarm};
use crate::http::{self, Service};
use crate::media::{self, Library, MediaItem};
use crate::model::{
    self, Member, NowPlaying, PlayMode, Progress, Repeat, Room, Scene, SpeakerId, Transport,
};
use crate::network::{self, NetworkNode};
use crate::queue::{self, QueueTrack};
use crate::sound::{self, SoundChange, SoundSettings};
use crate::xml;

/// How long to wait before looking for speakers again after finding none.
const RETRY_INTERVAL: Duration = Duration::from_secs(15);

/// How long speakers take to agree on a new grouping. Reading the topology
/// sooner returns the old one.
const REGROUP_SETTLE: Duration = Duration::from_millis(800);

/// Something the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Re-read every value from the speakers instead of trusting the cache.
    Refresh,
    /// Drop the current session and search the network again.
    Rediscover,
    TogglePlayback(SpeakerId),
    Next(SpeakerId),
    Previous(SpeakerId),
    SetVolume(SpeakerId, u8),
    SetMuted(SpeakerId, bool),
    /// Sets one speaker's own volume, leaving the rest of its group alone.
    SetSpeakerVolume(SpeakerId, u8),
    SetSpeakerMuted(SpeakerId, bool),
    /// Adds a speaker to a room, so it plays in sync with it.
    Join {
        speaker: SpeakerId,
        room: SpeakerId,
    },
    /// Takes a speaker out of whatever group it is in.
    Leave(SpeakerId),
    /// Starts something from the media library in a room.
    PlayMedia {
        room: SpeakerId,
        item: MediaItem,
    },
    /// Reads the household's favourites and playlists.
    LoadMedia,
    /// Reads how each speaker is connected.
    LoadNetwork,
    /// Moves to a point in the current track, in seconds from its start.
    Seek(SpeakerId, u32),
    SetPlayMode(SpeakerId, PlayMode),
    /// Pauses every room that is playing.
    PauseAll,
    /// Brings every other room into this room's group.
    GroupAll(SpeakerId),
    /// Regroups rooms and sets their volumes as a saved scene has them, then
    /// starts what it is set to play, if anything.
    ApplyScene(Scene),
    /// Reads what a room has queued.
    LoadQueue(SpeakerId),
    /// Plays the track at a place in a room's queue, counting from one.
    PlayQueueTrack(SpeakerId, u32),
    RemoveQueueTrack(SpeakerId, u32),
    /// Moves one track to another place in the queue; both count from one.
    MoveQueueTrack {
        room: SpeakerId,
        from: u32,
        to: u32,
    },
    ClearQueue(SpeakerId),
    /// Keeps what a room has queued as a Sonos playlist of this name.
    SaveQueue {
        room: SpeakerId,
        title: String,
    },
    /// Reads one speaker's sound settings.
    LoadSound(SpeakerId),
    SetSound(SpeakerId, SoundChange),
    /// Crossfade belongs to whatever the speaker is playing with.
    SetCrossfade(SpeakerId, bool),
    /// Stops the speaker's room after this many minutes; zero cancels.
    SetSleepTimer(SpeakerId, u32),
    /// Switches a home theatre speaker to the television.
    PlayTv(SpeakerId),
    /// Lists the inside of a music library container.
    Browse(String),
    LoadAlarms,
    /// Boxed: an alarm is several times the size of any other command.
    SetAlarmEnabled(Box<Alarm>, bool),
    /// Saves an alarm as it is given: a new one if it has no ID yet.
    SaveAlarm(Box<Alarm>),
    /// Removes the alarm with this ID from the household.
    RemoveAlarm(String),
}

impl Command {
    /// Whether this changes which speakers play together, which they take a
    /// moment to agree on.
    fn regroups(&self) -> bool {
        matches!(
            self,
            Self::Join { .. } | Self::Leave(_) | Self::GroupAll(_) | Self::ApplyScene(_)
        )
    }

    /// Whether this can change what is playing, where in it a room is, or
    /// the order it plays in: things speakers do not announce.
    fn moves_playback(&self) -> bool {
        matches!(
            self,
            Self::Next(_)
                | Self::Previous(_)
                | Self::PlayMedia { .. }
                | Self::Seek(..)
                | Self::SetPlayMode(..)
                | Self::PlayQueueTrack(..)
                | Self::RemoveQueueTrack(..)
                | Self::MoveQueueTrack { .. }
                | Self::ClearQueue(_)
                | Self::PlayTv(_)
        )
    }
}

/// Something the UI should show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    Searching,
    Rooms(Vec<Room>),
    Unavailable(String),
    CommandFailed(String),
    Media(Library),
    Network(Vec<NetworkNode>),
    Queue {
        room: SpeakerId,
        tracks: Vec<QueueTrack>,
    },
    Sound {
        speaker: SpeakerId,
        settings: SoundSettings,
    },
    /// What is inside a music library container.
    Browsed {
        id: String,
        items: Vec<MediaItem>,
    },
    Alarms(Vec<Alarm>),
}

/// What wakes the worker: a user command, or a speaker reporting a change.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Message {
    Command(Command),
    SpeakerChanged,
}

/// Handle used by the UI to send commands to the worker.
#[derive(Clone)]
pub struct SonosHandle {
    inbox: mpsc::Sender<Message>,
}

impl SonosHandle {
    pub fn send(&self, command: Command) {
        // The worker only stops when the process is exiting, so a failed send
        // has nobody left to report to.
        let _ = self.inbox.send(Message::Command(command));
    }
}

/// Records the commands a [`SonosHandle`] was asked to send, for UI tests.
#[cfg(any(test, feature = "test-support"))]
pub struct CommandLog {
    inbox: mpsc::Receiver<Message>,
}

#[cfg(any(test, feature = "test-support"))]
impl CommandLog {
    /// A handle with no worker behind it, and the log of what it is sent.
    pub fn handle() -> (SonosHandle, Self) {
        let (inbox_tx, inbox) = mpsc::channel();
        (SonosHandle { inbox: inbox_tx }, Self { inbox })
    }

    /// The commands sent since the last call.
    pub fn take(&self) -> Vec<Command> {
        self.inbox
            .try_iter()
            .filter_map(|message| match message {
                Message::Command(command) => Some(command),
                Message::SpeakerChanged => None,
            })
            .collect()
    }
}

/// Starts the worker thread and returns the handle plus its update stream.
pub fn spawn() -> Result<(SonosHandle, async_channel::Receiver<Update>)> {
    let (inbox_tx, inbox_rx) = mpsc::channel();
    let (updates_tx, updates_rx) = async_channel::unbounded();

    let worker_inbox = inbox_tx.clone();
    thread::Builder::new()
        .name("sonos-worker".into())
        .spawn(move || run(worker_inbox, inbox_rx, updates_tx))
        .context("failed to start the Sonos worker thread")?;

    Ok((SonosHandle { inbox: inbox_tx }, updates_rx))
}

/// Why a session ended.
enum SessionEnd {
    Rediscover,
    /// The UI is gone; stop the thread.
    Shutdown,
}

fn run(
    inbox_tx: mpsc::Sender<Message>,
    inbox: mpsc::Receiver<Message>,
    updates: async_channel::Sender<Update>,
) {
    loop {
        if updates.send_blocking(Update::Searching).is_err() {
            return;
        }

        match Session::connect(&inbox_tx) {
            Ok(mut session) => match session.serve(&inbox, &updates) {
                SessionEnd::Rediscover => continue,
                SessionEnd::Shutdown => return,
            },
            Err(error) => {
                tracing::warn!("Sonos discovery failed: {error:#}");
                let message = "No Sonos speakers found on this network.".to_owned();
                if updates.send_blocking(Update::Unavailable(message)).is_err() {
                    return;
                }
                if !wait_for_retry(&inbox) {
                    return;
                }
            }
        }
    }
}

/// Blocks until the user asks to search again or the retry interval passes.
/// Returns `false` when the UI has gone away.
fn wait_for_retry(inbox: &mpsc::Receiver<Message>) -> bool {
    loop {
        match inbox.recv_timeout(RETRY_INTERVAL) {
            Ok(Message::Command(Command::Rediscover | Command::Refresh)) => return true,
            Ok(_) => continue,
            Err(RecvTimeoutError::Timeout) => return true,
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
}

/// A connection to one discovered Sonos household.
struct Session {
    system: SonosSystem,
    /// UPnP subscriptions, kept alive for as long as they are held here.
    watches: Vec<Box<dyn Any>>,
    /// The topology the current subscriptions were made for.
    watched: BTreeSet<String>,
    /// Speakers bonded into another speaker's room, which are not rooms
    /// themselves. Bonding changes rarely, so this is read when the session
    /// starts and whenever the topology changes.
    hidden: HashSet<SpeakerId>,
    /// Every speaker's network details, and whether the UI has seen them.
    network: Vec<NetworkNode>,
    network_sent: bool,
    /// Each room's play mode and place in its track, which speakers have to
    /// be asked for and so are kept between asking.
    modes: HashMap<SpeakerId, PlayMode>,
    progress: HashMap<SpeakerId, Progress>,
    /// Whether something has happened that could have changed those.
    playback_moved: bool,
}

impl Session {
    fn connect(inbox: &mpsc::Sender<Message>) -> Result<Self> {
        let system = SonosSystem::new().context("discovery failed")?;

        // The iterator only sees changes made after it was created, so take it
        // before subscribing. It ends when the system is dropped, which is
        // what stops this thread at the end of the session.
        let changes = system.iter();
        let inbox = inbox.clone();
        thread::Builder::new()
            .name("sonos-events".into())
            .spawn(move || {
                for _ in changes {
                    if inbox.send(Message::SpeakerChanged).is_err() {
                        break;
                    }
                }
            })
            .context("failed to start the Sonos event thread")?;

        Ok(Self {
            system,
            watches: Vec::new(),
            watched: BTreeSet::new(),
            hidden: HashSet::new(),
            network: Vec::new(),
            network_sent: false,
            modes: HashMap::new(),
            progress: HashMap::new(),
            playback_moved: false,
        })
    }

    fn serve(
        &mut self,
        inbox: &mpsc::Receiver<Message>,
        updates: &async_channel::Sender<Update>,
    ) -> SessionEnd {
        let mut fresh = true;
        loop {
            let rooms = self.rooms(fresh);
            tracing::debug!(?rooms, fresh, "publishing rooms");
            if updates.send_blocking(Update::Rooms(rooms)).is_err() {
                return SessionEnd::Shutdown;
            }
            if !self.network_sent {
                self.network_sent = true;
                let update = Update::Network(self.network.clone());
                if updates.send_blocking(update).is_err() {
                    return SessionEnd::Shutdown;
                }
            }

            let Ok(first) = inbox.recv() else {
                return SessionEnd::Shutdown;
            };
            let batch = coalesce(std::iter::once(first).chain(inbox.try_iter()));

            fresh = false;
            for message in batch {
                match message {
                    Message::SpeakerChanged => {}
                    Message::Command(Command::Rediscover) => return SessionEnd::Rediscover,
                    Message::Command(Command::Refresh) => fresh = true,
                    Message::Command(Command::LoadNetwork) => self.read_topology(),
                    Message::Command(command) => {
                        let result = self.execute(&command);
                        if command.regroups() {
                            thread::sleep(REGROUP_SETTLE);
                            fresh = true;
                        }
                        if command.moves_playback() {
                            self.playback_moved = true;
                        }
                        let update = match result {
                            Ok(()) => self.answer(&command),
                            Err(error) => {
                                tracing::warn!("{command:?} failed: {error:#}");
                                // Show what the speaker really did, not what
                                // we hoped.
                                fresh = true;
                                Some(Update::CommandFailed(describe_failure(&command)))
                            }
                        };
                        if let Some(update) = update
                            && updates.send_blocking(update).is_err()
                        {
                            return SessionEnd::Shutdown;
                        }
                    }
                }
            }
        }
    }

    /// What a command that asks for something is answered with. Changes to a
    /// queue or an alarm are answered with the list as it now stands.
    fn answer(&self, command: &Command) -> Option<Update> {
        let answer = match command {
            Command::LoadMedia => self.library().map(Update::Media),
            Command::LoadQueue(room)
            | Command::RemoveQueueTrack(room, _)
            | Command::MoveQueueTrack { room, .. }
            | Command::ClearQueue(room) => self.queue(room).map(|tracks| Update::Queue {
                room: room.clone(),
                tracks,
            }),
            Command::LoadSound(speaker) => self.sound(speaker).map(|settings| Update::Sound {
                speaker: speaker.clone(),
                settings,
            }),
            Command::Browse(id) => self.browse(id).map(|items| Update::Browsed {
                id: id.clone(),
                items,
            }),
            Command::LoadAlarms
            | Command::SetAlarmEnabled(..)
            | Command::SaveAlarm(_)
            | Command::RemoveAlarm(_) => self.alarms().map(Update::Alarms),
            _ => return None,
        };
        Some(answer.unwrap_or_else(|error| {
            tracing::warn!("could not answer {command:?}: {error:#}");
            Update::CommandFailed(describe_failure(command))
        }))
    }

    fn execute(&self, command: &Command) -> Result<()> {
        match command {
            Command::Refresh
            | Command::Rediscover
            | Command::LoadMedia
            | Command::LoadNetwork
            | Command::LoadQueue(_)
            | Command::LoadSound(_)
            | Command::Browse(_)
            | Command::LoadAlarms => {}
            Command::Seek(room, seconds) => {
                let target = SeekTarget::Time(model::upnp_duration(*seconds));
                self.coordinator(room)?.seek(target)?;
            }
            Command::SetPlayMode(room, mode) => {
                self.coordinator(room)?
                    .set_play_mode(sdk_play_mode(*mode))?;
            }
            Command::PauseAll => {
                let mut failure = None;
                for group in self.system.groups() {
                    let Some(coordinator) = group.coordinator() else {
                        continue;
                    };
                    let playing = coordinator
                        .playback_state
                        .get()
                        .is_some_and(|state| transport(&state).is_active());
                    if playing && let Err(error) = coordinator.pause() {
                        failure.get_or_insert(error);
                    }
                }
                if let Some(error) = failure {
                    return Err(error.into());
                }
            }
            Command::GroupAll(room) => {
                let group = self.group(room)?;
                let mut failure = None;
                for speaker in self.system.speakers() {
                    let outside = !group.member_ids.contains(&speaker.id)
                        && model::plays_audio(&speaker.model_name)
                        && !self.hidden.contains(&model_id(&speaker.id));
                    if outside && let Err(error) = speaker.join_group(&group) {
                        failure.get_or_insert(error);
                    }
                }
                if let Some(error) = failure {
                    return Err(error.into());
                }
            }
            Command::ApplyScene(scene) => self.apply_scene(scene)?,
            Command::PlayQueueTrack(room, track) => {
                let coordinator = self.coordinator(room)?;
                // The room may be playing a stream; point it back at its queue.
                let queue = format!("x-rincon-queue:{}#0", coordinator.id.as_str());
                coordinator.set_av_transport_uri(&queue, "")?;
                coordinator.seek(SeekTarget::Track(*track))?;
                coordinator.play()?;
            }
            Command::RemoveQueueTrack(room, track) => {
                self.coordinator(room)?
                    .remove_track_from_queue(&queue::object_id(*track), 0)?;
            }
            Command::MoveQueueTrack { room, from, to } => {
                let arguments = format!(
                    "<InstanceID>0</InstanceID><StartingIndex>{from}</StartingIndex>\
                     <NumberOfTracks>1</NumberOfTracks><InsertBefore>{}</InsertBefore>\
                     <UpdateID>0</UpdateID>",
                    queue::insert_before(*from, *to)
                );
                let ip = self.coordinator(room)?.ip.to_string();
                http::call(
                    &ip,
                    Service::AvTransport,
                    "ReorderTracksInQueue",
                    &arguments,
                )?;
            }
            Command::ClearQueue(room) => {
                self.coordinator(room)?.remove_all_tracks_from_queue()?;
            }
            Command::SaveQueue { room, title } => {
                // No object ID: a new playlist, never one written over.
                self.coordinator(room)?.save_queue(title, "")?;
            }
            Command::SetSound(speaker, change) => {
                let device = self.speaker(speaker)?;
                match *change {
                    SoundChange::Bass(level) => device.set_bass(level.clamp(-10, 10))?,
                    SoundChange::Treble(level) => device.set_treble(level.clamp(-10, 10))?,
                    SoundChange::Loudness(on) => device.set_loudness(on)?,
                    other => {
                        if let Some((kind, value)) = other.eq() {
                            let arguments = format!(
                                "<InstanceID>0</InstanceID><EQType>{kind}</EQType>\
                                 <DesiredValue>{value}</DesiredValue>"
                            );
                            let ip = device.ip.to_string();
                            http::call(&ip, Service::RenderingControl, "SetEQ", &arguments)?;
                        }
                    }
                }
            }
            Command::SetCrossfade(speaker, on) => {
                self.coordinator(speaker)?.set_crossfade_mode(*on)?;
            }
            Command::SetSleepTimer(speaker, minutes) => {
                let coordinator = self.coordinator(speaker)?;
                if *minutes == 0 {
                    coordinator.cancel_sleep_timer()?;
                } else {
                    let duration = format!("{:02}:{:02}:00", minutes / 60, minutes % 60);
                    coordinator.configure_sleep_timer(&duration)?;
                }
            }
            Command::PlayTv(speaker) => {
                let device = self.speaker(speaker)?;
                let television = format!("x-sonos-htastream:{}:spdif", device.id.as_str());
                device.set_av_transport_uri(&television, "")?;
                device.play()?;
            }
            Command::SetAlarmEnabled(alarm, enabled) => {
                let arguments = alarm.update_arguments(*enabled);
                http::call(
                    &self.any_ip()?,
                    Service::AlarmClock,
                    "UpdateAlarm",
                    &arguments,
                )?;
            }
            Command::SaveAlarm(alarm) => {
                let (action, arguments) = if alarm.is_new() {
                    ("CreateAlarm", alarm.create_arguments())
                } else {
                    ("UpdateAlarm", alarm.update_arguments(alarm.enabled))
                };
                http::call(&self.any_ip()?, Service::AlarmClock, action, &arguments)?;
            }
            Command::RemoveAlarm(id) => {
                let arguments = format!("<ID>{}</ID>", xml::escape(id));
                http::call(
                    &self.any_ip()?,
                    Service::AlarmClock,
                    "DestroyAlarm",
                    &arguments,
                )?;
            }
            Command::PlayMedia { room, item } => self.play(room, item)?,
            Command::TogglePlayback(room) => {
                let coordinator = self.coordinator(room)?;
                let playing = coordinator
                    .playback_state
                    .get()
                    .is_some_and(|state| transport(&state).is_active());
                if playing {
                    coordinator.pause()?;
                } else {
                    coordinator.play()?;
                }
            }
            Command::Next(room) => self.coordinator(room)?.next()?,
            Command::Previous(room) => self.coordinator(room)?.previous()?,
            Command::SetVolume(room, volume) => {
                let group = self.group(room)?;
                let volume = (*volume).min(100);
                // Bonded speakers follow the one they are bonded to.
                let speakers: Vec<sonos_sdk::Speaker> = group
                    .members()
                    .into_iter()
                    .filter(|speaker| !self.hidden.contains(&model_id(&speaker.id)))
                    .collect();

                if speakers.len() > 1 {
                    // Sonos's own group volume shifts every speaker by the
                    // same amount, keeping any differences between them. This
                    // slider is the one that evens them out: each speaker is
                    // set to the same level. Every speaker is tried even if
                    // one fails, so a single offline room does not leave the
                    // rest behind.
                    let mut failure = None;
                    for speaker in &speakers {
                        if let Err(error) = speaker.set_volume(volume) {
                            failure.get_or_insert(error);
                        }
                    }
                    let _ = group.volume.fetch();
                    if let Some(error) = failure {
                        return Err(error.into());
                    }
                } else {
                    group.set_volume(u16::from(volume))?;
                }
            }
            Command::SetMuted(room, muted) => {
                let group = self.group(room)?;
                group.set_mute(*muted)?;
                for member in group.members() {
                    let _ = member.mute.fetch();
                }
            }
            Command::SetSpeakerVolume(speaker, volume) => {
                self.speaker(speaker)?.set_volume((*volume).min(100))?;
                // And one speaker's volume moves its group's.
                if let Ok(group) = self.group(speaker) {
                    let _ = group.volume.fetch();
                }
            }
            Command::SetSpeakerMuted(speaker, muted) => {
                self.speaker(speaker)?.set_mute(*muted)?;
                if let Ok(group) = self.group(speaker) {
                    let _ = group.mute.fetch();
                }
            }
            Command::Join { speaker, room } => {
                let group = self.group(room)?;
                if !group.member_ids.contains(&sdk_id(speaker)) {
                    self.speaker(speaker)?.join_group(&group)?;
                }
            }
            Command::Leave(speaker) => {
                self.speaker(speaker)?.leave_group()?;
            }
        }
        Ok(())
    }

    /// Plays a library item in a room.
    ///
    /// A single stream replaces what the room is playing. A collection is
    /// added to the room's queue, after the current track and without
    /// discarding what was already queued, and playback jumps to it.
    fn play(&self, room: &SpeakerId, item: &MediaItem) -> Result<()> {
        let coordinator = self.coordinator(room)?;
        if item.collection {
            let added = coordinator.add_uri_to_queue(&item.uri, &item.metadata, 0, true)?;
            let queue = format!("x-rincon-queue:{}#0", coordinator.id.as_str());
            coordinator.set_av_transport_uri(&queue, "")?;
            coordinator.seek(SeekTarget::Track(added.first_track_number_enqueued))?;
        } else {
            coordinator.set_av_transport_uri(&item.uri, &item.metadata)?;
        }
        coordinator.play()?;
        Ok(())
    }

    /// Puts rooms together, and at the volumes, a saved scene has them, then
    /// starts what the scene is set to play.
    ///
    /// The scene's first room is the one the group is built around. Rooms
    /// playing with it that the scene does not name are sent off on their
    /// own. A room that is switched off is skipped, and reported once the
    /// rest has been done.
    fn apply_scene(&self, scene: &Scene) -> Result<()> {
        let Some(first) = scene.rooms.first() else {
            return Ok(());
        };
        let lead = SpeakerId(first.id.clone());
        let wanted: HashSet<SpeakerId> = scene
            .rooms
            .iter()
            .map(|room| SpeakerId(room.id.clone()))
            .collect();

        // A room playing along with another has to leave before it can lead.
        if self.group(&lead)?.coordinator_id != sdk_id(&lead) {
            self.speaker(&lead)?.leave_group()?;
            thread::sleep(REGROUP_SETTLE);
        }
        let group = self.group(&lead)?;
        if group.coordinator_id != sdk_id(&lead) {
            return Err(anyhow!("{lead} is still playing along with another room"));
        }

        let mut failure: Option<anyhow::Error> = None;
        for member in group.members() {
            let id = model_id(&member.id);
            if !wanted.contains(&id)
                && !self.hidden.contains(&id)
                && let Err(error) = member.leave_group()
            {
                failure.get_or_insert(error.into());
            }
        }
        for room in &scene.rooms {
            let id = SpeakerId(room.id.clone());
            let result = self.speaker(&id).and_then(|speaker| {
                if !group.member_ids.contains(&speaker.id) {
                    speaker.join_group(&group)?;
                }
                speaker.set_volume(room.volume.min(100))?;
                Ok(())
            });
            if let Err(error) = result {
                failure.get_or_insert(error);
            }
        }
        // The volumes are set first, so nothing starts at the wrong one.
        if let Some(item) = &scene.plays
            && let Err(error) = self.play(&lead, item)
        {
            failure.get_or_insert(error);
        }
        failure.map_or(Ok(()), Err)
    }

    /// The address of a speaker that can answer for the whole household.
    fn any_ip(&self) -> Result<String> {
        self.system
            .speakers()
            .into_iter()
            .find(|speaker| model::plays_audio(&speaker.model_name))
            .map(|speaker| speaker.ip.to_string())
            .ok_or_else(|| anyhow!("there is no speaker to ask"))
    }

    /// Reads the household's favourites, saved playlists and radio stations.
    /// Any speaker can answer; they all hold the same library.
    fn library(&self) -> Result<Library> {
        let ip = self.any_ip()?;

        let favourites = media::items(&http::browse(&ip, media::FAVOURITES)?, &ip);
        // The rest is optional: a household without any still has favourites.
        let listed = |object: &str| {
            http::browse(&ip, object)
                .map(|response| media::items(&response, &ip))
                .unwrap_or_default()
        };
        Ok(Library {
            favourites,
            playlists: listed(media::PLAYLISTS),
            radio: listed(media::RADIO),
            music_library: http::browse_up_to(&ip, media::LIBRARY_ALBUMS, 1)
                .is_ok_and(|response| media::has_entries(&response)),
        })
    }

    /// Lists the inside of a music library container.
    fn browse(&self, id: &str) -> Result<Vec<MediaItem>> {
        let ip = self.any_ip()?;
        let response = http::browse_up_to(&ip, id, 500)?;
        let mut items = media::library_items(&response, &ip);
        // Containers and tracks arrive separately; a listing reads by name.
        items.sort_by_key(|item| item.title.to_lowercase());
        Ok(items)
    }

    /// Reads what a room has queued.
    fn queue(&self, room: &SpeakerId) -> Result<Vec<QueueTrack>> {
        let ip = self.coordinator(room)?.ip.to_string();
        let response = http::browse_up_to(&ip, queue::QUEUE, queue::LIMIT)?;
        Ok(queue::tracks(&response, &ip))
    }

    fn alarms(&self) -> Result<Vec<Alarm>> {
        let response = http::call(&self.any_ip()?, Service::AlarmClock, "ListAlarms", "")?;
        Ok(alarms::alarms(&response))
    }

    /// Reads how one speaker is set up to sound, and the crossfade and sleep
    /// timer of whatever it is playing with.
    fn sound(&self, speaker: &SpeakerId) -> Result<SoundSettings> {
        const INSTANCE: &str = "<InstanceID>0</InstanceID>";
        let device = self.speaker(speaker)?;
        let ip = device.ip.to_string();
        let rendering = |action: &str, arguments: &str| {
            http::call(&ip, Service::RenderingControl, action, arguments)
        };
        // Speakers refuse the settings they do not have, which is how the
        // absence of one is found out.
        let eq = |kind: &str| {
            rendering("GetEQ", &format!("{INSTANCE}<EQType>{kind}</EQType>"))
                .ok()
                .and_then(|response| sound::number(&response, "CurrentValue"))
        };
        let master = format!("{INSTANCE}<Channel>Master</Channel>");
        let home_theatre = model::is_home_theatre(&device.model_name);
        let has_sub = self.network.iter().any(|node| {
            node.bonded_to.as_ref() == Some(speaker)
                && node.role == Some(network::Role::Sub)
                && !node.missing
        });

        let bass = sound::number(&rendering("GetBass", INSTANCE)?, "CurrentBass");
        let treble = sound::number(&rendering("GetTreble", INSTANCE)?, "CurrentTreble");
        let loudness = sound::flag(&rendering("GetLoudness", &master)?, "CurrentLoudness");

        let coordinator = self.coordinator(speaker)?.ip.to_string();
        let transport = |action: &str, element: &str| {
            http::call(&coordinator, Service::AvTransport, action, INSTANCE)
                .ok()
                .and_then(|response| xml::element(&response, element).map(str::to_owned))
        };
        let crossfade = transport("GetCrossfadeMode", "CrossfadeMode");
        let sleep = transport(
            "GetRemainingSleepTimerDuration",
            "RemainingSleepTimerDuration",
        );

        Ok(SoundSettings {
            bass: bass.unwrap_or(0).clamp(-10, 10) as i8,
            treble: treble.unwrap_or(0).clamp(-10, 10) as i8,
            loudness: loudness.unwrap_or(false),
            night_mode: home_theatre
                .then(|| eq(sound::NIGHT_MODE))
                .flatten()
                .map(|value| value != 0),
            speech_enhancement: home_theatre
                .then(|| eq(sound::SPEECH_ENHANCEMENT))
                .flatten()
                .map(|value| value != 0),
            sub_level: has_sub
                .then(|| eq(sound::SUB_LEVEL))
                .flatten()
                .map(|value| value.clamp(-15, 15) as i8),
            crossfade: crossfade.is_some_and(|value| value.trim() == "1"),
            // Rounded up, so a timer with seconds left still shows a minute.
            sleep_minutes: sleep
                .and_then(|value| model::parse_duration(&value))
                .filter(|seconds| *seconds > 0)
                .map(|seconds| seconds.div_ceil(60)),
        })
    }

    /// Reads which speakers exist, how they are connected, and which are
    /// bonded into another speaker's room.
    fn read_topology(&mut self) {
        let Some(speaker) = self.system.speakers().into_iter().next() else {
            return;
        };
        match http::zone_group_state(&speaker.ip.to_string()) {
            Ok(state) => {
                // The state manager knows every device discovery found,
                // including the bonded ones that are not rooms.
                let models: std::collections::HashMap<String, String> = self
                    .system
                    .state_manager()
                    .speaker_infos()
                    .into_iter()
                    .map(|info| (info.id.as_str().to_owned(), info.model_name))
                    .collect();
                let mut nodes = network::nodes(&state);
                for node in &mut nodes {
                    node.model = models
                        .get(&node.id.0)
                        .filter(|model| !model.is_empty())
                        .cloned();
                }
                // Network equipment is not a speaker, but it is very much
                // part of the network, so it stays in this list.
                network::sort(&mut nodes);
                self.hidden = nodes
                    .iter()
                    .filter(|node| node.bonded)
                    .map(|node| node.id.clone())
                    .collect();
                self.network = nodes;
                self.network_sent = false;
            }
            // Keep the previous answer: bonded speakers then show up as
            // extra members at worst.
            Err(error) => tracing::debug!("could not read the topology: {error:#}"),
        }
    }

    fn group(&self, room: &SpeakerId) -> Result<Group> {
        self.system
            .group_for_speaker(&sdk_id(room))
            .ok_or_else(|| anyhow!("room {room} is no longer available"))
    }

    fn speaker(&self, speaker: &SpeakerId) -> Result<sonos_sdk::Speaker> {
        self.system
            .speaker_by_id(&sdk_id(speaker))
            .ok_or_else(|| anyhow!("speaker {speaker} is no longer available"))
    }

    fn coordinator(&self, room: &SpeakerId) -> Result<sonos_sdk::Speaker> {
        self.group(room)?
            .coordinator()
            .ok_or_else(|| anyhow!("room {room} has no coordinator"))
    }

    /// Builds the room list, subscribing to changes for any new topology.
    ///
    /// With `fresh` set, values are read from the speakers; otherwise the
    /// cache (kept current by the subscriptions) is used and the network is
    /// only touched for values that have never been seen.
    fn rooms(&mut self, fresh: bool) -> Vec<Room> {
        let groups = self.system.groups();
        self.watch(&groups);

        let asked = fresh || std::mem::take(&mut self.playback_moved);
        let mut rooms: Vec<Room> = Vec::with_capacity(groups.len());
        for group in &groups {
            if let Some(mut room) = self.room(group, fresh) {
                self.read_playback(group, &mut room, asked);
                rooms.push(room);
            }
        }
        // Rooms that have gone take what was remembered about them along.
        self.modes
            .retain(|id, _| rooms.iter().any(|room| &room.id == id));
        self.progress
            .retain(|id, _| rooms.iter().any(|room| &room.id == id));
        model::sort_rooms(&mut rooms);
        rooms
    }

    /// Fills in a room's play mode and its place in the current track.
    ///
    /// Speakers do not announce either, so both are asked for: the place
    /// whenever the room is playing, since it is always moving, and the mode
    /// when `asked` says something may have changed it.
    fn read_playback(&mut self, group: &Group, room: &mut Room, asked: bool) {
        const INSTANCE: &str = "<InstanceID>0</InstanceID>";
        let Some(coordinator) = group.coordinator() else {
            return;
        };
        let ip = coordinator.ip.to_string();
        let ask = |action: &str| http::call(&ip, Service::AvTransport, action, INSTANCE).ok();

        if (asked || !self.modes.contains_key(&room.id))
            && let Some(response) = ask("GetTransportSettings")
            && let Some(mode) = xml::element(&response, "PlayMode")
        {
            self.modes
                .insert(room.id.clone(), PlayMode::from_upnp(mode));
        }
        room.mode = self.modes.get(&room.id).copied().unwrap_or_default();

        let idle = room.transport == Transport::Stopped && room.now_playing.is_none();
        if idle {
            self.progress.remove(&room.id);
        } else if (asked || room.transport.is_active() || !self.progress.contains_key(&room.id))
            && let Some(response) = ask("GetPositionInfo")
        {
            let seconds = |element: &str| {
                xml::element(&response, element)
                    .and_then(model::parse_duration)
                    .unwrap_or(0)
            };
            let progress = Progress {
                elapsed: seconds("RelTime"),
                duration: seconds("TrackDuration"),
                track: sound::number(&response, "Track").map_or(0, |track| track.max(0) as u32),
            };
            self.progress.insert(room.id.clone(), progress);
        }
        room.progress = self.progress.get(&room.id).copied();
    }

    /// Subscribes to everything a room displays. Grouping changes replace the
    /// group handles, so the subscriptions are rebuilt whenever the topology
    /// differs from the one last subscribed to.
    fn watch(&mut self, groups: &[Group]) {
        let topology: BTreeSet<String> = groups
            .iter()
            .map(|group| format!("{}/{}", group.id, group.member_ids.len()))
            .collect();
        if topology == self.watched {
            return;
        }

        self.read_topology();

        let mut watches: Vec<Box<dyn Any>> = Vec::new();
        let mut keep = |watch: Result<Box<dyn Any>, sonos_sdk::SdkError>| match watch {
            Ok(handle) => watches.push(handle),
            // Without a subscription the room still works; it just only
            // updates on refresh.
            Err(error) => tracing::debug!("could not subscribe to a property: {error}"),
        };

        for group in groups {
            keep(group.volume.watch().map(|handle| Box::new(handle) as _));
            keep(group.mute.watch().map(|handle| Box::new(handle) as _));
            // Within a group, each speaker's own volume is shown too.
            if group.member_ids.len() > 1 {
                for member in group.members() {
                    keep(member.volume.watch().map(|handle| Box::new(handle) as _));
                    keep(member.mute.watch().map(|handle| Box::new(handle) as _));
                }
            }
            if let Some(coordinator) = group.coordinator() {
                keep(
                    coordinator
                        .playback_state
                        .watch()
                        .map(|handle| Box::new(handle) as _),
                );
                keep(
                    coordinator
                        .current_track
                        .watch()
                        .map(|handle| Box::new(handle) as _),
                );
            }
            for member in group.members() {
                keep(
                    member
                        .group_membership
                        .watch()
                        .map(|handle| Box::new(handle) as _),
                );
            }
        }

        // Replacing the old handles after the new ones exist means properties
        // present in both topologies never lose their subscription.
        self.watches = watches;
        self.watched = topology;
    }
}

fn model_id(speaker: &SdkSpeakerId) -> SpeakerId {
    SpeakerId(speaker.as_str().to_owned())
}

fn sdk_id(speaker: &SpeakerId) -> SdkSpeakerId {
    SdkSpeakerId::new(speaker.0.clone())
}

impl Session {
    fn room(&self, group: &Group, fresh: bool) -> Option<Room> {
        let coordinator = group.coordinator()?;
        if !model::plays_audio(&coordinator.model_name) {
            return None;
        }

        // Speakers playing together each keep a volume of their own, under
        // the group's. A room on its own has only the one.
        let grouped = group
            .members()
            .iter()
            .filter(|speaker| {
                !self
                    .hidden
                    .contains(&SpeakerId(speaker.id.as_str().to_owned()))
            })
            .count()
            > 1;
        let member = |speaker: &sonos_sdk::Speaker| {
            let member = Member::new(speaker.id.as_str(), speaker.name.clone())
                .with_model(speaker.model_name.clone());
            if !grouped {
                return member;
            }
            let volume = read(fresh, || speaker.volume.get(), || speaker.volume.fetch());
            let muted = read(fresh, || speaker.mute.get(), || speaker.mute.fetch());
            member.with_volume(
                volume.map_or(0, |volume| volume.0.min(100)),
                muted.is_some_and(|muted| muted.0),
            )
        };
        let others = group
            .members()
            .into_iter()
            .filter(|speaker| speaker.id != coordinator.id)
            .map(|speaker| member(&speaker))
            .filter(|member| !self.hidden.contains(&member.id));
        let members = model::members(member(&coordinator), others);

        let state = read(
            fresh,
            || coordinator.playback_state.get(),
            || coordinator.playback_state.fetch(),
        );
        let track = read(
            fresh,
            || coordinator.current_track.get(),
            || coordinator.current_track.fetch(),
        );
        let volume = read(fresh, || group.volume.get(), || group.volume.fetch());
        let muted = read(fresh, || group.mute.get(), || group.mute.fetch());

        if let Some(track) = &track {
            // The scheme alone: enough to see what kind of source this is.
            let scheme = track.uri.as_deref().and_then(|uri| uri.split(':').next());
            tracing::debug!(room = %coordinator.name, ?scheme, "current source");
        }
        let now_playing = track.as_ref().and_then(|track| {
            NowPlaying::from_metadata(
                track.title.as_deref(),
                track.artist.as_deref(),
                track.album.as_deref(),
                track.uri.as_deref(),
            )
        });
        // A line-in is named after the speaker it is plugged into.
        let now_playing = now_playing.map(|playing| {
            let socket = match &playing.source {
                model::Source::LineIn(id) => self.system.speaker_by_id(&sdk_id(id)),
                _ => None,
            };
            let name = socket.map(|speaker| model::room_name(&speaker.name).to_owned());
            playing.named_after(name.as_deref())
        });

        Some(Room {
            id: SpeakerId(coordinator.id.as_str().to_owned()),
            members,
            transport: state.as_ref().map(transport).unwrap_or_default(),
            art_url: track.as_ref().and_then(|track| {
                model::art_url(&coordinator.ip.to_string(), track.album_art_uri.as_deref())
            }),
            now_playing,
            volume: volume.map_or(0, |volume| volume.0.min(100) as u8),
            muted: muted.is_some_and(|muted| muted.0),
            mode: PlayMode::default(),
            progress: None,
        })
    }
}

/// Reads a property, preferring the network when `fresh` and the cache
/// otherwise, and falling back to the other source if the first has nothing.
fn read<T, E>(
    fresh: bool,
    cached: impl Fn() -> Option<T>,
    fetch: impl Fn() -> Result<T, E>,
) -> Option<T> {
    if fresh {
        fetch().ok().or_else(cached)
    } else {
        cached().or_else(|| fetch().ok())
    }
}

fn transport(state: &PlaybackState) -> Transport {
    match state {
        PlaybackState::Playing => Transport::Playing,
        PlaybackState::Paused => Transport::Paused,
        PlaybackState::Stopped => Transport::Stopped,
        PlaybackState::Transitioning => Transport::Transitioning,
    }
}

fn sdk_play_mode(mode: PlayMode) -> sonos_sdk::PlayMode {
    use sonos_sdk::PlayMode as Sdk;
    match (mode.shuffle, mode.repeat) {
        (false, Repeat::Off) => Sdk::Normal,
        (false, Repeat::All) => Sdk::RepeatAll,
        (false, Repeat::One) => Sdk::RepeatOne,
        (true, Repeat::Off) => Sdk::ShuffleNoRepeat,
        (true, Repeat::All) => Sdk::Shuffle,
        (true, Repeat::One) => Sdk::ShuffleRepeatOne,
    }
}

fn describe_failure(command: &Command) -> String {
    let action = match command {
        Command::Refresh | Command::Rediscover => "refresh",
        Command::TogglePlayback(_) => "change playback",
        Command::Next(_) => "skip forward",
        Command::Previous(_) => "skip back",
        Command::SetVolume(..) | Command::SetSpeakerVolume(..) => "change the volume",
        Command::SetMuted(..) | Command::SetSpeakerMuted(..) => "change mute",
        Command::Join { .. } => "group those rooms",
        Command::Leave(_) => "ungroup that room",
        Command::PlayMedia { .. } => "play that",
        Command::LoadMedia => "read your favourites",
        Command::LoadNetwork => "read the network details",
        Command::Seek(..) => "move within the track",
        Command::SetPlayMode(..) => "change shuffle or repeat",
        Command::PauseAll => "pause every room",
        Command::GroupAll(_) => "group every room",
        Command::ApplyScene(_) => "set up that scene",
        Command::LoadQueue(_) => "read the queue",
        Command::PlayQueueTrack(..) => "play that track",
        Command::RemoveQueueTrack(..) | Command::MoveQueueTrack { .. } | Command::ClearQueue(_) => {
            "change the queue"
        }
        Command::SaveQueue { .. } => "save the queue as a playlist",
        Command::LoadSound(_) => "read the sound settings",
        Command::SetSound(..) | Command::SetCrossfade(..) => "change the sound",
        Command::SetSleepTimer(..) => "set the sleep timer",
        Command::PlayTv(_) => "switch to the television",
        Command::Browse(_) => "read the music library",
        Command::LoadAlarms => "read the alarms",
        Command::SetAlarmEnabled(..) => "change that alarm",
        Command::SaveAlarm(_) => "save that alarm",
        Command::RemoveAlarm(_) => "remove that alarm",
    };
    format!("Couldn't {action}. The speaker may be offline or have nothing queued.")
}

/// Collapses a burst of queued messages into the work actually worth doing.
///
/// Dragging a volume slider queues a command per step; only the final value
/// for each room matters, and sending the rest would make the speaker lag
/// behind the pointer. Change notifications and refreshes are idempotent, so
/// one of each is enough. Everything else keeps its order.
fn coalesce(messages: impl IntoIterator<Item = Message>) -> Vec<Message> {
    let mut batch: Vec<Message> = Vec::new();
    for message in messages {
        let duplicate = batch.iter().position(|queued| match (queued, &message) {
            (
                Message::Command(Command::SetVolume(queued, _)),
                Message::Command(Command::SetVolume(new, _)),
            )
            | (
                Message::Command(Command::SetSpeakerVolume(queued, _)),
                Message::Command(Command::SetSpeakerVolume(new, _)),
            ) => queued == new,
            (
                Message::Command(Command::SetSound(queued, old)),
                Message::Command(Command::SetSound(new, change)),
            ) => queued == new && old.same_setting(*change),
            (
                Message::SpeakerChanged | Message::Command(Command::Refresh),
                Message::SpeakerChanged | Message::Command(Command::Refresh),
            ) => queued == &message,
            _ => false,
        });
        if let Some(index) = duplicate {
            batch.remove(index);
        }
        batch.push(message);
    }
    batch
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(id: &str) -> SpeakerId {
        SpeakerId(id.to_owned())
    }

    fn command(command: Command) -> Message {
        Message::Command(command)
    }

    #[test]
    fn only_the_last_volume_per_room_survives() {
        let batch = coalesce([
            command(Command::SetVolume(room("a"), 10)),
            command(Command::SetVolume(room("b"), 40)),
            command(Command::SetVolume(room("a"), 11)),
            command(Command::SetVolume(room("a"), 12)),
        ]);
        assert_eq!(
            batch,
            vec![
                command(Command::SetVolume(room("b"), 40)),
                command(Command::SetVolume(room("a"), 12)),
            ]
        );
    }

    #[test]
    fn a_speaker_and_its_group_keep_separate_volume_commands() {
        let batch = coalesce([
            command(Command::SetSpeakerVolume(room("a"), 10)),
            command(Command::SetVolume(room("a"), 40)),
            command(Command::SetSpeakerVolume(room("a"), 12)),
            command(Command::SetSpeakerVolume(room("b"), 5)),
        ]);
        assert_eq!(
            batch,
            vec![
                command(Command::SetVolume(room("a"), 40)),
                command(Command::SetSpeakerVolume(room("a"), 12)),
                command(Command::SetSpeakerVolume(room("b"), 5)),
            ]
        );
    }

    #[test]
    fn only_the_last_value_of_each_sound_setting_survives() {
        let batch = coalesce([
            command(Command::SetSound(room("a"), SoundChange::Bass(1))),
            command(Command::SetSound(room("a"), SoundChange::Treble(2))),
            command(Command::SetSound(room("b"), SoundChange::Bass(3))),
            command(Command::SetSound(room("a"), SoundChange::Bass(4))),
        ]);
        assert_eq!(
            batch,
            vec![
                command(Command::SetSound(room("a"), SoundChange::Treble(2))),
                command(Command::SetSound(room("b"), SoundChange::Bass(3))),
                command(Command::SetSound(room("a"), SoundChange::Bass(4))),
            ]
        );
    }

    #[test]
    fn commands_know_what_they_disturb() {
        assert!(Command::GroupAll(room("a")).regroups());
        assert!(!Command::PauseAll.regroups());
        assert!(Command::Seek(room("a"), 30).moves_playback());
        assert!(!Command::SetVolume(room("a"), 30).moves_playback());
        assert_eq!(
            sdk_play_mode(PlayMode::from_upnp("SHUFFLE_NOREPEAT")).to_string(),
            "SHUFFLE_NOREPEAT"
        );
    }

    #[test]
    fn repeated_notifications_and_refreshes_collapse() {
        let batch = coalesce([
            Message::SpeakerChanged,
            command(Command::Refresh),
            Message::SpeakerChanged,
            command(Command::Refresh),
        ]);
        assert_eq!(
            batch,
            vec![Message::SpeakerChanged, command(Command::Refresh)]
        );
    }

    #[test]
    fn discrete_commands_are_never_dropped() {
        let skips = [
            command(Command::Next(room("a"))),
            command(Command::Next(room("a"))),
            command(Command::TogglePlayback(room("a"))),
            command(Command::TogglePlayback(room("a"))),
        ];
        assert_eq!(coalesce(skips.clone()), skips);
    }

    #[test]
    fn read_prefers_the_requested_source_and_falls_back() {
        let ok = || Ok::<_, ()>(2);
        let err = || Err::<i32, ()>(());

        assert_eq!(read(true, || Some(1), ok), Some(2));
        assert_eq!(read(false, || Some(1), ok), Some(1));
        assert_eq!(read(true, || Some(1), err), Some(1));
        assert_eq!(read(false, || None, ok), Some(2));
        assert_eq!(read(false, || None, err), None);
    }
}
