//! The queue page: what one room has lined up, and changing it.

use gpui_kit::component::input::Input;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};

use super::PopoverView;
use super::glass::{self, Glass};
use crate::assets::AppIcon;
use crate::model::{Source, SpeakerId};
use crate::queue::{self, QueueTrack};
use crate::sonos::Command;

/// The longest name a playlist is saved under.
const LONGEST_NAME: usize = 60;

impl PopoverView {
    /// The header's buttons for keeping the queue as a playlist and for
    /// emptying it, while there is one.
    pub(super) fn render_queue_actions(
        &self,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let room = self.queue_room.clone()?;
        let household = self.household.read(cx);
        household.queue(&room).filter(|tracks| !tracks.is_empty())?;
        let suggested = household
            .rooms()
            .iter()
            .find(|candidate| candidate.id == room)
            .map_or_else(
                || "Queue".to_owned(),
                |room| format!("{} queue", room.display_name()),
            );

        let (id, label) = ("queue-save", "Save as a Sonos playlist");
        let save = if self.queue_saving {
            glass::filled_icon_button(id, AppIcon::Media, label, 30.0, glass)
        } else {
            glass::icon_button(id, AppIcon::Media, label, 30.0, glass)
        };
        Some(
            h_flex()
                .flex_none()
                .gap_1()
                .child(save.on_click(cx.listener(move |this, _, window, cx| {
                    this.queue_saving = !this.queue_saving;
                    if this.queue_saving {
                        // Named after the room until something else is typed.
                        let suggested = suggested.clone();
                        this.playlist_name.update(cx, |name, cx| {
                            name.set_value(suggested, window, cx);
                            name.focus(window, cx);
                        });
                    }
                    cx.notify();
                })))
                .child(
                    glass::icon_button(
                        "queue-clear",
                        AppIcon::Trash,
                        "Clear the queue",
                        30.0,
                        glass,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(Command::ClearQueue(room.clone()), cx);
                    })),
                )
                .into_any_element(),
        )
    }

    /// Saves the open queue under the name that has been typed.
    pub(super) fn save_queue(&mut self, cx: &mut Context<Self>) {
        let Some(room) = self.queue_room.clone() else {
            return;
        };
        let typed = self.playlist_name.read(cx).value().to_string();
        let title: String = typed.trim().chars().take(LONGEST_NAME).collect();
        // Without a name there is nothing to find it by afterwards.
        if title.is_empty() || !self.queue_saving {
            return;
        }
        self.send(
            Command::SaveQueue {
                room,
                title: title.clone(),
            },
            cx,
        );
        self.queue_saving = false;
        self.queue_saved = Some(title);
        cx.notify();
    }

    /// The line a playlist's name is typed on, or word of the last one saved.
    fn render_queue_saving(&self, glass: &Glass, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.queue_saving {
            let saved = self.queue_saved.as_ref()?;
            return Some(
                div()
                    .px_1()
                    .text_size(px(11.0))
                    .text_color(glass.text_dim)
                    .child(format!(
                        "Saved as the Sonos playlist {saved}. Find it under Media."
                    ))
                    .into_any_element(),
            );
        }
        Some(
            h_flex()
                .flex_none()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(34.0))
                        .flex()
                        .items_center()
                        .px_3()
                        .rounded(glass.radius(11.0))
                        .border_1()
                        .border_color(glass.panel_edge)
                        .bg(glass.control)
                        .text_color(glass.text)
                        .child(Input::new(&self.playlist_name).appearance(false)),
                )
                .child(
                    glass::chip("queue-save-confirm", "Save", glass)
                        .on_click(cx.listener(|this, _, _, cx| this.save_queue(cx))),
                )
                .into_any_element(),
        )
    }

    pub(super) fn render_queue(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let page = v_flex()
            .id("queue-page")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2()
            .px_3()
            .pb_3();
        let Some(room) = self.queue_room.clone() else {
            return page.into_any_element();
        };

        let household = self.household.read(cx);
        let tracks = household.queue(&room).map(<[QueueTrack]>::to_vec);
        // The track that is playing, when the room is playing from its queue
        // rather than a stream.
        let current = household
            .rooms()
            .iter()
            .find(|candidate| candidate.id == room)
            .filter(|room| {
                room.now_playing
                    .as_ref()
                    .is_some_and(|now| now.source == Source::Track)
            })
            .and_then(|room| room.progress)
            .map_or(0, |progress| progress.track);

        let Some(tracks) = tracks else {
            return page
                .child(
                    h_flex()
                        .justify_center()
                        .py_6()
                        .child(Spinner::new().color(glass.text_dim)),
                )
                .into_any_element();
        };
        if tracks.is_empty() {
            return page
                .child(note(
                    glass,
                    "Nothing is queued. Albums and playlists started from Media are added here.",
                ))
                .into_any_element();
        }

        let saving = self.render_queue_saving(glass, cx);
        let count = tracks.len() as u32;
        let rows: Vec<AnyElement> = tracks
            .iter()
            .zip(1u32..)
            .map(|(track, place)| {
                self.render_queue_row(&room, track, place, count, place == current, glass, cx)
            })
            .collect();

        page.children(saving)
            .child(
                glass::panel(glass)
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .children(rows),
            )
            .when(count >= queue::LIMIT, |page| {
                page.child(note(glass, "This queue is longer than is shown here."))
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_queue_row(
        &self,
        room: &SpeakerId,
        track: &QueueTrack,
        place: u32,
        count: u32,
        current: bool,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (hover, active) = (glass.control, glass.control_hover);
        let button = |name: &str, icon: AppIcon, label: String, command: Command| {
            glass::icon_button(
                SharedString::from(format!("queue-{name}-{place}")),
                icon,
                label,
                24.0,
                glass,
            )
            .text_color(glass.text_dim)
            .on_click(cx.listener(move |this, _, _, cx| {
                // The row underneath plays the track; this is not that.
                cx.stop_propagation();
                this.send(command.clone(), cx);
            }))
        };
        let moved = |to: u32| Command::MoveQueueTrack {
            room: room.clone(),
            from: place,
            to,
        };
        // The ends of the queue have nowhere further to go; the space is
        // kept so the buttons line up.
        let slot = |shown: bool, button: glass::Button| {
            div()
                .flex_none()
                .size(px(24.0))
                .when(shown, |slot| slot.child(button))
        };
        let up = button(
            "up",
            AppIcon::Up,
            format!("Move {} up", track.title),
            moved(place - 1),
        );
        let down = button(
            "down",
            AppIcon::Down,
            format!("Move {} down", track.title),
            moved(place + 1),
        );
        let remove = button(
            "remove",
            AppIcon::Close,
            format!("Remove {} from the queue", track.title),
            Command::RemoveQueueTrack(room.clone(), place),
        );
        let play = Command::PlayQueueTrack(room.clone(), place);
        let detail = match (&track.artist, &track.album) {
            (Some(artist), Some(album)) => Some(format!("{artist} · {album}")),
            (artist, album) => artist.clone().or_else(|| album.clone()),
        };

        h_flex()
            .id(SharedString::from(format!("queue-track-{place}")))
            .role(Role::Button)
            .aria_label(format!("Play {}", track.title))
            .test_support()
            .items_center()
            .gap_1()
            .h(px(46.0))
            .pl_2()
            .pr_2()
            .when(place < count, |row| {
                row.border_b_1().border_color(glass.divider)
            })
            .when(current, |row| row.bg(glass.accent_wash))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .active(move |style| style.bg(active))
            .on_click(cx.listener(move |this, _, _, cx| this.send(play.clone(), cx)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(px(26.0))
                    .text_size(px(11.0))
                    .text_color(if current {
                        glass.accent_text
                    } else {
                        glass.text_faint
                    })
                    .map(|slot| {
                        if current {
                            slot.child(Icon::new(AppIcon::Volume).with_size(px(13.0)))
                        } else {
                            slot.child(place.to_string())
                        }
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.0))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.0))
                            .font_medium()
                            .text_color(if current {
                                glass.accent_text
                            } else {
                                glass.text
                            })
                            .child(track.title.clone()),
                    )
                    .when_some(detail, |text, detail| {
                        text.child(
                            div()
                                .truncate()
                                .text_size(px(11.0))
                                .text_color(glass.text_dim)
                                .child(detail),
                        )
                    }),
            )
            .child(slot(place > 1, up))
            .child(slot(place < count, down))
            .child(remove)
            .into_any_element()
    }
}

/// A short explanatory paragraph.
pub(super) fn note(glass: &Glass, text: &'static str) -> impl IntoElement {
    div()
        .px_1()
        .pt_2()
        .text_size(px(11.0))
        .text_color(glass.text_faint)
        .child(text)
}
