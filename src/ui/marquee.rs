//! A single line of text that scrolls when it is too long for its space.
//!
//! Text that fits is drawn as it is. Text that does not is drawn twice with a
//! gap between, and slides left until the second copy sits where the first
//! began, so the loop has no visible seam. It waits a moment at the start of
//! each pass so the beginning can be read.

use std::time::Duration;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Animation, AnimationExt as _, App, ElementId, Hsla, IntoElement, ParentElement as _, Pixels,
    RenderOnce, SharedString, Styled as _, Window, canvas, div, px,
};

/// Space between the end of the text and its repeat.
const GAP: f32 = 36.0;
/// How fast the text travels, in pixels per second: slow enough to read.
const SPEED: f32 = 26.0;
/// How long the text rests at its start before each pass.
const REST: Duration = Duration::from_millis(1600);

/// How far, and for how long, a line has to travel to show all of itself.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pass {
    distance: f32,
    duration: Duration,
    /// The fraction of the pass spent resting before it moves.
    rest: f32,
}

impl Pass {
    /// `None` when the text fits, or before either width has been measured.
    fn new(text_width: f32, available: f32) -> Option<Self> {
        // Half a pixel of slack: measured widths are not exact, and text that
        // only just fits must not start scrolling.
        if available <= 0.0 || text_width <= available + 0.5 {
            return None;
        }
        let distance = text_width + GAP;
        let travel = Duration::from_secs_f32(distance / SPEED);
        let duration = REST + travel;
        Some(Self {
            distance,
            duration,
            rest: REST.as_secs_f32() / duration.as_secs_f32(),
        })
    }

    /// Where the text is at a point in the pass, from 0 (start) to 1 (end).
    fn offset(self, progress: f32) -> f32 {
        let moving = ((progress - self.rest) / (1.0 - self.rest)).clamp(0.0, 1.0);
        self.distance * moving
    }
}

/// The widths measured on the last frame, which decide whether this one scrolls.
#[derive(Clone, Copy, Default)]
struct Measured {
    text: f32,
    available: f32,
}

#[derive(IntoElement)]
pub struct Marquee {
    id: ElementId,
    text: SharedString,
    size: Pixels,
    color: Hsla,
}

impl Marquee {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            size: px(12.0),
            color: gpui_kit::black(),
        }
    }

    pub fn text_size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    pub fn text_color(mut self, color: Hsla) -> Self {
        self.color = color;
        self
    }
}

impl RenderOnce for Marquee {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Sizes are only known once the frame is laid out, so each frame
        // records them for the next. The state belongs to the enclosing view,
        // which redraws when it changes.
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| Measured::default());
        let measured = *state.read(cx);
        let pass = Pass::new(measured.text, measured.available);

        let record = |update: fn(&mut Measured, f32)| {
            let state = state.clone();
            move |width: Pixels, cx: &mut App| {
                let width = width.as_f32();
                let mut next = *state.read(cx);
                update(&mut next, width);
                let previous = *state.read(cx);
                let changed = (next.text - previous.text).abs() > 0.5
                    || (next.available - previous.available).abs() > 0.5;
                if changed {
                    state.update(cx, |measured, cx| {
                        *measured = next;
                        cx.notify();
                    });
                }
            }
        };
        let record_text = record(|measured, width| measured.text = width);
        let record_available = record(|measured, width| measured.available = width);

        let copy = || {
            div()
                .flex_none()
                .whitespace_nowrap()
                .child(self.text.clone())
        };
        let line = div()
            .flex()
            .flex_none()
            .gap(px(GAP))
            .child(copy())
            .when(pass.is_some(), |line| line.child(copy()))
            .on_children_prepainted(move |children, _, cx| {
                if let Some(first) = children.first() {
                    record_text(first.size.width, cx);
                }
            });

        div()
            .relative()
            .w_full()
            .overflow_hidden()
            .text_size(self.size)
            .text_color(self.color)
            .child(
                // Fills the space the line is allowed, to find out how much that is.
                canvas(
                    move |bounds, _, cx| record_available(bounds.size.width, cx),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .map(|container| match pass {
                Some(pass) => container.child(line.with_animation(
                    self.id,
                    Animation::new(pass.duration).repeat(),
                    move |line, progress| line.ml(px(-pass.offset(progress))),
                )),
                None => container.child(line),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_that_fits_stays_still() {
        assert_eq!(Pass::new(100.0, 160.0), None);
        assert_eq!(Pass::new(160.0, 160.0), None);
        // Within measuring error of fitting.
        assert_eq!(Pass::new(160.4, 160.0), None);
    }

    #[test]
    fn nothing_scrolls_before_it_has_been_measured() {
        assert_eq!(Pass::new(0.0, 0.0), None);
        assert_eq!(Pass::new(300.0, 0.0), None);
    }

    #[test]
    fn long_text_travels_its_own_width_plus_the_gap() {
        let pass = Pass::new(260.0, 160.0).expect("the text overflows");
        assert_eq!(pass.distance, 260.0 + GAP);
        assert_eq!(
            pass.duration,
            REST + Duration::from_secs_f32((260.0 + GAP) / SPEED)
        );
    }

    #[test]
    fn each_pass_rests_then_moves_steadily_to_the_seam() {
        let pass = Pass::new(260.0, 160.0).expect("the text overflows");
        assert_eq!(pass.offset(0.0), 0.0);
        assert_eq!(pass.offset(pass.rest), 0.0);
        assert!((pass.offset(1.0) - pass.distance).abs() < 0.001);

        let halfway = pass.rest + (1.0 - pass.rest) / 2.0;
        assert!((pass.offset(halfway) - pass.distance / 2.0).abs() < 0.001);
    }
}
