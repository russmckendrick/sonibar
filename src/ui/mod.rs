//! The popover's contents: the list of rooms, and the settings page.

mod glass;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, ObjectFit, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription, Task,
    TestSupportExt as _, Window, WindowBackgroundAppearance, div, img, linear_color_stop,
    linear_gradient, px, rgb,
};

use self::glass::Glass;
use crate::assets::AppIcon;
use crate::household::Household;
use crate::model::{Connection, Member, Room, SpeakerId};
use crate::settings::{Appearance, system_is_dark};
use crate::sonos::Command;
use crate::theme::{THEMES, ThemeId};

/// The popover's width; its height follows the number of rooms.
pub const WIDTH: f32 = 372.0;

/// The radius of the popover's corners.
pub const CORNER_RADIUS: f32 = 18.0;

/// How often values are re-read while the popover is open. Speakers push
/// changes as they happen; this covers networks where those events are
/// blocked from reaching this machine.
const REFRESH_INTERVAL: Duration = Duration::from_secs(10);

/// How long a volume slider ignores speaker updates after the user moved it,
/// so a report that predates the drag cannot yank the thumb backwards.
const SLIDER_SETTLE: Duration = Duration::from_millis(1500);

/// The height the popover wants for a household, before the screen has its say.
pub fn preferred_height(household: &Household) -> f32 {
    const HEADER: f32 = 66.0;
    const FULL_CARD: f32 = 122.0;
    const COMPACT_ROW: f32 = 52.0;
    const GAP: f32 = 8.0;
    // A little air under the last room.
    const SPARE: f32 = 36.0;

    let rooms = household.rooms();
    if rooms.is_empty() {
        return 320.0;
    }
    let cards: f32 = rooms
        .iter()
        .map(|room| if room.transport.is_active() { FULL_CARD } else { COMPACT_ROW } + GAP)
        .sum();
    (HEADER + cards + SPARE).clamp(280.0, 640.0)
}

/// The window background the current settings call for.
pub fn window_background(cx: &App) -> WindowBackgroundAppearance {
    if Appearance::settings(cx).solid_background {
        // Still transparent, so the corners outside the rounded edge are clear.
        WindowBackgroundAppearance::Transparent
    } else {
        WindowBackgroundAppearance::Blurred
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Rooms,
    Settings,
}

pub struct PopoverView {
    household: Entity<Household>,
    focus: FocusHandle,
    page: Page,
    sliders: HashMap<SpeakerId, VolumeSlider>,
    /// Idle rooms the user has opened up to their full controls.
    expanded: HashSet<SpeakerId>,
    /// The room whose group editor is open.
    editing: Option<SpeakerId>,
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
            cx.observe_global::<Appearance>(|_, cx| cx.notify()),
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
            page: Page::Rooms,
            sliders: HashMap::new(),
            expanded: HashSet::new(),
            editing: None,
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

    fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        cx.notify();
    }

    fn toggle_expanded(&mut self, room: &SpeakerId, cx: &mut Context<Self>) {
        if self.expanded.remove(room) {
            self.editing.take_if(|editing| editing == room);
        } else {
            self.expanded.insert(room.clone());
        }
        cx.notify();
    }

    fn toggle_editing(&mut self, room: &SpeakerId, cx: &mut Context<Self>) {
        self.editing = (self.editing.as_ref() != Some(room)).then(|| room.clone());
        cx.notify();
    }

    /// Whether a room shows its full controls rather than a single row.
    fn is_full(&self, room: &Room) -> bool {
        room.transport.is_active()
            || self.expanded.contains(&room.id)
            || self.editing.as_ref() == Some(&room.id)
    }

    /// Keeps one slider per room, positioned at the room's volume.
    fn sync_sliders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rooms: Vec<(SpeakerId, u8)> = self
            .household
            .read(cx)
            .rooms()
            .iter()
            .map(|room| (room.id.clone(), room.volume))
            .collect();
        let exists = |id: &SpeakerId| rooms.iter().any(|(room, _)| room == id);

        self.sliders.retain(|id, _| exists(id));
        // A room that was regrouped out of existence takes its state with it.
        self.expanded.retain(|id| exists(id));
        self.editing.take_if(|id| !exists(id));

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

    fn render_header(&self, glass: &Glass, cx: &mut Context<Self>) -> impl IntoElement {
        let row = h_flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(66.0))
            .pl_4()
            .pr_3();

        if self.page == Page::Settings {
            return row
                .justify_start()
                .gap_2()
                .pl_3()
                .child(
                    glass::icon_button("back", AppIcon::Back, "Back to rooms", 30.0, glass)
                        .on_click(cx.listener(|this, _, _, cx| this.show(Page::Rooms, cx))),
                )
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_semibold()
                        .text_color(glass.text)
                        .child("Settings"),
                );
        }

        let household = self.household.read(cx);
        let rooms = household.rooms();
        let playing = rooms
            .iter()
            .filter(|room| room.transport.is_active())
            .count();
        let status = match household.connection() {
            Connection::Searching => "Searching…".to_owned(),
            Connection::Unavailable(_) => "Not connected".to_owned(),
            Connection::Connected => {
                let rooms = match rooms.len() {
                    1 => "1 room".to_owned(),
                    count => format!("{count} rooms"),
                };
                match playing {
                    0 => rooms,
                    count => format!("{rooms} · {count} playing"),
                }
            }
        };

        row.child(
            h_flex()
                .gap_3()
                .items_center()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(32.0))
                        .rounded(px(9.0))
                        .bg(glass.accent)
                        .text_color(glass.on_accent)
                        .child(Icon::new(AppIcon::Mark).with_size(px(19.0))),
                )
                .child(
                    v_flex()
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_semibold()
                                .text_color(glass.text)
                                .child("Sonibar"),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(glass.text_dim)
                                .child(status),
                        ),
                ),
        )
        .child(
            h_flex()
                .gap_0p5()
                .child(
                    glass::icon_button(
                        "rediscover",
                        AppIcon::Refresh,
                        "Search for speakers",
                        30.0,
                        glass,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(Command::Rediscover, cx);
                    })),
                )
                .child(
                    glass::icon_button("settings", AppIcon::Settings, "Settings", 30.0, glass)
                        .on_click(cx.listener(|this, _, _, cx| this.show(Page::Settings, cx))),
                ),
        )
    }

    fn render_rooms(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let household = self.household.read(cx);
        let rooms = household.rooms().to_vec();
        let speakers = household.speakers();
        let notice = household.notice().map(SharedString::new);
        let connection = household.connection().clone();

        match connection {
            Connection::Searching => message(
                glass,
                Spinner::new().color(glass.text_dim).into_any_element(),
                "Looking for speakers…",
            )
            .into_any_element(),
            Connection::Unavailable(text) => message(
                glass,
                Icon::new(AppIcon::Warning)
                    .with_size(px(22.0))
                    .into_any_element(),
                text,
            )
            .child(
                glass::pill_button("retry", "Try again", glass).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.send(Command::Rediscover, cx);
                    },
                )),
            )
            .into_any_element(),
            Connection::Connected if rooms.is_empty() => message(
                glass,
                Icon::new(AppIcon::Speaker)
                    .with_size(px(22.0))
                    .into_any_element(),
                "No rooms found.",
            )
            .into_any_element(),
            Connection::Connected => {
                let cards: Vec<AnyElement> = rooms
                    .iter()
                    .enumerate()
                    .map(|(index, room)| {
                        if self.is_full(room) {
                            self.render_card(index, room, &speakers, glass, cx)
                        } else {
                            self.render_row(index, room, glass, cx)
                        }
                    })
                    .collect();

                v_flex()
                    .id("rooms")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap_2()
                    .px_3()
                    .pb_3()
                    .when_some(notice, |list, notice| {
                        list.child(
                            div()
                                .px_2()
                                .text_size(px(12.0))
                                .text_color(glass.danger)
                                .child(notice),
                        )
                    })
                    .children(cards)
                    .into_any_element()
            }
        }
    }

    /// An idle room: one line with its name, volume, and a way to start it.
    fn render_row(
        &self,
        index: usize,
        room: &Room,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = room.id.clone();
        let hover = glass.control;

        glass::panel(glass)
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(52.0))
            .pl_1()
            .pr_2()
            .child(
                // The name doubles as the way to open the room's full controls.
                v_flex()
                    .id(("room", index))
                    .role(Role::Button)
                    .aria_label(format!("Show controls for {}", room.display_name()))
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .justify_center()
                    .h(px(42.0))
                    .px_2()
                    .rounded(px(10.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, _, _, cx| this.toggle_expanded(&id, cx)
                    }))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.0))
                            .font_medium()
                            .text_color(glass.text)
                            .child(room.display_name()),
                    )
                    .when_some(subtitle(room), |name, subtitle| {
                        name.child(
                            div()
                                .truncate()
                                .text_size(px(11.0))
                                .text_color(glass.text_dim)
                                .child(subtitle),
                        )
                    }),
            )
            .when_some(self.sliders.get(&room.id), |row, slider| {
                row.child(volume_slider(slider, room, glass).w(px(92.0)).flex_none())
            })
            .child(
                glass::icon_button(("toggle", index), AppIcon::Play, "Play", 30.0, glass)
                    .bg(glass.control)
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, _, _, cx| this.send(Command::TogglePlayback(id.clone()), cx)
                    })),
            )
            .child(self.render_group_button(index, room, glass, cx))
            .into_any_element()
    }

    /// A playing or opened room: artwork, transport, volume and grouping.
    fn render_card(
        &self,
        index: usize,
        room: &Room,
        speakers: &[Member],
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let playing = room.transport.is_active();
        let editing = self.editing.as_ref() == Some(&room.id);
        let id = room.id.clone();
        let hover = glass.control;

        glass::panel(glass)
            .flex()
            .flex_col()
            .flex_none()
            .gap_2()
            .p_3()
            .when(playing, |card| {
                card.bg(glass.accent_wash)
                    .border_color(glass.accent.opacity(0.35))
            })
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .children(self.render_artwork(room, glass, cx))
                    .child(
                        v_flex()
                            .id(("room", index))
                            .role(Role::Button)
                            .aria_label(format!("Hide controls for {}", room.display_name()))
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .gap(px(1.0))
                            // A playing room always shows its controls, so
                            // there is nothing for a click to collapse.
                            .when(!playing, |titles| {
                                titles
                                    .cursor_pointer()
                                    .rounded(px(10.0))
                                    .hover(move |style| style.bg(hover))
                                    .on_click(cx.listener({
                                        let id = id.clone();
                                        move |this, _, _, cx| this.toggle_expanded(&id, cx)
                                    }))
                            })
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .font_semibold()
                                    .text_color(glass.text)
                                    .child(room.display_name()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(glass.text_dim)
                                    .child(
                                        subtitle(room)
                                            .unwrap_or_else(|| "Nothing playing".to_owned()),
                                    ),
                            ),
                    )
                    .child(self.render_transport(index, room, glass, cx)),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        glass::icon_button(
                            ("mute", index),
                            if room.muted {
                                AppIcon::VolumeMuted
                            } else {
                                AppIcon::Volume
                            },
                            if room.muted { "Unmute" } else { "Mute" },
                            28.0,
                            glass,
                        )
                        .when(room.muted, |button| button.text_color(glass.text_faint))
                        .on_click(cx.listener({
                            let id = id.clone();
                            let muted = !room.muted;
                            move |this, _, _, cx| {
                                this.send(Command::SetMuted(id.clone(), muted), cx);
                            }
                        })),
                    )
                    .when_some(self.sliders.get(&room.id), |row, slider| {
                        row.child(volume_slider(slider, room, glass).flex_1())
                    })
                    .child(
                        div()
                            .w(px(20.0))
                            .flex_none()
                            .text_size(px(11.0))
                            .text_right()
                            .text_color(glass.text_dim)
                            .child(room.volume.to_string()),
                    )
                    .child(self.render_group_button(index, room, glass, cx)),
            )
            .when(editing, |card| {
                card.child(self.render_group_editor(index, room, speakers, glass, cx))
            })
            .into_any_element()
    }

    fn render_group_button(
        &self,
        index: usize,
        room: &Room,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let editing = self.editing.as_ref() == Some(&room.id);
        let id = room.id.clone();

        glass::icon_button(("group", index), AppIcon::Link, "Group rooms", 28.0, glass)
            .text_color(glass.text_dim)
            .when(editing || room.is_grouped(), |button| {
                button.bg(glass.control_hover).text_color(glass.accent)
            })
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_editing(&id, cx)))
    }

    /// The track's artwork, or for a playing room without any, an accent tile.
    /// Idle rooms with no artwork get nothing: an empty tile says nothing.
    fn render_artwork(&self, room: &Room, glass: &Glass, cx: &App) -> Option<AnyElement> {
        const SIZE: f32 = 44.0;
        const RADIUS: f32 = 10.0;

        if let Some(image) = self.household.read(cx).artwork(room) {
            return Some(
                img(image)
                    .flex_none()
                    .size(px(SIZE))
                    .rounded(px(RADIUS))
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
            );
        }

        room.transport.is_active().then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(SIZE))
                .rounded(px(RADIUS))
                .bg(glass.accent.opacity(0.18))
                .text_color(glass.accent)
                .child(Icon::new(AppIcon::Music).with_size(px(20.0)))
                .into_any_element()
        })
    }

    fn render_transport(
        &self,
        index: usize,
        room: &Room,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let playing = room.transport.is_active();
        let id = room.id.clone();

        h_flex()
            .flex_none()
            .items_center()
            .gap_0p5()
            .child(
                glass::icon_button(
                    ("previous", index),
                    AppIcon::Previous,
                    "Previous",
                    28.0,
                    glass,
                )
                .on_click(cx.listener({
                    let id = id.clone();
                    move |this, _, _, cx| this.send(Command::Previous(id.clone()), cx)
                })),
            )
            .child(
                glass::icon_button(
                    ("toggle", index),
                    if playing {
                        AppIcon::Pause
                    } else {
                        AppIcon::Play
                    },
                    if playing { "Pause" } else { "Play" },
                    36.0,
                    glass,
                )
                .map(|button| {
                    if playing {
                        button.bg(glass.accent).text_color(glass.on_accent)
                    } else {
                        button.bg(glass.control)
                    }
                })
                .on_click(cx.listener({
                    let id = id.clone();
                    move |this, _, _, cx| {
                        // Pausing would otherwise shrink the card to a row
                        // under the pointer; keep it open so play is right
                        // where pause was.
                        this.expanded.insert(id.clone());
                        this.send(Command::TogglePlayback(id.clone()), cx);
                    }
                })),
            )
            .child(
                glass::icon_button(("next", index), AppIcon::Next, "Next", 28.0, glass).on_click(
                    cx.listener({
                        let id = id.clone();
                        move |this, _, _, cx| this.send(Command::Next(id.clone()), cx)
                    }),
                ),
            )
    }

    /// The list of every other speaker, ticked if it plays with this room.
    fn render_group_editor(
        &self,
        index: usize,
        room: &Room,
        speakers: &[Member],
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let household = self.household.read(cx);
        let rows: Vec<AnyElement> = speakers
            .iter()
            // The room cannot be grouped with, or removed from, itself.
            .filter(|speaker| speaker.id != room.id)
            .map(|speaker| {
                let member = room.contains(&speaker.id);
                let busy = household.is_regrouping(&speaker.id);
                let command = if member {
                    Command::Leave(speaker.id.clone())
                } else {
                    Command::Join {
                        speaker: speaker.id.clone(),
                        room: room.id.clone(),
                    }
                };
                let (hover, active) = (glass.control, glass.control_hover);

                h_flex()
                    .id(SharedString::from(format!("member-{index}-{}", speaker.id)))
                    .role(Role::CheckBox)
                    .aria_label(speaker.name.clone())
                    .test_support()
                    .items_center()
                    .gap_3()
                    .h(px(32.0))
                    .px_2()
                    .rounded(px(9.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .active(move |style| style.bg(active))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(command.clone(), cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(18.0))
                            .rounded_full()
                            .map(|tick| {
                                if busy {
                                    tick.child(Spinner::new().color(glass.text_dim).xsmall())
                                } else if member {
                                    tick.bg(glass.accent)
                                        .text_color(glass.on_accent)
                                        .child(Icon::new(AppIcon::Check).with_size(px(11.0)))
                                } else {
                                    tick.border_1().border_color(glass.text_faint)
                                }
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.0))
                            .text_color(if member { glass.text } else { glass.text_dim })
                            .child(speaker.name.clone()),
                    )
                    .into_any_element()
            })
            .collect();

        v_flex()
            .gap_0p5()
            .pt_2()
            .border_t_1()
            .border_color(glass.divider)
            .child(
                div()
                    .px_2()
                    .pb_1()
                    .text_size(px(11.0))
                    .text_color(glass.text_faint)
                    .child(format!("Play {} together with", room.members[0].name)),
            )
            .map(|editor| {
                if rows.is_empty() {
                    editor.child(
                        div()
                            .px_2()
                            .pb_1()
                            .text_size(px(12.0))
                            .text_color(glass.text_dim)
                            .child("There are no other rooms to group with."),
                    )
                } else {
                    editor.children(rows)
                }
            })
    }

    fn render_settings(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let settings = Appearance::settings(cx);
        let system_dark = system_is_dark(cx);
        let tile_width = (WIDTH - 2.0 * 12.0 - 8.0) / 2.0 - 1.0;

        let themes: Vec<AnyElement> = THEMES
            .into_iter()
            .map(|theme| {
                theme_tile(
                    theme,
                    theme == settings.theme,
                    system_dark,
                    tile_width,
                    glass,
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    Appearance::update(cx, |settings| settings.theme = theme);
                }))
                .into_any_element()
            })
            .collect();

        v_flex()
            .id("settings-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2()
            .px_3()
            .pb_3()
            .child(glass::section_label(glass, "Theme"))
            .child(h_flex().flex_wrap().gap_2().children(themes))
            .child(glass::section_label(glass, "Appearance").pt_2())
            .child(
                glass::panel(glass)
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(glass.text)
                                    .child("Solid background"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(glass.text_dim)
                                    .child("Stop the desktop showing through."),
                            ),
                    )
                    .child(
                        glass::toggle(
                            "solid-background",
                            "Solid background",
                            settings.solid_background,
                            glass,
                        )
                        .on_click(cx.listener(|_, _, window, cx| {
                            Appearance::update(cx, |settings| {
                                settings.solid_background = !settings.solid_background;
                            });
                            window.set_background_appearance(window_background(cx));
                        })),
                    ),
            )
            .child(glass::section_label(glass, "About").pt_2())
            .child(
                glass::panel(glass)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(glass.text)
                                    .child(concat!("Sonibar ", env!("CARGO_PKG_VERSION"))),
                            )
                            .child(
                                glass::pill_button("quit", "Quit Sonibar", glass)
                                    .on_click(|_, _, cx| cx.quit()),
                            ),
                    )
                    .child(div().text_size(px(11.0)).text_color(glass.text_dim).child(
                        "An unofficial, independent project. Not affiliated with, \
                                 endorsed by or sponsored by Sonos, Inc.",
                    )),
            )
            .into_any_element()
    }
}

impl Render for PopoverView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let glass = Glass::of(cx);

        v_flex()
            .size_full()
            .relative()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key != "escape" {
                    return;
                }
                // Escape steps back out: from settings to rooms, then away.
                match this.page {
                    Page::Settings => this.show(Page::Rooms, cx),
                    Page::Rooms => window.remove_window(),
                }
            }))
            .overflow_hidden()
            .rounded(px(CORNER_RADIUS))
            .border_1()
            .border_color(glass.edge)
            .bg(glass.tint)
            .text_color(glass.text)
            // Light catching the top of the glass.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(96.0))
                    // Clipping does not follow the popover's rounded corners.
                    .rounded_t(px(CORNER_RADIUS))
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(glass.sheen, 0.0),
                        linear_color_stop(glass.sheen.opacity(0.0), 1.0),
                    )),
            )
            .child(self.render_header(&glass, cx))
            .child(match self.page {
                Page::Rooms => self.render_rooms(&glass, cx),
                Page::Settings => self.render_settings(&glass, cx),
            })
    }
}

/// What a room is playing and who with, if either is worth saying.
fn subtitle(room: &Room) -> Option<String> {
    let playing = room
        .now_playing
        .as_ref()
        .map(|playing| match &playing.subtitle {
            Some(artist) => format!("{} · {artist}", playing.title),
            None => playing.title.clone(),
        });
    let grouped = room.grouped_with().map(|others| format!("with {others}"));

    match (playing, grouped) {
        (Some(playing), Some(grouped)) => Some(format!("{playing} · {grouped}")),
        (playing, grouped) => playing.or(grouped),
    }
}

fn volume_slider(slider: &VolumeSlider, room: &Room, glass: &Glass) -> Slider {
    Slider::new(&slider.state)
        .accessibility_label(format!("{} volume", room.display_name()))
        .bg(if room.muted {
            glass.text_faint
        } else {
            glass.accent
        })
        .text_color(rgb(0xFFFFFF))
}

/// One choice in the theme picker: a swatch of the theme and its name.
fn theme_tile(
    theme: ThemeId,
    selected: bool,
    system_dark: bool,
    width: f32,
    glass: &Glass,
) -> glass::Button {
    let palette = theme.palette(system_dark);
    let hover = glass.control;

    h_flex()
        .id(SharedString::from(format!("theme-{}", theme.slug())))
        .role(Role::RadioButton)
        .aria_label(theme.name())
        .test_support()
        .flex_none()
        .items_center()
        .gap_2()
        .w(px(width))
        .h(px(42.0))
        .px_2()
        .rounded(px(12.0))
        .border_1()
        .border_color(if selected {
            glass.accent
        } else {
            glass.panel_edge
        })
        .bg(glass.panel)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(
            // The theme in miniature: its background, a card, and its accent.
            h_flex()
                .flex_none()
                .items_center()
                .justify_center()
                .gap(px(3.0))
                .size(px(26.0))
                .rounded(px(7.0))
                .border_1()
                .border_color(glass.panel_edge)
                .bg(rgb(palette.background))
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(10.0))
                        .rounded(px(2.0))
                        .bg(rgb(palette.text)),
                )
                .child(div().size(px(8.0)).rounded_full().bg(rgb(palette.accent))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(12.0))
                .text_color(glass.text)
                .child(theme.name()),
        )
        .when(selected, |tile| {
            tile.child(
                Icon::new(AppIcon::Check)
                    .with_size(px(12.0))
                    .text_color(glass.accent),
            )
        })
}

/// A centred icon and line of text, for when there are no rooms to show.
fn message(glass: &Glass, icon: AnyElement, text: impl Into<SharedString>) -> gpui_kit::Div {
    v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_3()
        .p_6()
        .child(glass::badge(glass, icon))
        .child(
            div()
                .text_size(px(13.0))
                .text_center()
                .text_color(glass.text_dim)
                .child(text.into()),
        )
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
    use crate::model::{Connection, Member, NowPlaying, Room, SpeakerId, Transport};
    use crate::settings::{Appearance, Settings};
    use crate::sonos::{Command, CommandLog};
    use crate::theme::ThemeId;

    fn room(id: &str, name: &str, transport: Transport) -> Room {
        Room {
            id: SpeakerId(id.to_owned()),
            members: vec![Member::new(id, name)],
            transport,
            now_playing: Some(NowPlaying {
                title: "Song".to_owned(),
                subtitle: Some("Artist".to_owned()),
            }),
            art_url: None,
            volume: 30,
            muted: false,
        }
    }

    fn options() -> WindowOptions {
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(gpui_kit::Bounds::new(
                point(px(0.0), px(0.0)),
                size(px(super::WIDTH), px(560.0)),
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
        cx.update(|cx| {
            gpui_kit::init(cx);
            // No path: tests must not read or write the user's settings.
            Appearance::install(Settings::default(), None, cx);
        });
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
            // An idle room is a single row until it is opened.
            assert!(window.try_find(("next", 0usize)).is_none());
            window.click(("room", 0usize), cx);
            window.click(("next", 0usize), cx);
            window.click(("previous", 1usize), cx);
        })
        .expect("the window is open");

        assert_eq!(
            log.take(),
            [
                Command::TogglePlayback(SpeakerId("RINCON_B".into())),
                Command::Next(SpeakerId("RINCON_A".into())),
                Command::Previous(SpeakerId("RINCON_B".into())),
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
                [Command::SetMuted(SpeakerId("RINCON_A".into()), expected)]
            );
        }
    }

    #[gpui_kit::test]
    fn group_editor_joins_and_removes_speakers(cx: &mut TestAppContext) {
        let mut kitchen = room("RINCON_B", "Kitchen", Transport::Playing);
        kitchen.members.push(Member::new("RINCON_C", "Office"));
        let rooms = vec![room("RINCON_A", "Bedroom", Transport::Paused), kitchen];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            // The editor is closed until asked for.
            assert!(window.try_find("member-1-RINCON_A").is_none());

            window.click(("group", 1usize), cx);
            // A room is never offered itself.
            assert!(window.try_find("member-1-RINCON_B").is_none());
            // Bedroom is elsewhere, so ticking it brings it in.
            window.click("member-1-RINCON_A", cx);
            // Office already plays with Kitchen, so ticking it takes it out.
            window.click("member-1-RINCON_C", cx);
        })
        .expect("the window is open");

        assert_eq!(
            log.take(),
            [
                Command::Join {
                    speaker: SpeakerId("RINCON_A".into()),
                    room: SpeakerId("RINCON_B".into()),
                },
                Command::Leave(SpeakerId("RINCON_C".into())),
            ]
        );
        // Both are shown as busy until the speakers report the new grouping.
        cx.read(|cx| {
            let household = household.read(cx);
            assert!(household.is_regrouping(&SpeakerId("RINCON_A".into())));
            assert!(household.is_regrouping(&SpeakerId("RINCON_C".into())));
        });

        cx.update_window(window, |_, window, cx| {
            window.click(("group", 1usize), cx);
            assert!(window.try_find("member-1-RINCON_A").is_none());
        })
        .expect("the window is open");
    }

    #[gpui_kit::test]
    fn idle_rooms_start_playback_from_their_row(cx: &mut TestAppContext) {
        let rooms = vec![room("RINCON_A", "Bedroom", Transport::Stopped)];
        let (window, _, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("mute", 0usize)).is_none());
            window.click(("toggle", 0usize), cx);
        })
        .expect("the window is open");

        assert_eq!(
            log.take(),
            [Command::TogglePlayback(SpeakerId("RINCON_A".into()))]
        );
    }

    #[gpui_kit::test]
    fn settings_page_changes_the_theme_and_background(cx: &mut TestAppContext) {
        let rooms = vec![room("RINCON_A", "Bedroom", Transport::Playing)];
        let (window, _, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("theme-nord").is_none());

            window.click("settings", cx);
            // The rooms are replaced by the settings, not shown beside them.
            assert!(window.try_find(("toggle", 0usize)).is_none());
            window.click("theme-nord", cx);
            window.click("solid-background", cx);
        })
        .expect("the window is open");

        let settings = cx.read(Appearance::settings);
        assert_eq!(
            settings,
            Settings {
                theme: ThemeId::Nord,
                solid_background: true,
            }
        );

        cx.update_window(window, |_, window, cx| {
            window.click("back", cx);
            assert!(window.try_find("theme-nord").is_none());
            assert!(window.try_find(("toggle", 0usize)).is_some());
        })
        .expect("the window is open");
        // Changing settings never touches the speakers.
        assert_eq!(log.take(), []);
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
