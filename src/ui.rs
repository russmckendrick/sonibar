//! The popover's contents: a header and one card per room.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div, px,
};

use crate::household::Household;
use crate::model::{Connection, Room, RoomId};
use crate::sonos::Command;

/// How often values are re-read while the popover is open. Speakers push
/// changes as they happen; this covers networks where those events are
/// blocked from reaching this machine.
const REFRESH_INTERVAL: Duration = Duration::from_secs(10);

/// How long a volume slider ignores speaker updates after the user moved it,
/// so a report that predates the drag cannot yank the thumb backwards.
const SLIDER_SETTLE: Duration = Duration::from_millis(1500);

pub struct PopoverView {
    household: Entity<Household>,
    focus: FocusHandle,
    sliders: HashMap<RoomId, VolumeSlider>,
    /// Whether the window has been focused yet; it must not be dismissed for
    /// being inactive before it was ever active.
    activated: bool,
    _subscriptions: Vec<Subscription>,
    _refresh: Task<()>,
}

struct VolumeSlider {
    state: Entity<SliderState>,
    touched: Option<Instant>,
    _subscription: Subscription,
}

impl PopoverView {
    pub fn new(household: Entity<Household>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let subscriptions = vec![
            cx.observe_in(&household, window, |this, _, window, cx| {
                this.sync_sliders(window, cx);
                cx.notify();
            }),
            // A popover goes away when the user clicks elsewhere.
            cx.observe_window_activation(window, |this, window, _| {
                if window.is_window_active() {
                    this.activated = true;
                } else if this.activated {
                    window.remove_window();
                }
            }),
        ];

        // The cached values may be stale after the popover has been closed
        // for a while, so re-read on open and then periodically.
        let refresh = cx.spawn(async move |this, cx| {
            loop {
                let refreshed = this.update(cx, |this, cx| this.send(Command::Refresh, cx));
                if refreshed.is_err() {
                    break;
                }
                cx.background_executor().timer(REFRESH_INTERVAL).await;
            }
        });

        let mut this = Self {
            household,
            focus,
            sliders: HashMap::new(),
            activated: window.is_window_active(),
            _subscriptions: subscriptions,
            _refresh: refresh,
        };
        this.sync_sliders(window, cx);
        this
    }

    fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        self.household
            .update(cx, |household, cx| household.send(command, cx));
    }

    /// Keeps one slider per room, positioned at the room's volume.
    fn sync_sliders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rooms: Vec<(RoomId, u8)> = self
            .household
            .read(cx)
            .rooms()
            .iter()
            .map(|room| (room.id.clone(), room.volume))
            .collect();

        self.sliders
            .retain(|id, _| rooms.iter().any(|(room, _)| room == id));

        for (id, volume) in rooms {
            let volume = f32::from(volume);
            match self.sliders.get(&id) {
                Some(slider) => {
                    let settling = slider
                        .touched
                        .is_some_and(|touched| touched.elapsed() < SLIDER_SETTLE);
                    let state = slider.state.clone();
                    if !settling && single(state.read(cx).value()) != volume {
                        state.update(cx, |state, cx| state.set_value(volume, window, cx));
                    }
                }
                None => {
                    let state = cx.new(|_| {
                        SliderState::new()
                            .min(0.0)
                            .max(100.0)
                            .step(1.0)
                            .default_value(volume)
                    });
                    let room = id.clone();
                    let subscription =
                        cx.subscribe(&state, move |this, _, event: &SliderEvent, cx| {
                            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
                            if let Some(slider) = this.sliders.get_mut(&room) {
                                slider.touched = Some(Instant::now());
                            }
                            let volume = single(*value).round().clamp(0.0, 100.0) as u8;
                            this.send(Command::SetVolume(room.clone(), volume), cx);
                        });
                    self.sliders.insert(
                        id,
                        VolumeSlider {
                            state,
                            touched: None,
                            _subscription: subscription,
                        },
                    );
                }
            }
        }
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .flex_none()
            .items_center()
            .justify_between()
            .pl_4()
            .pr_2()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Icon::new(IconName::Speaker).small())
                    .child(div().text_sm().font_semibold().child("Sonibar")),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("rediscover")
                            .ghost()
                            .small()
                            .icon(IconName::RefreshCw)
                            .tooltip("Search for speakers")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.send(Command::Rediscover, cx);
                            })),
                    )
                    .child(
                        Button::new("quit")
                            .ghost()
                            .small()
                            .icon(IconName::Power)
                            .tooltip("Quit Sonibar")
                            .on_click(|_, _, cx| cx.quit()),
                    ),
            )
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let household = self.household.read(cx);
        let rooms = household.rooms().to_vec();
        let notice = household.notice().map(SharedString::new);

        let connection = household.connection().clone();
        let cards: Vec<AnyElement> = rooms
            .iter()
            .enumerate()
            .map(|(index, room)| self.render_room(index, room, cx))
            .collect();

        match connection {
            Connection::Searching => self
                .render_message(
                    Spinner::new().into_any_element(),
                    "Looking for speakers…",
                    cx,
                )
                .into_any_element(),
            Connection::Unavailable(message) => self
                .render_message(
                    Icon::new(IconName::TriangleAlert).into_any_element(),
                    message,
                    cx,
                )
                .child(
                    Button::new("retry")
                        .small()
                        .label("Try again")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send(Command::Rediscover, cx);
                        })),
                )
                .into_any_element(),
            Connection::Connected if rooms.is_empty() => self
                .render_message(
                    Icon::new(IconName::Speaker).into_any_element(),
                    "No rooms found.",
                    cx,
                )
                .into_any_element(),
            Connection::Connected => v_flex()
                .id("rooms")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .gap_2()
                .p_2()
                .when_some(notice, |list, notice| {
                    list.child(
                        div()
                            .px_2()
                            .py_1()
                            .text_xs()
                            .text_color(cx.theme().danger)
                            .child(notice),
                    )
                })
                .children(cards)
                .into_any_element(),
        }
    }

    fn render_message(
        &self,
        icon: AnyElement,
        message: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_3()
            .p_6()
            .text_color(cx.theme().muted_foreground)
            .child(icon)
            .child(div().text_sm().text_center().child(message.into()))
    }

    fn render_room(&self, index: usize, room: &Room, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted_text = theme.muted_foreground;
        let (title, subtitle) = match &room.now_playing {
            Some(playing) => (playing.title.clone(), playing.subtitle.clone()),
            None => ("Nothing playing".to_owned(), None),
        };
        let now_playing = match subtitle {
            Some(subtitle) => format!("{title} · {subtitle}"),
            None => title,
        };
        let playing = room.transport.is_active();
        let id = room.id.clone();

        v_flex()
            .gap_2()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.muted.opacity(0.4))
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .truncate()
                                    .child(room.display_name()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted_text)
                                    .truncate()
                                    .child(now_playing),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .gap_0p5()
                            .child(
                                Button::new(("previous", index))
                                    .ghost()
                                    .small()
                                    .icon(IconName::SkipBack)
                                    .tooltip("Previous")
                                    .on_click(cx.listener({
                                        let id = id.clone();
                                        move |this, _, _, cx| {
                                            this.send(Command::Previous(id.clone()), cx);
                                        }
                                    })),
                            )
                            .child(
                                Button::new(("toggle", index))
                                    .primary()
                                    .small()
                                    .icon(if playing {
                                        IconName::Pause
                                    } else {
                                        IconName::Play
                                    })
                                    .tooltip(if playing { "Pause" } else { "Play" })
                                    .on_click(cx.listener({
                                        let id = id.clone();
                                        move |this, _, _, cx| {
                                            this.send(Command::TogglePlayback(id.clone()), cx);
                                        }
                                    })),
                            )
                            .child(
                                Button::new(("next", index))
                                    .ghost()
                                    .small()
                                    .icon(IconName::SkipForward)
                                    .tooltip("Next")
                                    .on_click(cx.listener({
                                        let id = id.clone();
                                        move |this, _, _, cx| {
                                            this.send(Command::Next(id.clone()), cx);
                                        }
                                    })),
                            ),
                    ),
            )
            .when_some(room.grouped_with(), |card, others| {
                card.child(
                    div()
                        .text_xs()
                        .text_color(muted_text)
                        .truncate()
                        .child(format!("Grouped with {others}")),
                )
            })
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new(("mute", index))
                            .ghost()
                            .xsmall()
                            .icon(if room.muted {
                                IconName::VolumeX
                            } else {
                                IconName::Volume2
                            })
                            .tooltip(if room.muted { "Unmute" } else { "Mute" })
                            .on_click(cx.listener({
                                let id = id.clone();
                                let muted = !room.muted;
                                move |this, _, _, cx| {
                                    this.send(Command::SetMuted(id.clone(), muted), cx);
                                }
                            })),
                    )
                    .when_some(self.sliders.get(&room.id), |row, slider| {
                        row.child(
                            Slider::new(&slider.state)
                                .accessibility_label(format!("{} volume", room.display_name()))
                                .flex_1(),
                        )
                    })
                    .child(
                        div()
                            .w(px(24.0))
                            .flex_none()
                            .text_xs()
                            .text_right()
                            .text_color(muted_text)
                            .child(room.volume.to_string()),
                    ),
            )
            .into_any_element()
    }
}

impl Render for PopoverView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, event: &KeyDownEvent, window, _| {
                if event.keystroke.key == "escape" {
                    window.remove_window();
                }
            }))
            .overflow_hidden()
            .rounded_xl()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(self.render_header(cx))
            .child(self.render_body(cx))
    }
}

fn single(value: SliderValue) -> f32 {
    match value {
        SliderValue::Single(value) => value,
        SliderValue::Range(_, end) => end,
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AnyWindowHandle, App, AppContext as _, Entity, TestAppContext, WindowBounds, WindowOptions,
        point, px, size,
    };

    use super::PopoverView;
    use crate::household::Household;
    use crate::model::{Connection, NowPlaying, Room, RoomId, Transport};
    use crate::sonos::{Command, CommandLog};

    fn room(id: &str, name: &str, transport: Transport) -> Room {
        Room {
            id: RoomId(id.to_owned()),
            members: vec![name.to_owned()],
            transport,
            now_playing: Some(NowPlaying {
                title: "Song".to_owned(),
                subtitle: Some("Artist".to_owned()),
            }),
            volume: 30,
            muted: false,
        }
    }

    fn options() -> WindowOptions {
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(gpui_kit::Bounds::new(
                point(px(0.0), px(0.0)),
                size(px(360.0), px(480.0)),
            ))),
            focus: false,
            show: false,
            ..Default::default()
        }
    }

    fn open(
        cx: &mut App,
        connection: Connection,
        rooms: Vec<Room>,
    ) -> (AnyWindowHandle, Entity<Household>, CommandLog) {
        let (household, log) = Household::fixture(connection, rooms, cx);
        let (window, _) = gpui_kit::open_window(options(), cx, {
            let household = household.clone();
            |window, cx| cx.new(|cx| PopoverView::new(household, window, cx))
        })
        .expect("a test window");
        (window, household, log)
    }

    /// Opens the popover and lets its on-open refresh run, so the log only
    /// holds what the test itself causes.
    fn open_settled(
        cx: &mut TestAppContext,
        connection: Connection,
        rooms: Vec<Room>,
    ) -> (AnyWindowHandle, Entity<Household>, CommandLog) {
        cx.update(gpui_kit::init);
        let opened = cx.update(|cx| open(cx, connection, rooms));
        cx.run_until_parked();
        assert_eq!(opened.2.take(), [Command::Refresh]);
        opened
    }

    #[gpui_kit::test]
    fn transport_buttons_address_their_own_room(cx: &mut TestAppContext) {
        let rooms = vec![
            room("RINCON_A", "Bedroom", Transport::Paused),
            room("RINCON_B", "Kitchen", Transport::Playing),
        ];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click(("toggle", 1usize), cx);
            window.click(("next", 0usize), cx);
            window.click(("previous", 1usize), cx);
        })
        .expect("the window is open");

        assert_eq!(
            log.take(),
            [
                Command::TogglePlayback(RoomId("RINCON_B".into())),
                Command::Next(RoomId("RINCON_A".into())),
                Command::Previous(RoomId("RINCON_B".into())),
            ]
        );
        // The pause shows immediately, before any speaker has confirmed it.
        let transports: Vec<Transport> = cx.read(|cx| {
            household
                .read(cx)
                .rooms()
                .iter()
                .map(|room| room.transport)
                .collect()
        });
        assert_eq!(transports, [Transport::Paused, Transport::Paused]);
    }

    #[gpui_kit::test]
    fn mute_button_toggles_from_the_current_state(cx: &mut TestAppContext) {
        let rooms = vec![room("RINCON_A", "Bedroom", Transport::Playing)];
        let (window, _, log) = open_settled(cx, Connection::Connected, rooms);

        for expected in [true, false] {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.click(("mute", 0usize), cx);
            })
            .expect("the window is open");
            assert_eq!(
                log.take(),
                [Command::SetMuted(RoomId("RINCON_A".into()), expected)]
            );
        }
    }

    #[gpui_kit::test]
    fn retry_searches_again_when_no_speakers_were_found(cx: &mut TestAppContext) {
        let unavailable = Connection::Unavailable("No Sonos speakers found.".into());
        let (window, household, log) = open_settled(cx, unavailable, Vec::new());

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("toggle", 0usize)).is_none());
            window.click("retry", cx);
        })
        .expect("the window is open");

        assert_eq!(log.take(), [Command::Rediscover]);
        let connection = cx.read(|cx| household.read(cx).connection().clone());
        assert_eq!(connection, Connection::Searching);
    }
}
