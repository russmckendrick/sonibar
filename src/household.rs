//! The UI's view of the Sonos household: the single source of truth that
//! views observe, fed by the worker thread.

use anyhow::Result;
use gpui_kit::{App, AppContext as _, Context, Entity};

use crate::model::{Connection, Room, Transport};
use crate::sonos::{self, Command, SonosHandle, Update};

pub struct Household {
    connection: Connection,
    rooms: Vec<Room>,
    /// The most recent command failure, shown until the next command.
    notice: Option<String>,
    sonos: SonosHandle,
}

impl Household {
    /// Starts the Sonos worker and returns the model its updates flow into.
    pub fn start(cx: &mut App) -> Result<Entity<Self>> {
        let (sonos, updates) = sonos::spawn()?;
        let household = cx.new(|_| Self {
            connection: Connection::Searching,
            rooms: Vec::new(),
            notice: None,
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
            }
            Update::Unavailable(message) => {
                self.connection = Connection::Unavailable(message);
                self.rooms.clear();
            }
            Update::CommandFailed(message) => self.notice = Some(message),
        }
        cx.notify();
    }

    fn room_mut(&mut self, id: &crate::model::RoomId) -> Option<&mut Room> {
        self.rooms.iter_mut().find(|room| &room.id == id)
    }
}
