//! Ambient motion for the 370 × 214 sunset. Paint only the moving details
//! over the cached illustration, behind the toolbar and transport.
use std::f32::consts::{PI, TAU};
use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, Bounds, Hsla, IntoElement, ParentElement as _,
    PathBuilder, Pixels, Styled as _, Window, canvas, div, fill, point, px, size,
};

use super::glass::{self, Button, Glass};

/// Keep the button and its hit area fixed, including over album artwork.
pub(super) fn pulse(button: Button, accent: Hsla) -> AnyElement {
    button
        .with_animation(
            "afterglow-pulse",
            Animation::new(Duration::from_millis(2400)).repeat(),
            move |button, t| {
                let glow = 0.5 - 0.5 * (t * TAU).cos();
                button.shadow(glass::lift(
                    accent.opacity(0.23 + 0.38 * glow),
                    px(8. + 12. * glow),
                ))
            },
        )
        .into_any_element()
}

pub(super) fn sky(g: Glass) -> impl IntoElement {
    div()
        .absolute()
        .left_0()
        .top_0()
        .w_full()
        .h(px(214.))
        .with_animation(
            "sunset",
            Animation::new(Duration::from_secs(24)).repeat(),
            move |layer, t| {
                layer.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| paint(bounds, window, &g, t),
                    )
                    .size_full(),
                )
            },
        )
}

fn paint(bounds: Bounds<Pixels>, window: &mut Window, g: &Glass, t: f32) {
    let at = |x, y| bounds.origin + point(px(x), px(y));
    let phase = TAU * t;

    // A staggered flock coasts between short bursts of wingbeats. Wrap
    // beyond both edges so the entire formation stays together.
    let mut birds = PathBuilder::stroke(px(1.1));
    for (i, (dx, dy, span)) in [
        (0., 0., 6.),
        (-19., 9., 4.5),
        (-38., 16., 3.5),
        (-30., -6., 5.),
        (-52., -12., 4.),
    ]
    .into_iter()
    .enumerate()
    {
        let offset = i as f32 * 1.7;
        let x = (t + 0.36).fract() * 450. - 12. + dx;
        let y = 82. + dy + 8. * (phase * 2. + offset * 0.15).sin();
        let flap = (phase * 39. + offset).sin() * (phase * 7. + offset).cos().powi(2);
        let tip = y - span * (0.4 + 0.72 * flap);
        birds.move_to(at(x - span, tip));
        birds.curve_to(at(x, y), at(x - span * 0.35, y - 3.));
        birds.curve_to(at(x + span, tip - 1.), at(x + span * 0.35, y - 3.5));
    }
    if let Ok(path) = birds.build() {
        window.paint_path(path, g.tint.opacity(0.88));
    }

    let mut glint = |x, y, width, height, ink| {
        window.paint_quad(
            fill(Bounds::new(at(x, y), size(px(width), px(height))), ink)
                .corner_radii(px(height / 2.)),
        );
    };
    for i in 0..30 {
        let angle = i as f32 * 1.8 + phase * (3 + i % 4) as f32;
        let glow = (0.5 + 0.5 * angle.sin()).powi(3);
        let diameter = 1. + glow;
        glint(
            8. + (i * 73 % 351) as f32,
            9. + (i * 37 % 74) as f32 + angle.cos() * 2.,
            diameter,
            diameter,
            g.text.opacity(glow * 0.9),
        );
    }

    // Two brief streaks per cycle with a tapered, fading tail.
    let pass = (t * 2. + 0.94).fract() * 9.;
    if pass < 1. {
        for i in 0..36 {
            let trail = i as f32 / 36.;
            let alpha = (PI * pass).sin() * (1. - trail).powi(2);
            glint(
                219. - pass * 133. + trail * 38.,
                40. + pass * 41. - trail * 12.,
                1.8,
                1.4,
                g.text.opacity(alpha),
            );
        }
    }

    // Flecks of sunlight narrow toward the tip of the reflection.
    for i in 0..22 {
        let depth = i as f32 / 22.;
        let ripple = phase * (6 + i % 4) as f32 + i as f32 * 2.4;
        let glow = (ripple.cos() * 0.5 + 0.5).powi(2);
        let width = (5. + 17. * glow) * (1. - depth * 0.7);
        let x = 250. + (i as f32 * 4.3).sin() * 19. * (1. - depth) + ripple.sin() * 6.;
        glint(
            x - width / 2.,
            159. + depth * 25.,
            width,
            1.,
            g.text.opacity(glow * 0.82),
        );
    }
}
