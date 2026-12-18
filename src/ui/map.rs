//! The same room inventory drives Orbit and the room index. The lines show
//! logical connections, never inferred wireless hops.
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, Bounds, ClipboardItem, Context, Div, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, PathBuilder, Pixels, Point, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    canvas, div, fill, point, px, size,
};
use std::time::{Duration, Instant};

use super::glass::{self, Glass};
use super::{PopoverView, WIDTH, player, speaker_icon};
use crate::assets::AppIcon;
use crate::diagram::{self, Card, Kind};

const PAGE: usize = 8;
const X: f32 = (WIDTH - 2.) / 2.;
const Y: f32 = 130.;

fn node_width(count: usize) -> f32 {
    if count == PAGE { 90. } else { 100. }
}

fn position(i: usize, n: usize) -> (f32, f32) {
    let angle = std::f32::consts::TAU * i as f32 / n as f32;
    (X + 131. * angle.sin(), Y - 100. * angle.cos())
}

#[derive(Clone, Copy)]
struct Spoke {
    x: f32,
    y: f32,
    wired: bool,
    playing: bool,
    grouped: bool,
}

fn disc(window: &mut Window, centre: Point<Pixels>, radius: f32, ink: Hsla) {
    window.paint_quad(
        fill(
            Bounds::new(
                centre - point(px(radius), px(radius)),
                size(px(radius * 2.), px(radius * 2.)),
            ),
            ink,
        )
        .corner_radii(px(radius)),
    );
}

fn paint_links(window: &mut Window, origin: Point<Pixels>, spokes: &[Spoke], g: Glass, t: f32) {
    let centre = origin + point(px(X), px(Y));
    disc(
        window,
        centre,
        28. + t * 45.,
        g.accent.opacity(0.15 * (1. - t)),
    );
    for s in spokes {
        // Stop before the speaker and label so a line never crosses text.
        let dx = s.x - X;
        let dy = s.y - Y;
        let stop = 1. - (44. / dx.abs()).min(26. / dy.abs());
        let at = |f: f32| centre + point(px(f * dx), px(f * dy));
        let mut line = PathBuilder::stroke(px(if s.grouped { 2. } else { 1.25 }));
        if !s.wired {
            line = line.dash_array(&[px(3.), px(3.)]);
        }
        line.move_to(centre);
        line.line_to(at(stop));
        if let Ok(path) = line.build() {
            window.paint_path(
                path,
                if s.grouped {
                    g.accent_text
                } else {
                    g.text_faint.opacity(0.75)
                },
            );
        }
        if s.playing {
            let f = (t * 2.).fract();
            let p = at(0.17 + f * (stop - 0.17));
            let strength = (f * std::f32::consts::PI).sin();
            disc(window, p, 5., g.accent.opacity(0.24 * strength));
            disc(window, p, 2.5, g.accent.opacity(strength));
        }
    }
}

fn section(g: &Glass, name: &str, count: usize, highlight: bool) -> Div {
    h_flex()
        .flex_none()
        .px_4()
        .h(px(32.))
        .items_center()
        .justify_between()
        .text_size(px(12.))
        .font_semibold()
        .text_color(g.text_dim)
        .when(highlight, |line| {
            line.bg(g.accent_wash).text_color(g.accent_text)
        })
        .child(name.to_owned())
        .child(count.to_string())
}

impl PopoverView {
    pub(super) fn render_copy_button(&self, g: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let copied = self
            .copied_at
            .is_some_and(|when| when.elapsed() < Duration::from_millis(1600));
        glass::icon_button(
            "copy-mermaid",
            if copied {
                AppIcon::Check
            } else {
                AppIcon::Copy
            },
            if copied { "Copied" } else { "Copy as Mermaid" },
            30.,
            g,
        )
        .when(copied, |button| button.text_color(g.accent_text))
        .on_click(cx.listener(|this, _, _, cx| {
            let home = this.household.read(cx);
            let text = diagram::mermaid(home.network(), home.rooms());
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            this.copied_at = Some(Instant::now());
            cx.notify();
        }))
        .into_any_element()
    }

    pub(super) fn render_room_index(
        &self,
        cards: &[Card],
        g: &Glass,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut body = v_flex().flex_none();
        let mut rows = Vec::new();
        let mut grouped = false;
        for room in self
            .household
            .read(cx)
            .rooms()
            .iter()
            .filter(|room| room.members.len() > 1)
        {
            let members = cards
                .iter()
                .filter(|c| c.grouped_with > 0 && room.contains(&c.id))
                .collect::<Vec<_>>();
            if members.is_empty() {
                continue;
            }
            grouped = true;
            rows.push((
                if room.transport.is_active() {
                    "Playing together"
                } else {
                    "Grouped rooms"
                },
                members,
                true,
            ));
        }
        for (kind, name) in [
            (Kind::Room, if grouped { "Other rooms" } else { "Rooms" }),
            (Kind::Equipment, "Equipment"),
        ] {
            let members = cards
                .iter()
                .filter(|c| c.kind == kind && c.grouped_with == 0)
                .collect::<Vec<_>>();
            if !members.is_empty() {
                rows.push((name, members, false));
            }
        }
        for (name, members, active) in rows {
            body = body.child(section(g, name, members.len(), active));
            for card in members {
                body = body.child(self.room_row(card, false, g, cx));
            }
        }
        body.into_any_element()
    }

    fn room_row(
        &self,
        card: &Card,
        selected: bool,
        g: &Glass,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = card.id.clone();
        let multi = !card.parts.is_empty();
        let hover = g.control_hover;
        let muted = g.text_dim;
        let summary = if multi {
            let missing = card.parts.iter().filter(|p| p.missing).count();
            let status = if missing > 0 {
                format!(" · {missing} offline")
            } else {
                String::new()
            };
            format!("{} devices{status} · {}", card.parts.len(), card.detail)
        } else {
            card.detail.clone()
        };
        h_flex()
            .id(SharedString::from(format!("map-node-{id}")))
            .test_support()
            .role(Role::Button)
            .aria_label(format!("Details for {}, {summary}", card.title))
            .flex_none()
            .w_full()
            .h(px(52.))
            .px_4()
            .gap_3()
            .items_center()
            .border_t_1()
            .border_color(g.divider)
            .when(selected, |row| row.bg(g.panel))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(cx.listener(move |this, _, window, cx| {
                if multi {
                    this.open_room(&id, window, cx);
                } else {
                    this.open_speaker(&id, window, cx);
                }
            }))
            .child(speaker_icon(&card.model, 26.).text_color(if card.playing {
                g.accent_text
            } else {
                muted
            }))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_semibold()
                            .text_size(px(14.))
                            .child(card.title.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_color(muted)
                            .text_size(px(11.))
                            .child(summary),
                    ),
            )
            .when(card.playing, |row| {
                row.child(player::levels(0, g.accent_text))
            })
            .when(selected && card.grouped_with > 0, |row| {
                row.child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(11.))
                        .text_color(g.accent_text)
                        .child(Icon::new(AppIcon::Link).with_size(px(13.)))
                        .child(format!("+{}", card.grouped_with)),
                )
            })
            .child(
                Icon::new(AppIcon::Forward)
                    .with_size(px(13.))
                    .text_color(muted),
            )
            .into_any_element()
    }

    pub(super) fn render_orbit(
        &self,
        cards: &[Card],
        g: &Glass,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let index = cards
            .iter()
            .position(|c| self.orbit_room.as_ref() == Some(&c.id))
            .or_else(|| cards.iter().take(PAGE).position(|c| c.playing))
            .unwrap_or(0);
        let current = &cards[index];
        let page = index / PAGE;
        let visible = &cards[page * PAGE..cards.len().min((page + 1) * PAGE)];
        let width = node_width(visible.len());
        let mut spokes = Vec::new();
        let mut buttons = Vec::new();
        for (i, c) in visible.iter().enumerate() {
            let (x, y) = position(i, visible.len());
            spokes.push(Spoke {
                x,
                y,
                wired: c.wired,
                playing: c.playing,
                grouped: c.grouped_with > 0,
            });
            let id = c.id.clone();
            let active = c.id == current.id;
            let hover = g.control_hover;
            buttons.push(
                v_flex()
                    .id(SharedString::from(format!("orbit-{id}")))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(format!("Select {}, {}", c.title, c.detail))
                    .absolute()
                    .left(px(x - width / 2.))
                    .top(px(y - 23.))
                    .w(px(width))
                    .h(px(46.))
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .rounded(g.radius(11.))
                    .when(active, |button| {
                        button.bg(g.accent_wash).border_1().border_color(g.accent)
                    })
                    .hover(move |style| style.bg(hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.orbit_room = Some(id.clone());
                        cx.notify();
                    }))
                    .child(speaker_icon(&c.model, 22.).text_color(if c.playing {
                        g.accent_text
                    } else {
                        g.text_dim
                    }))
                    .child(
                        div()
                            .max_w(px(width - 6.))
                            .truncate()
                            .text_size(px(if g.layout == crate::settings::Layout::Skin98 {
                                10.
                            } else {
                                11.
                            }))
                            .font_medium()
                            .child(c.title.clone()),
                    ),
            );
        }
        let ink = *g;
        let mut orbit = div().relative().w_full().h(px(2. * Y)).flex_none();
        for radius in [36., 72., 108.] {
            orbit = orbit.child(
                div()
                    .absolute()
                    .left(px(X - radius))
                    .top(px(Y - radius))
                    .size(px(2. * radius))
                    .rounded_full()
                    .border_1()
                    .border_color(g.divider.opacity(0.65)),
            );
        }
        let spokes = std::sync::Arc::new(spokes);
        orbit = orbit
            .child(div().absolute().inset_0().with_animation(
                "orbit-signal",
                Animation::new(Duration::from_millis(2700)).repeat(),
                move |layer, t| {
                    let spokes = spokes.clone();
                    layer.child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                paint_links(window, bounds.origin, &spokes, ink, t)
                            },
                        )
                        .size_full(),
                    )
                },
            ))
            .child(
                h_flex()
                    .absolute()
                    .left(px(X - 22.))
                    .top(px(Y - 22.))
                    .size(px(44.))
                    .justify_center()
                    .items_center()
                    .rounded(g.radius(22.))
                    .bg(g.accent)
                    .text_color(g.on_accent)
                    .shadow(glass::lift(g.accent.opacity(0.35), px(12.)))
                    .child(Icon::new(AppIcon::Network).with_size(px(22.))),
            )
            .children(buttons);
        let mut body = v_flex().flex_none().child(orbit);
        let pages = cards.len().div_ceil(PAGE);
        if pages > 1 {
            let mut nav = h_flex()
                .items_center()
                .justify_center()
                .gap_2()
                .text_size(px(12.));
            for (direction, next) in [(page + pages - 1) % pages, (page + 1) % pages]
                .into_iter()
                .enumerate()
            {
                let id = cards[next * PAGE].id.clone();
                let (key, icon, label) = if direction == 0 {
                    ("orbit-back", AppIcon::Back, "Previous rooms")
                } else {
                    ("orbit-next", AppIcon::Forward, "Next rooms")
                };
                nav = nav.child(glass::icon_button(key, icon, label, 26., g).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.orbit_room = Some(id.clone());
                        cx.notify();
                    }),
                ));
                if direction == 0 {
                    nav = nav.child(format!("{} / {pages}", page + 1));
                }
            }
            body = body.child(nav);
        }
        let legend =
            h_flex()
                .flex_none()
                .justify_center()
                .items_center()
                .h(px(26.))
                .gap_3()
                .text_size(px(11.))
                .text_color(g.text_dim)
                .children(
                    [
                        ("Wi-Fi", true, g.text_dim),
                        ("Ethernet", false, g.text_dim),
                        ("Grouped", true, g.accent_text),
                    ]
                    .map(|(label, dashed, color)| {
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(h_flex().gap(px(2.)).children(
                                (0..if dashed { 3 } else { 1 }).map(|_| {
                                    div()
                                        .h(px(2.))
                                        .w(px(if dashed { 4. } else { 16. }))
                                        .bg(color)
                                }),
                            ))
                            .child(label)
                    }),
                );
        body = body
            .child(legend)
            .child(self.room_row(current, true, g, cx));
        for part in &current.parts {
            let id = part.id.clone();
            let hover = g.control;
            let link = part.detail.clone();
            let model = part.model.strip_prefix("Sonos ").unwrap_or(&part.model);
            body = body.child(
                h_flex()
                    .id(SharedString::from(format!("map-node-{id}-part")))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(format!("{}, {}, {link}", part.title, model))
                    .flex_none()
                    .h(px(32.))
                    .px_4()
                    .items_center()
                    .gap_2()
                    .text_size(px(12.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.open_speaker(&id, window, cx)),
                    )
                    .child(speaker_icon(&part.model, 20.).text_color(g.text_dim))
                    .child(div().font_medium().child(part.title.clone()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(g.text_dim)
                            .child(model.to_owned()),
                    )
                    .child(
                        div()
                            .text_color(if part.missing { g.danger } else { g.text_dim })
                            .text_size(px(11.))
                            .child(link),
                    )
                    .child(
                        Icon::new(AppIcon::Forward)
                            .with_size(px(12.))
                            .text_color(g.text_faint),
                    ),
            );
        }
        body.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_hit_areas_are_separate_and_inside_the_map() {
        for count in 1..=PAGE {
            let width = node_width(count);
            for i in 0..count {
                let (x, y) = position(i, count);
                assert!((width / 2. ..=2. * X - width / 2.).contains(&x));
                assert!((23. ..=2. * Y - 23.).contains(&y));
                for other in 0..i {
                    let (u, v) = position(other, count);
                    assert!(
                        (u - x).abs() >= width || (v - y).abs() >= 46.,
                        "{i} overlaps {other} with {count} nodes"
                    );
                }
            }
        }
    }
}
