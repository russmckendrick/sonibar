//! The network map: the household drawn as a tree, with links that draw
//! themselves in and carry pulses to whatever is playing.

use std::time::Duration;

use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Bounds, ClipboardItem, Context, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, PathBuilder, Pixels, Point, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    canvas, div, fill, point, px, size,
};

use super::glass::{self, Glass};
use super::{PopoverView, WIDTH, speaker_icon};
use crate::assets::AppIcon;
use crate::diagram::{self, Card, Diagram, Kind, Part, Span};

/// The map's width: the popover's, less the page's padding either side.
const MAP_WIDTH: f32 = WIDTH - 24.0;
/// Where the hub sits, and its radius.
const HUB: (f32, f32) = (26.0, 26.0);
const HUB_RADIUS: f32 = 18.0;
/// The left edge of the cards.
const CARD_LEFT: f32 = 58.0;
/// The radius of the bend where a link turns towards its box.
const BEND: f32 = 10.0;

/// How far apart, in seconds, successive rows appear.
const STAGGER: f32 = 0.045;
/// How fast a pulse travels along a link, in pixels per second.
const PULSE_SPEED: f32 = 110.0;
/// How long the halo around something playing takes to swell and fade.
const HALO_PERIOD: f32 = 1.8;
/// How long "Copied" is shown for.
const COPIED_FOR: Duration = Duration::from_millis(1600);

/// The link from the hub to a card: down the trunk, round a bend, across.
struct Link {
    /// Where the link leaves the hub, and the card edge it arrives at.
    from: Point<Pixels>,
    to: Point<Pixels>,
    wired: bool,
    playing: bool,
    /// How far down the trunk this card is, for timing its appearance.
    order: usize,
}

impl Link {
    fn to_card(card: &Card, order: usize) -> Self {
        Self {
            from: point(px(HUB.0), px(HUB.1 + HUB_RADIUS)),
            to: point(px(CARD_LEFT), px(card.anchor())),
            wired: card.wired,
            playing: card.playing,
            order,
        }
    }

    /// The length of the link: down the trunk, round the bend, across to the card.
    fn length(&self) -> f32 {
        let down = (self.to.y - self.from.y).as_f32() - BEND;
        let across = (self.to.x - self.from.x).as_f32() - BEND;
        down.max(0.0) + BEND * std::f32::consts::FRAC_PI_2 + across.max(0.0)
    }

    /// The point a given distance along the link.
    fn at(&self, distance: f32) -> Point<Pixels> {
        let down = ((self.to.y - self.from.y).as_f32() - BEND).max(0.0);
        let bend = BEND * std::f32::consts::FRAC_PI_2;
        let (x, y) = (self.from.x.as_f32(), self.from.y.as_f32());

        if distance <= down {
            point(px(x), px(y + distance))
        } else if distance <= down + bend {
            // A quarter circle from heading down to heading right.
            let angle = (distance - down) / BEND;
            point(
                px(x + BEND * (1.0 - angle.cos())),
                px(y + down + BEND * angle.sin()),
            )
        } else {
            point(
                px((x + BEND + (distance - down - bend)).min(self.to.x.as_f32())),
                self.to.y,
            )
        }
    }
}

/// Everything the map's lines and pulses need, captured for painting.
struct Scene {
    links: Vec<Link>,
    /// Seconds since the map was opened.
    elapsed: f32,
    wired: Hsla,
    wireless: Hsla,
    accent: Hsla,
}

impl Scene {
    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let origin = bounds.origin;
        let at = |point: Point<Pixels>| point + origin;

        for link in &self.links {
            // Links appear in order down the trunk, each drawing itself in.
            let shown = ((self.elapsed - link.order as f32 * STAGGER) / 0.45).clamp(0.0, 1.0);
            if shown <= 0.0 {
                continue;
            }
            let length = link.length();
            let end = length * ease_out(shown);
            let colour = if link.wired {
                self.wired
            } else {
                self.wireless
            };

            let mut path = PathBuilder::stroke(px(if link.wired { 1.8 } else { 1.2 }));
            if !link.wired {
                path = path.dash_array(&[px(3.0), px(3.0)]);
            }
            path.move_to(at(link.from));
            // Short straight steps follow the bend closely enough.
            let steps = (end / 3.0).ceil().max(1.0) as usize;
            for step in 1..=steps {
                path.line_to(at(link.at(end * step as f32 / steps as f32)));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, colour.opacity(0.85 * shown));
            }

            // Audio on its way: pulses run from the hub to whatever is playing.
            if link.playing && shown >= 1.0 {
                let period = length + 46.0;
                for offset in [0.0, 0.5] {
                    let travelled = (self.elapsed * PULSE_SPEED + offset * period) % period;
                    if travelled <= length {
                        // Fade in and out at the ends rather than popping.
                        let edge = (travelled.min(length - travelled) / 10.0).clamp(0.0, 1.0);
                        let centre = at(link.at(travelled));
                        dot(window, centre, 5.0, self.accent.opacity(0.22 * edge));
                        dot(window, centre, 2.4, self.accent.opacity(edge));
                    }
                }
            }
        }
    }
}

fn dot(window: &mut Window, centre: Point<Pixels>, radius: f32, colour: Hsla) {
    let bounds = Bounds::new(
        point(centre.x - px(radius), centre.y - px(radius)),
        size(px(radius * 2.0), px(radius * 2.0)),
    );
    window.paint_quad(fill(bounds, colour).corner_radii(px(radius)));
}

/// Starts fast and settles, like something coming to rest.
fn ease_out(progress: f32) -> f32 {
    1.0 - (1.0 - progress.clamp(0.0, 1.0)).powi(3)
}

impl PopoverView {
    /// The map as Mermaid text, on the clipboard.
    fn copy_mermaid(&mut self, cx: &mut Context<Self>) {
        let household = self.household.read(cx);
        let text = diagram::mermaid(household.network(), household.rooms());
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied_at = Some(std::time::Instant::now());
        cx.notify();
    }

    /// The button that copies the map, which confirms it has done so.
    pub(super) fn render_copy_button(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let copied = self
            .copied_at
            .is_some_and(|copied| copied.elapsed() < COPIED_FOR);
        glass::pill_button(
            "copy-mermaid",
            if copied { "Copied" } else { "Copy as Mermaid" },
            glass,
        )
        .h(px(26.0))
        .px_3()
        .gap_1p5()
        .text_size(px(12.0))
        .when(copied, |button| button.text_color(glass.accent_text))
        .child(
            Icon::new(if copied {
                AppIcon::Check
            } else {
                AppIcon::Copy
            })
            .with_size(px(12.0)),
        )
        .on_click(cx.listener(|this, _, _, cx| this.copy_mermaid(cx)))
        .into_any_element()
    }

    pub(super) fn render_map(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let household = self.household.read(cx);
        let nodes = household.network().to_vec();
        let diagram = diagram::layout(&nodes, household.rooms());
        let elapsed = self.map_opened.elapsed().as_secs_f32();

        let scene = Scene {
            links: diagram
                .cards
                .iter()
                .enumerate()
                .map(|(order, card)| Link::to_card(card, order))
                .collect(),
            elapsed,
            wired: glass.accent,
            wireless: glass.text_faint,
            accent: glass.accent,
        };

        let cards: Vec<AnyElement> = diagram
            .cards
            .iter()
            .enumerate()
            .map(|(index, card)| self.render_card_on_map(index, card, elapsed, glass, cx))
            .collect();

        // The halo around the hub breathes for as long as the map is open.
        let breath = (elapsed / (HALO_PERIOD * 1.6)).fract();

        div()
            .relative()
            .flex_none()
            .w(px(MAP_WIDTH))
            .h(px(diagram.height.max(HUB.1 + HUB_RADIUS + 12.0)))
            // Nothing here moves by itself: this keeps frames coming, and
            // every frame is drawn for the time it is shown at.
            .child(div().size_0().with_animation(
                "map-clock",
                Animation::new(Duration::from_secs(1)).repeat(),
                |clock, _| clock,
            ))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| scene.paint(bounds, window),
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .left(px(HUB.0 - HUB_RADIUS * (1.0 + 0.5 * breath)))
                    .top(px(HUB.1 - HUB_RADIUS * (1.0 + 0.5 * breath)))
                    .size(px(HUB_RADIUS * 2.0 * (1.0 + 0.5 * breath)))
                    .rounded_full()
                    .bg(glass.accent.opacity(0.28 * (1.0 - breath))),
            )
            .child(
                div()
                    .absolute()
                    .left(px(HUB.0 - HUB_RADIUS))
                    .top(px(HUB.1 - HUB_RADIUS))
                    .size(px(HUB_RADIUS * 2.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(glass.accent)
                    .text_color(glass.on_accent)
                    .shadow(glass::lift(glass.accent.opacity(0.4), px(10.0)))
                    .child(Icon::new(AppIcon::Network).with_size(px(18.0))),
            )
            .child(
                v_flex()
                    .absolute()
                    .left(px(CARD_LEFT))
                    .top(px(HUB.1 - 15.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_medium()
                            .text_color(glass.text)
                            .child("Your network"),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(glass.text_dim)
                            .child(summary(&diagram)),
                    ),
            )
            .children(cards)
            .into_any_element()
    }

    /// One room: its name and link, and inside it, the speakers it is made of.
    fn render_card_on_map(
        &self,
        index: usize,
        card: &Card,
        elapsed: f32,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Each card fades up into place just after its link reaches it.
        let shown = ease_out((elapsed - 0.2 - index as f32 * STAGGER) / 0.35);
        let halo = (elapsed / HALO_PERIOD + index as f32 * 0.17).fract();
        let single = card.parts.is_empty();
        let hover = glass.control_hover;
        let id = card.id.clone();

        // The speakers, row by row. A pair shares its row.
        let rows = card
            .parts
            .iter()
            .map(|part| part.row + 1)
            .max()
            .unwrap_or(0);
        let part_rows: Vec<AnyElement> = (0..rows)
            .map(|row| {
                h_flex()
                    .flex_none()
                    .gap(px(diagram::PART_GAP))
                    .h(px(diagram::PART_HEIGHT))
                    .children(
                        card.parts
                            .iter()
                            .filter(|part| part.row == row)
                            .map(|part| self.render_part(part, card.playing, halo, glass, cx)),
                    )
                    .into_any_element()
            })
            .collect();

        v_flex()
            .absolute()
            .left(px(CARD_LEFT + 8.0 * (1.0 - shown)))
            .top(px(card.top))
            .w(px(MAP_WIDTH - CARD_LEFT))
            .h(px(card.height))
            // Never quite invisible: a card can be clicked from the first
            // frame, without waiting for its entrance to play out.
            .opacity(shown.max(0.02))
            .rounded(px(13.0))
            .border_1()
            .border_color(if card.playing {
                glass.accent.opacity(0.4)
            } else {
                glass.panel_edge
            })
            .bg(if card.playing {
                glass.accent_wash
            } else {
                glass.panel
            })
            .child(
                h_flex()
                    .id(SharedString::from(format!("map-node-{}", card.id)))
                    .role(Role::Button)
                    .aria_label(format!("Details for {}, {}", card.title, card.detail))
                    .test_support()
                    .flex_none()
                    .h(px(diagram::HEADER_HEIGHT))
                    .items_center()
                    .gap_2()
                    .px_2()
                    .rounded(px(12.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        // A room of several speakers opens all of them.
                        if single {
                            this.open_speaker(&id, window, cx);
                        } else {
                            this.open_room(&id, window, cx);
                        }
                    }))
                    // A room of one speaker shows it here; a room of several
                    // shows them in the boxes beneath.
                    .when(single, |header| {
                        header.child(icon_with_halo(
                            &card.model,
                            24.0,
                            card.playing,
                            false,
                            halo,
                            glass,
                        ))
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .when(!single, |text| text.pl_1())
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(13.0))
                                    .font_medium()
                                    .text_color(glass.text)
                                    .child(card.title.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(10.5))
                                    .text_color(glass.text_dim)
                                    .child(card.detail.clone()),
                            ),
                    )
                    .when(card.grouped_with > 0, |header| {
                        header.child(
                            div()
                                .flex_none()
                                .px_2()
                                .py(px(2.0))
                                .rounded_full()
                                .bg(glass.accent.opacity(0.18))
                                .text_size(px(10.5))
                                .text_color(glass.accent_text)
                                .child(format!(
                                    "{} {}",
                                    if card.playing {
                                        "Playing with"
                                    } else {
                                        "Grouped with"
                                    },
                                    card.grouped_with
                                )),
                        )
                    }),
            )
            .when(!single, |body| {
                body.child(
                    v_flex()
                        .gap(px(diagram::PART_GAP))
                        .px(px(diagram::CARD_PADDING))
                        .children(part_rows),
                )
            })
            .into_any_element()
    }

    /// One speaker inside a room's card.
    fn render_part(
        &self,
        part: &Part,
        playing: bool,
        halo: f32,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hover = glass.control_hover;
        let id = part.id.clone();
        let half = part.span != Span::Full;

        h_flex()
            .id(SharedString::from(format!("map-node-{}-part", part.id)))
            .role(Role::Button)
            .aria_label(format!("Details for {}, {}", part.title, part.detail))
            .test_support()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .gap_2()
            .px_2()
            .rounded(px(9.0))
            .border_1()
            .border_color(glass.panel_edge)
            // A speaker that is not answering is drawn as an empty outline.
            .when(!part.missing, |tile| tile.bg(glass.control))
            .when(part.missing, |tile| tile.border_dashed())
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(cx.listener(move |this, _, window, cx| this.open_speaker(&id, window, cx)))
            .child(icon_with_halo(
                &part.model,
                18.0,
                playing && !part.missing,
                part.missing,
                // The two of a pair pulse a beat apart.
                (halo
                    + if part.span == Span::RightHalf {
                        0.5
                    } else {
                        0.0
                    })
                .fract(),
                glass,
            ))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.0))
                            .font_medium()
                            .text_color(if part.missing {
                                glass.text_dim
                            } else {
                                glass.text
                            })
                            .child(part.title.clone()),
                    )
                    .when(!half || !part.detail.is_empty(), |text| {
                        text.child(
                            div()
                                .truncate()
                                .text_size(px(10.0))
                                .text_color(glass.text_dim)
                                .child(part.detail.clone()),
                        )
                    }),
            )
            .into_any_element()
    }

    /// What the lines mean.
    pub(super) fn render_map_legend(&self, glass: &Glass, has_groups: bool) -> impl IntoElement {
        let entry = |swatch: gpui_kit::Div, label: &'static str| {
            h_flex().items_center().gap_1p5().child(swatch).child(
                div()
                    .text_size(px(10.5))
                    .text_color(glass.text_faint)
                    .child(label),
            )
        };
        let line =
            |colour: Hsla, height: f32| div().w(px(14.0)).h(px(height)).rounded_full().bg(colour);

        h_flex()
            .flex_none()
            .gap_3()
            .px_1()
            .child(entry(line(glass.accent, 2.0), "Ethernet"))
            .child(entry(
                h_flex()
                    .gap(px(2.0))
                    .children((0..3).map(|_| line(glass.text_faint, 1.5).w(px(3.0)))),
                "Wireless",
            ))
            .when(has_groups, |legend| {
                legend.child(entry(
                    div()
                        .w(px(14.0))
                        .h(px(8.0))
                        .rounded_full()
                        .bg(glass.accent.opacity(0.3)),
                    "Grouped",
                ))
            })
    }
}

/// A speaker's drawing, giving off a ring that swells and fades while it plays.
fn icon_with_halo(
    model: &str,
    size: f32,
    playing: bool,
    missing: bool,
    halo: f32,
    glass: &Glass,
) -> impl IntoElement {
    let tile = size + 4.0;
    div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(tile))
        .when(playing, |icon| {
            let reach = tile * (0.7 + 0.7 * halo);
            let inset = (tile - reach) / 2.0;
            icon.child(
                div()
                    .absolute()
                    .left(px(inset))
                    .top(px(inset))
                    .size(px(reach))
                    .rounded_full()
                    .bg(glass.accent.opacity(0.3 * (1.0 - halo))),
            )
        })
        .child(speaker_icon(model, size).text_color(if playing {
            glass.accent_text
        } else if missing {
            glass.text_faint
        } else {
            glass.text_dim
        }))
}

fn summary(diagram: &Diagram) -> String {
    let rooms = diagram
        .cards
        .iter()
        .filter(|card| card.kind == Kind::Room)
        .count();
    let wired = diagram.cards.iter().filter(|card| card.wired).count();
    format!(
        "{rooms} {} · {} devices · {wired} on Ethernet",
        if rooms == 1 { "room" } else { "rooms" },
        diagram.devices()
    )
}

/// Whether the map has anything to say about groups, for the legend.
pub(super) fn has_groups(cx: &App, view: &PopoverView) -> bool {
    view.household
        .read(cx)
        .rooms()
        .iter()
        .any(|room| room.is_grouped())
}
