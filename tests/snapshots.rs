//! Writes PNGs of every popover state, in light and dark themes, for visual
//! review. Nothing is asserted about the pixels.
//!
//! ```bash
//! SONIBAR_SNAPSHOT_DIR=/tmp/sonibar-shots cargo test --features test-support --test snapshots
//! ```
//!
//! Needs a GPU: Metal on macOS, WGPU on Linux.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, HeadlessAppContext, WindowBounds, WindowOptions, point, px, size};
use sonibar::assets::AppAssets;
use sonibar::household::Household;
use sonibar::model::{Connection, NowPlaying, Room, RoomId, Transport};
use sonibar::ui::PopoverView;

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

    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        for (name, connection, rooms) in states() {
            let path = dir.join(format!("{name}-{}.png", mode.name()));
            render(mode, connection, rooms, &path);
            println!("snapshots: wrote {}", path.display());
        }
    }
}

fn render(mode: ThemeMode, connection: Connection, rooms: Vec<Room>, path: &Path) {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_kit::platform::current_platform(true).text_system(),
        Arc::new(AppAssets),
        gpui_kit::platform::current_headless_renderer,
    );
    cx.update(|cx| {
        gpui_kit::init(cx);
        Theme::change(mode, None, cx);
    });

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(gpui_kit::Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(360.0), px(480.0)),
        ))),
        focus: false,
        show: false,
        ..Default::default()
    };
    let (window, _) = cx
        .update(|cx| {
            let (household, _log) = Household::fixture(connection, rooms, cx);
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| PopoverView::new(household, window, cx))
            })
        })
        .expect("a window");
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .expect("the window is open");
    cx.capture_screenshot(window)
        .expect("offscreen rendering is available")
        .save(path)
        .expect("the snapshot can be written");
}

fn states() -> Vec<(&'static str, Connection, Vec<Room>)> {
    let room = |id: &str,
                members: &[&str],
                transport,
                now_playing: Option<(&str, &str)>,
                volume,
                muted| Room {
        id: RoomId(id.to_owned()),
        members: members.iter().map(|name| name.to_string()).collect(),
        transport,
        now_playing: now_playing.map(|(title, artist)| NowPlaying {
            title: title.to_owned(),
            subtitle: Some(artist.to_owned()),
        }),
        volume,
        muted,
    };

    vec![
        (
            "rooms",
            Connection::Connected,
            vec![
                room(
                    "A",
                    &["Bathroom"],
                    Transport::Paused,
                    Some(("Song", "Artist")),
                    30,
                    false,
                ),
                room("B", &["Bedroom"], Transport::Stopped, None, 4, true),
                room(
                    "C",
                    &["Dining Room", "Kitchen", "Living Room"],
                    Transport::Playing,
                    Some((
                        "A Rather Long Track Title That Will Not Fit On One Line",
                        "An Artist",
                    )),
                    62,
                    false,
                ),
            ],
        ),
        ("searching", Connection::Searching, Vec::new()),
        (
            "unavailable",
            Connection::Unavailable("No Sonos speakers found on this network.".into()),
            Vec::new(),
        ),
    ]
}
