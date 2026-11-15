//! The popover's visual language: translucent panels over a blurred backdrop,
//! with hairline edges and a single accent colour, all derived from the
//! current theme's palette.

use gpui_kit::base::ObservedElement;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::{
    App, BoxShadow, Div, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Rgba, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, black, div, point, px, rgb, white,
};

use crate::assets::AppIcon;
use crate::settings::{Appearance, Backdrop};
use crate::theme::Palette;

/// Every colour the popover draws with, resolved for the current theme.
#[derive(Clone, Copy)]
pub struct Glass {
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
    /// A faint wash of the accent, for the surface of whatever is playing.
    pub accent_wash: Hsla,
}

impl Glass {
    pub fn of(cx: &App) -> Self {
        Self::from_palette(Appearance::palette(cx), Appearance::settings(cx).backdrop)
    }

    pub fn from_palette(palette: Palette, backdrop: Backdrop) -> Self {
        // How much of the popover is the theme's colour rather than the
        // desktop's. A uniform wallpaper blurred behind a heavy tint is hard
        // to tell from a solid colour, so "clear" lets a good deal through.
        let (tint_opacity, panel_opacity) = match backdrop {
            Backdrop::Solid => (1.0, 0.6),
            // Without a compositor that blurs what is behind the window, the
            // tint is all that separates the text from the desktop. X11 and
            // many Wayland compositors do not blur.
            _ if cfg!(target_os = "linux") => (0.94, 0.6),
            Backdrop::Frosted if palette.dark => (0.72, 0.55),
            Backdrop::Frosted => (0.64, 0.6),
            Backdrop::Clear if palette.dark => (0.42, 0.42),
            Backdrop::Clear => (0.36, 0.46),
        };

        let background: Hsla = rgb(palette.background).into();
        let surface: Hsla = rgb(palette.surface).into();
        let text: Hsla = rgb(palette.text).into();
        let accent: Hsla = rgb(palette.accent).into();

        Self {
            text,
            text_dim: mix(palette.text, palette.background, 0.32),
            text_faint: mix(palette.text, palette.background, 0.55),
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
            accent_wash: accent.opacity(if palette.dark { 0.13 } else { 0.1 }),
        }
    }
}

/// Blends two `0xRRGGBB` colours: `amount` 0 gives `from`, 1 gives `to`.
fn mix(from: u32, to: u32, amount: f32) -> Hsla {
    let (from, to): (Rgba, Rgba) = (rgb(from), rgb(to));
    Rgba {
        r: from.r + (to.r - from.r) * amount,
        g: from.g + (to.g - from.g) * amount,
        b: from.b + (to.b - from.b) * amount,
        a: 1.0,
    }
    .into()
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
        .rounded(px(14.0))
        .border_1()
        .border_color(glass.panel_edge)
        .bg(glass.panel)
        .shadow(lift(glass.shadow, px(10.0)))
}

/// A clickable glass control. In test builds the element is wrapped so UI
/// tests can find and click it by ID; otherwise this is exactly
/// `Stateful<Div>`.
pub type Button = ObservedElement<Stateful<Div>>;

/// A round, icon-only button. The label is what assistive technology and the
/// tooltip say; the caller adds `on_click`.
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: AppIcon,
    label: impl Into<SharedString>,
    diameter: f32,
    glass: &Glass,
) -> Button {
    let label: SharedString = label.into();
    let (hover, active) = (glass.control_hover, glass.control_active);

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
        .rounded_full()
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
    let label: SharedString = label.into();
    let (hover, active) = (glass.control_hover, glass.control_active);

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
        .rounded_full()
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
    div()
        .px_1()
        .text_size(px(11.0))
        .text_color(glass.text_faint)
        .child(text)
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
        .rounded(px(8.0))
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
