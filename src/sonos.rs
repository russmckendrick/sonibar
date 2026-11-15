//! The Sonos worker.
//!
//! `sonos-sdk` is synchronous: discovery and every command block on the
//! network. All of it therefore runs on one dedicated thread, which the UI
//! talks to over channels. The UI sends [`Command`]s and receives [`Update`]s;
//! it never blocks on a speaker.

use std::any::Any;
use std::collections::{BTreeSet, HashSet};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow};
use sonos_sdk::{Group, PlaybackState, SeekTarget, SonosSystem, SpeakerId as SdkSpeakerId};

use crate::http;
use crate::media::{self, Library, MediaItem};
use crate::model::{self, Member, NowPlaying, Room, SpeakerId, Transport};
use crate::network::{self, NetworkNode};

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
                    Message::Command(Command::LoadMedia) => {
                        let update = match self.library() {
                            Ok(library) => Update::Media(library),
                            Err(error) => {
                                tracing::warn!("could not read the media library: {error:#}");
                                Update::CommandFailed(describe_failure(&Command::LoadMedia))
                            }
                        };
                        if updates.send_blocking(update).is_err() {
                            return SessionEnd::Shutdown;
                        }
                    }
                    Message::Command(command) => {
                        let regroups = matches!(command, Command::Join { .. } | Command::Leave(_));
                        let result = self.execute(&command);
                        if regroups {
                            thread::sleep(REGROUP_SETTLE);
                            fresh = true;
                        }
                        if let Err(error) = result {
                            tracing::warn!("{command:?} failed: {error:#}");
                            let update = Update::CommandFailed(describe_failure(&command));
                            if updates.send_blocking(update).is_err() {
                                return SessionEnd::Shutdown;
                            }
                            // Show what the speaker really did, not what we hoped.
                            fresh = true;
                        }
                    }
                }
            }
        }
    }

    fn execute(&self, command: &Command) -> Result<()> {
        match command {
            Command::Refresh | Command::Rediscover | Command::LoadMedia | Command::LoadNetwork => {}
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

    /// Reads the household's favourites and saved playlists. Any speaker can
    /// answer; they all hold the same library.
    fn library(&self) -> Result<Library> {
        let speaker = self
            .system
            .speakers()
            .into_iter()
            .find(|speaker| model::plays_audio(&speaker.model_name))
            .ok_or_else(|| anyhow!("there is no speaker to ask"))?;
        let ip = speaker.ip.to_string();

        let favourites = media::items(&http::browse(&ip, media::FAVOURITES)?, &ip);
        // Playlists are optional: a household without any still has favourites.
        let playlists = http::browse(&ip, media::PLAYLISTS)
            .map(|response| media::items(&response, &ip))
            .unwrap_or_default();
        Ok(Library {
            favourites,
            playlists,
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

        let mut rooms: Vec<Room> = groups
            .iter()
            .filter_map(|group| self.room(group, fresh))
            .collect();
        model::sort_rooms(&mut rooms);
        rooms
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
