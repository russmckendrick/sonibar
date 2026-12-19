//! Single-room players. The cursor is both the keyboard target and the room
//! on the display. The dial uses the same slider states as Classic.

use std::cell::Cell;
use std::time::Duration;

use gpui_kit::base::{Slider, SliderIndicator, SliderThumb, SliderTrack};
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Bounds, Context, Div,
    DragMoveEvent, Empty, Hsla, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, TestSupportExt as _, Transformation, Window, canvas, div, fill, img,
    linear_color_stop, linear_gradient, percentage, point, px, relative, size,
};

use super::glass::{self, Button, Glass};
use super::{CORNER_RADIUS, Marquee, Page, PopoverView, VolumeSlider, single};
use crate::assets::{self, AppIcon};
use crate::model::{self, Member, Room, Source, SpeakerId};
use crate::settings::{Layout, Settings};
use crate::theme;

/// Size for the tallest selectable room without reserving a seek bar
/// when the entire household is idle or listening to streams.
pub(super) fn height(settings: &Settings, rooms: &[Room]) -> f32 {
    let count = rooms.len();
    let seek = rooms
        .iter()
        .any(|r| r.progress.is_some_and(|p| p.is_seekable()));
    let player = match settings.layout {
        Layout::Afterglow | Layout::Synthwave | Layout::Aurora | Layout::BlueHour => {
            let metadata = if rooms.iter().any(|r| r.now_playing.is_some()) {
                19.
            } else {
                0.
            };
            211. + metadata
        }
        Layout::TapeDeck => 280.,
        Layout::Skin98 => 131.,
        Layout::Modern => 110.,
    } + if seek { 34. } else { 0. };
    let list = if count > 1 && settings.layout == Layout::Modern {
        46. + (count - 1) as f32 * 53.
    } else if count > 1 {
        38. + (count - 1) as f32 * 52.
    } else {
        0.
    };
    let shortcuts = if settings.scenes.is_empty() && settings.pins.is_empty() {
        0.
    } else {
        34.
    };
    let footer = if super::playback::has_actions(rooms, !settings.pins.is_empty()) {
        60. + shortcuts
    } else {
        0.
    };
    (58. + player + list + footer).clamp(320., 680.)
}

impl PopoverView {
    pub(super) fn select_player_room(&mut self, id: &SpeakerId, cx: &mut Context<Self>) {
        self.cursor = Some(id.clone());
        self.rooms_scroll.set_offset(Default::default());
        self.editing = None;
        cx.notify();
    }

    pub(super) fn player_index(&self, rooms: &[Room]) -> usize {
        rooms
            .iter()
            .position(|room| self.cursor.as_ref() == Some(&room.id))
            .unwrap_or(0)
    }

    pub(super) fn render_player(
        &self,
        layout: Layout,
        rooms: &[Room],
        speakers: &[Member],
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let index = self.player_index(rooms);
        let room = &rooms[index];
        let display = match layout {
            Layout::Afterglow | Layout::Synthwave | Layout::Aurora | Layout::BlueHour => {
                self.scenic(index, room, glass, cx)
            }
            Layout::TapeDeck => self.tape_deck(index, room, cx),
            Layout::Skin98 => self.skin98(index, room, cx),
            Layout::Modern => self.modern(index, room, glass, cx),
        };
        let modern = layout == Layout::Modern;
        let hero = self
            .masthead(glass, Some(room), cx)
            .child(display)
            .border_b_1()
            .border_color(glass.divider);
        let mut items = vec![hero.into_any_element()];
        if self.members_open.contains(&room.id) && room.is_grouped() {
            items.push(
                v_flex()
                    .flex_none()
                    .px_4()
                    .py_2()
                    .child(self.render_group_members(room, glass, cx))
                    .into_any_element(),
            );
        }
        if self.editing.as_ref() == Some(&room.id) {
            items.push(
                v_flex()
                    .flex_none()
                    .px_4()
                    .py_2()
                    .child(self.render_group_editor(index, room, speakers, glass, cx))
                    .into_any_element(),
            );
        }
        if rooms.len() > 1 {
            let others = rooms
                .iter()
                .filter(|r| r.id != room.id && r.transport.is_active())
                .count();
            let status = match others {
                0 => "All quiet".to_owned(),
                n => format!("{n} playing"),
            };
            items.push(
                h_flex()
                    .flex_none()
                    .h(px(38.))
                    .px_4()
                    .when(modern, |row| row.px_5().h(px(32.)))
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(if modern { 12. } else { 14. }))
                            .font_semibold()
                            .text_color(if modern {
                                glass.text_dim
                            } else {
                                glass.accent_text
                            })
                            .child(if layout == Layout::Skin98 {
                                "OTHER ROOMS"
                            } else {
                                "Other rooms"
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(glass.text_dim)
                            .child(status),
                    )
                    .into_any_element(),
            );
            if modern {
                let mut list = v_flex()
                    .flex_none()
                    .mx_3()
                    .mb_2()
                    .rounded(px(16.))
                    .border_1()
                    .border_color(glass.panel_edge)
                    .bg(glass.panel)
                    .overflow_hidden();
                let mut first = true;
                for (i, other) in rooms.iter().enumerate() {
                    if i != index {
                        if !first {
                            list = list.child(div().h(px(1.)).mx_3().bg(glass.divider));
                        }
                        first = false;
                        list = list.child(self.render_row(i, other, glass, cx));
                    }
                }
                items.push(list.into_any_element());
            } else {
                for (i, other) in rooms.iter().enumerate() {
                    if i != index {
                        items.push(self.render_row(i, other, glass, cx));
                    }
                }
            }
        }
        items
    }

    fn display_name(
        &self,
        index: usize,
        room: &Room,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id = room.id.clone();
        let hover = glass.control_hover;
        h_flex()
            .id(("room", index))
            .test_support()
            .items_center()
            .gap_1p5()
            .min_w_0()
            .h(px(24.))
            .text_size(px(12.))
            .font_semibold()
            .text_color(glass.text)
            .when(room.is_grouped(), |row| {
                row.role(Role::Button)
                    .aria_label(format!("Speakers in {}", room.display_name()))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_expanded(&id, cx)))
            })
            .when(room.transport.is_active(), |row| {
                row.child(levels(index, glass.accent_text))
            })
            .child(div().truncate().child(room.display_name()))
            .when(room.is_grouped(), |row| {
                row.child(Icon::new(AppIcon::Expand).with_size(px(12.)))
            })
    }

    /// The toolbar and player share one uninterrupted surface. Secondary
    /// pages keep a shallow crop of the same landscape behind navigation.
    pub(super) fn masthead(&self, g: &Glass, room: Option<&Room>, cx: &mut Context<Self>) -> Div {
        let mut head = v_flex().relative().flex_none().rounded_t(px(CORNER_RADIUS));
        if let Some((image, palette)) = scenery(g.layout, cx) {
            let cover = room
                .filter(|_| g.layout == Layout::Afterglow)
                .and_then(|room| self.household.read(cx).artwork(room));
            let illustration = cover.is_none();
            let art = cover.map(img).unwrap_or_else(|| img(image));
            let bg = Glass::display(palette);
            let progress = room
                .and_then(|r| self.household.read(cx).progress(r))
                .filter(|p| p.is_seekable())
                .map(|p| (p.elapsed as f32 / p.duration as f32).min(1.));
            let height = if room.is_some() { 214. } else { 72. };
            let layer = || {
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px(height))
                    .rounded_t(px(CORNER_RADIUS))
            };
            head = head
                .bg(bg.tint)
                .child(
                    art.absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(px(height))
                        .rounded_t(px(CORNER_RADIUS))
                        .object_fit(ObjectFit::Cover),
                )
                .when(g.layout == Layout::BlueHour, |head| {
                    head.child(
                        img(assets::night(cx))
                            .absolute()
                            .top_0()
                            .left_0()
                            .w_full()
                            .h(px(height))
                            .rounded_t(px(CORNER_RADIUS))
                            .object_fit(ObjectFit::Cover)
                            .opacity(progress.unwrap_or(0.65)),
                    )
                })
                .when(g.layout == Layout::Aurora && room.is_some(), |head| {
                    head.child(aurora(&bg))
                })
                .when(
                    g.layout == Layout::Afterglow && illustration && room.is_some(),
                    |head| head.child(super::afterglow::sky(bg)),
                )
                .when(g.layout == Layout::Synthwave && room.is_some(), |head| {
                    head.child(grid(
                        room.is_some_and(|r| r.transport.is_active()),
                        bg.accent,
                    ))
                })
                .child(layer().bg(linear_gradient(
                    180.,
                    linear_color_stop(
                        bg.tint.opacity(if room.is_none() {
                            0.54
                        } else if illustration {
                            0.36
                        } else {
                            0.90
                        }),
                        0.,
                    ),
                    linear_color_stop(
                        bg.tint.opacity(0.),
                        if room.is_none() {
                            1.
                        } else if illustration {
                            0.35
                        } else {
                            0.66
                        },
                    ),
                )))
                .child(layer().bg(linear_gradient(
                    180.,
                    linear_color_stop(
                        bg.tint.opacity(0.),
                        if room.is_none() {
                            0.
                        } else if illustration {
                            0.60
                        } else {
                            0.40
                        },
                    ),
                    linear_color_stop(bg.tint, 1.),
                )))
                .when(room.is_none(), |head| head.pb_4().mb_2());
        }
        if g.layout == Layout::Modern
            && let Some(room) = room
        {
            let cover = self.household.read(cx).artwork(room);
            head = head.child(modern_backdrop(g, cover, room.transport.is_active()));
        }
        head.child(self.render_header(g, cx)).when(
            g.layout == Layout::TapeDeck && room.is_none(),
            |head| {
                let label = Glass::display(theme::LABEL);
                head.child(h_flex().mb_2().h(px(4.)).children(
                    [label.tint, g.accent, label.accent].map(|ink| div().flex_1().h_full().bg(ink)),
                ))
            },
        )
    }

    fn scenic(&self, index: usize, room: &Room, g: &Glass, cx: &mut Context<Self>) -> Div {
        let synth = g.layout == Layout::Synthwave;
        let source = room
            .now_playing
            .as_ref()
            .is_some_and(|n| n.is_line_in() || n.source == Source::Tv);
        let id = room.id.clone();
        let idle = room.now_playing.is_none();
        v_flex()
            .flex_none()
            .px_4()
            .pt(px(93.))
            .pb_3()
            .gap_2()
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .when(source, |row| row.child(self.render_artwork(room, g, cx)))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                h_flex().child(
                                    h_flex()
                                        .max_w_full()
                                        .px_2()
                                        .rounded(g.radius(20.))
                                        .bg(g.tint.opacity(0.86))
                                        .when(synth, |chip| {
                                            chip.font_family(mono())
                                                .border_1()
                                                .border_color(g.panel_edge)
                                        })
                                        .child(self.display_name(index, room, g, cx)),
                                ),
                            )
                            .when(!idle, |col| {
                                col.child(track(index, room, g, if source { 21. } else { 27. }))
                            })
                            .when(idle, |col| {
                                col.child(
                                    h_flex()
                                        .id("choose-music")
                                        .test_support()
                                        .role(Role::Button)
                                        .aria_label("Choose music")
                                        .cursor_pointer()
                                        .gap_1()
                                        .h(px(43.))
                                        .items_center()
                                        .text_color(g.text)
                                        .hover({
                                            let accent = g.accent_text;
                                            move |row| row.text_color(accent)
                                        })
                                        .child(
                                            div()
                                                .text_size(px(22.))
                                                .font_bold()
                                                .child("Choose music"),
                                        )
                                        .child(Icon::new(AppIcon::Forward).with_size(px(16.)))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.target = Some(id.clone());
                                            this.show(Page::Media, window, cx);
                                        })),
                                )
                            }),
                    )
                    .child(self.render_transport(index, room, g, cx)),
            )
            .children(self.render_progress(index, room, g, cx))
            .child(self.volume_controls(index, room, g, cx))
    }

    /// The selected room across the top in the theme's own colours: its
    /// artwork, what is playing and the transport on one line, then the
    /// place in the track and the volume. The backdrop is `modern_backdrop`.
    fn modern(&self, index: usize, room: &Room, g: &Glass, cx: &mut Context<Self>) -> Div {
        const ART: f32 = 64.;
        let playing = room.transport.is_active();
        let idle = room.now_playing.is_none();
        let id = room.id.clone();
        let line_in = room.now_playing.as_ref().is_some_and(|n| n.is_line_in());
        let tv = room
            .now_playing
            .as_ref()
            .is_some_and(|n| n.source == Source::Tv);
        let cover = self.household.read(cx).artwork(room);
        let art: AnyElement = if let Some(image) = cover.clone() {
            img(image)
                .flex_none()
                .size(px(ART))
                .rounded(px(12.))
                .object_fit(ObjectFit::Cover)
                .into_any_element()
        } else if line_in {
            super::record(ART, playing, g).into_any_element()
        } else if tv {
            super::television(ART, playing, g).into_any_element()
        } else {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(ART))
                .rounded(px(14.))
                .bg(g.accent.opacity(if playing { 0.22 } else { 0.1 }))
                .text_color(if playing { g.accent_text } else { g.text_dim })
                .map(|tile| {
                    if idle {
                        tile.child(super::speaker_icon(&room.members[0].model, 40.))
                    } else {
                        tile.child(Icon::new(AppIcon::Music).with_size(px(26.)))
                    }
                })
                .into_any_element()
        };
        v_flex()
            .px_4()
            .pt_1()
            .pb_3()
            .gap_2()
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .child(art)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(h_flex().child(self.display_name(index, room, g, cx)))
                            .when(!idle, |col| col.child(track(index, room, g, 18.)))
                            .when(idle, |col| {
                                col.child(
                                    h_flex()
                                        .id("choose-music")
                                        .test_support()
                                        .role(Role::Button)
                                        .aria_label("Choose music")
                                        .cursor_pointer()
                                        .gap_1()
                                        .items_center()
                                        .text_color(g.text)
                                        .hover({
                                            let accent = g.accent_text;
                                            move |row| row.text_color(accent)
                                        })
                                        .child(
                                            div()
                                                .text_size(px(18.))
                                                .font_bold()
                                                .child("Choose music"),
                                        )
                                        .child(Icon::new(AppIcon::Forward).with_size(px(16.)))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.target = Some(id.clone());
                                            this.show(Page::Media, window, cx);
                                        })),
                                )
                            }),
                    )
                    .child(self.render_transport(index, room, g, cx)),
            )
            .children(self.render_progress(index, room, g, cx))
            .child(self.volume_controls(index, room, g, cx))
    }

    fn tape_deck(&self, index: usize, room: &Room, cx: &mut Context<Self>) -> Div {
        let case = Glass::of(cx);
        let label = Glass::display(theme::LABEL);
        let playing = room.transport.is_active();
        let cassette = v_flex()
            .relative()
            .w(px(338.))
            .h(px(184.))
            .flex_none()
            .rounded(px(10.))
            .shadow(glass::lift(case.shadow, px(8.)))
            .child(img(assets::cassette(cx)).absolute().inset_0().size_full())
            .children([97., 241.].into_iter().enumerate().map(|(i, centre)| {
                let hub = Icon::new(AppIcon::Reel)
                    .with_size(px(38.))
                    .text_color(label.tint);
                div()
                    .absolute()
                    .left(px(centre - 19.))
                    .top(px(80.))
                    .size(px(38.))
                    .map(|slot| {
                        if playing {
                            slot.child(hub.with_animation(
                                ("tape-reel", i),
                                Animation::new(Duration::from_secs(3)).repeat(),
                                |hub, turn| hub.transform(Transformation::rotate(percentage(turn))),
                            ))
                        } else {
                            slot.child(hub)
                        }
                    })
            }))
            .child(
                v_flex()
                    .absolute()
                    .left(px(56.))
                    .top(px(18.))
                    .right(px(26.))
                    .font_family(mono())
                    .text_color(label.text)
                    .child(
                        div().font_bold().child(
                            Marquee::new(
                                ("track", index),
                                room.now_playing
                                    .as_ref()
                                    .map_or_else(|| "Side A".into(), |n| n.title.clone()),
                            )
                            .text_size(px(17.))
                            .text_color(label.text),
                        ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(self.display_name(index, room, &label, cx))
                            .when_some(
                                room.now_playing.as_ref().and_then(|n| n.subtitle.clone()),
                                |line, by| {
                                    line.child(
                                        div().flex_1().min_w_0().child(
                                            Marquee::new(("by", index), by)
                                                .text_size(px(11.))
                                                .text_color(label.text_dim),
                                        ),
                                    )
                                },
                            ),
                    ),
            );
        v_flex()
            .flex_none()
            .px_4()
            .pb_3()
            .gap_2()
            .child(cassette)
            .children(self.render_progress(index, room, &case, cx))
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(self.volume_controls(index, room, &case, cx)),
                    )
                    .when_some(self.sliders.get(&room.id), |row, slider| {
                        row.child(dial(slider, room, &case))
                    }),
            )
    }

    fn skin98(&self, index: usize, room: &Room, cx: &mut Context<Self>) -> Div {
        let metal = Glass::of(cx);
        let led = Glass::display(theme::PHOSPHOR);
        let elapsed = self
            .household
            .read(cx)
            .progress(room)
            .map(|p| model::clock(p.elapsed))
            .unwrap_or_else(|| "--:--".into());
        panel(&metal)
            .font_family(mono())
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        v_flex()
                            .w(px(104.))
                            .flex_none()
                            .items_center()
                            .bg(led.tint)
                            .py_1()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(22.))
                                    .font_bold()
                                    .text_color(led.text)
                                    .child(elapsed),
                            )
                            .child(spectrum(room, &led, Some(metal.accent))),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(self.display_name(index, room, &metal, cx))
                            .child(
                                v_flex()
                                    .bg(led.tint)
                                    .px_2()
                                    .py_1()
                                    .child(track(index, room, &led, 14.)),
                            ),
                    ),
            )
            .children(self.render_progress(index, room, &metal, cx))
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(self.render_transport(index, room, &metal, cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(self.volume_controls(index, room, &metal, cx)),
                    ),
            )
    }
}

fn panel(g: &Glass) -> Div {
    v_flex()
        .flex_none()
        .px_3()
        .pb_3()
        .gap_2()
        .text_color(g.text)
}

pub(super) fn mono() -> &'static str {
    if cfg!(target_os = "macos") {
        "Menlo"
    } else if cfg!(windows) {
        "Consolas"
    } else {
        "monospace"
    }
}

fn track(index: usize, room: &Room, g: &Glass, size: f32) -> Div {
    let now = room.now_playing.as_ref();
    let title = now.map_or("Nothing playing", |n| n.title.as_str());
    let by = now
        .and_then(|n| n.subtitle.clone())
        .or_else(|| room.grouped_with().map(|others| format!("with {others}")));
    v_flex()
        .flex_1()
        .min_w_0()
        .w_full()
        .child(
            div().w_full().font_bold().child(
                Marquee::new(("track", index), title.to_owned())
                    .text_size(px(size))
                    .text_color(g.text),
            ),
        )
        .when_some(by, |col, by| {
            col.child(
                Marquee::new(("by", index), by)
                    .text_size(px(12.))
                    .text_color(g.text_dim),
            )
        })
}

pub(super) fn transport_key(button: Button, main: bool, layout: Layout, g: &Glass) -> Button {
    match layout {
        Layout::Modern
        | Layout::Afterglow
        | Layout::Synthwave
        | Layout::Aurora
        | Layout::BlueHour => {
            if main {
                button
                    .size(px(48.))
                    .when(layout == Layout::Synthwave, |b| {
                        b.rounded_full()
                            .shadow(glass::lift(g.accent.opacity(0.54), px(15.)))
                    })
                    .bg(g.accent)
                    .text_color(g.on_accent)
            } else {
                button.size(px(30.))
            }
        }
        Layout::TapeDeck | Layout::Skin98 => {
            let deck = layout == Layout::TapeDeck;
            button
                .w(px(if deck {
                    if main { 46. } else { 36. }
                } else {
                    28.
                }))
                .h(px(if deck { 48. } else { 28. }))
                .rounded(px(if deck { 5. } else { 2. }))
                .border_1()
                .border_color(g.edge)
                .shadow(glass::lift(g.shadow, px(2.)))
                .when(main, |button| button.bg(g.accent).text_color(g.on_accent))
                .when(!main, |button| {
                    button
                        .bg(linear_gradient(
                            180.,
                            linear_color_stop(g.text, 0.),
                            linear_color_stop(g.text_dim, 1.),
                        ))
                        .text_color(g.tint)
                })
        }
    }
}

/// Decorative segmented bars. The speakers report transport state, not PCM.
fn spectrum(room: &Room, g: &Glass, peak: Option<Hsla>) -> AnyElement {
    let playing = room.transport.is_active();
    let ink = g.text;
    let bars = move |phase: f32| {
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                for i in 0..22 {
                    let x = i as f32;
                    let level = if playing {
                        let sample = (x * 0.39 + phase).sin() * (x * 0.73 - phase).cos();
                        2 + (8. * sample.abs()) as i32
                    } else {
                        1
                    };
                    for j in 0..level {
                        let color = if j >= 7 { peak.unwrap_or(ink) } else { ink };
                        window.paint_quad(fill(
                            Bounds::new(
                                bounds.origin + point(px(x * 4.), px((10 - j) as f32 * 3.)),
                                size(px(3.), px(2.)),
                            ),
                            color,
                        ));
                    }
                }
            },
        )
        .w(px(88.))
        .h(px(33.))
        .flex_none()
    };
    if playing {
        div()
            .flex_none()
            .with_animation(
                gpui_kit::SharedString::from(format!("spectrum-{}", room.id)),
                Animation::new(Duration::from_secs(2)).repeat(),
                move |container, t| container.child(bars(t * std::f32::consts::TAU)),
            )
            .into_any_element()
    } else {
        bars(0.).into_any_element()
    }
}

/// A relative gesture: touching the top of a dial must never jump to 100.
#[derive(Clone)]
struct Turn {
    slider: gpui_kit::EntityId,
    start: Cell<Option<f32>>,
    volume: f32,
}
impl Render for Turn {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}
impl Turn {
    fn level(&self, y: f32) -> f32 {
        let origin = self.start.get().unwrap_or(y);
        self.start.set(Some(origin));
        (self.volume + (origin - y) / 2.).round().clamp(0., 100.)
    }
}

fn dial(slider: &VolumeSlider, room: &Room, g: &Glass) -> Slider {
    let state = slider.state.clone();
    let volume = f32::from(room.volume);
    let angle = (volume * 2.7 - 135.).to_radians();
    let (ink, hot) = (g.text, g.accent);
    Slider::new(&state)
        .vertical()
        .accessibility_label(format!("{} volume", room.display_name()))
        .size(px(74.))
        .flex_none()
        .child(
            div()
                .id("volume-dial")
                .test_support()
                .relative()
                .size_full()
                .cursor_ns_resize()
                .on_drag(
                    Turn {
                        slider: state.entity_id(),
                        start: Cell::new(None),
                        volume,
                    },
                    |turn, _, _, cx| cx.new(|_| turn.clone()),
                )
                .on_drag_move(move |event: &DragMoveEvent<Turn>, window, cx| {
                    // A regroup or a keyboard change can replace the room mid-drag.
                    let turn = event.drag(cx);
                    if turn.slider != state.entity_id() {
                        return;
                    }
                    let next = turn.level(event.event.position.y.as_f32());
                    state.update(cx, |state, cx| {
                        let delta = next - single(state.value());
                        state.step_thumb(false, delta, window, cx);
                    });
                })
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            for n in 0..=30 {
                                let a = (n as f32 * 9. - 135.).to_radians();
                                let dot = bounds.origin
                                    + point(px(36. + a.sin() * 35.), px(36. - a.cos() * 35.));
                                window.paint_quad(fill(
                                    Bounds::new(dot, size(px(2.), px(2.))),
                                    ink.opacity(0.7),
                                ));
                            }
                        },
                    )
                    .absolute()
                    .size_full(),
                )
                .child(
                    div()
                        .absolute()
                        .inset(px(7.))
                        .rounded_full()
                        .shadow(glass::lift(g.shadow, px(5.)))
                        .border_2()
                        .border_color(g.text_dim)
                        .bg(linear_gradient(
                            130.,
                            linear_color_stop(g.text, 0.),
                            linear_color_stop(g.text_faint, 1.),
                        ))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(g.tint)
                        .font_family(mono())
                        .font_bold()
                        .text_size(px(17.))
                        .child(room.volume.to_string())
                        .child(
                            div()
                                .absolute()
                                .left(px(25. + angle.sin() * 22.))
                                .top(px(25. - angle.cos() * 22.))
                                .size(px(6.))
                                .rounded_full()
                                .bg(hot),
                        ),
                ),
        )
}

/// A small sample of each display so users can recognise a layout by sight.
pub(super) fn layout_tile(layout: Layout, selected: bool, glass: &Glass, cx: &App) -> Button {
    let g = match layout {
        Layout::Modern => *glass,
        Layout::Afterglow | Layout::BlueHour | Layout::Aurora | Layout::Synthwave => *glass,
        Layout::TapeDeck => Glass::display(theme::DECK),
        Layout::Skin98 => Glass::display(theme::PHOSPHOR),
    };
    let preview = h_flex()
        .relative()
        .items_center()
        .justify_center()
        .h(px(30.))
        .w_full()
        .rounded(px(5.))
        .bg(g.tint);
    let preview = match layout {
        Layout::Modern => preview.child(
            Icon::new(AppIcon::Mark)
                .with_size(px(20.))
                .text_color(g.accent_text),
        ),
        _ if layout != Layout::Skin98 => {
            let art = scenery(layout, cx).map_or_else(|| assets::cassette(cx), |(image, _)| image);
            preview
                .child(
                    img(art)
                        .size_full()
                        .rounded(px(5.))
                        .object_fit(ObjectFit::Cover),
                )
                .when(layout == Layout::BlueHour, |preview| {
                    preview.child(
                        img(assets::night(cx))
                            .absolute()
                            .inset_0()
                            .size_full()
                            .rounded(px(5.))
                            .object_fit(ObjectFit::Cover)
                            .opacity(0.52),
                    )
                })
        }
        _ => preview.gap(px(2.)).items_end().pb_1p5().children(
            [5., 11., 18., 14., 6., 9., 15., 7.]
                .map(|height| div().w(px(3.)).h(px(height)).bg(g.text)),
        ),
    };
    let hover = glass.control_hover;
    div()
        .id(gpui_kit::SharedString::from(format!(
            "layout-{}",
            layout.slug()
        )))
        .role(Role::RadioButton)
        .aria_label(layout.name())
        .test_support()
        .flex()
        .flex_col()
        .w(px(
            if matches!(
                layout,
                Layout::Synthwave | Layout::BlueHour | Layout::Aurora
            ) {
                112.
            } else {
                83.
            },
        ))
        .min_w_0()
        .p_1()
        .gap_1()
        .items_center()
        .cursor_pointer()
        .rounded(glass.radius(9.))
        .border_1()
        .border_color(if selected {
            glass.accent
        } else {
            glass.panel_edge
        })
        .bg(if selected {
            glass.accent_wash
        } else {
            glass.control
        })
        .hover(move |style| style.bg(hover))
        .child(preview)
        .child(
            div()
                .whitespace_nowrap()
                .text_size(px(10.))
                .font_medium()
                .text_color(glass.text)
                .child(layout.name()),
        )
}

/// Small playback indicator. The pattern is decorative, never sampled audio.
pub(super) fn levels(index: usize, ink: Hsla) -> impl IntoElement {
    h_flex()
        .flex_none()
        .h(px(14.))
        .items_center()
        .gap(px(1.5))
        .with_animation(
            ("levels", index),
            Animation::new(Duration::from_millis(1200)).repeat(),
            move |line, t| {
                line.children([2., 3., 1., 2.].into_iter().enumerate().map(|(i, rate)| {
                    let v = (std::f32::consts::TAU * t * rate + i as f32 * 2.).sin();
                    div().w(px(2.)).h(px(8. + v * 4.)).rounded_full().bg(ink)
                }))
            },
        )
}

/// Perspective lines accelerate out of the horizon, one row per cycle.
fn grid(playing: bool, ink: Hsla) -> AnyElement {
    let surface = div().absolute().top(px(132.)).left_0().w_full().h(px(82.));
    let lines = move |surface: Div, t: f32| {
        surface.children((0..8).map(|i| {
            let y = ((i as f32 + t) / 8.).powi(2);
            div()
                .absolute()
                .top(px(y * 81.))
                .w_full()
                .h(px(1.))
                .bg(ink.opacity(0.65 * (1. - y)))
        }))
    };
    if playing {
        surface
            .with_animation(
                "grid",
                Animation::new(Duration::from_millis(760)).repeat(),
                lines,
            )
            .into_any_element()
    } else {
        lines(surface, 0.).into_any_element()
    }
}

pub(super) fn trim(g: &Glass) -> Div {
    let space = v_flex().flex_1().min_w_0();
    match g.layout {
        Layout::Skin98 | Layout::TapeDeck => space.gap(px(2.)).children((0..4).map(|_| {
            div()
                .h(px(2.))
                .bg(g.shadow)
                .border_b_1()
                .border_color(g.edge)
        })),
        _ => space,
    }
}

/// Keep the full hit area while drawing a slimmer track. The base slider
/// retains keyboard, drag, accessibility and release behaviour.
pub(super) fn strip(
    slider: &VolumeSlider,
    label: String,
    g: &Glass,
    muted: bool,
    seek: bool,
    cx: &App,
) -> Slider {
    let state = &slider.state;
    let level =
        relative(single(state.read(cx).value()) / if seek { super::PROGRESS_STEPS } else { 100. });
    let hardware = matches!(g.layout, Layout::TapeDeck | Layout::Skin98);
    let ink = if muted {
        g.text_faint
    } else if seek && g.layout == Layout::Afterglow {
        g.text
    } else {
        g.accent
    };
    let width = if hardware || seek { 8. } else { 11. };
    let height = if hardware { 14. } else { width };
    let thickness = if seek { 3. } else { 4. };
    Slider::new(state)
        .accessibility_label(label)
        .min_w_0()
        .h(px(24.))
        .child(
            SliderTrack::new(state)
                .size_full()
                .flex()
                .items_center()
                .child(
                    SliderIndicator::new(state)
                        .relative()
                        .w_full()
                        .h(px(thickness))
                        .rounded_full()
                        .bg(g.text.opacity(0.18))
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .w(level)
                                .h_full()
                                .rounded_full()
                                .bg(ink),
                        )
                        .child(
                            SliderThumb::new(state)
                                .absolute()
                                .left(level)
                                .ml(px(-width / 2.))
                                .top(px((thickness - height) / 2.))
                                .w(px(width))
                                .h(px(height))
                                .rounded(px(if hardware { 1. } else { width / 2. }))
                                .bg(g.text)
                                .shadow(glass::lift(g.shadow, px(3.))),
                        ),
                ),
        )
}

/// Each illustrated style uses one continuous image for the player, with
/// a shallow crop behind navigation on the other pages.
fn scenery(
    layout: Layout,
    cx: &App,
) -> Option<(std::sync::Arc<gpui_kit::RenderImage>, theme::Palette)> {
    Some(match layout {
        Layout::Afterglow => (assets::landscape(cx), theme::SUNSET),
        Layout::BlueHour => (assets::dusk(cx), theme::TWILIGHT),
        Layout::Aurora => (assets::aurora(cx), theme::AURORA),
        Layout::Synthwave => (assets::horizon(cx), theme::NEON),
        _ => return None,
    })
}

/// Behind the header and the selected room: the track's cover art under a
/// scrim of the theme's background, heavier towards the controls so text
/// reads against much the same colour as without it; or, with no artwork,
/// a glow of the accent from the top corner while the room plays.
fn modern_backdrop(
    g: &Glass,
    cover: Option<std::sync::Arc<gpui_kit::Image>>,
    playing: bool,
) -> Div {
    let layer = || {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .rounded_t(px(CORNER_RADIUS))
    };
    let base = Hsla { a: 1., ..g.tint };
    match cover {
        Some(image) => layer()
            .child(
                img(image)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded_t(px(CORNER_RADIUS))
                    .object_fit(ObjectFit::Cover),
            )
            .child(layer().bg(linear_gradient(
                180.,
                linear_color_stop(base.opacity(0.5), 0.),
                linear_color_stop(base.opacity(0.94), 0.62),
            )))
            .child(flow(g, if playing { 0.16 } else { 0.06 }, playing)),
        None => layer().child(flow(g, if playing { 0.32 } else { 0.12 }, playing)),
    }
}

/// Two soft washes of the accent, the second a little along the colour
/// wheel, that drift and swell slowly while the room plays and rest when it
/// does not.
fn flow(g: &Glass, strength: f32, moving: bool) -> AnyElement {
    let accent = g.accent;
    let shifted = Hsla {
        h: (accent.h + 0.92).fract(),
        ..accent
    };
    let paint = move |layer: Div, t: f32| {
        let phase = t * std::f32::consts::TAU;
        let wash = || {
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .rounded_t(px(CORNER_RADIUS))
        };
        layer
            .child(wash().bg(linear_gradient(
                150. + 40. * phase.sin(),
                linear_color_stop(accent.opacity(strength * (0.85 + 0.15 * phase.cos())), 0.),
                linear_color_stop(accent.opacity(0.), 0.62 + 0.12 * (phase * 2.).sin()),
            )))
            .child(wash().bg(linear_gradient(
                315. + 35. * phase.cos(),
                linear_color_stop(
                    shifted.opacity(strength * (0.5 + 0.25 * (phase + 1.3).sin())),
                    0.,
                ),
                linear_color_stop(shifted.opacity(0.), 0.55 + 0.1 * phase.sin()),
            )))
    };
    let layer = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .rounded_t(px(CORNER_RADIUS));
    if moving {
        layer
            .with_animation(
                "modern-flow",
                Animation::new(Duration::from_secs(18)).repeat(),
                paint,
            )
            .into_any_element()
    } else {
        paint(layer, 0.).into_any_element()
    }
}

fn aurora(g: &Glass) -> impl IntoElement {
    let mint = g.accent;
    let violet = Glass::display(theme::TWILIGHT).accent;
    div()
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(214.))
        .with_animation(
            "northern-lights",
            Animation::new(Duration::from_secs(20)).repeat(),
            move |layer, t| {
                layer.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            let phase = t * std::f32::consts::TAU;
                            for x in 0..370 {
                                let x = x as f32;
                                for (offset, colour) in [(0., mint), (2.8, violet)] {
                                    let u = x * 0.022 + phase + offset;
                                    let edge = 70. + 18. * u.sin() + 8. * (u * 2. + phase).cos()
                                        - 5. * offset;
                                    let strength = (0.66
                                        + 0.2 * (u * 3. - phase).sin()
                                        + 0.09 * (x * 2. + phase).cos())
                                        / (1. + offset * 0.48);
                                    let height =
                                        (edge - 9.).min(48. + 14. * (u - phase * 2.).cos());
                                    window.paint_quad(fill(
                                        Bounds::new(
                                            bounds.origin + point(px(x), px(edge - height)),
                                            size(px(1.), px(height)),
                                        ),
                                        linear_gradient(
                                            180.,
                                            linear_color_stop(colour.opacity(0.), 0.),
                                            linear_color_stop(colour.opacity(strength), 1.),
                                        ),
                                    ));
                                }
                            }
                        },
                    )
                    .size_full(),
                )
            },
        )
}
