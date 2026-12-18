//! The popover's visual language: translucent panels over a blurred backdrop,
//! with hairline edges and a single accent colour, all derived from the
//! current theme's palette.

use gpui_kit::base::ObservedElement;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{
    App, BoxShadow, Div, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, black, div, point, px, rgb, white,
};

use crate::assets::AppIcon;
use crate::settings::{Appearance, Backdrop, Layout};
use crate::theme;
use crate::theme::Palette;

/// Every colour the popover draws with, resolved for the current theme.
#[derive(Clone, Copy)]
pub struct Glass {
    pub(super) layout: Layout,
    pub text: Hsla,
    pub text_dim: Hsla,
    pub text_faint: Hsla,
    /// Laid over the blurred desktop to make the whole popover legible.
    pub tint: Hsla,
    /// The hairline around the popover.
    pub edge: Hsla,
    /// The reflection fading down from the top of the popover.
    pub sheen: Hsla,
    pub panel: Hsla,
    pub panel_edge: Hsla,
    pub control: Hsla,
    pub control_hover: Hsla,
    pub control_active: Hsla,
    pub divider: Hsla,
    pub shadow: Hsla,
    pub danger: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    /// The accent under the pointer and while pressed, for controls filled
    /// with it.
    pub accent_hover: Hsla,
    pub accent_active: Hsla,
    /// The accent for text and icons drawn straight on the glass. A theme's
    /// accent is chosen to be a fill, and can sit too close to the glass to
    /// be read as a line.
    pub accent_text: Hsla,
    /// A faint wash of the accent, for the surface of whatever is playing.
    pub accent_wash: Hsla,
}

impl Glass {
    /// A player display is opaque even on clear glass, so artwork and the
    /// desktop cannot change the contrast of its controls.
    pub(super) fn display(palette: Palette) -> Self {
        Self::from_palette(palette, Backdrop::Solid)
    }

    /// Carry the material, ink and control shapes through every page.
    pub fn of(cx: &App) -> Self {
        let settings = Appearance::settings(cx);
        Self::styled(settings.layout, Appearance::palette(cx), settings.backdrop)
    }

    fn styled(layout: Layout, palette: Palette, backdrop: Backdrop) -> Self {
        let mut case = match layout {
            Layout::Classic => return Self::from_palette(palette, backdrop),
            Layout::Afterglow => theme::SUNSET,
            Layout::TapeDeck => theme::DECK,
            Layout::Skin98 => theme::STEEL,
            Layout::Synthwave => theme::NEON,
            Layout::BlueHour => theme::TWILIGHT,
            Layout::Aurora => theme::AURORA,
        };
        let strength = if palette.dark { 0.74 } else { 0.94 };
        case.background = blend(case.background, palette.background, strength);
        case.surface = blend(case.surface, palette.surface, strength);
        let mut glass = Self::from_palette(case, backdrop);
        glass.layout = layout;
        glass.tint.a = 1.0 - (1.0 - glass.tint.a) * 0.35;
        if layout == Layout::Skin98 {
            glass.panel = Self::display(theme::PHOSPHOR).tint;
            glass.accent_text = Self::display(theme::PHOSPHOR).text;
        }
        if layout == Layout::Synthwave {
            glass.panel_edge = Self::display(theme::MAGENTA).accent.opacity(0.38);
            glass.divider = glass.panel_edge;
        }
        glass
    }

    pub(super) fn radius(&self, usual: f32) -> Pixels {
        px(match self.layout {
            Layout::Classic | Layout::Afterglow | Layout::BlueHour | Layout::Aurora => usual,
            Layout::TapeDeck => usual.min(4.),
            Layout::Skin98 => 2.,
            Layout::Synthwave => usual.min(9.),
        })
    }

    pub fn from_palette(palette: Palette, backdrop: Backdrop) -> Self {
        // X11 and many Wayland compositors do not blur what is behind a
        // window.
        Self::resolve(palette, backdrop, !cfg!(target_os = "linux"))
    }

    /// The colours for a palette and backdrop, given whether the desktop
    /// behind the popover is blurred.
    pub fn resolve(palette: Palette, backdrop: Backdrop, blurred: bool) -> Self {
        // How much of the popover is the theme's colour rather than the
        // desktop's. A uniform wallpaper blurred behind a heavy tint is hard
        // to tell from a solid colour, so "clear" lets a good deal through.
        let (tint_opacity, panel_opacity) = match backdrop {
            Backdrop::Solid => (1.0, 0.6),
            // Without a blur, the tint is all that separates the text from
            // the desktop.
            _ if !blurred => (0.94, 0.6),
            Backdrop::Frosted if palette.dark => (0.72, 0.55),
            Backdrop::Frosted => (0.64, 0.6),
            Backdrop::Clear if palette.dark => (0.56, 0.42),
            Backdrop::Clear => (0.46, 0.46),
        };

        let background: Hsla = rgb(palette.background).into();
        let surface: Hsla = rgb(palette.surface).into();
        // Text has to be read against the tint mixed with whatever is behind
        // it, which is not the theme's background any more. A theme's softer
        // text colours can all but vanish there, so each is strengthened
        // until it stands out from the likely result.
        let behind = blend(palette.background, TYPICAL_DESKTOP, tint_opacity);
        // The desktop is not always typical: a white window behind a dark
        // theme, or a black one behind a light theme, is the least the tint
        // can be relied on to hide. Text keeps a lower, second standard
        // there, as far as the glass allows.
        let against = blend(
            palette.background,
            hardest_desktop(palette.dark),
            tint_opacity,
        );
        let strongest = if palette.dark { 0xFFFFFF } else { 0x000000 };
        let readable = |colour: u32, weight: Weight| {
            let usual = legible(colour, behind, strongest, weight.usual);
            legible(usual, against, strongest, weight.hardest)
        };
        let body = readable(palette.text, TEXT);
        let dim = readable(blend(palette.text, palette.background, 0.68), DIM);
        let faint = readable(blend(palette.text, palette.background, 0.45), FAINT);
        let accent_text = readable(palette.accent, ACCENT);
        let text: Hsla = rgb(body).into();
        let accent: Hsla = rgb(palette.accent).into();

        Self {
            layout: Layout::Classic,
            text,
            text_dim: rgb(dim).into(),
            text_faint: rgb(faint).into(),
            tint: background.opacity(tint_opacity),
            edge: if palette.dark {
                white().opacity(0.14)
            } else {
                white().opacity(0.7)
            },
            sheen: white().opacity(if palette.dark { 0.05 } else { 0.35 }),
            panel: surface.opacity(panel_opacity),
            panel_edge: text.opacity(0.09),
            control: text.opacity(0.08),
            control_hover: text.opacity(0.14),
            control_active: text.opacity(0.2),
            divider: text.opacity(0.09),
            shadow: black().opacity(if palette.dark { 0.22 } else { 0.07 }),
            danger: rgb(if palette.dark { 0xFF8A80 } else { 0xC62828 }).into(),
            accent,
            on_accent: rgb(palette.on_accent).into(),
            // A filled control answers the pointer by leaning towards the
            // text colour: lighter in a dark theme, darker in a light one.
            accent_hover: rgb(blend(palette.accent, palette.text, 0.88)).into(),
            accent_active: rgb(blend(palette.accent, palette.text, 0.76)).into(),
            accent_text: rgb(accent_text).into(),
            accent_wash: accent.opacity(if palette.dark { 0.13 } else { 0.1 }),
        }
    }
}

/// The least contrast a weight of text is given against the glass: over a
/// typical desktop, and over the hardest one to be read on.
#[derive(Clone, Copy)]
struct Weight {
    usual: f32,
    hardest: f32,
}

/// Body text clears the WCAG AA minimum of 4.5:1 with room to spare over a
/// typical desktop; the dimmer weights are for secondary and incidental
/// text. Over the hardest desktop the see-through backdrops cannot reach
/// those figures without ceasing to be see-through, so body text is held to
/// AA's 3:1 for large text and the rest fall in behind it.
const TEXT: Weight = Weight {
    usual: 5.2,
    hardest: 3.0,
};
const DIM: Weight = Weight {
    usual: 3.8,
    hardest: 2.4,
};
const FAINT: Weight = Weight {
    usual: 2.7,
    hardest: 1.9,
};
/// Accent-coloured text and icons mark something as on or current, so they
/// are held to the same standard as secondary text.
const ACCENT: Weight = DIM;

/// A mid-toned desktop, standing in for whatever is really behind the glass.
const TYPICAL_DESKTOP: u32 = 0x6E8FB0;

/// The desktop a theme's text is hardest to read over: the one nearest the
/// colour of the text itself.
fn hardest_desktop(dark: bool) -> u32 {
    if dark { 0xFFFFFF } else { 0x000000 }
}

/// Lays one `0xRRGGBB` colour over another at the given opacity.
fn blend(over: u32, under: u32, opacity: f32) -> u32 {
    let channel = |shift: u32| {
        let (over, under) = ((over >> shift) & 0xFF, (under >> shift) & 0xFF);
        let mixed = over as f32 * opacity + under as f32 * (1.0 - opacity);
        (mixed.round().clamp(0.0, 255.0) as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// Relative luminance, per WCAG 2.
fn luminance(colour: u32) -> f32 {
    let channel = |shift: u32| {
        let value = ((colour >> shift) & 0xFF) as f32 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

/// The WCAG contrast ratio between two colours, from 1 (none) to 21.
fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Moves a colour towards `strongest` only as far as it takes to reach the
/// wanted contrast against `behind`, so a theme keeps as much of its own
/// colour as legibility allows.
fn legible(colour: u32, behind: u32, strongest: u32, wanted: f32) -> u32 {
    const STEPS: u32 = 20;
    (0..=STEPS)
        .map(|step| blend(strongest, colour, step as f32 / STEPS as f32))
        .find(|candidate| contrast(*candidate, behind) >= wanted)
        .unwrap_or(strongest)
}

/// A soft shadow that lifts a surface off the glass beneath it.
pub fn lift(color: Hsla, blur: Pixels) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color,
        offset: point(px(0.0), px(2.0)),
        blur_radius: blur,
        spread_radius: px(0.0),
        inset: false,
    }]
}

/// A raised glass panel: the surface of a room card.
pub fn panel(glass: &Glass) -> Div {
    div()
        .rounded(glass.radius(14.0))
        .border_1()
        .border_color(glass.panel_edge)
        .bg(glass.panel)
        .shadow(lift(glass.shadow, px(10.0)))
}

/// A clickable glass control. In test builds the element is wrapped so UI
/// tests can find and click it by ID; otherwise this is exactly
/// `Stateful<Div>`.
pub type Button = ObservedElement<Stateful<Div>>;

/// How a control is painted. An element's hover style can be set only once,
/// so a control is told this when it is made rather than restyled afterwards.
#[derive(Clone, Copy)]
enum Fill {
    /// Clear until the pointer is over it.
    Plain,
    /// The accent, to show it is on or the one chosen. It stays filled under
    /// the pointer, where the usual wash would make it look switched off.
    Accent,
}

impl Fill {
    /// What the control shows under the pointer and while pressed.
    fn response(self, glass: &Glass) -> (Hsla, Hsla) {
        match self {
            Self::Plain => (glass.control_hover, glass.control_active),
            Self::Accent => (glass.accent_hover, glass.accent_active),
        }
    }
}

/// A round, icon-only button. The label is what assistive technology and the
/// tooltip say; the caller adds `on_click`.
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: AppIcon,
    label: impl Into<SharedString>,
    diameter: f32,
    glass: &Glass,
) -> Button {
    round_button(id, icon, label, diameter, glass, Fill::Plain)
}

/// An icon button filled with the accent: one that is on.
pub fn filled_icon_button(
    id: impl Into<ElementId>,
    icon: AppIcon,
    label: impl Into<SharedString>,
    diameter: f32,
    glass: &Glass,
) -> Button {
    round_button(id, icon, label, diameter, glass, Fill::Accent)
        .bg(glass.accent)
        .text_color(glass.on_accent)
}

fn round_button(
    id: impl Into<ElementId>,
    icon: AppIcon,
    label: impl Into<SharedString>,
    diameter: f32,
    glass: &Glass,
    fill: Fill,
) -> Button {
    let label: SharedString = label.into();
    let (hover, active) = fill.response(glass);

    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(diameter))
        .rounded(glass.radius(100.))
        .cursor_pointer()
        .text_color(glass.text)
        .hover(move |style| style.bg(hover))
        .active(move |style| style.bg(active))
        .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
        .child(Icon::new(icon).with_size(px(diameter * 0.5)))
}

/// A pill-shaped text button.
pub fn pill_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    glass: &Glass,
) -> Button {
    pill(id, label, glass, Fill::Plain)
}

fn pill(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    glass: &Glass,
    fill: Fill,
) -> Button {
    let label: SharedString = label.into();
    let (hover, active) = fill.response(glass);

    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .h(px(30.0))
        .px_4()
        .rounded(glass.radius(100.))
        .border_1()
        .border_color(glass.panel_edge)
        .bg(glass.control)
        .cursor_pointer()
        .text_size(px(13.0))
        .text_color(glass.text)
        .hover(move |style| style.bg(hover))
        .active(move |style| style.bg(active))
        .child(label)
}

/// A small pill: one of a row of choices or actions.
pub fn chip(id: impl Into<ElementId>, label: impl Into<SharedString>, glass: &Glass) -> Button {
    small(pill(id, label, glass, Fill::Plain))
}

fn small(pill: Button) -> Button {
    pill.h(px(26.0)).px_3().text_size(px(12.0))
}

/// A chip that is one of a row of choices. The one chosen is filled with the
/// accent.
pub fn choice(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    chosen: bool,
    glass: &Glass,
) -> Button {
    let fill = if chosen { Fill::Accent } else { Fill::Plain };
    let chip = small(pill(id, label, glass, fill));
    if chosen {
        chip.bg(glass.accent)
            .border_color(glass.accent)
            .text_color(glass.on_accent)
    } else {
        chip
    }
}

/// The words of one line of settings: what it is, and a line about it
/// underneath where there is something to say. The caller adds the control.
pub fn setting_row(
    glass: &Glass,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
) -> Div {
    let detail: SharedString = detail.into();
    let words = div().flex().flex_col().flex_1().min_w_0().child(
        div()
            .text_size(px(13.0))
            .text_color(glass.text)
            .child(title.into()),
    );
    let words = if detail.is_empty() {
        words
    } else {
        words.child(
            div()
                .text_size(px(11.0))
                .text_color(glass.text_dim)
                .child(detail),
        )
    };
    div()
        .flex()
        .items_center()
        .gap_3()
        .min_h(px(34.0))
        .child(words)
}

/// An on/off switch.
pub fn toggle(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    glass: &Glass,
) -> Button {
    let switch = div()
        .id(id)
        .role(Role::Switch)
        .aria_label(label.into())
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .w(px(38.0))
        .h(px(22.0))
        .p(px(2.0))
        .rounded_full()
        .cursor_pointer()
        .bg(if on {
            glass.accent
        } else {
            glass.control_active
        });
    // The knob rests at the right-hand end when the switch is on.
    if on { switch.justify_end() } else { switch }.child(
        div()
            .size(px(18.0))
            .rounded_full()
            .bg(if on { glass.on_accent } else { white() })
            .shadow(lift(black().opacity(0.2), px(3.0))),
    )
}

/// A small round tile holding an icon or a spinner, for empty states.
pub fn badge(glass: &Glass, content: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(52.0))
        .rounded_full()
        .border_1()
        .border_color(glass.panel_edge)
        .bg(glass.panel)
        .text_color(glass.text_dim)
        .child(content)
}

/// A heading above a group of settings.
pub fn section_label(glass: &Glass, text: &'static str) -> Div {
    let styled = glass.layout != Layout::Classic;
    let label = match glass.layout {
        Layout::TapeDeck | Layout::Skin98 | Layout::Synthwave => text.to_uppercase(),
        _ => text.to_owned(),
    };
    div()
        .px_1()
        .text_size(px(if styled { 12. } else { 11. }))
        .text_color(if styled {
            glass.accent_text
        } else {
            glass.text_dim
        })
        .child(label)
}

/// One option in a row of mutually exclusive choices.
pub fn segment(
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
    glass: &Glass,
) -> Button {
    let hover = glass.control_hover;

    div()
        .id(id)
        .role(Role::RadioButton)
        .aria_label(label)
        .test_support()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .h(px(26.0))
        .rounded(glass.radius(8.0))
        .cursor_pointer()
        .text_size(px(12.0))
        .text_color(if selected {
            glass.on_accent
        } else {
            glass.text_dim
        })
        .map_selected(selected, glass.accent, hover)
        .child(label)
}

trait MapSelected {
    fn map_selected(self, selected: bool, fill: Hsla, hover: Hsla) -> Self;
}

impl MapSelected for Button {
    /// The chosen segment is filled; the others only respond to the pointer.
    fn map_selected(self, selected: bool, fill: Hsla, hover: Hsla) -> Self {
        if selected {
            self.bg(fill)
        } else {
            self.hover(move |style| style.bg(hover))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::THEMES;
    use gpui_kit::Rgba;

    #[test]
    fn blending_and_contrast_behave_at_their_limits() {
        assert_eq!(blend(0xFFFFFF, 0x000000, 1.0), 0xFFFFFF);
        assert_eq!(blend(0xFFFFFF, 0x000000, 0.0), 0x000000);
        assert_eq!(blend(0xFF0000, 0x0000FF, 0.5), 0x800080);
        assert!((contrast(0xFFFFFF, 0x000000) - 21.0).abs() < 0.01);
        assert!((contrast(0x777777, 0x777777) - 1.0).abs() < 0.01);
    }

    #[test]
    fn a_colour_that_is_already_legible_is_left_alone() {
        assert_eq!(legible(0xEEEEEE, 0x111111, 0xFFFFFF, 4.5), 0xEEEEEE);
        // One that is not is moved only as far as it needs to go.
        let lifted = legible(0x555555, 0x444444, 0xFFFFFF, 4.5);
        assert!(contrast(lifted, 0x444444) >= 4.5);
        assert!(contrast(blend(0xFFFFFF, lifted, -0.05), 0x444444) < 4.6);
    }

    #[test]
    fn every_theme_stays_readable_on_every_backdrop() {
        let rgb_of = |colour: Hsla| {
            let colour: Rgba = colour.into();
            let channel = |value: f32| (value * 255.0).round() as u32;
            (channel(colour.r) << 16) | (channel(colour.g) << 8) | channel(colour.b)
        };

        for theme in THEMES {
            for system_dark in [false, true] {
                let palette = theme.palette(system_dark);
                for backdrop in Backdrop::ALL {
                    for layout in Layout::ALL {
                        let glass = Glass::styled(layout, palette, backdrop);
                        let background = rgb_of(glass.tint);
                        // What the text is actually read against: the tint over
                        // a mid-toned desktop.
                        let behind = blend(background, TYPICAL_DESKTOP, glass.tint.a);
                        // And the worst it might be read against: a window the
                        // colour of the text showing through the tint.
                        let against = blend(
                            background,
                            hardest_desktop(layout != Layout::Classic || palette.dark),
                            glass.tint.a,
                        );
                        let name = format!(
                            "{} with {} on {}",
                            layout.name(),
                            theme.name(),
                            backdrop.name()
                        );

                        for (what, colour, weight) in [
                            ("text", glass.text, TEXT),
                            ("dim text", glass.text_dim, DIM),
                            ("faint text", glass.text_faint, FAINT),
                            ("accent text", glass.accent_text, ACCENT),
                        ] {
                            for (desktop, under, wanted) in [
                                ("a typical", behind, weight.usual),
                                ("the hardest", against, weight.hardest),
                            ] {
                                let ratio = contrast(rgb_of(colour), under);
                                // Rounding to 8-bit colour can shave a hair off.
                                assert!(
                                    ratio >= wanted - 0.1,
                                    "{name}: {what} is only {ratio:.2}:1 over {desktop} desktop, \
                                 wanted {wanted}"
                                );
                            }
                        }
                        // Dimmer text must still be the dimmer of the two.
                        assert!(
                            contrast(rgb_of(glass.text), behind)
                                >= contrast(rgb_of(glass.text_faint), behind),
                            "{name}: faint text outshines body text"
                        );
                    }
                }
            }
        }
    }
}
