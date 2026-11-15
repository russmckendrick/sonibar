//! Works out where on screen the popover should open.

use gpui_kit::{Bounds, Pixels, Point, Size, point, px, size};

/// Space between the tray icon and the popover.
const GAP: f32 = 6.0;
/// Minimum space between the popover and the edge of the usable screen area.
const MARGIN: f32 = 8.0;

/// A display, described by the two rectangles placement cares about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// The whole display, including the menu bar or taskbar the tray lives in.
    pub bounds: Bounds<Pixels>,
    /// The part of the display windows may cover.
    pub usable: Bounds<Pixels>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Index into the `screens` slice passed to [`place`].
    pub screen: usize,
    pub bounds: Bounds<Pixels>,
}

/// Places a popover of the wanted size next to the tray icon.
///
/// The popover is centred on the icon and opens away from the screen edge the
/// icon sits on: downwards from a top menu bar, upwards from a bottom taskbar.
/// It is kept inside the usable area, and shortened if the screen is too small
/// for it. Without an anchor it goes in the top-right corner of the first
/// screen, which is where trays usually are.
pub fn place(
    anchor: Option<Bounds<Pixels>>,
    screens: &[Screen],
    wanted: Size<Pixels>,
) -> Option<Placement> {
    let located = anchor.and_then(|anchor| {
        let centre = anchor.center();
        screens
            .iter()
            .position(|screen| screen.bounds.contains(&centre))
            .map(|index| (index, anchor))
    });
    let index = located.map_or(0, |(index, _)| index);
    let usable = screens.get(index)?.usable;

    let left = usable.origin.x.as_f32();
    let top = usable.origin.y.as_f32();
    let right = left + usable.size.width.as_f32();
    let bottom = top + usable.size.height.as_f32();

    let width = wanted.width.as_f32().min(right - left - 2.0 * MARGIN);
    let height = wanted.height.as_f32().min(bottom - top - 2.0 * MARGIN);
    if width <= 0.0 || height <= 0.0 {
        return None;
    }

    let (x, y) = match located {
        Some((_, anchor)) => {
            let centre: Point<Pixels> = anchor.center();
            let anchor_top = anchor.origin.y.as_f32();
            let anchor_bottom = anchor_top + anchor.size.height.as_f32();
            let opens_down = centre.y.as_f32() < (top + bottom) / 2.0;
            let y = if opens_down {
                anchor_bottom + GAP
            } else {
                anchor_top - GAP - height
            };
            (centre.x.as_f32() - width / 2.0, y)
        }
        None => (right - width - MARGIN, top + MARGIN),
    };

    // `clamp` would panic if the bounds crossed, which the size limits above
    // rule out, but `max`/`min` cannot panic at all.
    let x = x.max(left + MARGIN).min(right - width - MARGIN);
    let y = y.max(top + GAP).min(bottom - height - MARGIN);

    Some(Placement {
        screen: index,
        bounds: Bounds::new(point(px(x), px(y)), size(px(width), px(height))),
    })
}

#[cfg(test)]
mod tests {
    use super::{Placement, Screen, place};
    use gpui_kit::{Bounds, Pixels, point, px, size};

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
    }

    /// A 1440×900 display with a 24pt menu bar across the top.
    fn mac_screen() -> Screen {
        Screen {
            bounds: rect(0.0, 0.0, 1440.0, 900.0),
            usable: rect(0.0, 24.0, 1440.0, 876.0),
        }
    }

    /// A 1920×1080 display with a 48px taskbar across the bottom.
    fn windows_screen() -> Screen {
        Screen {
            bounds: rect(0.0, 0.0, 1920.0, 1080.0),
            usable: rect(0.0, 0.0, 1920.0, 1032.0),
        }
    }

    fn placed(anchor: Option<Bounds<Pixels>>, screens: &[Screen]) -> Placement {
        place(anchor, screens, size(px(360.0), px(480.0))).expect("a placement")
    }

    #[test]
    fn opens_below_a_menu_bar_icon_and_centred_on_it() {
        let placement = placed(Some(rect(1000.0, 0.0, 30.0, 24.0)), &[mac_screen()]);
        assert_eq!(placement.screen, 0);
        assert_eq!(placement.bounds, rect(835.0, 30.0, 360.0, 480.0));
    }

    #[test]
    fn opens_above_a_taskbar_icon() {
        let placement = placed(Some(rect(1700.0, 1040.0, 24.0, 32.0)), &[windows_screen()]);
        // The taskbar is taller than the icon, so the popover rests a margin
        // above the usable area's bottom edge: 1032 - 8 - 480.
        assert_eq!(placement.bounds, rect(1532.0, 544.0, 360.0, 480.0));
    }

    #[test]
    fn stays_on_screen_when_the_icon_is_near_the_edge() {
        let placement = placed(Some(rect(1420.0, 0.0, 20.0, 24.0)), &[mac_screen()]);
        assert_eq!(placement.bounds.origin.x, px(1440.0 - 360.0 - 8.0));

        let placement = placed(Some(rect(0.0, 0.0, 20.0, 24.0)), &[mac_screen()]);
        assert_eq!(placement.bounds.origin.x, px(8.0));
    }

    #[test]
    fn uses_the_screen_the_icon_is_on() {
        let second = Screen {
            bounds: rect(1440.0, 0.0, 1920.0, 1080.0),
            usable: rect(1440.0, 24.0, 1920.0, 1056.0),
        };
        let placement = placed(Some(rect(2000.0, 0.0, 30.0, 24.0)), &[mac_screen(), second]);
        assert_eq!(placement.screen, 1);
        assert_eq!(placement.bounds.origin, point(px(1835.0), px(30.0)));
    }

    #[test]
    fn falls_back_to_the_top_right_corner_without_an_anchor() {
        let placement = placed(None, &[mac_screen()]);
        assert_eq!(placement.bounds, rect(1072.0, 32.0, 360.0, 480.0));
    }

    #[test]
    fn an_anchor_off_every_screen_is_treated_as_unknown() {
        let placement = placed(Some(rect(5000.0, 5000.0, 10.0, 10.0)), &[mac_screen()]);
        assert_eq!(placement, placed(None, &[mac_screen()]));
    }

    #[test]
    fn shrinks_to_fit_a_small_screen() {
        let small = Screen {
            bounds: rect(0.0, 0.0, 320.0, 240.0),
            usable: rect(0.0, 0.0, 320.0, 240.0),
        };
        let placement = placed(None, &[small]);
        assert_eq!(placement.bounds, rect(8.0, 8.0, 304.0, 224.0));
    }

    #[test]
    fn no_screens_means_no_placement() {
        assert_eq!(place(None, &[], size(px(360.0), px(480.0))), None);
    }
}
