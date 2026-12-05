//! Ties the tray icon to the popover window.

use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, Pixels, WindowBounds,
    WindowDecorations, WindowKind, WindowOptions, px, size,
};

use crate::announce::{self, TrackWatcher, TrayStatus};
use crate::hotkeys::{Action, GlobalHotkeys};
use crate::household::Household;
use crate::placement::{self, Screen};
use crate::settings::{Appearance, Hotkeys};
use crate::sonos::Command;
use crate::tray::{Tray, TrayEvent};
use crate::ui::{self, PopoverView};

/// Clicking the tray icon while the popover is open takes focus from the
/// popover, which dismisses it, and then delivers the click, which would open
/// it again. A click this soon after a dismissal is that same click.
const REOPEN_GUARD: Duration = Duration::from_millis(300);

pub struct Shell {
    tray: Tray,
    household: Entity<Household>,
    popover: Option<AnyWindowHandle>,
    closed_at: Option<Instant>,
    /// What the tray icon was last told to show.
    status: TrayStatus,
    /// The words beside the tray icon, if any.
    title: Option<String>,
    tracks: TrackWatcher,
    /// The system's global shortcuts, where it has them, and the settings
    /// they were last registered from.
    hotkeys: Option<GlobalHotkeys>,
    registered: Hotkeys,
}

impl Shell {
    /// Installs the tray icon and starts reacting to it. The returned entity
    /// owns the icon, so it must be kept for the life of the app.
    pub fn start(cx: &mut App) -> Result<Entity<Self>> {
        let household = Household::start(cx)?;
        let (events_tx, events) = async_channel::unbounded();
        let tray = Tray::install(events_tx)?;

        let (pressed_tx, pressed) = async_channel::unbounded();
        let hotkeys = match GlobalHotkeys::install(pressed_tx) {
            Ok(hotkeys) => Some(hotkeys),
            Err(error) => {
                tracing::warn!("global shortcuts are unavailable: {error:#}");
                None
            }
        };

        let shell = cx.new(|cx| {
            cx.observe(&household, |shell: &mut Self, _, cx| {
                shell.household_changed(cx)
            })
            .detach();
            cx.observe_global::<Appearance>(|shell, cx| {
                shell.register_hotkeys(cx);
                shell.show_title(cx);
            })
            .detach();
            let mut shell = Self {
                tray,
                household,
                popover: None,
                closed_at: None,
                status: TrayStatus::default(),
                title: None,
                tracks: TrackWatcher::default(),
                hotkeys,
                // Disabled, so the first registration happens only if the
                // settings ask for shortcuts.
                registered: Hotkeys {
                    enabled: false,
                    ..Hotkeys::default()
                },
            };
            shell.register_hotkeys(cx);
            shell
        });

        let weak = shell.downgrade();
        cx.spawn(async move |cx| {
            while let Ok(action) = pressed.recv().await {
                if weak.update(cx, |shell, cx| shell.act(action, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        // For development: open the popover straight away instead of waiting
        // for a click on the tray icon.
        if std::env::var_os("SONIBAR_SHOW").is_some() {
            shell.update(cx, |shell, cx| shell.toggle(None, cx));
        }

        let weak = shell.downgrade();
        cx.spawn(async move |cx| {
            while let Ok(event) = events.recv().await {
                let handled = weak.update(cx, |shell, cx| match event {
                    TrayEvent::Toggle(reported) => {
                        let anchor = shell.tray.anchor(reported);
                        shell.toggle(anchor, cx);
                    }
                    TrayEvent::Quit => cx.quit(),
                    TrayEvent::Scroll(notches) => shell.nudge_volume(notches, cx),
                });
                if handled.is_err() {
                    break;
                }
            }
        })
        .detach();

        Ok(shell)
    }

    /// Keeps the tray icon in step with the household, and says so when a
    /// room moves on to another track, if the user wants to be told.
    fn household_changed(&mut self, cx: &mut Context<Self>) {
        let household = self.household.read(cx);
        let status = TrayStatus::of(household.rooms());
        let changes = self.tracks.changes(household.rooms());

        if status != self.status {
            self.tray.set_status(status.playing, &status.tooltip);
            self.status = status;
        }
        self.show_title(cx);
        if Appearance::settings(cx).notifications {
            changes.into_iter().for_each(announce::notify);
        }
    }

    /// Puts the playing track beside the tray icon, if the user wants it
    /// there, and takes it away when they do not or nothing is playing.
    fn show_title(&mut self, cx: &mut Context<Self>) {
        let wanted = if Appearance::settings(cx).menu_bar_title {
            self.status.title.clone()
        } else {
            None
        };
        if wanted != self.title {
            self.tray.set_title(wanted.as_deref());
            self.title = wanted;
        }
    }

    /// Registers the shortcuts in the settings, if they have changed.
    fn register_hotkeys(&mut self, cx: &mut Context<Self>) {
        let wanted = Appearance::settings(cx).hotkeys;
        if wanted == self.registered {
            return;
        }
        if let Some(hotkeys) = &mut self.hotkeys {
            for shortcut in hotkeys.apply(&wanted) {
                tracing::warn!("the shortcut {shortcut:?} could not be registered");
            }
        }
        self.registered = wanted;
    }

    /// Does what a global shortcut asks, to the default room.
    fn act(&mut self, action: Action, cx: &mut Context<Self>) {
        self.household.update(cx, |household, cx| {
            let Some(room) = household.default_room(cx).map(|room| room.id.clone()) else {
                return;
            };
            match action {
                Action::PlayPause => household.send(Command::TogglePlayback(room), cx),
                Action::Next => household.send(Command::Next(room), cx),
                Action::Previous => household.send(Command::Previous(room), cx),
                Action::VolumeUp => household.nudge_volume(&room, 1, cx),
                Action::VolumeDown => household.nudge_volume(&room, -1, cx),
            }
        });
    }

    fn nudge_volume(&mut self, notches: i32, cx: &mut Context<Self>) {
        self.household.update(cx, |household, cx| {
            if let Some(room) = household.default_room(cx).map(|room| room.id.clone()) {
                household.nudge_volume(&room, notches.clamp(-5, 5) as i16, cx);
            }
        });
    }

    fn toggle(&mut self, anchor: Option<Bounds<Pixels>>, cx: &mut Context<Self>) {
        if let Some(popover) = self.popover.take() {
            // Fails only if the window has already gone, which is the goal.
            let _ = popover.update(cx, |_, window, _| window.remove_window());
            return;
        }
        if self
            .closed_at
            .is_some_and(|closed| closed.elapsed() < REOPEN_GUARD)
        {
            return;
        }
        if let Err(error) = self.open(anchor, cx) {
            tracing::error!("failed to open the popover: {error:#}");
        }
    }

    fn open(&mut self, anchor: Option<Bounds<Pixels>>, cx: &mut Context<Self>) -> Result<()> {
        let displays = cx.displays();
        let screens: Vec<Screen> = displays
            .iter()
            .map(|display| Screen {
                bounds: display.bounds(),
                usable: display.visible_bounds(),
            })
            .collect();
        let wanted = size(
            px(ui::WIDTH),
            px(ui::preferred_height(self.household.read(cx), cx)),
        );
        let placement =
            placement::place(anchor, &screens, wanted).context("no display to open on")?;

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(placement.bounds)),
            display_id: displays.get(placement.screen).map(|display| display.id()),
            // No title bar, taskbar entry or resizing: it is a panel hanging
            // off the tray icon, not a document window.
            titlebar: None,
            kind: WindowKind::PopUp,
            window_decorations: Some(WindowDecorations::Client),
            // Usually the desktop shows through, blurred; the view tints it
            // and draws its own rounded edge.
            window_background: ui::window_background(cx),
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            focus: true,
            show: true,
            ..Default::default()
        };

        let household = self.household.clone();
        let (window, view) = ui::open_window(options, cx, |window, cx| {
            cx.new(|cx| PopoverView::new(household, window, cx))
        })?;

        #[cfg(target_os = "macos")]
        if let Err(error) = window.update(cx, |_, window, _| round_corners(window)) {
            tracing::debug!("could not round the popover's corners: {error:#}");
        }

        // The view goes away with its window, however that was closed.
        cx.observe_release(&view, |shell, _, _| {
            shell.popover = None;
            shell.closed_at = Some(Instant::now());
        })
        .detach();

        self.popover = Some(window);
        // A tray app is never frontmost on its own, and the popover can only
        // notice the user clicking away if it held focus first.
        cx.activate(true);
        Ok(())
    }
}

/// Clips the window's contents to the popover's rounded shape.
///
/// The view draws its own rounded edge, but the system blur behind it fills
/// the window's whole rectangle and would show as square corners. Masking the
/// content view's layer clips the blur along with everything else.
#[cfg(target_os = "macos")]
fn round_corners(window: &gpui_kit::Window) {
    use objc2_app_kit::NSView;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    // Named in full: GPUI's `Window` has its own, unrelated `window_handle`.
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    // SAFETY: the handle comes from a live GPUI window on the main thread,
    // which is where windows are created and where this runs; AppKit keeps
    // the view alive for at least as long as that window is open.
    let view: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };

    let Some(ns_window) = view.window() else {
        return;
    };
    let Some(content) = ns_window.contentView() else {
        return;
    };
    content.setWantsLayer(true);
    if let Some(layer) = content.layer() {
        layer.setCornerRadius(f64::from(ui::CORNER_RADIUS));
        layer.setMasksToBounds(true);
    }
    // The shadow is cut to the window's shape, which has just changed.
    ns_window.invalidateShadow();
}
