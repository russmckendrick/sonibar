//! The popover's contents: the list of rooms, and the settings page.

mod afterglow;
mod alarms;
mod glass;
mod map;
mod marquee;
mod media;
mod network;
mod playback;
mod player;
mod preferences;
mod queue;
pub mod site;
mod sound;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui_kit::base::Root;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, AnyWindowHandle, App, AppContext as _, Context,
    Entity, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, ObjectFit,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Subscription, Task, TestSupportExt as _, Transformation, Window,
    WindowBackgroundAppearance, WindowOptions, div, img, linear_color_stop, linear_gradient,
    percentage, px, rgb, transparent_black, white,
};

use self::glass::Glass;
use self::marquee::Marquee;
use crate::assets::{AppIcon, SpeakerIcon};
use crate::household::Household;
use crate::model::{Connection, Member, Room, Scene, Source, SpeakerId, Transport};
use crate::settings::{Appearance, Backdrop, Layout, system_is_dark};
use crate::sonos::Command;
use crate::theme::{THEMES, ThemeId};
use crate::update::UpdateCheck;

/// The popover's width; its height follows the number of rooms.
pub const WIDTH: f32 = 372.0;

/// The radius of the popover's corners.
pub const CORNER_RADIUS: f32 = 18.0;

/// How often values are re-read while the popover is open. Speakers push
/// changes as they happen; this covers networks where those events are
/// blocked from reaching this machine.
const REFRESH_INTERVAL: Duration = Duration::from_secs(10);

/// How long a volume slider ignores speaker updates after the user moved it,
/// so a report that predates the drag cannot yank the thumb backwards.
const SLIDER_SETTLE: Duration = Duration::from_millis(1500);

/// The height the popover wants for a household, before the screen has its say.
pub fn preferred_height(household: &Household, cx: &App) -> f32 {
    const HEADER: f32 = 66.0;
    const FULL_CARD: f32 = 110.0;
    // The line a track's progress is shown on.
    const PROGRESS: f32 = 28.0;
    const COMPACT_ROW: f32 = 52.0;
    const GAP: f32 = 8.0;
    // The row of household actions along the bottom.
    const ACTIONS: f32 = 48.0;
    // A little air under the last room, when nothing else is below it.
    const SPARE: f32 = 36.0;

    let rooms = household.rooms();
    if rooms.is_empty() {
        return 320.0;
    }
    let settings = Appearance::settings(cx);
    if settings.layout != Layout::Classic {
        return player::height(&settings, rooms);
    }
    let cards: f32 = rooms
        .iter()
        .map(|room| {
            let card = if !room.transport.is_active() {
                COMPACT_ROW
            } else if room.progress.is_some_and(|progress| progress.is_seekable()) {
                FULL_CARD + PROGRESS
            } else {
                FULL_CARD
            };
            card + GAP
        })
        .sum();
    let pinned = !settings.pins.is_empty();
    let below = if playback::has_actions(rooms, pinned) {
        ACTIONS
    } else {
        SPARE
    };
    (HEADER + cards + below).clamp(280.0, 680.0)
}

/// A title cut down to fit a chip.
fn shortened(title: &str) -> String {
    const LONGEST: usize = 28;
    if title.chars().count() <= LONGEST {
        title.to_owned()
    } else {
        let kept: String = title.chars().take(LONGEST - 1).collect();
        format!("{}…", kept.trim_end())
    }
}

/// Opens a window showing a view, with nothing painted behind it.
///
/// This is `gpui_kit::open_window` with one difference. That wraps the view
/// in a `Root` (which tooltips and focus handling need), and `Root` fills the
/// window with the component theme's opaque background. Under a translucent
/// view that fill is all that shows through, hiding the desktop the window
/// was made see-through to reveal, so here it is cleared.
pub fn open_window<V: Render>(
    options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
) -> anyhow::Result<(AnyWindowHandle, Entity<V>)> {
    let mut built = None;
    let window = cx.open_window(options, |window, cx| {
        let view = build(window, cx);
        built = Some(view.clone());
        cx.new(|cx| Root::new(view, window, cx).bg(transparent_black()))
    })?;
    let view = built.ok_or_else(|| anyhow::anyhow!("the window did not build its view"))?;
    Ok((window.into(), view))
}

/// The window background the current settings call for.
pub fn window_background(cx: &App) -> WindowBackgroundAppearance {
    if Appearance::settings(cx).backdrop == Backdrop::Solid {
        // Still transparent, so the corners outside the rounded edge are clear.
        WindowBackgroundAppearance::Transparent
    } else {
        WindowBackgroundAppearance::Blurred
    }
}

/// The least height the pages other than the room list are given, since
/// their length has nothing to do with the number of rooms.
const PAGE_HEIGHT: f32 = 520.0;
/// Enough space for Orbit and the four members of a home theatre.
const NETWORK_HEIGHT: f32 = 640.;

/// One revolution of a 33⅓ rpm record.
const RECORD_REVOLUTION: Duration = Duration::from_millis(1800);

/// The steps a track's progress slider is divided into, whatever its length.
const PROGRESS_STEPS: f32 = 1000.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Rooms,
    Media,
    /// Inside the music library, reached from Media.
    Browse,
    /// What one room has queued.
    Queue,
    /// One speaker's sound settings.
    Sound,
    Alarms,
    Network,
    /// One speaker's details, reached from the network map.
    Speaker,
    Settings,
}

/// Network opens on Orbit. Returning from a device preserves the selection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NetworkView {
    Orbit,
    Rooms,
    Channels,
}

impl Page {
    /// Where "back" leads from this page.
    fn parent(self) -> Self {
        match self {
            Self::Speaker => Self::Network,
            Self::Browse => Self::Media,
            Self::Alarms => Self::Settings,
            Self::Rooms
            | Self::Media
            | Self::Queue
            | Self::Sound
            | Self::Network
            | Self::Settings => Self::Rooms,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Rooms => "Sonibar",
            Self::Media => "Media",
            Self::Browse => "Music library",
            Self::Queue => "Queue",
            Self::Sound => "Sound",
            Self::Alarms => "Alarms",
            Self::Network => "Network",
            Self::Speaker => "Speaker",
            Self::Settings => "Settings",
        }
    }
}

pub struct PopoverView {
    household: Entity<Household>,
    focus: FocusHandle,
    page: Page,
    sliders: HashMap<SpeakerId, VolumeSlider>,
    /// A slider for each speaker's own volume, for speakers in a group.
    speaker_sliders: HashMap<SpeakerId, VolumeSlider>,
    /// A slider for each room's place in its track, where it has one.
    progress_sliders: HashMap<SpeakerId, VolumeSlider>,
    /// The room selected by the arrow keys or a player’s room list.
    cursor: Option<SpeakerId>,
    rooms_scroll: gpui_kit::ScrollHandle,
    /// The room whose queue is open.
    queue_room: Option<SpeakerId>,
    /// The speaker whose sound settings are open, and their sliders.
    sound: Option<sound::SoundControls>,
    /// The way into the music library so far: each container's ID and name.
    browse_path: Vec<(String, String)>,
    /// What has been typed to narrow down the media lists.
    filter: Entity<InputState>,
    /// The name for the playlist a queue is being saved as.
    playlist_name: Entity<InputState>,
    /// Whether that name is being asked for.
    queue_saving: bool,
    /// The name the open queue was last saved under.
    queue_saved: Option<String>,
    /// Whether a newer version has been looked for, and what was found.
    update_check: UpdateCheck,
    /// Groups opened up to show the speakers in them.
    members_open: HashSet<SpeakerId>,
    /// Idle rooms the user has opened up to their full controls.
    expanded: HashSet<SpeakerId>,
    /// The room whose group editor is open.
    editing: Option<SpeakerId>,
    /// The saved scene, by name, whose choice of what to play is open.
    scene_choosing: Option<String>,
    /// The alarm being changed, as it will be saved; one with no ID is being
    /// added.
    alarm_draft: Option<crate::alarms::Alarm>,
    /// The global shortcut waiting for keys to be pressed for it.
    shortcut_choosing: Option<crate::hotkeys::Action>,
    /// The room the media page will play in, once one has been picked.
    target: Option<SpeakerId>,
    /// Speakers whose details are open on the network page.
    inspecting: HashSet<SpeakerId>,
    network_view: NetworkView,
    orbit_room: Option<SpeakerId>,
    channel: Option<crate::network::Channel>,
    /// The speaker whose page is open, or the room's own speaker when the
    /// page is about a whole room.
    selected_node: Option<SpeakerId>,
    /// Whether that page shows every speaker in the room.
    whole_room: bool,
    /// When the map was last copied, to confirm it for a moment.
    copied_at: Option<Instant>,
    /// Why the last change in Settings could not be made, if it could not.
    settings_error: Option<String>,
    /// Whether the window has been focused yet; it must not be dismissed for
    /// being inactive before it was ever active.
    activated: bool,
    _subscriptions: Vec<Subscription>,
    _refresh: Task<()>,
    _tick: Task<()>,
}

/// What a slider on a room sets: the whole room's volume, one speaker's, or
/// the place in the track.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SliderKind {
    Room,
    Speaker,
    Progress,
}

impl SliderKind {
    fn max(self) -> f32 {
        match self {
            Self::Room | Self::Speaker => 100.0,
            Self::Progress => PROGRESS_STEPS,
        }
    }
}

struct VolumeSlider {
    state: Entity<SliderState>,
    touched: Option<Instant>,
    _subscription: Subscription,
}

impl PopoverView {
    pub fn new(household: Entity<Household>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter"));
        let playlist_name =
            cx.new(|cx| InputState::new(window, cx).placeholder("Name for the playlist"));
        let subscriptions = vec![
            cx.observe_in(&household, window, |this, _, window, cx| {
                this.sync_sliders(window, cx);
                this.sync_sound(window, cx);
                cx.notify();
            }),
            cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe(&playlist_name, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.save_queue(cx);
                }
            }),
            cx.observe_global::<Appearance>(|_, cx| cx.notify()),
            // A popover closed part-way through choosing a shortcut must
            // not leave the shortcuts switched off.
            cx.on_release(|this, cx| {
                if this.shortcut_choosing.is_some() {
                    Appearance::update(cx, |settings| settings.hotkeys.choosing = false);
                }
            }),
            // A popover goes away when the user clicks elsewhere.
            cx.observe_window_activation(window, |this, window, _| {
                if window.is_window_active() {
                    this.activated = true;
                } else if this.activated {
                    window.remove_window();
                }
            }),
        ];

        // The cached values may be stale after the popover has been closed
        // for a while, so re-read on open and then periodically.
        let refresh = cx.spawn(async move |this, cx| {
            loop {
                let refreshed = this.update(cx, |this, cx| this.send(Command::Refresh, cx));
                if refreshed.is_err() {
                    break;
                }
                cx.background_executor().timer(REFRESH_INTERVAL).await;
            }
        });

        // A playing track moves on by itself; once a second is often enough
        // to show it.
        let tick = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let ticked = this.update_in(cx, |this, window, cx| {
                    let moving = this.household.read(cx).rooms().iter().any(|room| {
                        room.transport == Transport::Playing && room.progress.is_some()
                    });
                    if moving {
                        this.sync_sliders(window, cx);
                        cx.notify();
                    }
                });
                if ticked.is_err() {
                    break;
                }
            }
        });

        let mut this = Self {
            household,
            focus,
            page: Page::Rooms,
            sliders: HashMap::new(),
            speaker_sliders: HashMap::new(),
            progress_sliders: HashMap::new(),
            cursor: None,
            rooms_scroll: gpui_kit::ScrollHandle::new(),
            queue_room: None,
            sound: None,
            browse_path: Vec::new(),
            filter,
            playlist_name,
            queue_saving: false,
            queue_saved: None,
            update_check: UpdateCheck::NotAsked,
            members_open: HashSet::new(),
            expanded: HashSet::new(),
            editing: None,
            scene_choosing: None,
            alarm_draft: None,
            shortcut_choosing: None,
            target: None,
            inspecting: HashSet::new(),
            network_view: NetworkView::Orbit,
            orbit_room: None,
            channel: None,
            selected_node: None,
            whole_room: false,
            copied_at: None,
            settings_error: None,
            activated: window.is_window_active(),
            _subscriptions: subscriptions,
            _refresh: refresh,
            _tick: tick,
        };
        this.sync_sliders(window, cx);
        this
    }

    fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        self.household
            .update(cx, |household, cx| household.send(command, cx));
    }

    fn show(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        // Leaving Settings gives up on a shortcut being chosen.
        if self.shortcut_choosing.is_some() {
            self.choose_shortcut(None, cx);
        }
        // These pages show what the speakers say now, not what they said
        // the last time the page was open.
        match page {
            // Coming back out of the music library, the lists are as they
            // were left.
            Page::Media if self.page == Page::Browse => {}
            Page::Media => self.send(Command::LoadMedia, cx),
            Page::Alarms => {
                self.alarm_draft = None;
                self.send(Command::LoadAlarms, cx);
            }
            // Coming back from a speaker's page, the map is as it was left.
            Page::Network if self.page == Page::Speaker => {}
            Page::Network => {
                self.send(Command::LoadNetwork, cx);
                self.network_view = NetworkView::Orbit;
            }
            Page::Rooms
            | Page::Browse
            | Page::Queue
            | Page::Sound
            | Page::Speaker
            | Page::Settings => {}
        }

        // Grow or shrink by the difference between what the two pages want,
        // leaving the width and anything else about the window as it is.
        let wanted = |page| {
            let rooms = preferred_height(self.household.read(cx), cx);
            match page {
                Page::Rooms => rooms,
                Page::Network | Page::Speaker => rooms.max(NETWORK_HEIGHT),
                Page::Media
                | Page::Browse
                | Page::Queue
                | Page::Sound
                | Page::Alarms
                | Page::Settings => rooms.max(PAGE_HEIGHT),
            }
        };
        let change = wanted(page) - wanted(self.page);
        self.page = page;
        if change != 0.0 {
            let mut bounds = window.bounds().size;
            bounds.height += px(change);
            window.resize(bounds);
        }
        cx.notify();
    }

    /// Steps back out of the page that is showing.
    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Browse {
            self.clear_filter(window, cx);
            // One level up inside the library, until there are none left.
            self.browse_path.pop();
            if !self.browse_path.is_empty() {
                cx.notify();
                return;
            }
        }
        self.show(self.page.parent(), window, cx);
    }

    /// The heading of the page that is showing.
    fn page_title(&self, cx: &Context<Self>) -> String {
        let named = |title: &str, speaker: Option<&SpeakerId>| {
            let household = self.household.read(cx);
            let name = speaker.and_then(|speaker| {
                household
                    .rooms()
                    .iter()
                    .flat_map(|room| &room.members)
                    .find(|member| &member.id == speaker)
                    .map(|member| member.name.clone())
            });
            match name {
                Some(name) => format!("{title} · {name}"),
                None => title.to_owned(),
            }
        };
        match self.page {
            Page::Speaker => self.speaker_page_title(cx),
            Page::Browse => self
                .browse_path
                .last()
                .map_or_else(|| self.page.title().to_owned(), |(_, title)| title.clone()),
            Page::Queue => named("Queue", self.queue_room.as_ref()),
            Page::Sound => named(
                "Sound",
                self.sound.as_ref().map(|controls| &controls.speaker),
            ),
            page => page.title().to_owned(),
        }
    }

    /// Opens or closes a room in the list.
    ///
    /// A room on its own opens from one row to its full controls. A group
    /// opens further, to the speakers in it; closing that returns an idle
    /// group to a row, while a playing one keeps its controls.
    fn toggle_expanded(&mut self, room: &SpeakerId, cx: &mut Context<Self>) {
        let state = self
            .household
            .read(cx)
            .rooms()
            .iter()
            .find(|candidate| &candidate.id == room)
            .map(|room| (room.is_grouped(), room.transport.is_active()));
        let Some((grouped, playing)) = state else {
            return;
        };

        let open = if grouped {
            &mut self.members_open
        } else {
            &mut self.expanded
        };
        if open.remove(room) {
            self.editing.take_if(|editing| editing == room);
            if !playing {
                self.expanded.remove(room);
            }
        } else {
            open.insert(room.clone());
            self.expanded.insert(room.clone());
        }
        cx.notify();
    }

    fn toggle_editing(&mut self, room: &SpeakerId, cx: &mut Context<Self>) {
        if Appearance::layout(cx) != Layout::Classic {
            self.cursor = Some(room.clone());
            self.rooms_scroll.set_offset(Default::default());
        }
        self.editing = (self.editing.as_ref() != Some(room)).then(|| room.clone());
        cx.notify();
    }

    /// Whether a room shows its full controls rather than a single row.
    fn is_full(&self, room: &Room) -> bool {
        room.transport.is_active()
            || self.expanded.contains(&room.id)
            || self.editing.as_ref() == Some(&room.id)
    }

    /// Keeps one slider per room at the room's volume, and one per speaker
    /// in a group at that speaker's own.
    fn sync_sliders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let household = self.household.read(cx);
        let rooms: Vec<(SpeakerId, u8)> = household
            .rooms()
            .iter()
            .map(|room| (room.id.clone(), room.volume))
            .collect();
        let speakers: Vec<(SpeakerId, u8)> = household
            .rooms()
            .iter()
            .filter(|room| room.is_grouped())
            .flat_map(|room| &room.members)
            .map(|member| (member.id.clone(), member.volume))
            .collect();
        let progress: Vec<(SpeakerId, f32)> = household
            .rooms()
            .iter()
            .filter_map(|room| {
                let progress = household
                    .progress(room)
                    .filter(|progress| progress.is_seekable())?;
                let done = progress.elapsed as f32 / progress.duration as f32;
                Some((room.id.clone(), (done * PROGRESS_STEPS).round()))
            })
            .collect();
        let volumes = |levels: Vec<(SpeakerId, u8)>| -> Vec<(SpeakerId, f32)> {
            levels
                .into_iter()
                .map(|(id, volume)| (id, f32::from(volume)))
                .collect()
        };
        let exists = |id: &SpeakerId| rooms.iter().any(|(room, _)| room == id);
        self.cursor.take_if(|id| !exists(id));

        // A room that was regrouped out of existence takes its state with it.
        self.expanded.retain(|id| exists(id));
        self.members_open.retain(|id| exists(id));
        self.editing.take_if(|id| !exists(id));

        self.sync_slider_set(SliderKind::Room, volumes(rooms), window, cx);
        self.sync_slider_set(SliderKind::Speaker, volumes(speakers), window, cx);
        self.sync_slider_set(SliderKind::Progress, progress, window, cx);
    }

    fn slider_set(&mut self, kind: SliderKind) -> &mut HashMap<SpeakerId, VolumeSlider> {
        match kind {
            SliderKind::Room => &mut self.sliders,
            SliderKind::Speaker => &mut self.speaker_sliders,
            SliderKind::Progress => &mut self.progress_sliders,
        }
    }

    fn sync_slider_set(
        &mut self,
        kind: SliderKind,
        wanted: Vec<(SpeakerId, f32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.slider_set(kind)
            .retain(|id, _| wanted.iter().any(|(wanted, _)| wanted == id));

        for (id, volume) in wanted {
            match self.slider_set(kind).get(&id) {
                Some(slider) => {
                    let settling = slider
                        .touched
                        .is_some_and(|touched| touched.elapsed() < SLIDER_SETTLE);
                    let state = slider.state.clone();
                    if !settling && single(state.read(cx).value()) != volume {
                        state.update(cx, |state, cx| state.set_value(volume, window, cx));
                    }
                }
                None => {
                    let state = cx.new(|_| {
                        SliderState::new()
                            .min(0.0)
                            .max(kind.max())
                            .step(1.0)
                            .default_value(volume)
                    });
                    let target = id.clone();
                    let subscription =
                        cx.subscribe(&state, move |this, _, event: &SliderEvent, cx| {
                            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
                            let released = matches!(event, SliderEvent::Release(_));
                            if let Some(slider) = this.slider_set(kind).get_mut(&target) {
                                slider.touched = Some(Instant::now());
                            }
                            let volume = single(*value).round().clamp(0.0, 100.0) as u8;
                            let command = match kind {
                                SliderKind::Room => Command::SetVolume(target.clone(), volume),
                                SliderKind::Speaker => {
                                    Command::SetSpeakerVolume(target.clone(), volume)
                                }
                                // A speaker is only asked to move once the
                                // thumb has been let go of.
                                SliderKind::Progress if !released => return,
                                SliderKind::Progress => {
                                    let duration = this
                                        .household
                                        .read(cx)
                                        .rooms()
                                        .iter()
                                        .find(|room| room.id == target)
                                        .and_then(|room| room.progress)
                                        .map_or(0, |progress| progress.duration);
                                    if duration == 0 {
                                        return;
                                    }
                                    let done = single(*value) / PROGRESS_STEPS;
                                    let seconds = (done * duration as f32).round() as u32;
                                    Command::Seek(target.clone(), seconds.min(duration))
                                }
                            };
                            this.send(command, cx);
                        });
                    self.slider_set(kind).insert(
                        id,
                        VolumeSlider {
                            state,
                            touched: None,
                            _subscription: subscription,
                        },
                    );
                }
            }
        }
    }

    fn render_header(&self, glass: &Glass, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = glass.layout;
        let styled = layout != Layout::Classic;
        let row = h_flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap_3()
            .h(px(if styled { 56. } else { 66. }))
            .pl_4()
            .pr_3();

        if self.page != Page::Rooms {
            return row
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap_2()
                        .ml(px(-4.0))
                        .child(
                            glass::icon_button("back", AppIcon::Back, "Back", 30.0, glass)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.back(window, cx);
                                })),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(if styled { 17. } else { 15. }))
                                .font_semibold()
                                .when(styled, |title| title.font_bold())
                                .text_color(glass.text)
                                .when(layout == Layout::Skin98, |label| {
                                    label.text_color(glass.accent_text).bg(glass.panel).px_2()
                                })
                                .when(layout == Layout::TapeDeck, |label| {
                                    label.font_family(player::mono())
                                })
                                .child(self.page_title(cx)),
                        )
                        .when(styled, |row| row.child(player::trim(glass))),
                )
                .when(self.page == Page::Queue, |row| {
                    row.children(self.render_queue_actions(glass, cx))
                })
                .when(self.page == Page::Network, |row| {
                    row.when(!self.household.read(cx).network().is_empty(), |row| {
                        row.child(self.render_copy_button(glass, cx))
                    })
                    .child(
                        glass::icon_button(
                            "rediscover",
                            AppIcon::Refresh,
                            "Search for speakers again",
                            30.0,
                            glass,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.send(Command::Rediscover, cx);
                            this.show(Page::Rooms, window, cx);
                        })),
                    )
                });
        }

        let household = self.household.read(cx);
        let rooms = household.rooms();
        let playing = rooms
            .iter()
            .filter(|room| room.transport.is_active())
            .count();
        let status = match household.connection() {
            Connection::Searching => "Searching…".to_owned(),
            Connection::Unavailable(_) => "Not connected".to_owned(),
            Connection::Connected => {
                let rooms = match rooms.len() {
                    1 => "1 room".to_owned(),
                    count => format!("{count} rooms"),
                };
                match playing {
                    0 => rooms,
                    count => format!("{rooms} · {count} playing"),
                }
            }
        };

        row.child(
            h_flex()
                .gap_3()
                .when(styled, |row| row.gap_2())
                .items_center()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(32.0))
                        .rounded(px(9.0))
                        .bg(glass.accent)
                        .text_color(glass.on_accent)
                        .when(layout != Layout::Classic, |mark| {
                            mark.bg(transparent_black())
                                .text_color(if layout == Layout::Afterglow {
                                    glass.text
                                } else {
                                    glass.accent
                                })
                                .size(px(24.))
                        })
                        .child(
                            Icon::new(AppIcon::Mark).with_size(px(if layout == Layout::Classic {
                                19.
                            } else {
                                24.
                            })),
                        ),
                )
                .child(
                    v_flex()
                        .child(
                            div()
                                .text_size(px(if styled { 17. } else { 15. }))
                                .font_semibold()
                                .when(styled, |title| title.font_bold())
                                .text_color(glass.text)
                                .child("Sonibar"),
                        )
                        .when(!styled || rooms.is_empty(), |col| {
                            col.child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(glass.text_dim)
                                    .child(status),
                            )
                        }),
                ),
        )
        .when(styled, |row| row.child(player::trim(glass)))
        .child(
            h_flex()
                .gap_0p5()
                .child(
                    glass::icon_button(
                        "rediscover",
                        AppIcon::Refresh,
                        "Search for speakers",
                        30.0,
                        glass,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.send(Command::Rediscover, cx);
                    })),
                )
                .child(
                    glass::icon_button("media", AppIcon::Media, "Media", 30.0, glass).on_click(
                        cx.listener(|this, _, window, cx| this.show(Page::Media, window, cx)),
                    ),
                )
                .child(
                    glass::icon_button("network", AppIcon::Network, "Network", 30.0, glass)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.show(Page::Network, window, cx)),
                        ),
                )
                .child(
                    glass::icon_button("settings", AppIcon::Settings, "Settings", 30.0, glass)
                        .on_click(
                            cx.listener(|this, _, window, cx| {
                                this.show(Page::Settings, window, cx)
                            }),
                        ),
                ),
        )
    }

    fn render_rooms(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let household = self.household.read(cx);
        let rooms = household.rooms().to_vec();
        let speakers = household.speakers();
        let notice = household.notice().map(SharedString::new);
        let connection = household.connection().clone();

        match connection {
            Connection::Searching => message(
                glass,
                Spinner::new().color(glass.text_dim).into_any_element(),
                "Looking for speakers…",
            )
            .into_any_element(),
            Connection::Unavailable(text) => message(
                glass,
                Icon::new(AppIcon::Warning)
                    .with_size(px(22.0))
                    .into_any_element(),
                text,
            )
            .child(
                glass::pill_button("retry", "Try again", glass).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.send(Command::Rediscover, cx);
                    },
                )),
            )
            .into_any_element(),
            Connection::Connected if rooms.is_empty() => message(
                glass,
                Icon::new(AppIcon::Speaker)
                    .with_size(px(22.0))
                    .into_any_element(),
                "No rooms found.",
            )
            .into_any_element(),
            Connection::Connected => {
                let layout = Appearance::layout(cx);
                let cards: Vec<AnyElement> = if layout != Layout::Classic {
                    self.render_player(layout, &rooms, &speakers, glass, cx)
                } else {
                    rooms
                        .iter()
                        .enumerate()
                        .map(|(index, room)| {
                            if self.is_full(room) {
                                self.render_card(index, room, &speakers, glass, cx)
                            } else {
                                self.render_row(index, room, glass, cx)
                            }
                        })
                        .collect()
                };

                let list = v_flex()
                    .id("rooms")
                    .track_scroll(&self.rooms_scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .when(layout == Layout::Classic, |list| list.gap_2().px_3().pb_2())
                    .when_some(notice, |list, notice| {
                        list.child(
                            div()
                                .px_2()
                                .text_size(px(12.0))
                                .text_color(glass.danger)
                                .child(notice),
                        )
                    })
                    .children(cards);

                // The actions stay put along the bottom while the rooms
                // scroll above them.
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .children(self.render_actions(&rooms, glass, cx))
                    .into_any_element()
            }
        }
    }

    /// A compact room row with its own playback, volume and grouping controls.
    fn render_row(
        &self,
        index: usize,
        room: &Room,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = room.id.clone();
        let hover = glass.control;
        let layout = Appearance::layout(cx);
        let playing = room.transport.is_active();

        let row = if layout == Layout::Classic {
            glass::panel(glass).gap_2().h(px(52.)).pl_1().pr_2()
        } else {
            div()
                .h(px(52.))
                .gap_1p5()
                .pl_3()
                .pr_3()
                .border_t_1()
                .border_color(glass.divider)
                .when(layout == Layout::Skin98, |row| row.bg(glass.panel))
                .when(playing, |row| row.bg(glass.accent_wash))
        };
        row.flex()
            .flex_none()
            .items_center()
            .when(self.cursor.as_ref() == Some(&room.id), |row| {
                row.border_color(glass.accent)
            })
            .child(
                // The name doubles as the way to open the room's full controls.
                h_flex()
                    .id(("room", index))
                    .role(Role::Button)
                    .aria_label(format!("Show controls for {}", room.display_name()))
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .h(px(42.0))
                    .px_2()
                    .when(layout != Layout::Classic, |row| row.gap_1().px_1())
                    .rounded(px(10.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, _, _, cx| {
                            if layout == Layout::Classic {
                                this.toggle_expanded(&id, cx);
                            } else {
                                this.select_player_room(&id, cx);
                            }
                        }
                    }))
                    .map(|row| {
                        if layout == Layout::Skin98 {
                            row.child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(glass.accent)
                                    .child(format!("{:02}", index + 1)),
                            )
                        } else {
                            row.child(
                                speaker_icon(&room.members[0].model, 24.0)
                                    .text_color(glass.text_dim),
                            )
                        }
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(13.0))
                                    .font_medium()
                                    .text_color(if layout == Layout::Skin98 {
                                        Glass::display(crate::theme::PHOSPHOR).text
                                    } else {
                                        glass.text
                                    })
                                    .child(room.display_name()),
                            )
                            .when_some(subtitle(room), |name, subtitle| {
                                name.child(
                                    Marquee::new(("subtitle", index), subtitle)
                                        .text_size(px(11.0))
                                        .text_color(glass.text_dim),
                                )
                            }),
                    ),
            )
            .when_some(self.sliders.get(&room.id), |row, slider| {
                row.child(if layout == Layout::Classic {
                    volume_slider(slider, room, glass)
                        .w(px(92.))
                        .flex_none()
                        .into_any_element()
                } else {
                    player::strip(
                        slider,
                        format!("{} volume", room.display_name()),
                        glass,
                        room.muted,
                        false,
                        cx,
                    )
                    .w(px(74.))
                    .flex_none()
                    .into_any_element()
                })
                .when(layout != Layout::Classic, |row| {
                    row.child(
                        div()
                            .w(px(20.))
                            .text_right()
                            .text_size(px(11.))
                            .text_color(glass.text_dim)
                            .child(room.volume.to_string()),
                    )
                })
            })
            .child(
                if playing {
                    glass::filled_icon_button(
                        ("toggle", index),
                        AppIcon::Pause,
                        "Pause",
                        30.0,
                        glass,
                    )
                } else {
                    glass::icon_button(("toggle", index), AppIcon::Play, "Play", 30.0, glass)
                        .bg(glass.control)
                }
                .on_click(cx.listener({
                    let id = id.clone();
                    move |this, _, _, cx| this.send(Command::TogglePlayback(id.clone()), cx)
                })),
            )
            .child(self.render_group_button(index, room, glass, cx))
            .into_any_element()
    }

    /// A playing or opened room: artwork, transport, volume and grouping.
    fn render_card(
        &self,
        index: usize,
        room: &Room,
        speakers: &[Member],
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let playing = room.transport.is_active();
        let editing = self.editing.as_ref() == Some(&room.id);
        let members_open = self.members_open.contains(&room.id);
        let id = room.id.clone();
        let hover = glass.control;

        glass::panel(glass)
            .flex()
            .flex_col()
            .flex_none()
            .gap_2()
            .p_3()
            .when(playing, |card| {
                card.bg(glass.accent_wash)
                    .border_color(glass.accent.opacity(0.35))
            })
            .when(self.cursor.as_ref() == Some(&room.id), |card| {
                card.border_color(glass.accent)
            })
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .child(self.render_artwork(room, glass, cx))
                    .child(
                        v_flex()
                            .id(("room", index))
                            .role(Role::Button)
                            .aria_label(if room.is_grouped() && !members_open {
                                format!("Show the speakers in {}", room.display_name())
                            } else {
                                format!("Show less of {}", room.display_name())
                            })
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .gap(px(1.0))
                            // A playing room on its own always shows its
                            // controls, so a click has nothing to change.
                            .when(!playing || room.is_grouped(), |titles| {
                                titles
                                    .cursor_pointer()
                                    .rounded(px(10.0))
                                    .hover(move |style| style.bg(hover))
                                    .on_click(cx.listener({
                                        let id = id.clone();
                                        move |this, _, _, cx| this.toggle_expanded(&id, cx)
                                    }))
                            })
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .font_semibold()
                                    .text_color(glass.text)
                                    .child(
                                        h_flex()
                                            .gap_1()
                                            .items_center()
                                            .when(playing, |line| {
                                                line.child(player::levels(index, glass.accent_text))
                                            })
                                            .child(div().truncate().child(room.display_name())),
                                    ),
                            )
                            .child(
                                // Scrolls when the track and group names
                                // together are too long to show at once.
                                Marquee::new(
                                    ("subtitle", index),
                                    subtitle(room).unwrap_or_else(|| "Nothing playing".to_owned()),
                                )
                                .text_size(px(12.0))
                                .text_color(glass.text_dim),
                            ),
                    )
                    .child(self.render_transport(index, room, glass, cx)),
            )
            .children(self.render_progress(index, room, glass, cx))
            .child(self.volume_controls(index, room, glass, cx))
            .when(members_open && room.is_grouped(), |card| {
                card.child(self.render_group_members(room, glass, cx))
            })
            .when(editing, |card| {
                card.child(self.render_group_editor(index, room, speakers, glass, cx))
            })
            .into_any_element()
    }

    fn volume_controls(
        &self,
        index: usize,
        room: &Room,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let id = room.id.clone();
        let layout = Appearance::layout(cx);
        h_flex()
            .items_center()
            .gap_1()
            .child(
                glass::icon_button(
                    ("mute", index),
                    if room.muted {
                        AppIcon::VolumeMuted
                    } else {
                        AppIcon::Volume
                    },
                    if room.muted { "Unmute" } else { "Mute" },
                    28.0,
                    glass,
                )
                .when(room.muted, |button| button.text_color(glass.text_faint))
                .on_click(cx.listener({
                    let id = id.clone();
                    let muted = !room.muted;
                    move |this, _, _, cx| {
                        this.send(Command::SetMuted(id.clone(), muted), cx);
                    }
                })),
            )
            .map(|row| {
                if layout == Layout::TapeDeck {
                    row.child(
                        h_flex()
                            .flex_1()
                            .justify_center()
                            .child(self.render_transport(index, room, glass, cx)),
                    )
                } else {
                    row.when_some(self.sliders.get(&room.id), |row, slider| {
                        if layout == Layout::Classic {
                            row.child(volume_slider(slider, room, glass).flex_1())
                        } else {
                            row.child(
                                player::strip(
                                    slider,
                                    format!("{} volume", room.display_name()),
                                    glass,
                                    room.muted,
                                    false,
                                    cx,
                                )
                                .flex_1(),
                            )
                        }
                    })
                    .child(
                        div()
                            .w(px(20.0))
                            .flex_none()
                            .text_size(px(11.0))
                            .text_right()
                            .text_color(glass.text_dim)
                            .child(room.volume.to_string()),
                    )
                }
            })
            .child(
                glass::icon_button(("queue", index), AppIcon::Queue, "Queue", 28.0, glass)
                    .text_color(glass.text_dim)
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, _, window, cx| this.open_queue(&id, window, cx)
                    })),
            )
            .child(
                glass::icon_button(("sound", index), AppIcon::Sound, "Sound", 28.0, glass)
                    .text_color(glass.text_dim)
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, _, window, cx| this.open_sound(&id, window, cx)
                    })),
            )
            .child(self.render_group_button(index, room, glass, cx))
    }

    /// The speakers in a group, each with a volume of its own.
    ///
    /// The slider above sets the whole group's volume and moves these with
    /// it; these set one speaker's without touching the others.
    fn render_group_members(
        &self,
        room: &Room,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let rows: Vec<AnyElement> = room
            .members
            .iter()
            .map(|member| {
                let id = member.id.clone();
                let coordinator = member.id == room.id;

                h_flex()
                    .items_center()
                    .gap_1p5()
                    .h(px(34.0))
                    .child(speaker_icon(&member.model, 20.0).text_color(glass.text_dim))
                    .child(
                        div()
                            .w(px(78.0))
                            .flex_none()
                            .truncate()
                            .text_size(px(12.0))
                            .text_color(glass.text)
                            .child(member.name.clone()),
                    )
                    .child(
                        glass::icon_button(
                            SharedString::from(format!("speaker-mute-{}", member.id)),
                            if member.muted {
                                AppIcon::VolumeMuted
                            } else {
                                AppIcon::Volume
                            },
                            if member.muted {
                                format!("Unmute {}", member.name)
                            } else {
                                format!("Mute {}", member.name)
                            },
                            24.0,
                            glass,
                        )
                        .when(member.muted, |button| button.text_color(glass.text_faint))
                        .on_click(cx.listener({
                            let id = id.clone();
                            let muted = !member.muted;
                            move |this, _, _, cx| {
                                this.send(Command::SetSpeakerMuted(id.clone(), muted), cx);
                            }
                        })),
                    )
                    .when_some(self.speaker_sliders.get(&member.id), |row, slider| {
                        row.child(
                            Slider::new(&slider.state)
                                .accessibility_label(format!("{} volume", member.name))
                                .bg(if member.muted || room.muted {
                                    glass.text_faint
                                } else {
                                    glass.accent
                                })
                                .text_color(rgb(0xFFFFFF))
                                .flex_1(),
                        )
                    })
                    .child(
                        div()
                            .w(px(20.0))
                            .flex_none()
                            .text_size(px(11.0))
                            .text_right()
                            .text_color(glass.text_dim)
                            .child(member.volume.to_string()),
                    )
                    .child(
                        // The room the group is built around cannot leave it;
                        // the space is kept so the sliders line up.
                        div().flex_none().size(px(24.0)).when(!coordinator, |slot| {
                            slot.child(
                                glass::icon_button(
                                    SharedString::from(format!("speaker-leave-{}", member.id)),
                                    AppIcon::Unlink,
                                    format!("Remove {} from the group", member.name),
                                    24.0,
                                    glass,
                                )
                                .text_color(glass.text_dim)
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.send(Command::Leave(id.clone()), cx);
                                    },
                                )),
                            )
                        }),
                    )
                    .into_any_element()
            })
            .collect();

        v_flex()
            .pt_1()
            .border_t_1()
            .border_color(glass.divider)
            .child(
                div()
                    .pt_1()
                    .text_size(px(11.0))
                    .text_color(glass.text_faint)
                    .child(format!("{} speakers in this group", room.members.len())),
            )
            .children(rows)
    }

    fn render_group_button(
        &self,
        index: usize,
        room: &Room,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let editing = self.editing.as_ref() == Some(&room.id);
        let id = room.id.clone();

        let button = if editing || room.is_grouped() {
            glass::filled_icon_button(("group", index), AppIcon::Link, "Group rooms", 28.0, glass)
        } else {
            glass::icon_button(("group", index), AppIcon::Link, "Group rooms", 28.0, glass)
                .text_color(glass.text_dim)
        };
        button.on_click(cx.listener(move |this, _, _, cx| this.toggle_editing(&id, cx)))
    }

    /// What stands for the room's audio: the track's artwork, a record for
    /// line-in (turning while it plays), a television for its sound (its
    /// screen alive with static while it plays), a note for other audio, or
    /// for a room that is not playing, the speaker itself.
    fn render_artwork(&self, room: &Room, glass: &Glass, cx: &App) -> AnyElement {
        const SIZE: f32 = 44.0;
        const RADIUS: f32 = 10.0;
        let playing = room.transport.is_active();

        if let Some(image) = self.household.read(cx).artwork(room) {
            return img(image)
                .flex_none()
                .size(px(SIZE))
                .rounded(px(RADIUS))
                .object_fit(ObjectFit::Cover)
                .into_any_element();
        }

        let tile = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(SIZE));

        if room
            .now_playing
            .as_ref()
            .is_some_and(|now| now.is_line_in())
        {
            return record(SIZE + 4.0, playing, glass).into_any_element();
        }

        if room
            .now_playing
            .as_ref()
            .is_some_and(|now| now.source == Source::Tv)
        {
            return television(SIZE + 4.0, playing, glass).into_any_element();
        }

        if playing {
            tile.rounded(px(RADIUS))
                .bg(glass.accent.opacity(0.18))
                .text_color(glass.accent_text)
                .child(Icon::new(AppIcon::Music).with_size(px(20.0)))
                .into_any_element()
        } else {
            tile.child(speaker_icon(&room.members[0].model, 34.0).text_color(glass.text_dim))
                .into_any_element()
        }
    }

    fn render_transport(
        &self,
        index: usize,
        room: &Room,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let playing = room.transport.is_active();
        let id = room.id.clone();

        let layout = Appearance::layout(cx);
        let key = |button, primary| player::transport_key(button, primary, layout, glass);
        h_flex()
            .flex_none()
            .items_center()
            .gap_0p5()
            .child(
                glass::icon_button(
                    ("previous", index),
                    AppIcon::Previous,
                    "Previous",
                    28.0,
                    glass,
                )
                .map(|button| key(button, false))
                .on_click(cx.listener({
                    let id = id.clone();
                    move |this, _, _, cx| this.send(Command::Previous(id.clone()), cx)
                })),
            )
            .child(
                if playing || layout != Layout::Classic {
                    glass::filled_icon_button(
                        ("toggle", index),
                        if playing {
                            AppIcon::Pause
                        } else {
                            AppIcon::Play
                        },
                        if playing { "Pause" } else { "Play" },
                        36.0,
                        glass,
                    )
                } else {
                    glass::icon_button(("toggle", index), AppIcon::Play, "Play", 36.0, glass)
                        .bg(glass.control)
                }
                .map(|button| key(button, true))
                .on_click(cx.listener({
                    let id = id.clone();
                    move |this, _, _, cx| {
                        // Pausing would otherwise shrink the card to a row
                        // under the pointer; keep it open so play is right
                        // where pause was.
                        if layout == Layout::Classic {
                            this.expanded.insert(id.clone());
                        } else {
                            this.cursor = Some(id.clone());
                        }
                        this.send(Command::TogglePlayback(id.clone()), cx);
                    }
                }))
                .map(|button| {
                    if playing && layout == Layout::Afterglow {
                        afterglow::pulse(button, glass.accent)
                    } else {
                        button.into_any_element()
                    }
                }),
            )
            .child(
                glass::icon_button(("next", index), AppIcon::Next, "Next", 28.0, glass)
                    .map(|button| key(button, false))
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, _, _, cx| this.send(Command::Next(id.clone()), cx)
                    })),
            )
    }

    /// The list of every other speaker, ticked if it plays with this room.
    fn render_group_editor(
        &self,
        index: usize,
        room: &Room,
        speakers: &[Member],
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let household = self.household.read(cx);
        let rows: Vec<AnyElement> = speakers
            .iter()
            // The room cannot be grouped with, or removed from, itself.
            .filter(|speaker| speaker.id != room.id)
            .map(|speaker| {
                let member = room.contains(&speaker.id);
                let busy = household.is_regrouping(&speaker.id);
                let command = if member {
                    Command::Leave(speaker.id.clone())
                } else {
                    Command::Join {
                        speaker: speaker.id.clone(),
                        room: room.id.clone(),
                    }
                };
                let (hover, active) = (glass.control, glass.control_hover);

                h_flex()
                    .id(SharedString::from(format!("member-{index}-{}", speaker.id)))
                    .role(Role::CheckBox)
                    .aria_label(speaker.name.clone())
                    .test_support()
                    .items_center()
                    .gap_3()
                    .h(px(32.0))
                    .px_2()
                    .rounded(px(9.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .active(move |style| style.bg(active))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(command.clone(), cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(18.0))
                            .rounded_full()
                            .map(|tick| {
                                if busy {
                                    tick.child(Spinner::new().color(glass.text_dim).xsmall())
                                } else if member {
                                    tick.bg(glass.accent)
                                        .text_color(glass.on_accent)
                                        .child(Icon::new(AppIcon::Check).with_size(px(11.0)))
                                } else {
                                    tick.border_1().border_color(glass.text_faint)
                                }
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.0))
                            .text_color(if member { glass.text } else { glass.text_dim })
                            .child(speaker.name.clone()),
                    )
                    .into_any_element()
            })
            .collect();

        v_flex()
            .gap_0p5()
            .pt_2()
            .border_t_1()
            .border_color(glass.divider)
            .child(
                div()
                    .px_2()
                    .pb_1()
                    .text_size(px(11.0))
                    .text_color(glass.text_faint)
                    .child(format!("Play {} together with", room.members[0].name)),
            )
            .map(|editor| {
                if rows.is_empty() {
                    editor.child(
                        div()
                            .px_2()
                            .pb_1()
                            .text_size(px(12.0))
                            .text_color(glass.text_dim)
                            .child("There are no other rooms to group with."),
                    )
                } else {
                    editor.children(rows)
                }
            })
            .when(room.is_grouped(), |editor| {
                let scene = Scene::of(room);
                // What a scene plays is set afterwards, in Settings.
                let saved = Appearance::settings(cx)
                    .scenes
                    .iter()
                    .any(|saved| saved.name == scene.name && saved.rooms == scene.rooms);
                editor.child(
                    h_flex().px_2().pt_1().child(
                        glass::pill_button(
                            ("save-scene", index),
                            if saved {
                                "Saved as a scene"
                            } else {
                                "Save as a scene"
                            },
                            glass,
                        )
                        .h(px(26.0))
                        .px_3()
                        .text_size(px(12.0))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            let scene = scene.clone();
                            Appearance::update(cx, |settings| settings.save_scene(scene));
                        })),
                    ),
                )
            })
    }

    fn render_settings(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let settings = Appearance::settings(cx);
        let system_dark = system_is_dark(cx);
        let tile_width = (WIDTH - 2.0 * 12.0 - 8.0) / 2.0 - 1.0;

        let themes: Vec<AnyElement> = THEMES
            .into_iter()
            .map(|theme| {
                theme_tile(
                    theme,
                    theme == settings.theme,
                    system_dark,
                    tile_width,
                    glass,
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    Appearance::update(cx, |settings| settings.theme = theme);
                }))
                .into_any_element()
            })
            .collect();

        let preferences = self.render_preferences(&settings, glass, cx);

        v_flex()
            .id("settings-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2()
            .px_3()
            .pb_3()
            .children(preferences.household)
            .child(glass::section_label(glass, "App style").pt_2())
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .children(Layout::ALL.map(|layout| {
                        player::layout_tile(layout, settings.layout == layout, glass, cx).on_click(
                            cx.listener(move |this, _, window, cx| {
                                let height = |cx: &App| {
                                    preferred_height(this.household.read(cx), cx).max(PAGE_HEIGHT)
                                };
                                let old = height(cx);
                                Appearance::update(cx, |settings| settings.layout = layout);
                                let change = height(cx) - old;
                                if change != 0.0 {
                                    let mut size = window.bounds().size;
                                    size.height += px(change);
                                    window.resize(size);
                                }
                                this.editing = None;
                                this.rooms_scroll.set_offset(Default::default());
                            }),
                        )
                    })),
            )
            .child(glass::section_label(glass, "Theme").pt_2())
            .child(h_flex().flex_wrap().gap_2().children(themes))
            .child(glass::section_label(glass, "Appearance").pt_2())
            .child(
                glass::panel(glass)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(glass.text)
                                    .child("Background"),
                            )
                            .child(div().text_size(px(11.0)).text_color(glass.text_dim).child(
                                match settings.backdrop {
                                    Backdrop::Clear => "The desktop shows through.",
                                    Backdrop::Frosted => "A hint of the desktop.",
                                    Backdrop::Solid => "Nothing shows through.",
                                },
                            )),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .p(px(3.0))
                            .rounded(glass.radius(11.0))
                            .bg(glass.control)
                            .children(Backdrop::ALL.map(|backdrop| {
                                glass::segment(
                                    SharedString::from(format!("backdrop-{}", backdrop.slug())),
                                    backdrop.name(),
                                    backdrop == settings.backdrop,
                                    glass,
                                )
                                .on_click(cx.listener(
                                    move |_, _, window, cx| {
                                        Appearance::update(cx, |settings| {
                                            settings.backdrop = backdrop;
                                        });
                                        window.set_background_appearance(window_background(cx));
                                    },
                                ))
                            })),
                    ),
            )
            .children(preferences.behaviour)
            .into_any_element()
    }
}

impl Render for PopoverView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let glass = Glass::of(cx);
        let household = self.household.read(cx);
        let player_header = self.page == Page::Rooms
            && glass.layout != Layout::Classic
            && matches!(household.connection(), Connection::Connected)
            && !household.rooms().is_empty();

        v_flex()
            .size_full()
            .relative()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                // Keys pressed for a shortcut being chosen are not commands.
                if this.shortcut_key(event, cx) {
                    return;
                }
                if event.keystroke.key != "escape" {
                    this.handle_key(event, cx);
                    return;
                }
                // Escape steps back out: from settings to rooms, then away.
                match this.page {
                    Page::Rooms => window.remove_window(),
                    _ => this.back(window, cx),
                }
            }))
            .overflow_hidden()
            .rounded(px(CORNER_RADIUS))
            .border_1()
            .border_color(glass.edge)
            .bg(glass.tint)
            .text_color(glass.text)
            // Light catching the top of the glass.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(96.0))
                    // Clipping does not follow the popover's rounded corners.
                    .rounded_t(px(CORNER_RADIUS))
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(glass.sheen, 0.0),
                        linear_color_stop(glass.sheen.opacity(0.0), 1.0),
                    )),
            )
            .when(glass.layout == Layout::Skin98, |root| {
                root.font_family(player::mono())
            })
            .when(!player_header, |root| {
                root.child(self.masthead(&glass, None, cx))
            })
            // The rooms list shows a failure among its rooms; elsewhere it
            // goes under the heading, so that it is seen where it happened.
            .children(
                self.household
                    .read(cx)
                    .notice()
                    .filter(|_| self.page != Page::Rooms)
                    .map(|notice| {
                        div()
                            .id("notice")
                            .test_support()
                            .flex_none()
                            .px_4()
                            .pb_2()
                            .text_size(px(12.0))
                            .text_color(glass.danger)
                            .child(SharedString::new(notice))
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .child(match self.page {
                        Page::Rooms => self.render_rooms(&glass, cx),
                        Page::Media => self.render_media(&glass, cx),
                        Page::Browse => self.render_browse(&glass, cx),
                        Page::Queue => self.render_queue(&glass, cx),
                        Page::Sound => self.render_sound(&glass, cx),
                        Page::Alarms => self.render_alarms(&glass, cx),
                        Page::Network => self.render_network(&glass, cx),
                        Page::Speaker => self.render_speaker(&glass, cx),
                        Page::Settings => self.render_settings(&glass, cx),
                    })
                    .with_animation(
                        ("page-enter", self.page as usize),
                        Animation::new(Duration::from_millis(180)),
                        |page, t| page.opacity(1. - 0.32 * (1. - t).powi(3)),
                    ),
            )
    }
}

/// in the accent colour that turns while the record plays.
fn record(size: f32, spinning: bool, glass: &Glass) -> impl IntoElement {
    let groove = |inset: f32| {
        div()
            .absolute()
            .inset(px(inset))
            .rounded_full()
            .border_1()
            .border_color(white().opacity(0.07))
    };
    let label = Icon::new(AppIcon::RecordLabel)
        .with_size(px(size))
        .text_color(glass.accent);

    // Every layer is laid over the same square, so they share one centre.
    // The disc's border is drawn on a layer of its own: on the container it
    // would push the layers inside it off-centre by its width.
    let layer = || div().absolute().inset_0();

    div()
        .relative()
        .flex_none()
        .size(px(size))
        .child(
            layer()
                .rounded_full()
                .bg(rgb(0x121214))
                .border_1()
                .border_color(white().opacity(0.14))
                .shadow(glass::lift(glass.shadow, px(6.0))),
        )
        .child(groove(size * 0.08))
        .child(groove(size * 0.15))
        .child(groove(size * 0.22))
        // Light falls on a record from one side however it turns.
        .child(
            layer().child(
                Icon::new(AppIcon::RecordSheen)
                    .with_size(px(size))
                    .text_color(white().opacity(0.1)),
            ),
        )
        .child(layer().map(|layer| {
            if spinning {
                layer.child(label.with_animation(
                    "record-label",
                    Animation::new(RECORD_REVOLUTION).repeat(),
                    |label, turn| label.transform(Transformation::rotate(percentage(turn))),
                ))
            } else {
                layer.child(label)
            }
        }))
}

/// How many times a second a television's static changes.
const STATIC_FRAMES_PER_SECOND: f32 = 14.0;

/// How bright one speck of static is, from 0 to 1, at a place on the screen
/// in one frame. The same place and frame always give the same answer, so a
/// screen that is not playing holds still.
fn static_speck(column: u32, row: u32, frame: u32) -> f32 {
    let mut mixed = column
        .wrapping_mul(374_761_393)
        .wrapping_add(row.wrapping_mul(668_265_263))
        .wrapping_add(frame.wrapping_mul(2_246_822_519));
    mixed = (mixed ^ (mixed >> 13)).wrapping_mul(1_274_126_177);
    ((mixed ^ (mixed >> 16)) & 0xFF) as f32 / 255.0
}

/// A television set: a dark cabinet on a stand in the accent colour, with a
/// screen of static that dances while the room is playing its sound and
/// holds still, dimmed, while it is not.
fn television(size: f32, playing: bool, glass: &Glass) -> impl IntoElement {
    const COLUMNS: u32 = 18;
    const ROWS: u32 = 12;
    // Everything is set out on a 48-point square and scaled from there.
    let unit = size / 48.0;
    let speck = 2.0 * unit;
    let (screen_width, screen_height) = (COLUMNS as f32 * speck, ROWS as f32 * speck);
    let brightness = if playing { 0.85 } else { 0.4 };

    let picture = move |frame: u32| {
        (0..ROWS).map(move |row| {
            h_flex()
                .flex_none()
                .children((0..COLUMNS).map(move |column| {
                    let level = static_speck(column, row, frame);
                    div()
                        .flex_none()
                        .size(px(speck))
                        .bg(white().opacity(level * level * brightness))
                }))
        })
    };
    let screen = v_flex()
        .flex_none()
        .w(px(screen_width))
        .h(px(screen_height))
        .overflow_hidden()
        .bg(rgb(0x1B1C22));
    let screen = if playing {
        screen
            .with_animation(
                "television-static",
                Animation::new(Duration::from_secs(1)).repeat(),
                move |screen, second| {
                    screen.children(picture((second * STATIC_FRAMES_PER_SECOND) as u32))
                },
            )
            .into_any_element()
    } else {
        screen.children(picture(0)).into_any_element()
    };

    v_flex()
        .flex_none()
        .size(px(size))
        .items_center()
        .justify_center()
        .gap(px(1.5 * unit))
        .child(
            // The cabinet, a little larger than the screen all round.
            div()
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(screen_width + 8.0 * unit))
                .h(px(screen_height + 8.0 * unit))
                .rounded(px(7.0 * unit))
                .bg(rgb(0x121214))
                .border_1()
                .border_color(white().opacity(0.14))
                .shadow(glass::lift(glass.shadow, px(6.0)))
                .child(screen)
                // Light falling across the glass, as on the record.
                .child(div().absolute().inset(px(4.0 * unit)).bg(linear_gradient(
                    135.0,
                    linear_color_stop(white().opacity(0.14), 0.0),
                    linear_color_stop(white().opacity(0.0), 0.55),
                ))),
        )
        .child(
            div()
                .flex_none()
                .w(px(16.0 * unit))
                .h(px(3.0 * unit))
                .rounded_full()
                .bg(glass.accent),
        )
}

/// The drawing of a speaker model, or a generic speaker for models there is
/// no drawing of.
fn speaker_icon(model: &str, size: f32) -> Icon {
    match SpeakerIcon::for_model(model) {
        Some(icon) => Icon::new(icon),
        None => Icon::new(AppIcon::Speaker),
    }
    .with_size(px(size))
    .flex_none()
}

/// What a room is playing and who with, if either is worth saying.
fn subtitle(room: &Room) -> Option<String> {
    let playing = room
        .now_playing
        .as_ref()
        .map(|playing| match &playing.subtitle {
            Some(artist) => format!("{} · {artist}", playing.title),
            None => playing.title.clone(),
        });
    let grouped = room.grouped_with().map(|others| format!("with {others}"));

    match (playing, grouped) {
        (Some(playing), Some(grouped)) => Some(format!("{playing} · {grouped}")),
        (playing, grouped) => playing.or(grouped),
    }
}

fn volume_slider(slider: &VolumeSlider, room: &Room, glass: &Glass) -> Slider {
    Slider::new(&slider.state)
        .accessibility_label(format!("{} volume", room.display_name()))
        .bg(if room.muted {
            glass.text_faint
        } else {
            glass.accent
        })
        .text_color(rgb(0xFFFFFF))
}

/// One choice in the theme picker: a swatch of the theme and its name.
fn theme_tile(
    theme: ThemeId,
    selected: bool,
    system_dark: bool,
    width: f32,
    glass: &Glass,
) -> glass::Button {
    let palette = theme.palette(system_dark);
    let hover = glass.control;

    h_flex()
        .id(SharedString::from(format!("theme-{}", theme.slug())))
        .role(Role::RadioButton)
        .aria_label(theme.name())
        .test_support()
        .flex_none()
        .items_center()
        .gap_2()
        .w(px(width))
        .h(px(42.0))
        .px_2()
        .rounded(glass.radius(12.0))
        .border_1()
        .border_color(if selected {
            glass.accent
        } else {
            glass.panel_edge
        })
        .bg(glass.panel)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(
            // The theme in miniature: its background, a card, and its accent.
            h_flex()
                .flex_none()
                .items_center()
                .justify_center()
                .gap(px(3.0))
                .size(px(26.0))
                .rounded(px(7.0))
                .border_1()
                .border_color(glass.panel_edge)
                .bg(rgb(palette.background))
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(10.0))
                        .rounded(px(2.0))
                        .bg(rgb(palette.text)),
                )
                .child(div().size(px(8.0)).rounded_full().bg(rgb(palette.accent))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(12.0))
                .text_color(glass.text)
                .child(theme.name()),
        )
        .when(selected, |tile| {
            tile.child(
                Icon::new(AppIcon::Check)
                    .with_size(px(12.0))
                    .text_color(glass.accent_text),
            )
        })
}

/// A centred icon and line of text, for when there are no rooms to show.
fn message(glass: &Glass, icon: AnyElement, text: impl Into<SharedString>) -> gpui_kit::Div {
    v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_3()
        .p_6()
        .child(glass::badge(glass, icon))
        .child(
            div()
                .text_size(px(13.0))
                .text_center()
                .text_color(glass.text_dim)
                .child(text.into()),
        )
}

fn single(value: SliderValue) -> f32 {
    match value {
        SliderValue::Single(value) => value,
        SliderValue::Range(_, end) => end,
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AnyWindowHandle, App, AppContext as _, Entity, TestAppContext, WindowBounds, WindowOptions,
        point, px, size,
    };

    use super::PopoverView;
    use crate::household::{Device, Household};
    use crate::media::{Library, MediaItem};
    use crate::model::{
        Connection, Member, NowPlaying, PlayMode, Progress, Repeat, Room, Scene, Source, SpeakerId,
        Transport,
    };
    use crate::network::{NetworkNode, Role};
    use crate::settings::{Appearance, Backdrop, Layout, Settings};
    use crate::sonos::{Command, CommandLog};
    use crate::theme::ThemeId;

    fn room(id: &str, name: &str, transport: Transport) -> Room {
        Room {
            id: SpeakerId(id.to_owned()),
            members: vec![Member::new(id, name)],
            transport,
            now_playing: Some(NowPlaying {
                title: "Song".to_owned(),
                subtitle: Some("Artist".to_owned()),
                source: Source::Track,
            }),
            art_url: None,
            volume: 30,
            muted: false,
            mode: PlayMode::default(),
            progress: None,
        }
    }

    fn options() -> WindowOptions {
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(gpui_kit::Bounds::new(
                point(px(0.0), px(0.0)),
                // Tall enough that nothing a test clicks is scrolled out of
                // sight on the longest page.
                size(px(super::WIDTH), px(1600.0)),
            ))),
            focus: false,
            show: false,
            ..Default::default()
        }
    }

    fn open(
        cx: &mut App,
        connection: Connection,
        rooms: Vec<Room>,
    ) -> (AnyWindowHandle, Entity<Household>, CommandLog) {
        let (household, log) = Household::fixture(connection, rooms, cx);
        let (window, _) = super::open_window(options(), cx, {
            let household = household.clone();
            |window, cx| cx.new(|cx| PopoverView::new(household, window, cx))
        })
        .expect("a test window");
        (window, household, log)
    }

    /// Opens the popover and lets its on-open refresh run, so the log only
    /// holds what the test itself causes.
    fn open_settled(
        cx: &mut TestAppContext,
        connection: Connection,
        rooms: Vec<Room>,
    ) -> (AnyWindowHandle, Entity<Household>, CommandLog) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            // No path: tests must not read or write the user's settings.
            Appearance::install(Settings::default(), None, cx);
        });
        let opened = cx.update(|cx| open(cx, connection, rooms));
        cx.run_until_parked();
        assert_eq!(opened.2.take(), [Command::Refresh]);
        opened
    }

    #[gpui_kit::test]
    fn transport_buttons_address_their_own_room(cx: &mut TestAppContext) {
        let rooms = vec![
            room("RINCON_A", "Bedroom", Transport::Paused),
            room("RINCON_B", "Kitchen", Transport::Playing),
        ];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click(("toggle", 1usize), cx);
            // An idle room is a single row until it is opened.
            assert!(window.try_find(("next", 0usize)).is_none());
            window.click(("room", 0usize), cx);
            window.click(("next", 0usize), cx);
            window.click(("previous", 1usize), cx);
        })
        .expect("the window is open");

        assert_eq!(
            log.take(),
            [
                Command::TogglePlayback(SpeakerId("RINCON_B".into())),
                Command::Next(SpeakerId("RINCON_A".into())),
                Command::Previous(SpeakerId("RINCON_B".into())),
            ]
        );
        // The pause shows immediately, before any speaker has confirmed it.
        let transports: Vec<Transport> = cx.read(|cx| {
            household
                .read(cx)
                .rooms()
                .iter()
                .map(|room| room.transport)
                .collect()
        });
        assert_eq!(transports, [Transport::Paused, Transport::Paused]);
    }

    #[gpui_kit::test]
    fn mute_button_toggles_from_the_current_state(cx: &mut TestAppContext) {
        let rooms = vec![room("RINCON_A", "Bedroom", Transport::Playing)];
        let (window, _, log) = open_settled(cx, Connection::Connected, rooms);

        for expected in [true, false] {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.click(("mute", 0usize), cx);
            })
            .expect("the window is open");
            assert_eq!(
                log.take(),
                [Command::SetMuted(SpeakerId("RINCON_A".into()), expected)]
            );
        }
    }

    #[gpui_kit::test]
    fn group_editor_joins_and_removes_speakers(cx: &mut TestAppContext) {
        let mut kitchen = room("RINCON_B", "Kitchen", Transport::Playing);
        kitchen.members.push(Member::new("RINCON_C", "Office"));
        let rooms = vec![room("RINCON_A", "Bedroom", Transport::Paused), kitchen];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            // The editor is closed until asked for.
            assert!(window.try_find("member-1-RINCON_A").is_none());

            window.click(("group", 1usize), cx);
            // A room is never offered itself.
            assert!(window.try_find("member-1-RINCON_B").is_none());
            // Bedroom is elsewhere, so ticking it brings it in.
            window.click("member-1-RINCON_A", cx);
            // Office already plays with Kitchen, so ticking it takes it out.
            window.click("member-1-RINCON_C", cx);
        })
        .expect("the window is open");

        assert_eq!(
            log.take(),
            [
                Command::Join {
                    speaker: SpeakerId("RINCON_A".into()),
                    room: SpeakerId("RINCON_B".into()),
                },
                Command::Leave(SpeakerId("RINCON_C".into())),
            ]
        );
        // Both are shown as busy until the speakers report the new grouping.
        cx.read(|cx| {
            let household = household.read(cx);
            assert!(household.is_regrouping(&SpeakerId("RINCON_A".into())));
            assert!(household.is_regrouping(&SpeakerId("RINCON_C".into())));
        });

        cx.update_window(window, |_, window, cx| {
            window.click(("group", 1usize), cx);
            assert!(window.try_find("member-1-RINCON_A").is_none());
        })
        .expect("the window is open");
    }

    #[gpui_kit::test]
    fn refresh_on_the_main_page_searches_for_speakers(cx: &mut TestAppContext) {
        let rooms = vec![room("RINCON_A", "Bedroom", Transport::Stopped)];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("rediscover", cx);
        })
        .expect("the window is open");

        assert_eq!(log.take(), [Command::Rediscover]);
        let connection = cx.read(|cx| household.read(cx).connection().clone());
        assert_eq!(connection, Connection::Searching);
    }

    #[gpui_kit::test]
    fn idle_rooms_start_playback_from_their_row(cx: &mut TestAppContext) {
        let rooms = vec![room("RINCON_A", "Bedroom", Transport::Stopped)];
        let (window, _, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("mute", 0usize)).is_none());
            window.click(("toggle", 0usize), cx);
        })
        .expect("the window is open");

        assert_eq!(
            log.take(),
            [Command::TogglePlayback(SpeakerId("RINCON_A".into()))]
        );
    }

    #[gpui_kit::test]
    fn player_layouts_target_the_selected_room(cx: &mut TestAppContext) {
        let mut group = room("A", "Kitchen", Transport::Playing);
        group.members.push(Member::new("C", "Hall"));
        let rooms = vec![group, room("B", "Office", Transport::Paused)];
        let (window, _, log) = open_settled(cx, Connection::Connected, rooms);
        for layout in Layout::ALL
            .into_iter()
            .filter(|layout| *layout != Layout::Classic)
        {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.click("settings", cx);
                window.click(format!("layout-{}", layout.slug()), cx);
                window.click("back", cx);
                assert_eq!(Appearance::layout(cx), layout);
                assert!(log.take().is_empty());
                window.click(("room", 1usize), cx);
                window.click(("next", 1usize), cx);
                window.click(("mute", 1usize), cx);
                window.click(("group", 0usize), cx);
                assert!(window.try_find("member-0-B").is_some());
                window.click(("group", 0usize), cx);
                window.click(("room", 0usize), cx);
                assert!(window.try_find("speaker-mute-C").is_some());
                window.click(("room", 0usize), cx);
                window.press("n", cx);
            })
            .expect("the window is open");
            let commands = log.take();
            assert_eq!(commands[0], Command::Next(id("B")));
            assert!(matches!(&commands[1],Command::SetMuted(target,_) if *target==id("B")));
            assert_eq!(commands[2..], [Command::Next(id("A"))]);
        }
    }

    #[gpui_kit::test]
    fn tape_deck_dial_changes_volume_by_drag_distance_and_respects_limits(cx: &mut TestAppContext) {
        let (window, _, log) = open_settled(
            cx,
            Connection::Connected,
            vec![room("A", "Kitchen", Transport::Playing)],
        );
        cx.update_window(window, |_, window, cx| {
            Appearance::update(cx, |settings| {
                settings.layout = Layout::TapeDeck;
                settings.set_volume_limit(&id("A"), 35);
            });
            window.render_frame(cx);
            window.click("volume-dial", cx);
            assert!(log.take().is_empty());
            let start = window.find("volume-dial").bounds().center();
            window.drag(start, start - point(px(0.), px(48.)), cx);
        })
        .expect("the window is open");
        let commands = log.take();
        assert_eq!(commands.last(), Some(&Command::SetVolume(id("A"), 35)));
        assert!(
            commands
                .iter()
                .all(|cmd| matches!(cmd, Command::SetVolume(_, 30..=35)))
        );
    }

    #[gpui_kit::test]
    fn idle_player_opens_media_for_the_selected_room(cx: &mut TestAppContext) {
        let mut office = room("B", "Office", Transport::Stopped);
        office.now_playing = None;
        let (window, household, log) = open_settled(
            cx,
            Connection::Connected,
            vec![room("A", "Kitchen", Transport::Playing), office],
        );
        let item = favourite("Radio", false);
        cx.update_window(window, |_, window, cx| {
            household.update(cx, |h, _| {
                h.set_library(Library {
                    favourites: vec![item.clone()],
                    ..Library::default()
                })
            });
            Appearance::update(cx, |settings| settings.layout = Layout::Afterglow);
            window.render_frame(cx);
            window.click(("room", 1usize), cx);
            window.click("choose-music", cx);
            assert_eq!(log.take(), [Command::LoadMedia]);
            window.click("media-favourite-0", cx);
        })
        .expect("the window is open");
        assert_eq!(
            log.take(),
            [Command::PlayMedia {
                room: id("B"),
                item
            }]
        );
    }

    #[gpui_kit::test]
    fn slim_sliders_separate_track_position_from_room_volume(cx: &mut TestAppContext) {
        let mut playing = room("A", "Kitchen", Transport::Playing);
        playing.progress = Some(Progress {
            elapsed: 30,
            duration: 200,
            track: 1,
        });
        let (window, _, log) = open_settled(
            cx,
            Connection::Connected,
            vec![playing, room("B", "Office", Transport::Stopped)],
        );
        cx.update_window(window, |_, window, cx| {
            Appearance::update(cx, |settings| settings.layout = Layout::Synthwave);
            window.render_frame(cx);
            let tracks = window.find_all("slider-bar-container");
            assert_eq!(tracks.len(), 3);
            let seek = tracks[0].bounds();
            window.drag(
                seek.center(),
                seek.center() + point(seek.size.width * 0.25, px(0.)),
                cx,
            );
        })
        .expect("the window is open");
        let commands = log.take();
        assert!(
            matches!(&commands[..], [Command::Seek(target, 149..=151)] if *target == id("A")),
            "{commands:?}"
        );
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let other = window.find_all("slider-bar-container")[2].bounds();
            window.drag(
                other.center(),
                other.center() + point(other.size.width * 0.25, px(0.)),
                cx,
            );
        })
        .expect("the window is open");
        let commands = log.take();
        assert!(
            matches!(commands.last(), Some(Command::SetVolume(target, 74..=76)) if *target == id("B")),
            "{commands:?}"
        );
    }

    #[gpui_kit::test]
    fn settings_page_changes_the_theme_and_background(cx: &mut TestAppContext) {
        let rooms = vec![room("RINCON_A", "Bedroom", Transport::Playing)];
        let (window, _, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("theme-nord").is_none());

            window.click("settings", cx);
            // The rooms are replaced by the settings, not shown beside them.
            assert!(window.try_find(("toggle", 0usize)).is_none());
            window.click("theme-nord", cx);
            window.click("backdrop-solid", cx);
        })
        .expect("the window is open");

        let settings = cx.read(Appearance::settings);
        assert_eq!(settings, Settings::new(ThemeId::Nord, Backdrop::Solid));

        // Start at login is recorded, and switches back off. (With no
        // settings file, as here, nothing is registered with the system.)
        for expected in [true, false] {
            cx.update_window(window, |_, window, cx| window.click("start-at-login", cx))
                .expect("the window is open");
            assert_eq!(cx.read(Appearance::settings).start_at_login, expected);
        }

        cx.update_window(window, |_, window, cx| {
            window.click("back", cx);
            assert!(window.try_find("theme-nord").is_none());
            assert!(window.try_find(("toggle", 0usize)).is_some());
        })
        .expect("the window is open");
        // Changing settings never touches the speakers.
        assert_eq!(log.take(), []);
    }

    fn favourite(title: &str, collection: bool) -> MediaItem {
        MediaItem {
            title: title.to_owned(),
            description: Some("A service".to_owned()),
            art_url: None,
            uri: format!("x-test:{title}"),
            metadata: "<DIDL-Lite/>".to_owned(),
            collection,
            browse: None,
        }
    }

    #[gpui_kit::test]
    fn media_page_plays_in_the_chosen_room(cx: &mut TestAppContext) {
        let mut office = room("RINCON_B", "Office", Transport::Stopped);
        office.members[0].model = "Sonos Port".to_owned();
        let rooms = vec![room("RINCON_A", "Bedroom", Transport::Playing), office];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);
        let library = Library {
            favourites: vec![favourite("Radio", false), favourite("Album", true)],
            ..Library::default()
        };

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("media", cx);
        })
        .expect("the window is open");
        // Opening the page asks the speakers for the library.
        assert_eq!(log.take(), [Command::LoadMedia]);

        cx.update(|cx| {
            household.update(cx, |household, cx| {
                household.set_library(library.clone());
                cx.notify();
            })
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            // With nothing chosen, media plays in the first room listed.
            window.click("media-favourite-1", cx);
        })
        .expect("the window is open");
        assert_eq!(
            log.take(),
            [Command::PlayMedia {
                room: SpeakerId("RINCON_A".into()),
                item: library.favourites[1].clone(),
            }]
        );

        cx.update_window(window, |_, window, cx| {
            // Playing returns to the rooms.
            assert!(window.try_find("media-favourite-0").is_none());
            window.click("media", cx);
            window.click(("target", 1usize), cx);
            // The Port's line-in is offered as a source of its own.
            window.click("media-line-in-0", cx);
        })
        .expect("the window is open");
        assert_eq!(
            log.take(),
            [
                Command::LoadMedia,
                Command::PlayMedia {
                    room: SpeakerId("RINCON_B".into()),
                    item: crate::media::line_in(
                        &Member::new("RINCON_B", "Office").with_model("Sonos Port")
                    ),
                },
            ]
        );
    }

    #[gpui_kit::test]
    fn network_page_lists_every_speaker(cx: &mut TestAppContext) {
        let rooms = vec![room("RINCON_A", "Bedroom", Transport::Playing)];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);
        let node = |id: &str, bonded: bool| NetworkNode {
            id: SpeakerId(id.to_owned()),
            room: "Bedroom".to_owned(),
            model: Some("Sonos One".to_owned()),
            ip: Some("192.168.1.20".to_owned()),
            software: Some("86.11".to_owned()),
            wired: !bonded,
            frequency_mhz: Some(2437),
            bonded,
            bonded_to: None,
            missing: false,
            role: None,
            battery: None,
            generation: None,
            microphone: false,
            airplay: false,
        };
        cx.update(|cx| {
            household.update(cx, |household, _| {
                household.set_network(vec![node("RINCON_A", false), node("RINCON_Z", true)]);
            })
        });

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("network", cx);
            // The page opens on the map, which shows the same speakers.
            assert!(window.try_find("map-node-RINCON_A").is_some());
            assert!(window.try_find("orbit-RINCON_Z").is_some());
            window.click("orbit-RINCON_Z", cx);
            assert!(window.try_find("map-node-RINCON_Z").is_some());
            assert!(window.try_find("map-node-RINCON_A").is_none());
            window.click("network-view-rooms", cx);
            assert!(window.try_find("map-node-RINCON_A").is_some());
            assert!(window.try_find("map-node-RINCON_Z").is_some());
            assert!(window.try_find("node-RINCON_A").is_none());

            window.click("network-view-channels", cx);
            window.click(("network-channel", 0usize), cx);
            assert!(window.try_find("node-RINCON_A").is_none());
            assert!(window.try_find("node-RINCON_Z").is_some());
            window.click("channels-all", cx);
            assert!(window.try_find("map-node-RINCON_A").is_none());
            assert!(window.try_find("node-RINCON_A").is_some());
            // Bonded speakers are not rooms, but they are on the network.
            assert!(window.try_find("node-RINCON_Z").is_some());
            assert!(window.try_find(("toggle", 0usize)).is_none());
        })
        .expect("the window is open");
        assert_eq!(log.take(), [Command::LoadNetwork]);

        // A click opens a speaker's details and asks it for the rest.
        cx.update_window(window, |_, window, cx| {
            assert!(window.try_find("details-RINCON_A").is_none());
            window.click("node-RINCON_A", cx);
            assert!(window.try_find("details-RINCON_A").is_some());
            assert!(window.try_find("details-RINCON_Z").is_none());
        })
        .expect("the window is open");
        // Nothing is downloaded in tests, so the speaker counts as silent.
        let device = cx.read(|cx| {
            household
                .read(cx)
                .device(&SpeakerId("RINCON_A".into()))
                .cloned()
        });
        assert_eq!(device, Some(Device::Unavailable));

        cx.update_window(window, |_, window, cx| {
            window.click("node-RINCON_A", cx);
            assert!(window.try_find("details-RINCON_A").is_none());
        })
        .expect("the window is open");

        cx.update_window(window, |_, window, cx| window.click("rediscover", cx))
            .expect("the window is open");
        assert_eq!(log.take(), [Command::Rediscover]);
    }

    #[gpui_kit::test]
    fn orbit_pages_and_back_preserve_the_selected_room(cx: &mut TestAppContext) {
        let (window, household, log) = open_settled(
            cx,
            Connection::Connected,
            vec![room("R0", "Room 0", Transport::Playing)],
        );
        let nodes = (0..9)
            .map(|index| NetworkNode {
                id: SpeakerId(format!("R{index}")),
                room: format!("Room {index}"),
                model: Some("Sonos One".to_owned()),
                ip: None,
                software: None,
                wired: false,
                frequency_mhz: None,
                bonded: false,
                bonded_to: None,
                missing: false,
                role: None,
                battery: None,
                generation: None,
                microphone: false,
                airplay: false,
            })
            .collect();
        cx.update(|cx| household.update(cx, |home, _| home.set_network(nodes)));
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("network", cx);
            assert!(window.try_find("orbit-R7").is_some());
            assert!(window.try_find("orbit-R8").is_none());
            window.click("orbit-next", cx);
            window.click("map-node-R8", cx);
            window.click("back", cx);
            assert!(window.try_find("map-node-R8").is_some());
            window.click("orbit-back", cx);
            window.click("network-view-rooms", cx);
            window.click("map-node-R0", cx);
            window.click("back", cx);
            assert!(window.try_find("map-node-R1").is_some());
            window.click("back", cx);
            window.click("network", cx);
            assert!(window.try_find("orbit-R0").is_some());
        })
        .expect("the window is open");
        assert_eq!(log.take(), [Command::LoadNetwork, Command::LoadNetwork]);
    }

    #[gpui_kit::test]
    fn map_shows_details_and_copies_itself_as_mermaid(cx: &mut TestAppContext) {
        let rooms = vec![room("RINCON_A", "Bedroom", Transport::Playing)];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);
        let node = NetworkNode {
            id: SpeakerId("RINCON_A".into()),
            room: "Bedroom".to_owned(),
            model: Some("Sonos One".to_owned()),
            ip: Some("192.168.1.20".to_owned()),
            software: None,
            wired: true,
            frequency_mhz: None,
            bonded: false,
            bonded_to: None,
            missing: false,
            role: None,
            battery: None,
            generation: None,
            microphone: false,
            airplay: false,
        };
        cx.update(|cx| household.update(cx, |household, _| household.set_network(vec![node])));

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("network", cx);
            // Picking a speaker opens a page of its own.
            assert!(window.try_find("speaker-page").is_none());
            window.click("map-node-RINCON_A", cx);
            assert!(window.try_find("speaker-page").is_some());
            assert!(window.try_find("map-node-RINCON_A").is_none());
            // Back returns to the map, not all the way to the rooms.
            window.click("back", cx);
            assert!(window.try_find("speaker-page").is_none());
            assert!(window.try_find("map-node-RINCON_A").is_some());

            window.click("copy-mermaid", cx);
        })
        .expect("the window is open");

        let copied = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .expect("the map was copied");
        assert_eq!(
            copied,
            concat!(
                "flowchart LR\n",
                "    net((\"Network\"))\n",
                "    n0[\"Bedroom<br/>Sonos One\"]\n",
                "    net ==>|\"Ethernet\"| n0\n",
            )
        );
        assert_eq!(log.take(), [Command::LoadNetwork]);
    }

    #[gpui_kit::test]
    fn a_room_on_the_map_opens_every_speaker_in_it(cx: &mut TestAppContext) {
        let rooms = vec![room("RINCON_L", "Dining", Transport::Playing)];
        let (window, household, _) = open_settled(cx, Connection::Connected, rooms);
        let node = |id: &str, owner: Option<&str>, role, missing| NetworkNode {
            id: SpeakerId(id.to_owned()),
            room: "Dining".to_owned(),
            model: Some("Sonos Play:5".to_owned()),
            ip: None,
            software: None,
            wired: false,
            frequency_mhz: None,
            bonded: owner.is_some(),
            bonded_to: owner.map(|owner| SpeakerId(owner.to_owned())),
            missing,
            role: Some(role),
            battery: None,
            generation: None,
            microphone: false,
            airplay: false,
        };
        cx.update(|cx| {
            household.update(cx, |household, _| {
                household.set_network(vec![
                    node("RINCON_L", None, Role::Left, false),
                    node("RINCON_R", Some("RINCON_L"), Role::Right, false),
                    node("RINCON_S", Some("RINCON_L"), Role::Sub, true),
                ]);
            })
        });

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("network", cx);
            // The room's header opens the room: all three, the missing sub included.
            window.click("map-node-RINCON_L", cx);
            for speaker in ["RINCON_L", "RINCON_R", "RINCON_S"] {
                assert!(
                    window
                        .try_find(format!("speaker-block-{speaker}"))
                        .is_some(),
                    "{speaker} is on the room's page"
                );
            }

            // A speaker's own box opens just that speaker.
            window.click("back", cx);
            window.click("map-node-RINCON_R-part", cx);
            assert!(window.try_find("speaker-block-RINCON_R").is_some());
            assert!(window.try_find("speaker-block-RINCON_L").is_none());
            assert!(window.try_find("speaker-block-RINCON_S").is_none());
        })
        .expect("the window is open");
    }

    #[gpui_kit::test]
    fn line_in_rooms_render_playing_and_paused(cx: &mut TestAppContext) {
        let line_in = |id: &str, transport| {
            let mut room = room(id, "Lounge", transport);
            room.now_playing = Some(NowPlaying {
                title: "Record Player".to_owned(),
                subtitle: Some("Line-in".to_owned()),
                source: Source::LineIn(SpeakerId("RINCON_P".into())),
            });
            room
        };
        let rooms = vec![
            line_in("RINCON_A", Transport::Playing),
            line_in("RINCON_B", Transport::Paused),
        ];
        let (window, _, _) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click(("room", 1usize), cx);
            window.render_frame(cx);
            assert!(window.try_find(("previous", 1usize)).is_some());
        })
        .expect("the window is open");
    }

    #[gpui_kit::test]
    fn a_group_opens_to_its_speakers_and_controls_each(cx: &mut TestAppContext) {
        let mut kitchen = room("RINCON_B", "Kitchen", Transport::Playing);
        kitchen
            .members
            .push(Member::new("RINCON_C", "Office").with_volume(40, true));
        let rooms = vec![kitchen, room("RINCON_A", "Bedroom", Transport::Stopped)];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            // The speakers are tucked away until the group is opened.
            assert!(window.try_find("speaker-mute-RINCON_C").is_none());
            window.click(("room", 0usize), cx);

            // Office is muted, so its button unmutes it.
            window.click("speaker-mute-RINCON_C", cx);
            window.click("speaker-mute-RINCON_B", cx);
            // The room the group is built around cannot be removed from it.
            assert!(window.try_find("speaker-leave-RINCON_B").is_none());
            window.click("speaker-leave-RINCON_C", cx);
        })
        .expect("the window is open");

        assert_eq!(
            log.take(),
            [
                Command::SetSpeakerMuted(SpeakerId("RINCON_C".into()), false),
                Command::SetSpeakerMuted(SpeakerId("RINCON_B".into()), true),
                Command::Leave(SpeakerId("RINCON_C".into())),
            ]
        );
        // Each speaker's own state changes at once; the group's does not.
        cx.read(|cx| {
            let room = &household.read(cx).rooms()[0];
            assert!(!room.muted);
            assert!(room.members[0].muted && !room.members[1].muted);
        });

        cx.update_window(window, |_, window, cx| {
            // Closing a playing group keeps its transport controls.
            window.click(("room", 0usize), cx);
            assert!(window.try_find("speaker-mute-RINCON_C").is_none());
            assert!(window.try_find(("previous", 0usize)).is_some());
            // A room on its own has no speakers to open up.
            window.click(("room", 1usize), cx);
            assert!(window.try_find("speaker-mute-RINCON_A").is_none());
        })
        .expect("the window is open");
    }

    #[gpui_kit::test]
    fn the_group_slider_levels_its_speakers_and_theirs_average_back(cx: &mut TestAppContext) {
        let mut kitchen = room("RINCON_B", "Kitchen", Transport::Playing);
        kitchen.members[0].volume = 37;
        kitchen
            .members
            .push(Member::new("RINCON_C", "Office").with_volume(43, false));
        let (_, household, log) = open_settled(cx, Connection::Connected, vec![kitchen]);
        let kitchen_id = SpeakerId("RINCON_B".into());
        let office_id = SpeakerId("RINCON_C".into());
        let volumes = |cx: &mut TestAppContext| {
            cx.read(|cx| {
                let room = &household.read(cx).rooms()[0];
                (
                    room.volume,
                    room.members
                        .iter()
                        .map(|member| member.volume)
                        .collect::<Vec<_>>(),
                )
            })
        };

        // The group's volume brings both speakers to the same level.
        cx.update(|cx| {
            household.update(cx, |household, cx| {
                household.send(Command::SetVolume(kitchen_id.clone(), 40), cx);
            })
        });
        assert_eq!(volumes(cx), (40, vec![40, 40]));

        // One speaker's volume moves only that speaker, and the group's
        // volume follows as the average.
        cx.update(|cx| {
            household.update(cx, |household, cx| {
                household.send(Command::SetSpeakerVolume(office_id.clone(), 21), cx);
            })
        });
        assert_eq!(volumes(cx), (31, vec![40, 21]));
        assert_eq!(
            log.take(),
            [
                Command::SetVolume(kitchen_id, 40),
                Command::SetSpeakerVolume(office_id, 21),
            ]
        );
    }

    fn id(id: &str) -> SpeakerId {
        SpeakerId(id.to_owned())
    }

    fn settings(cx: &mut TestAppContext) -> Settings {
        cx.read(Appearance::settings)
    }

    #[gpui_kit::test]
    fn a_track_shows_its_progress_with_shuffle_and_repeat(cx: &mut TestAppContext) {
        let mut kitchen = room("RINCON_A", "Kitchen", Transport::Playing);
        kitchen.progress = Some(Progress {
            elapsed: 30,
            duration: 200,
            track: 1,
        });
        // A stream has no length to be part-way through.
        let mut radio = room("RINCON_B", "Office", Transport::Playing);
        radio.progress = Some(Progress::default());
        let (window, household, log) =
            open_settled(cx, Connection::Connected, vec![kitchen, radio]);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("shuffle", 1usize)).is_none());
            window.click(("shuffle", 0usize), cx);
            // Repeat steps round from off, keeping the shuffle just set.
            window.click(("repeat", 0usize), cx);
            window.click(("repeat", 0usize), cx);
        })
        .expect("the window is open");

        let mode = |shuffle, repeat| PlayMode { shuffle, repeat };
        assert_eq!(
            log.take(),
            [
                Command::SetPlayMode(id("RINCON_A"), mode(true, Repeat::Off)),
                Command::SetPlayMode(id("RINCON_A"), mode(true, Repeat::All)),
                Command::SetPlayMode(id("RINCON_A"), mode(true, Repeat::One)),
            ]
        );

        // A seek shows at once, before the speaker has moved.
        cx.update(|cx| {
            household.update(cx, |household, cx| {
                household.send(Command::Seek(id("RINCON_A"), 120), cx);
            })
        });
        let elapsed = cx.read(|cx| {
            let household = household.read(cx);
            household
                .progress(&household.rooms()[0])
                .map(|progress| progress.elapsed)
        });
        assert!(matches!(elapsed, Some(120..=122)), "{elapsed:?}");
    }

    #[gpui_kit::test]
    fn the_household_can_be_paused_grouped_and_set_to_a_scene(cx: &mut TestAppContext) {
        let mut kitchen = room("RINCON_B", "Kitchen", Transport::Playing);
        kitchen
            .members
            .push(Member::new("RINCON_C", "Office").with_volume(12, false));
        kitchen.members[0].volume = 25;
        let rooms = vec![
            kitchen.clone(),
            room("RINCON_A", "Bedroom", Transport::Stopped),
        ];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("scene", 0usize)).is_none());
            // A group can be kept from its editor.
            window.click(("group", 0usize), cx);
            window.click(("save-scene", 0usize), cx);
        })
        .expect("the window is open");
        let scene = Scene::of(&kitchen);
        assert_eq!(scene.name, "Kitchen + Office");
        assert_eq!(settings(cx).scenes, std::slice::from_ref(&scene));

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click(("scene", 0usize), cx);
            window.click("group-all", cx);
            window.click("pause-all", cx);
        })
        .expect("the window is open");
        assert_eq!(
            log.take(),
            [
                Command::ApplyScene(scene),
                // Everything joins the room listed first.
                Command::GroupAll(id("RINCON_B")),
                Command::PauseAll,
            ]
        );
        cx.read(|cx| {
            let household = household.read(cx);
            assert!(
                household
                    .rooms()
                    .iter()
                    .all(|room| !room.transport.is_active())
            );
            assert!(household.is_regrouping(&id("RINCON_A")));
        });

        // With nothing playing there is nothing to pause; a scene can be
        // forgotten from Settings.
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("pause-all").is_none());
            window.click("settings", cx);
            window.click(("scene-remove", 0usize), cx);
        })
        .expect("the window is open");
        assert_eq!(settings(cx).scenes, []);
    }

    #[gpui_kit::test]
    fn a_scene_can_be_set_to_start_something_playing(cx: &mut TestAppContext) {
        let mut kitchen = room("RINCON_A", "Kitchen", Transport::Stopped);
        kitchen
            .members
            .push(Member::new("RINCON_B", "Office").with_volume(12, false));
        let rooms = vec![kitchen, room("RINCON_C", "Bedroom", Transport::Stopped)];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);
        let library = Library {
            favourites: vec![favourite("Radio", false), favourite("Album", true)],
            ..Library::default()
        };

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click(("group", 0usize), cx);
            window.click(("save-scene", 0usize), cx);
            window.click("settings", cx);
            // Nothing is offered until the choice is opened.
            assert!(window.try_find(("scene-plays-nothing", 0usize)).is_none());
            window.click(("scene-plays", 0usize), cx);
        })
        .expect("the window is open");
        // Opening the choice asks the speakers what the household has saved.
        assert_eq!(log.take(), [Command::LoadMedia]);
        assert_eq!(settings(cx).scenes[0].plays, None);

        cx.update(|cx| {
            household.update(cx, |household, cx| {
                household.set_library(library.clone());
                cx.notify();
            })
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("scene-plays-0-1", cx);
            // Choosing closes the choice.
            assert!(window.try_find(("scene-plays-nothing", 0usize)).is_none());
        })
        .expect("the window is open");
        let scene = settings(cx).scenes[0].clone();
        assert_eq!(scene.plays.as_ref(), Some(&library.favourites[1]));

        // The scene's chip now carries what to play to the worker, and what
        // it starts is remembered as recently played.
        cx.update_window(window, |_, window, cx| {
            window.click("back", cx);
            window.click(("scene", 0usize), cx);
        })
        .expect("the window is open");
        assert_eq!(log.take(), [Command::ApplyScene(scene)]);
        cx.read(|cx| {
            assert_eq!(
                household.read(cx).recents(),
                std::slice::from_ref(&library.favourites[1])
            );
        });

        // Saving the same rooms again keeps the choice, and it can be undone.
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("settings", cx);
            window.click(("scene-plays", 0usize), cx);
            window.click(("scene-plays-nothing", 0usize), cx);
        })
        .expect("the window is open");
        assert_eq!(settings(cx).scenes[0].plays, None);
    }

    #[gpui_kit::test]
    fn something_pinned_plays_from_below_the_rooms(cx: &mut TestAppContext) {
        // One idle room: nothing else would be offered below it.
        let rooms = vec![room("RINCON_A", "Kitchen", Transport::Stopped)];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);
        let library = Library {
            favourites: vec![favourite("Radio", false), favourite("Album", true)],
            ..Library::default()
        };
        cx.update(|cx| {
            household.update(cx, |household, cx| {
                household.set_library(library.clone());
                cx.notify();
            })
        });

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("pin", 0usize)).is_none());
            window.click("media", cx);
            // Pinning is not playing: the page stays open.
            window.click("media-favourite-1-pin", cx);
            assert!(window.try_find("media-favourite-0").is_some());
        })
        .expect("the window is open");
        assert_eq!(log.take(), [Command::LoadMedia]);
        assert_eq!(
            settings(cx).pins,
            std::slice::from_ref(&library.favourites[1])
        );

        cx.update_window(window, |_, window, cx| {
            window.click("back", cx);
            window.click(("pin", 0usize), cx);
        })
        .expect("the window is open");
        assert_eq!(
            log.take(),
            [Command::PlayMedia {
                room: id("RINCON_A"),
                item: library.favourites[1].clone(),
            }]
        );

        // The same button takes it down again.
        cx.update_window(window, |_, window, cx| {
            window.click("media", cx);
            window.click("media-favourite-1-pin", cx);
            window.click("back", cx);
            assert!(window.try_find(("pin", 0usize)).is_none());
        })
        .expect("the window is open");
        assert_eq!(settings(cx).pins, []);
    }

    #[gpui_kit::test]
    fn the_queue_page_plays_moves_and_removes_tracks(cx: &mut TestAppContext) {
        use crate::queue::QueueTrack;

        let mut kitchen = room("RINCON_A", "Kitchen", Transport::Playing);
        kitchen.progress = Some(Progress {
            elapsed: 5,
            duration: 100,
            track: 2,
        });
        let (window, household, log) = open_settled(cx, Connection::Connected, vec![kitchen]);
        let track = |title: &str| QueueTrack {
            title: title.to_owned(),
            artist: Some("Artist".to_owned()),
            album: None,
            art_url: None,
        };

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click(("queue", 0usize), cx);
            // Nothing to clear until the queue has been read.
            assert!(window.try_find("queue-clear").is_none());
        })
        .expect("the window is open");
        assert_eq!(log.take(), [Command::LoadQueue(id("RINCON_A"))]);

        cx.update(|cx| {
            household.update(cx, |household, cx| {
                household.set_queue(
                    id("RINCON_A"),
                    vec![track("One"), track("Two"), track("Three")],
                );
                cx.notify();
            })
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            // The ends of the queue have nowhere further to go.
            assert!(window.try_find("queue-up-1").is_none());
            assert!(window.try_find("queue-down-3").is_none());
            window.click("queue-track-3", cx);
            window.click("queue-down-1", cx);
        })
        .expect("the window is open");
        let titles = |cx: &mut TestAppContext| -> Vec<String> {
            cx.read(|cx| {
                household
                    .read(cx)
                    .queue(&id("RINCON_A"))
                    .unwrap_or_default()
                    .iter()
                    .map(|track| track.title.clone())
                    .collect()
            })
        };
        // The move shows before the speaker has confirmed it.
        assert_eq!(titles(cx), ["Two", "One", "Three"]);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("queue-remove-1", cx);
        })
        .expect("the window is open");
        assert_eq!(titles(cx), ["One", "Three"]);

        // The queue can be kept as a playlist, named after the room unless
        // something else is typed.
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("queue-save-confirm").is_none());
            window.click("queue-save", cx);
            window.click("queue-save-confirm", cx);
            // Saved, the name is no longer asked for.
            assert!(window.try_find("queue-save-confirm").is_none());
        })
        .expect("the window is open");

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("queue-page").is_some());
            window.click("queue-clear", cx);
            window.click("back", cx);
            assert!(window.try_find("queue-page").is_none());
        })
        .expect("the window is open");
        assert_eq!(
            log.take(),
            [
                Command::PlayQueueTrack(id("RINCON_A"), 3),
                Command::MoveQueueTrack {
                    room: id("RINCON_A"),
                    from: 1,
                    to: 2,
                },
                Command::RemoveQueueTrack(id("RINCON_A"), 1),
                Command::SaveQueue {
                    room: id("RINCON_A"),
                    title: "Kitchen queue".into(),
                },
                Command::ClearQueue(id("RINCON_A")),
            ]
        );
        assert_eq!(titles(cx), Vec::<String>::new());
    }

    #[gpui_kit::test]
    fn the_sound_page_sets_tone_home_theatre_and_the_sleep_timer(cx: &mut TestAppContext) {
        use crate::sound::{SoundChange, SoundSettings};

        let rooms = vec![room("RINCON_A", "Lounge", Transport::Playing)];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click(("sound", 0usize), cx);
            // Nothing to switch until the speaker has said how it is set.
            assert!(window.try_find("loudness").is_none());
        })
        .expect("the window is open");
        assert_eq!(log.take(), [Command::LoadSound(id("RINCON_A"))]);

        cx.update(|cx| {
            household.update(cx, |household, cx| {
                household.set_sound(
                    id("RINCON_A"),
                    SoundSettings {
                        bass: 2,
                        night_mode: Some(false),
                        speech_enhancement: Some(true),
                        ..SoundSettings::default()
                    },
                );
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("loudness", cx);
            window.click("night-mode", cx);
            window.click("speech-enhancement", cx);
            window.click("crossfade", cx);
            window.click("sleep-30", cx);
        })
        .expect("the window is open");
        let speaker = id("RINCON_A");
        assert_eq!(
            log.take(),
            [
                Command::SetSound(speaker.clone(), SoundChange::Loudness(true)),
                Command::SetSound(speaker.clone(), SoundChange::NightMode(true)),
                Command::SetSound(speaker.clone(), SoundChange::SpeechEnhancement(false)),
                Command::SetCrossfade(speaker.clone(), true),
                Command::SetSleepTimer(speaker.clone(), 30),
            ]
        );
        let sound = cx.read(|cx| household.read(cx).sound(&speaker).cloned());
        assert_eq!(
            sound,
            Some(SoundSettings {
                bass: 2,
                loudness: true,
                night_mode: Some(true),
                speech_enhancement: Some(false),
                crossfade: true,
                sleep_minutes: Some(30),
                ..SoundSettings::default()
            })
        );

        // Switching the timer off again is the first choice.
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("sleep-0", cx);
        })
        .expect("the window is open");
        assert_eq!(log.take(), [Command::SetSleepTimer(speaker, 0)]);
    }

    #[gpui_kit::test]
    fn a_volume_limit_holds_sonibar_to_it(cx: &mut TestAppContext) {
        let mut kitchen = room("RINCON_B", "Kitchen", Transport::Playing);
        kitchen
            .members
            .push(Member::new("RINCON_C", "Office").with_volume(20, false));
        let (_, household, log) = open_settled(cx, Connection::Connected, vec![kitchen]);
        cx.update(|cx| {
            Appearance::update(cx, |settings| {
                settings.set_volume_limit(&id("RINCON_C"), 40);
            });
        });

        cx.update(|cx| {
            household.update(cx, |household, cx| {
                // The room goes no louder than its most limited speaker.
                household.send(Command::SetVolume(id("RINCON_B"), 90), cx);
                household.send(Command::SetSpeakerVolume(id("RINCON_C"), 75), cx);
                // A speaker without a limit is left alone.
                household.send(Command::SetSpeakerVolume(id("RINCON_B"), 75), cx);
                household.nudge_volume(&id("RINCON_B"), 30, cx);
            })
        });
        assert_eq!(
            log.take(),
            [
                Command::SetVolume(id("RINCON_B"), 40),
                Command::SetSpeakerVolume(id("RINCON_C"), 40),
                Command::SetSpeakerVolume(id("RINCON_B"), 75),
                Command::SetVolume(id("RINCON_B"), 40),
            ]
        );
        let volume = cx.read(|cx| household.read(cx).rooms()[0].volume);
        assert_eq!(volume, 40);
    }

    #[gpui_kit::test]
    fn alarms_are_switched_from_their_page(cx: &mut TestAppContext) {
        use crate::alarms::Alarm;

        let rooms = vec![room("RINCON_A", "Bedroom", Transport::Stopped)];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);
        let alarm = Alarm {
            id: "3".to_owned(),
            start_time: "07:00:00".to_owned(),
            duration: "01:00:00".to_owned(),
            recurrence: "WEEKDAYS".to_owned(),
            enabled: false,
            room: id("RINCON_A"),
            program_uri: "x-rincon-buzzer:0".to_owned(),
            program_metadata: String::new(),
            play_mode: "NORMAL".to_owned(),
            volume: "20".to_owned(),
            include_linked_zones: "0".to_owned(),
        };

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("settings", cx);
            window.click("alarms", cx);
        })
        .expect("the window is open");
        assert_eq!(log.take(), [Command::LoadAlarms]);

        cx.update(|cx| {
            household.update(cx, |household, cx| {
                household.set_alarms(vec![alarm.clone()]);
                cx.notify();
            })
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("alarm-3", cx);
            // Back leads to Settings, where the page was opened from.
            window.click("back", cx);
            assert!(window.try_find("alarms").is_some());
        })
        .expect("the window is open");
        assert_eq!(
            log.take(),
            [Command::SetAlarmEnabled(Box::new(alarm), true)]
        );
        let enabled = cx.read(|cx| household.read(cx).alarms().map(|alarms| alarms[0].enabled));
        assert_eq!(enabled, Some(true));
    }

    #[gpui_kit::test]
    fn alarms_are_changed_added_and_removed(cx: &mut TestAppContext) {
        use crate::alarms::Alarm;

        let rooms = vec![
            room("RINCON_A", "Bedroom", Transport::Stopped),
            room("RINCON_B", "Kitchen", Transport::Stopped),
        ];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);
        let alarm = Alarm {
            id: "3".to_owned(),
            recurrence: "WEEKDAYS".to_owned(),
            ..Alarm::new(id("RINCON_A"))
        };
        cx.update(|cx| {
            household.update(cx, |household, cx| {
                household.set_alarms(vec![alarm.clone()]);
                cx.notify();
            })
        });

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("settings", cx);
            window.click("alarms", cx);
            // Nothing can be changed until an alarm is opened.
            assert!(window.try_find("alarm-save").is_none());
            window.click("alarm-open-3", cx);
            window.click("alarm-hour-down", cx);
            window.click("alarm-minute-up", cx);
            window.click("alarm-volume-up", cx);
            // Friday off, Saturday on.
            window.click(("alarm-day", 5usize), cx);
            window.click(("alarm-day", 6usize), cx);
            window.click(("alarm-room", 1usize), cx);
        })
        .expect("the window is open");
        // Nothing is sent until it is saved.
        assert_eq!(log.take(), [Command::LoadAlarms]);

        cx.update_window(window, |_, window, cx| {
            window.click("alarm-save", cx);
            assert!(window.try_find("alarm-save").is_none());
        })
        .expect("the window is open");
        let changed = Alarm {
            start_time: "06:05:00".to_owned(),
            recurrence: "ON_12346".to_owned(),
            volume: "25".to_owned(),
            room: id("RINCON_B"),
            ..alarm.clone()
        };
        assert_eq!(log.take(), [Command::SaveAlarm(Box::new(changed.clone()))]);
        // It shows as changed before the speakers have confirmed it.
        let listed = cx.read(|cx| household.read(cx).alarms().map(<[Alarm]>::to_vec));
        assert_eq!(listed, Some(vec![changed.clone()]));

        // A new one is the chime at seven in the first room, until changed;
        // giving up on it sends nothing.
        cx.update_window(window, |_, window, cx| {
            window.click("alarm-add", cx);
            window.click("alarm-remove", cx);
            assert!(window.try_find("alarm-save").is_none());
            window.click("alarm-add", cx);
            window.click("alarm-hour-up", cx);
            window.click("alarm-save", cx);
        })
        .expect("the window is open");
        let added = Alarm {
            start_time: "08:00:00".to_owned(),
            ..Alarm::new(id("RINCON_A"))
        };
        assert_eq!(log.take(), [Command::SaveAlarm(Box::new(added))]);

        cx.update_window(window, |_, window, cx| {
            window.click("alarm-open-3", cx);
            window.click("alarm-remove", cx);
        })
        .expect("the window is open");
        assert_eq!(log.take(), [Command::RemoveAlarm("3".to_owned())]);
        let listed = cx.read(|cx| household.read(cx).alarms().map(<[Alarm]>::to_vec));
        assert_eq!(listed, Some(Vec::new()));
    }

    #[gpui_kit::test]
    fn the_music_library_is_looked_through_and_played_from(cx: &mut TestAppContext) {
        let mut lounge = room("RINCON_A", "Lounge", Transport::Playing);
        lounge.members[0].model = "Sonos Arc".to_owned();
        let (window, household, log) = open_settled(cx, Connection::Connected, vec![lounge]);
        let album = MediaItem {
            browse: Some("A:ALBUM/Blue".to_owned()),
            ..favourite("Blue", true)
        };
        let track = favourite("One", false);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("media", cx);
        })
        .expect("the window is open");
        cx.update(|cx| {
            household.update(cx, |household, cx| {
                household.set_library(Library {
                    music_library: true,
                    ..Library::default()
                });
                household.set_browsed("A:ALBUM", vec![album.clone()]);
                household.set_browsed("A:ALBUM/Blue", vec![track.clone()]);
                cx.notify();
            })
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            // Albums is the second way into the library.
            window.click("media-library-1", cx);
            assert!(window.try_find("browse-page").is_some());
            // The album opens to its tracks…
            window.click("media-browse-0", cx);
            // …and back comes out one level at a time.
            window.click("back", cx);
            assert!(window.try_find("browse-page").is_some());
            // Its own button plays the whole of it.
            window.click("media-browse-0-play", cx);
            assert!(window.try_find("browse-page").is_none());
        })
        .expect("the window is open");
        let played = |item: &MediaItem| Command::PlayMedia {
            room: id("RINCON_A"),
            item: item.clone(),
        };
        assert_eq!(
            log.take(),
            [
                Command::LoadMedia,
                Command::Browse("A:ALBUM".into()),
                Command::Browse("A:ALBUM/Blue".into()),
                played(&album),
            ]
        );

        cx.update_window(window, |_, window, cx| {
            window.click("media", cx);
            // What was just played is offered again, and the soundbar's
            // television input is a source of its own.
            window.click("media-recent-0", cx);
            window.click("media", cx);
            window.click("media-tv-0", cx);
        })
        .expect("the window is open");
        assert_eq!(
            log.take(),
            [
                Command::LoadMedia,
                // From here it is something to play, not to look inside.
                played(&MediaItem {
                    browse: None,
                    ..album.clone()
                }),
                Command::LoadMedia,
                Command::PlayTv(id("RINCON_A")),
            ]
        );
    }

    #[gpui_kit::test]
    fn rooms_can_be_worked_from_the_keyboard(cx: &mut TestAppContext) {
        use gpui_kit::test::TestEventExt as _;

        let rooms = vec![
            room("RINCON_A", "Bedroom", Transport::Playing),
            room("RINCON_B", "Kitchen", Transport::Stopped),
        ];
        let (window, _, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            // Before the arrows are used, the keys act on the first room.
            window.key_down("space", false, cx);
            window.key_down("down", false, cx);
            window.key_down("down", false, cx);
            window.key_down("right", false, cx);
            window.key_down("m", false, cx);
            window.key_down("n", false, cx);
            // Past the last room there is nowhere to go.
            window.key_down("down", false, cx);
            window.key_down("up", false, cx);
            window.key_down("left", false, cx);
        })
        .expect("the window is open");

        assert_eq!(
            log.take(),
            [
                Command::TogglePlayback(id("RINCON_A")),
                Command::SetVolume(id("RINCON_B"), 32),
                Command::SetMuted(id("RINCON_B"), true),
                Command::Next(id("RINCON_B")),
                Command::SetVolume(id("RINCON_A"), 28),
            ]
        );
    }

    #[gpui_kit::test]
    fn settings_hold_shortcuts_notifications_and_the_default_room(cx: &mut TestAppContext) {
        let rooms = vec![
            room("RINCON_A", "Bedroom", Transport::Playing),
            room("RINCON_B", "Kitchen", Transport::Stopped),
        ];
        let (window, household, log) = open_settled(cx, Connection::Connected, rooms);

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("settings", cx);
            window.click("notifications", cx);
            window.click("hotkeys", cx);
            window.click(("default-room", 1usize), cx);
        })
        .expect("the window is open");
        let saved = settings(cx);
        assert!(saved.notifications && saved.hotkeys.enabled);
        assert_eq!(saved.default_room.as_deref(), Some("RINCON_B"));
        let default = cx.read(|cx| {
            household
                .read(cx)
                .default_room(cx)
                .map(|room| room.id.clone())
        });
        assert_eq!(default, Some(id("RINCON_B")));

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.click("default-room-auto", cx);
            // Tests reach nothing beyond this process, so the check for a
            // newer version fails rather than asking GitHub.
            window.click("check-updates", cx);
            window.render_frame(cx);
            assert!(window.try_find("download-update").is_none());
            assert!(window.try_find("check-updates").is_some());
        })
        .expect("the window is open");
        assert_eq!(settings(cx).default_room, None);
        let default = cx.read(|cx| {
            household
                .read(cx)
                .default_room(cx)
                .map(|room| room.id.clone())
        });
        assert_eq!(default, Some(id("RINCON_A")));

        // A shortcut is changed by clicking it and pressing the new keys.
        let press = |keys: &'static str, window: &mut gpui_kit::Window, cx: &mut gpui_kit::App| {
            let keystroke = gpui_kit::Keystroke::parse(keys).expect("a keystroke");
            window.dispatch_keystroke(keystroke, cx);
        };
        cx.update_window(window, |_, window, cx| {
            window.click(("shortcut", 1usize), cx);
            // Meanwhile none of them is registered.
            assert!(Appearance::settings(cx).hotkeys.choosing);
            // A key on its own is not a shortcut, and is not a command.
            press("n", window, cx);
            assert!(Appearance::settings(cx).hotkeys.choosing);
            // Taking another action's keys leaves that one with none.
            press("ctrl-alt-space", window, cx);
        })
        .expect("the window is open");
        let hotkeys = settings(cx).hotkeys;
        assert!(!hotkeys.choosing);
        assert_eq!(hotkeys.next, "ctrl+alt+Space");
        assert_eq!(hotkeys.play_pause, "");

        cx.update_window(window, |_, window, cx| {
            // Escape keeps what was there, and stays on the page.
            window.click(("shortcut", 0usize), cx);
            press("escape", window, cx);
            assert!(window.try_find("hotkeys").is_some());
            assert_eq!(Appearance::settings(cx).hotkeys.play_pause, "");
            window.click(("shortcut", 0usize), cx);
            press("cmd-shift-p", window, cx);
            // Backspace leaves an action with no shortcut.
            window.click(("shortcut", 1usize), cx);
            press("backspace", window, cx);
            // Leaving the page gives up, and puts the shortcuts back.
            window.click(("shortcut", 2usize), cx);
            window.click("back", cx);
        })
        .expect("the window is open");
        let hotkeys = settings(cx).hotkeys;
        assert!(!hotkeys.choosing);
        assert_eq!(hotkeys.play_pause, "shift+cmd+KeyP");
        assert_eq!(hotkeys.next, "");
        assert_eq!(
            hotkeys.previous,
            crate::settings::Hotkeys::default().previous
        );
        // None of it touches the speakers.
        assert_eq!(log.take(), []);
    }

    #[gpui_kit::test]
    fn retry_searches_again_when_no_speakers_were_found(cx: &mut TestAppContext) {
        let unavailable = Connection::Unavailable("No Sonos speakers found.".into());
        let (window, household, log) = open_settled(cx, unavailable, Vec::new());

        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find(("toggle", 0usize)).is_none());
            window.click("retry", cx);
        })
        .expect("the window is open");

        assert_eq!(log.take(), [Command::Rediscover]);
        let connection = cx.read(|cx| household.read(cx).connection().clone());
        assert_eq!(connection, Connection::Searching);
    }
}
