//! Writes PNGs of the popover in every theme, and of its other pages, for visual
//! review. Check transparency and compare frames for motion after the
//! page entrance finishes.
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
use sonibar::alarms::Alarm;
use sonibar::assets::AppAssets;
use sonibar::household::Household;
use sonibar::media::{Library, MediaItem};
use sonibar::model::{
    Connection, Member, NowPlaying, PlayMode, Progress, Repeat, Room, Scene, SceneRoom, Source,
    SpeakerId, Transport,
};
use sonibar::network::{DeviceDetails, NetworkNode, Role};
use sonibar::queue::QueueTrack;
use sonibar::settings::{Appearance, Backdrop, Layout, Settings};
use sonibar::sound::SoundSettings;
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
    assert_see_through();

    // Every theme with the room list; the other pages in a couple of themes.
    let mut shots = Vec::new();
    for layout in Layout::ALL
        .into_iter()
        .filter(|layout| *layout != Layout::Modern)
    {
        let mut idle = rooms();
        idle.name = "idle";
        idle.layout = layout;
        for room in &mut idle.rooms {
            room.transport = Transport::Stopped;
            room.now_playing = None;
            room.progress = None;
            match room.id.0.as_str() {
                "C" => room.members.push(Member::new("H", "Conservatory")),
                "F" => room.members[0].name = "Sonos Move".into(),
                _ => {}
            }
        }
        sonibar::model::sort_rooms(&mut idle.rooms);
        for (r, volume) in idle.rooms.iter_mut().zip([27, 26, 30, 33, 31]) {
            r.volume = volume;
        }
        shots.push((ThemeId::System, idle));
        for (name, click) in [
            ("network", Click::Network),
            ("network-rooms", Click::RoomIndex),
            ("network-channels", Click::Channels),
            ("network-details", Click::Node("E")),
            ("speaker", Click::MapNode("E-part")),
            ("settings", Click::Settings),
            ("media", Click::Media),
            ("queue", Click::Queue),
            ("sound", Click::Sound),
            ("alarms", Click::Alarms),
        ] {
            shots.push((
                ThemeId::System,
                State {
                    layout,
                    name,
                    click: Some(click),
                    ..rooms()
                },
            ));
        }
        let mut state = rooms();
        state.layout = layout;
        state.name = layout.slug();
        state.rooms.retain(|r| r.id.0 != "B");
        state.rooms.swap(0, 1);
        state.rooms[0].now_playing = Some(NowPlaying {
            title: "Apricots".into(),
            subtitle: Some("Bicep · Isles".into()),
            source: Source::Track,
        });
        state.rooms[1].transport = Transport::Paused;
        if layout == Layout::BlueHour {
            for (name, elapsed) in [("gold", 0), ("violet", 214)] {
                let mut sample = state.rooms.clone();
                sample[0].progress.as_mut().expect("track").elapsed = elapsed;
                shots.push((
                    ThemeId::System,
                    State {
                        name,
                        layout,
                        rooms: sample,
                        ..rooms()
                    },
                ));
            }
        }
        shots.push((ThemeId::CatppuccinMocha, state));
        shots.push((
            ThemeId::System,
            State {
                layout,
                name: layout.slug(),
                ..rooms()
            },
        ));
    }
    shots.extend(THEMES.into_iter().map(|theme| (theme, rooms())));
    for theme in [ThemeId::System, ThemeId::CatppuccinMocha] {
        shots.extend([
            (theme, grouping()),
            (
                theme,
                State {
                    name: "group-speakers",
                    click: Some(Click::Room(1)),
                    extra_height: 130.0,
                    ..rooms()
                },
            ),
            (theme, settings()),
            (
                theme,
                State {
                    name: "scene-plays",
                    click: Some(Click::ScenePlays),
                    ..settings()
                },
            ),
            (theme, page("media", Click::Media)),
            (theme, page("network", Click::Network)),
            (theme, page("network-rooms", Click::RoomIndex)),
            (theme, page("network-channels", Click::Channels)),
            (theme, page("network-details", Click::Node("E"))),
            (theme, page("speaker", Click::MapNode("E-part"))),
            (theme, page("room", Click::MapNode("C"))),
            (theme, page("queue", Click::Queue)),
            (theme, page("queue-save", Click::QueueSave)),
            (theme, page("sound", Click::Sound)),
            (theme, page("alarms", Click::Alarms)),
            (theme, page("alarm-editing", Click::AlarmEditing)),
            (theme, page("library", Click::Library)),
        ]);
    }
    shots.extend([
        (ThemeId::System, searching()),
        (ThemeId::System, unavailable()),
    ]);
    // The desktops each kind of theme is hardest to read over.
    for theme in [ThemeId::SolarizedDark, ThemeId::Nord] {
        shots.push((
            theme,
            State {
                name: "rooms-on-white",
                desktop: Some(0xFFFFFF),
                ..rooms()
            },
        ));
    }
    for theme in [ThemeId::CatppuccinLatte, ThemeId::GruvboxLight] {
        shots.push((
            theme,
            State {
                name: "rooms-on-black",
                desktop: Some(0x000000),
                ..rooms()
            },
        ));
    }

    for (theme, state) in shots {
        let prefix = if state.layout == Layout::Modern || state.name == state.layout.slug() {
            String::new()
        } else {
            format!("{}-", state.layout.slug())
        };
        let path = dir.join(format!("{prefix}{}-{}.png", state.name, theme.slug()));
        render(theme, state, &path);
        println!("snapshots: wrote {}", path.display());
    }
}

/// Something to click before the capture.
enum Click {
    Group(usize),
    /// A room's name, which opens a group to its speakers.
    Room(usize),
    Settings,
    /// The settings page, with the choice of what the saved scene plays.
    ScenePlays,
    Media,
    Network,
    RoomIndex,
    Channels,
    /// The network page's list, with this speaker's details opened.
    Node(&'static str),
    /// The page of the speaker with this box on the network map.
    MapNode(&'static str),
    /// The queue of the room that is playing a track.
    Queue,
    /// That queue, being saved as a playlist.
    QueueSave,
    /// The sound settings of the soundbar's group.
    Sound,
    Alarms,
    /// The alarms page with the first alarm opened up.
    AlarmEditing,
    /// The albums of the music library.
    Library,
}

/// The one thing checked here, because only real pixels can show it: with no
/// wallpaper drawn behind it, the popover leaves the window see-through.
/// Anything opaque painted underneath (as GPUI Kit's `Root` does by default)
/// would hide the desktop and make glass indistinguishable from solid.
fn assert_see_through() {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_kit::platform::current_platform(true).text_system(),
        Arc::new(AppAssets),
        gpui_kit::platform::current_headless_renderer,
    );
    cx.update(|cx| {
        gpui_kit::init(cx);
        // A fixed light theme, so the check does not depend on this machine.
        let settings = Settings::new(ThemeId::CatppuccinLatte, Backdrop::Clear);
        Appearance::install(settings, None, cx);
    });
    let (window, _) = cx
        .update(|cx| {
            let (household, _log) = Household::fixture(Connection::Searching, Vec::new(), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(gpui_kit::Bounds::new(
                    point(px(0.0), px(0.0)),
                    size(px(ui::WIDTH), px(320.0)),
                ))),
                window_background: gpui_kit::WindowBackgroundAppearance::Transparent,
                focus: false,
                show: false,
                ..Default::default()
            };
            ui::open_window(options, cx, |window, cx| {
                cx.new(|cx| PopoverView::new(household, window, cx))
            })
        })
        .expect("a window");
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .expect("the window is open");
    let image = cx
        .capture_screenshot(window)
        .expect("offscreen rendering is available");

    // The offscreen renderer has no alpha channel: it clears to black and
    // blends onto that. So "see-through" shows up as black where nothing is
    // drawn, and as the tint darkened by the black behind it elsewhere.
    let corner = image.get_pixel(1, 1);
    let body = image.get_pixel(image.width() / 2, image.height() - 30);
    assert_eq!(
        corner.0[..3],
        [0, 0, 0],
        "outside the rounded corner must be clear"
    );
    // The red channel of the theme's near-white background.
    let tint = (ThemeId::CatppuccinLatte.palette(false).background >> 16) as u8;
    let lightest = body.0[..3].iter().copied().max().unwrap_or(0);
    assert!(
        (40..(f32::from(tint) * 0.9) as u8).contains(&lightest),
        "the glass must let what is behind it through, but drew {body:?} for a tint of {tint}"
    );
    println!("snapshots: popover is see-through ({body:?} over black)");
}

struct State {
    layout: Layout,
    name: &'static str,
    connection: Connection,
    rooms: Vec<Room>,
    click: Option<Click>,
    /// Extra height over what the room list alone asks for.
    extra_height: f32,
    /// A plain colour to stand in for the desktop, rather than the wallpaper.
    desktop: Option<u32>,
}

fn render(theme: ThemeId, state: State, path: &Path) {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_kit::platform::current_platform(true).text_system(),
        Arc::new(AppAssets),
        gpui_kit::platform::current_headless_renderer,
    );
    cx.update(|cx| {
        gpui_kit::init(cx);
        let mut settings = Settings::new(theme, Backdrop::Clear);
        settings.layout = state.layout;
        if state.layout == Layout::Modern {
            settings.save_scene(Scene {
                name: "Downstairs".into(),
                rooms: vec![SceneRoom {
                    id: "C".into(),
                    volume: 30,
                }],
                plays: sample_library().favourites.first().cloned(),
            });
            settings.set_volume_limit(&SpeakerId("E".into()), 70);
            settings.toggle_pin(&sample_library().radio[0]);
        }
        // No path: snapshots must not touch the user's settings.
        Appearance::install(settings, None, cx);
    });

    let (window, _) = cx
        .update(|cx| {
            let (household, _log) = Household::fixture(state.connection, state.rooms, cx);
            household.update(cx, |household, _| {
                household.set_library(sample_library());
                household.set_network(sample_network());
                household.set_queue(SpeakerId("F".into()), sample_queue());
                household.set_alarms(sample_alarms());
                household.set_browsed("A:ALBUM", sample_albums());
                for speaker in ["C", "D", "E"] {
                    household.set_sound(
                        SpeakerId(speaker.into()),
                        SoundSettings {
                            bass: 2,
                            treble: -1,
                            loudness: true,
                            night_mode: Some(false),
                            speech_enhancement: Some(true),
                            sub_level: Some(3),
                            crossfade: false,
                            sleep_minutes: Some(30),
                        },
                    );
                }
                for speaker in ["C", "C2", "E"] {
                    household.set_device(
                        SpeakerId(speaker.into()),
                        DeviceDetails {
                            version: Some("16.3".into()),
                            hardware: Some("1.36.1.10-2.2".into()),
                            model_number: Some("S19".into()),
                            series: Some("A101".into()),
                            serial: Some("00-11-22-33-44-55:7".into()),
                            mac: Some("00:11:22:33:44:55".into()),
                            memory_mb: Some(1024),
                        },
                    );
                }
            });
            let height = ui::preferred_height(household.read(cx), cx) + state.extra_height;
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
            ui::open_window(options, cx, |window, cx| {
                let popover = cx.new(|cx| PopoverView::new(household, window, cx));
                cx.new(|_| Wallpaper {
                    popover,
                    dark,
                    plain: state.desktop,
                })
            })
        })
        .expect("a window");
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        {
            let target = match state.click {
                Some(Click::Queue | Click::QueueSave) => Some(2usize),
                Some(Click::Sound) => Some(1usize),
                _ => None,
            };
            if let Some(index) = target {
                window.click(("room", index), cx);
                window.render_frame(cx);
            }
        }
        match state.click {
            Some(Click::Group(index)) => window.click(("group", index), cx),
            Some(Click::Room(index)) => window.click(("room", index), cx),
            Some(Click::Settings) => window.click("settings", cx),
            Some(Click::ScenePlays) => {
                window.click("settings", cx);
                window.click(("scene-plays", 0usize), cx);
            }
            Some(Click::Media) => window.click("media", cx),
            Some(Click::Network) => window.click("network", cx),
            Some(Click::RoomIndex) => {
                window.click("network", cx);
                window.click("network-view-rooms", cx);
            }
            Some(Click::Channels) => {
                window.click("network", cx);
                window.click("network-view-channels", cx);
                window.click(("network-channel", 1usize), cx);
            }
            Some(Click::Node(id)) => {
                window.click("network", cx);
                window.click("network-view-channels", cx);
                window.click(format!("node-{id}"), cx);
            }
            Some(Click::MapNode(id)) => {
                window.click("network", cx);
                let owner = id.strip_suffix("-part").unwrap_or(id);
                window.click(format!("orbit-{owner}"), cx);
                window.click(format!("map-node-{id}"), cx);
            }
            // Rooms are listed with whatever is playing first.
            Some(Click::Queue) => window.click(("queue", 2usize), cx),
            Some(Click::QueueSave) => {
                window.click(("queue", 2usize), cx);
                window.click("queue-save", cx);
            }
            Some(Click::Sound) => {
                window.click(("sound", 1usize), cx);
                window.click(("sound-speaker", 2usize), cx);
            }
            Some(Click::Alarms) => {
                window.click("settings", cx);
                window.click("alarms", cx);
            }
            Some(Click::AlarmEditing) => {
                window.click("settings", cx);
                window.click("alarms", cx);
                let first = sample_alarms().remove(0).id;
                window.click(format!("alarm-open-{first}"), cx);
            }
            Some(Click::Library) => {
                window.click("media", cx);
                window.click("media-library-1", cx);
            }
            None => {}
        }
        // The headless platform resizes its target without sending the
        // native bounds event. Lay out the page at its new height too.
        if window.viewport_size() != window.bounds().size {
            window.bounds_changed(cx);
        }
        window.render_frame(cx);
    })
    .expect("the window is open");
    // GPUI animations use the test clock.
    cx.advance_clock(std::time::Duration::from_millis(250));
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .expect("the window is open");

    let frame = cx
        .capture_screenshot(window)
        .expect("offscreen rendering is available");
    frame.save(path).expect("the snapshot can be written");

    // Compare two frames after the entrance has settled. The fixtures here
    // have no live speaker events or artwork downloads to cause a redraw.
    let sunset = state.layout == Layout::Afterglow && state.name == "idle";
    if sunset
        || (theme == ThemeId::CatppuccinMocha
            && (state.name == state.layout.slug() || state.name == "rooms"))
    {
        cx.advance_clock(std::time::Duration::from_millis(173));
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .expect("the window is open");
        let next = cx
            .capture_screenshot(window)
            .expect("second playback frame");
        if sunset {
            // Check the sky itself, above any scrolling room names.
            let sky = frame.height() as usize / 4 * frame.width() as usize * 4;
            assert!(
                frame.as_raw()[..sky] != next.as_raw()[..sky],
                "the idle sky should move"
            );
        } else {
            assert!(
                frame != next,
                "{} should animate during playback",
                state.layout.name()
            );
        }
    }
}

/// A soft, colourful stand-in for a blurred desktop, with the popover on it.
struct Wallpaper {
    popover: Entity<PopoverView>,
    dark: bool,
    /// One flat colour instead of the washes.
    plain: Option<u32>,
}

impl Render for Wallpaper {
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
            .children(
                self.plain
                    .map(|colour| div().absolute().inset_0().bg(rgb(colour))),
            )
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
    let room = |members: &[(&str, &str, &str)], transport, now_playing, volume: u8, muted| Room {
        id: SpeakerId(members[0].0.to_owned()),
        members: members
            .iter()
            .enumerate()
            .map(|(index, (id, name, model))| {
                Member::new(*id, *name)
                    .with_model(*model)
                    .with_volume(volume.saturating_sub(index as u8 * 17), index == 2)
            })
            .collect(),
        transport,
        now_playing,
        art_url: None,
        volume,
        muted,
        mode: PlayMode::default(),
        progress: None,
    };
    let track = |title: &str, artist: &str| {
        Some(NowPlaying {
            title: title.to_owned(),
            subtitle: Some(artist.to_owned()),
            source: Source::Track,
        })
    };
    let line_in = Some(NowPlaying {
        title: "Record Player".to_owned(),
        subtitle: Some("Line-in".to_owned()),
        source: Source::LineIn(SpeakerId("G".into())),
    });

    let mut rooms = vec![
        room(
            &[("A", "Bathroom", "Sonos One")],
            Transport::Paused,
            track("Song", "Artist"),
            30,
            false,
        ),
        room(
            &[("B", "Bedroom", "Sonos Beam")],
            Transport::Playing,
            Some(NowPlaying {
                title: "TV".to_owned(),
                subtitle: None,
                source: Source::Tv,
            }),
            24,
            false,
        ),
        room(
            &[
                ("C", "Dining Room", "Sonos Play:5"),
                ("D", "Kitchen", "Sonos Play:1"),
                ("E", "Living Room", "Sonos Arc"),
            ],
            Transport::Playing,
            line_in,
            62,
            false,
        ),
        Room {
            mode: PlayMode {
                shuffle: true,
                repeat: Repeat::All,
            },
            progress: Some(Progress {
                elapsed: 84,
                duration: 215,
                track: 2,
            }),
            ..room(
                &[("F", "Office", "Sonos Move")],
                Transport::Playing,
                track("A Song With Somewhere To Be", "The Band"),
                18,
                false,
            )
        },
        room(
            &[("G", "Record Player", "Sonos Port")],
            Transport::Stopped,
            None,
            33,
            false,
        ),
    ];
    sonibar::model::sort_rooms(&mut rooms);
    rooms
}

fn sample_library() -> Library {
    let item = |title: &str, description: &str, collection| MediaItem {
        title: title.to_owned(),
        description: Some(description.to_owned()),
        art_url: None,
        uri: format!("x-sample:{title}"),
        metadata: String::new(),
        collection,
        browse: None,
    };
    Library {
        favourites: vec![
            item("Morning Radio", "TuneIn", false),
            item("Dinner Jazz", "Apple Music", true),
            item("An Album With A Fairly Long Name", "Spotify", true),
            // A line-in saved as a favourite, as the Sonos app allows.
            MediaItem {
                uri: "x-rincon-stream:G".to_owned(),
                ..item("Turntable", "Line-In", false)
            },
        ],
        playlists: vec![item("Saturday", "Sonos playlist", true)],
        radio: vec![item("Evening Classics", "Radio station", false)],
        music_library: true,
    }
}

fn sample_queue() -> Vec<QueueTrack> {
    [
        ("Opening", "The Band"),
        ("A Song With Somewhere To Be", "The Band"),
        ("The Long One In The Middle", "The Band"),
        ("Interlude", "The Band"),
        ("Closer", "Someone Else"),
    ]
    .into_iter()
    .map(|(title, artist)| QueueTrack {
        title: title.to_owned(),
        artist: Some(artist.to_owned()),
        album: Some("An Album".to_owned()),
        art_url: None,
    })
    .collect()
}

fn sample_alarms() -> Vec<Alarm> {
    let alarm = |id: &str, time: &str, recurrence: &str, enabled, room: &str, uri: &str| Alarm {
        id: id.to_owned(),
        start_time: time.to_owned(),
        duration: "01:00:00".to_owned(),
        recurrence: recurrence.to_owned(),
        enabled,
        room: SpeakerId(room.to_owned()),
        program_uri: uri.to_owned(),
        program_metadata: String::new(),
        play_mode: "NORMAL".to_owned(),
        volume: "20".to_owned(),
        include_linked_zones: "0".to_owned(),
    };
    vec![
        alarm("1", "06:45:00", "WEEKDAYS", true, "B", "x-rincon-buzzer:0"),
        alarm(
            "2",
            "08:30:00",
            "WEEKENDS",
            false,
            "B",
            "x-sonosapi-radio:station",
        ),
        alarm(
            "3",
            "17:00:00",
            "ON_135",
            true,
            "D",
            "x-sonosapi-radio:station",
        ),
    ]
}

fn sample_albums() -> Vec<MediaItem> {
    ["Blue", "Kind Of Green", "Live At The Hall", "Red"]
        .into_iter()
        .map(|title| MediaItem {
            title: title.to_owned(),
            description: Some("The Band".to_owned()),
            uri: format!("x-rincon-playlist:A#A:ALBUM/{title}"),
            collection: true,
            browse: Some(format!("A:ALBUM/{title}")),
            ..MediaItem::default()
        })
        .collect()
}

fn sample_network() -> Vec<NetworkNode> {
    let node =
        |id: &str, room: &str, model: &str, host: u8, wired, frequency, bonded| NetworkNode {
            id: SpeakerId(id.to_owned()),
            room: room.to_owned(),
            model: Some(model.to_owned()),
            ip: Some(format!("192.168.1.{host}")),
            software: Some("86.11-82170".to_owned()),
            wired,
            frequency_mhz: Some(frequency),
            bonded,
            bonded_to: None,
            missing: false,
            role: None,
            battery: None,
            generation: Some("S2".to_owned()),
            microphone: false,
            airplay: true,
        };
    let mut nodes = vec![
        NetworkNode {
            role: Some(Role::Left),
            ..node("H", "Conservatory", "Sonos Play:1", 41, false, 2462, false)
        },
        NetworkNode {
            bonded_to: Some(SpeakerId("H".into())),
            role: Some(Role::Right),
            ..node("H2", "Conservatory", "Sonos Play:1", 42, false, 2462, true)
        },
        node("A", "Bathroom", "Sonos One", 21, false, 2437, false),
        node("B", "Bedroom", "Sonos Era 100", 22, false, 2437, false),
        NetworkNode {
            role: Some(Role::Left),
            ..node("C", "Dining Room", "Sonos Play:5", 23, true, 2437, false)
        },
        NetworkNode {
            bonded_to: Some(SpeakerId("C".into())),
            role: Some(Role::Right),
            ..node("C2", "Dining Room", "Sonos Play:5", 32, false, 2437, true)
        },
        // Set up as part of the room, but switched off.
        NetworkNode {
            bonded_to: Some(SpeakerId("C".into())),
            role: Some(Role::Sub),
            missing: true,
            model: None,
            ip: None,
            software: None,
            frequency_mhz: None,
            ..node("C3", "Dining Room", "", 0, false, 0, true)
        },
        NetworkNode {
            role: Some(Role::Left),
            ..node("D", "Kitchen", "Sonos Play:1", 24, false, 2437, false)
        },
        NetworkNode {
            bonded_to: Some(SpeakerId("D".into())),
            role: Some(Role::Right),
            ..node("D2", "Kitchen", "Sonos Play:1", 25, false, 2437, true)
        },
        node("E", "A Living Room", "Sonos Arc", 26, true, 2437, false),
        NetworkNode {
            bonded_to: Some(SpeakerId("E".into())),
            role: Some(Role::Sub),
            ..node("E2", "Sub", "Sonos Sub", 27, false, 5200, true)
        },
        NetworkNode {
            bonded_to: Some(SpeakerId("E".into())),
            role: Some(Role::SurroundLeft),
            ..node("E3", "Living Room", "Sonos One", 30, false, 5200, true)
        },
        NetworkNode {
            bonded_to: Some(SpeakerId("E".into())),
            role: Some(Role::SurroundRight),
            ..node("E4", "Living Room", "Sonos One", 31, false, 5200, true)
        },
        node("F", "Office", "Sonos Move", 29, false, 2412, false),
        node("G", "Record Player", "Sonos Port", 28, true, 2437, false),
    ];
    sonibar::network::sort(&mut nodes);
    nodes
}

fn rooms() -> State {
    State {
        layout: Layout::Modern,
        name: "rooms",
        connection: Connection::Connected,
        rooms: sample_rooms(),
        click: None,
        extra_height: 0.0,
        desktop: None,
    }
}

fn grouping() -> State {
    State {
        name: "grouping",
        click: Some(Click::Group(1)),
        extra_height: 110.0,
        ..rooms()
    }
}

fn settings() -> State {
    State {
        name: "settings",
        click: Some(Click::Settings),
        extra_height: 620.0,
        ..rooms()
    }
}

fn page(name: &'static str, click: Click) -> State {
    State {
        name,
        click: Some(click),
        extra_height: 400.0,
        ..rooms()
    }
}

fn searching() -> State {
    State {
        layout: Layout::Modern,
        name: "searching",
        connection: Connection::Searching,
        rooms: Vec::new(),
        click: None,
        extra_height: 0.0,
        desktop: None,
    }
}

fn unavailable() -> State {
    State {
        name: "unavailable",
        connection: Connection::Unavailable("No Sonos speakers found on this network.".into()),
        ..searching()
    }
}
