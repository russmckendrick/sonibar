//! Writes PNGs of the popover in every theme, and of its other pages, for visual
//! review. Nothing is asserted about the pixels.
//!
//! ```bash
//! SONIBAR_SNAPSHOT_DIR=/tmp/sonibar-shots cargo test --features test-support --test snapshots
//! ```
//!
//! The popover is translucent and, on a real desktop, shows a blur of whatever
//! is behind it. Here it is drawn over a made-up wallpaper so the glass has
//! something to tint. Needs a GPU: Metal on macOS, WGPU on Linux.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    Context, Entity, HeadlessAppContext, Window, WindowBounds, WindowOptions, div,
    linear_color_stop, linear_gradient, point, px, rgb, size,
};
use sonibar::assets::AppAssets;
use sonibar::household::Household;
use sonibar::model::{Connection, Member, NowPlaying, Room, SpeakerId, Transport};
use sonibar::settings::{Appearance, Settings};
use sonibar::theme::{THEMES, ThemeId};
use sonibar::ui::{self, PopoverView};

/// Wallpaper visible around the popover.
const MARGIN: f32 = 28.0;

fn main() {
    let Some(dir) = std::env::var_os("SONIBAR_SNAPSHOT_DIR").map(PathBuf::from) else {
        println!("snapshots: skipped; set SONIBAR_SNAPSHOT_DIR to a directory to write into");
        return;
    };
    if !cfg!(any(target_os = "macos", target_os = "linux")) {
        println!("snapshots: skipped; GPUI has no offscreen renderer on this platform");
        return;
    }
    std::fs::create_dir_all(&dir).expect("the snapshot directory can be created");

    // Every theme with the room list; the other pages in a couple of themes.
    let mut shots: Vec<(ThemeId, State)> =
        THEMES.into_iter().map(|theme| (theme, rooms())).collect();
    for theme in [ThemeId::System, ThemeId::CatppuccinMocha] {
        shots.extend([(theme, grouping()), (theme, settings())]);
    }
    shots.extend([
        (ThemeId::System, searching()),
        (ThemeId::System, unavailable()),
    ]);

    for (theme, state) in shots {
        let path = dir.join(format!("{}-{}.png", state.name, theme.slug()));
        render(theme, state, &path);
        println!("snapshots: wrote {}", path.display());
    }
}

/// Something to click before the capture.
enum Click {
    Group(usize),
    Settings,
}

struct State {
    name: &'static str,
    connection: Connection,
    rooms: Vec<Room>,
    click: Option<Click>,
    /// Extra height over what the room list alone asks for.
    extra_height: f32,
}

fn render(theme: ThemeId, state: State, path: &Path) {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_kit::platform::current_platform(true).text_system(),
        Arc::new(AppAssets),
        gpui_kit::platform::current_headless_renderer,
    );
    cx.update(|cx| {
        gpui_kit::init(cx);
        let settings = Settings {
            theme,
            solid_background: false,
        };
        // No path: snapshots must not touch the user's settings.
        Appearance::install(settings, None, cx);
    });

    let (window, _) = cx
        .update(|cx| {
            let (household, _log) = Household::fixture(state.connection, state.rooms, cx);
            let height = ui::preferred_height(household.read(cx)) + state.extra_height;
            let dark = Appearance::palette(cx).dark;
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(gpui_kit::Bounds::new(
                    point(px(0.0), px(0.0)),
                    size(px(ui::WIDTH + 2.0 * MARGIN), px(height + 2.0 * MARGIN)),
                ))),
                focus: false,
                show: false,
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                let popover = cx.new(|cx| PopoverView::new(household, window, cx));
                cx.new(|_| Backdrop { popover, dark })
            })
        })
        .expect("a window");
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        match state.click {
            Some(Click::Group(index)) => window.click(("group", index), cx),
            Some(Click::Settings) => window.click("settings", cx),
            None => {}
        }
        window.render_frame(cx);
    })
    .expect("the window is open");

    cx.capture_screenshot(window)
        .expect("offscreen rendering is available")
        .save(path)
        .expect("the snapshot can be written");
}

/// A soft, colourful stand-in for a blurred desktop, with the popover on it.
struct Backdrop {
    popover: Entity<PopoverView>,
    dark: bool,
}

impl Render for Backdrop {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let wash = |from: u32, to: u32, angle: f32, strength: f32| {
            div().absolute().inset_0().bg(linear_gradient(
                angle,
                linear_color_stop(rgb(from).opacity(strength), 0.0),
                linear_color_stop(rgb(to).opacity(strength), 1.0),
            ))
        };

        div()
            .size_full()
            .relative()
            .bg(if self.dark {
                rgb(0x16161F)
            } else {
                rgb(0xDDE1EE)
            })
            .child(wash(0xF4729C, 0x4F7DF7, 110.0, 0.75))
            .child(wash(0xFDB85A, 0x2DD4BF, 200.0, 0.45))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .p(px(MARGIN))
                    .child(self.popover.clone()),
            )
    }
}

fn sample_rooms() -> Vec<Room> {
    let room =
        |members: &[(&str, &str)], transport, playing: Option<(&str, &str)>, volume, muted| Room {
            id: SpeakerId(members[0].0.to_owned()),
            members: members
                .iter()
                .map(|(id, name)| Member::new(*id, *name))
                .collect(),
            transport,
            now_playing: playing.map(|(title, artist)| NowPlaying {
                title: title.to_owned(),
                subtitle: Some(artist.to_owned()),
            }),
            art_url: None,
            volume,
            muted,
        };

    let mut rooms = vec![
        room(
            &[("A", "Bathroom")],
            Transport::Paused,
            Some(("Song", "Artist")),
            30,
            false,
        ),
        room(&[("B", "Bedroom")], Transport::Stopped, None, 4, true),
        room(
            &[("C", "Dining Room"), ("D", "Kitchen"), ("E", "Living Room")],
            Transport::Playing,
            Some((
                "A Rather Long Track Title That Will Not Fit On One Line",
                "An Artist",
            )),
            62,
            false,
        ),
        room(&[("F", "Office")], Transport::Stopped, None, 18, false),
        room(
            &[("G", "Record Player")],
            Transport::Stopped,
            None,
            33,
            false,
        ),
    ];
    sonibar::model::sort_rooms(&mut rooms);
    rooms
}

fn rooms() -> State {
    State {
        name: "rooms",
        connection: Connection::Connected,
        rooms: sample_rooms(),
        click: None,
        extra_height: 0.0,
    }
}

fn grouping() -> State {
    State {
        name: "grouping",
        click: Some(Click::Group(0)),
        extra_height: 110.0,
        ..rooms()
    }
}

fn settings() -> State {
    State {
        name: "settings",
        click: Some(Click::Settings),
        extra_height: 150.0,
        ..rooms()
    }
}

fn searching() -> State {
    State {
        name: "searching",
        connection: Connection::Searching,
        rooms: Vec::new(),
        click: None,
        extra_height: 0.0,
    }
}

fn unavailable() -> State {
    State {
        name: "unavailable",
        connection: Connection::Unavailable("No Sonos speakers found on this network.".into()),
        ..searching()
    }
}
