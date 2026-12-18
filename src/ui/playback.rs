//! What a room's card shows about playback beyond its transport buttons: the
//! place in the track, shuffle and repeat. Also the household-wide actions
//! below the rooms, and working the rooms from the keyboard.

use gpui_kit::component::slider::Slider;
use gpui_kit::component::{Icon, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, IntoElement, KeyDownEvent, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, rgb,
};

use super::glass::{self, Glass};
use super::{Page, PopoverView};
use crate::assets::AppIcon;
use crate::model::{self, PlayMode, Repeat, Room, SpeakerId};
use crate::settings::{Appearance, Layout};
use crate::sonos::Command;

/// Whether there is anything to offer below the rooms: something to pause,
/// or rooms to bring together.
pub(super) fn has_actions(rooms: &[Room], pinned: bool) -> bool {
    pinned || rooms.len() > 1 || rooms.iter().any(|room| room.transport.is_active())
}

impl PopoverView {
    /// Actions on the household as a whole, the saved scenes, and what has
    /// been pinned to play.
    pub(super) fn render_actions(
        &self,
        rooms: &[Room],
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let settings = Appearance::settings(cx);
        if !has_actions(rooms, !settings.pins.is_empty()) {
            return None;
        }
        let mut chips: Vec<AnyElement> = Vec::new();

        let styled = settings.layout != Layout::Classic;
        let action = |id: &'static str, label: &'static str, icon| {
            if styled {
                glass::pill_button(id, label, glass)
                    .flex_1()
                    .justify_center()
                    .gap_2()
                    .h(px(36.))
                    .child(
                        Icon::new(icon)
                            .with_size(px(15.))
                            .text_color(glass.accent_text),
                    )
            } else {
                glass::chip(id, label, glass)
            }
        };
        if rooms.iter().any(|room| room.transport.is_active()) {
            chips.push(
                action("pause-all", "Pause all", AppIcon::Pause)
                    .on_click(cx.listener(|this, _, _, cx| this.send(Command::PauseAll, cx)))
                    .into_any_element(),
            );
        }
        // Everything joins the first room listed, which is whatever is
        // playing. With one room there is nothing to bring together.
        if let [first, _, ..] = rooms {
            let lead = first.id.clone();
            chips.push(
                action("group-all", "Group all", AppIcon::Link)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(Command::GroupAll(lead.clone()), cx);
                    }))
                    .into_any_element(),
            );
        }
        let actions = if styled && !chips.is_empty() {
            Some(
                h_flex()
                    .w_full()
                    .gap_2()
                    .children(std::mem::take(&mut chips)),
            )
        } else {
            None
        };
        // Pinned things play in the room the shortcuts work on.
        let target = self
            .household
            .read(cx)
            .default_room(cx)
            .map(|room| room.id.clone());
        for (index, item) in settings.pins.iter().enumerate() {
            let Some(room) = target.clone() else { break };
            let item = item.clone();
            chips.push(
                glass::chip(
                    ("pin", index),
                    format!("▶ {}", super::shortened(&item.title)),
                    glass,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let (room, item) = (room.clone(), item.clone());
                    this.send(Command::PlayMedia { room, item }, cx);
                }))
                .into_any_element(),
            );
        }
        for (index, scene) in settings.scenes.into_iter().enumerate() {
            let name = scene.name.clone();
            chips.push(
                glass::chip(("scene", index), name, glass)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(Command::ApplyScene(scene.clone()), cx);
                    }))
                    .into_any_element(),
            );
        }

        Some(
            h_flex()
                .flex_none()
                .flex_wrap()
                .justify_center()
                .gap_1p5()
                .px_3()
                .pt_1()
                .pb_3()
                .when(styled, |row| row.px_4().pt_2().pb_4())
                .children(actions)
                .children(chips)
                .into_any_element(),
        )
    }

    /// The place in the current track, with shuffle and repeat either side.
    /// Nothing for streams, which have no length to be part-way through.
    pub(super) fn render_progress(
        &self,
        index: usize,
        room: &Room,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let progress = self
            .household
            .read(cx)
            .progress(room)
            .filter(|progress| progress.is_seekable())?;
        let slider = self.progress_sliders.get(&room.id)?;
        let mode = room.mode;
        let time = |seconds: u32| {
            div()
                .w(px(34.0))
                .flex_none()
                .text_size(px(11.0))
                .text_color(glass.text_dim)
                .child(model::clock(seconds))
        };
        let lit = |on: bool| {
            if on {
                glass.accent_text
            } else {
                glass.text_faint
            }
        };

        let shuffle = glass::icon_button(
            ("shuffle", index),
            AppIcon::Shuffle,
            if mode.shuffle {
                "Shuffle is on"
            } else {
                "Shuffle"
            },
            24.0,
            glass,
        )
        .text_color(lit(mode.shuffle))
        .on_click(cx.listener({
            let id = room.id.clone();
            let mode = PlayMode {
                shuffle: !mode.shuffle,
                ..mode
            };
            move |this, _, _, cx| this.send(Command::SetPlayMode(id.clone(), mode), cx)
        }));
        let repeat = glass::icon_button(
            ("repeat", index),
            if mode.repeat == Repeat::One {
                AppIcon::RepeatOne
            } else {
                AppIcon::Repeat
            },
            match mode.repeat {
                Repeat::Off => "Repeat",
                Repeat::All => "Repeating the queue",
                Repeat::One => "Repeating this track",
            },
            24.0,
            glass,
        )
        .text_color(lit(mode.repeat != Repeat::Off))
        .on_click(cx.listener({
            let id = room.id.clone();
            let mode = PlayMode {
                repeat: mode.repeat.next(),
                ..mode
            };
            move |this, _, _, cx| this.send(Command::SetPlayMode(id.clone(), mode), cx)
        }));

        Some(
            h_flex()
                .items_center()
                .gap_1()
                .child(shuffle)
                .child(time(progress.elapsed).text_right())
                .child({
                    let label = format!("Place in the track in {}", room.display_name());
                    if Appearance::layout(cx) != Layout::Classic {
                        super::player::strip(slider, label, glass, false, true, cx)
                            .flex_1()
                            .into_any_element()
                    } else {
                        Slider::new(&slider.state)
                            .accessibility_label(label)
                            .bg(glass.accent)
                            .text_color(rgb(0xFFFFFF))
                            .flex_1()
                            .into_any_element()
                    }
                })
                .child(time(progress.duration))
                .child(repeat)
                .into_any_element(),
        )
    }

    pub(super) fn open_queue(
        &mut self,
        room: &SpeakerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.queue_room = Some(room.clone());
        self.queue_saving = false;
        self.queue_saved = None;
        self.send(Command::LoadQueue(room.clone()), cx);
        self.show(Page::Queue, window, cx);
    }

    /// Works the rooms from the keyboard: the arrows move between rooms and
    /// change the volume, and a few keys stand for the buttons on a card.
    pub(super) fn handle_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.page != Page::Rooms || event.keystroke.modifiers.modified() {
            return;
        }
        let rooms: Vec<(SpeakerId, bool)> = self
            .household
            .read(cx)
            .rooms()
            .iter()
            .map(|room| (room.id.clone(), room.muted))
            .collect();
        if rooms.is_empty() {
            return;
        }
        // Until the arrows have been used, the keys act on the first room.
        let classic = Appearance::layout(cx) == Layout::Classic;
        let place = self
            .cursor
            .as_ref()
            .and_then(|cursor| rooms.iter().position(|(id, _)| id == cursor))
            .or_else(|| (!classic).then_some(0));
        let (room, muted) = rooms[place.unwrap_or(0)].clone();

        match event.keystroke.key.as_str() {
            "down" => {
                let next = place.map_or(0, |place| (place + 1).min(rooms.len() - 1));
                self.cursor = Some(rooms[next].0.clone());
            }
            "up" => {
                let previous = place.map_or(rooms.len() - 1, |place| place.saturating_sub(1));
                self.cursor = Some(rooms[previous].0.clone());
            }
            key => {
                match key {
                    "space" => self.send(Command::TogglePlayback(room.clone()), cx),
                    "right" | "left" => {
                        let steps = if key == "right" { 1 } else { -1 };
                        self.household.update(cx, |household, cx| {
                            household.nudge_volume(&room, steps, cx);
                        });
                    }
                    "m" => self.send(Command::SetMuted(room.clone(), !muted), cx),
                    "n" => self.send(Command::Next(room.clone()), cx),
                    "p" => self.send(Command::Previous(room.clone()), cx),
                    "enter" => self.toggle_expanded(&room, cx),
                    _ => return,
                }
                self.cursor = Some(room);
            }
        }
        if !classic && matches!(event.keystroke.key.as_str(), "down" | "up") {
            self.rooms_scroll.set_offset(Default::default());
            self.editing = None;
        }
        cx.notify();
    }
}
