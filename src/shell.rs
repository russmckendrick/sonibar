//! Ties the tray icon to the popover window.

use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, Pixels, Size,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions, px,
    size,
};

use crate::household::Household;
use crate::placement::{self, Screen};
use crate::tray::{Tray, TrayEvent};
use crate::ui::PopoverView;

const POPOVER_SIZE: Size<Pixels> = size(px(360.0), px(480.0));

/// Clicking the tray icon while the popover is open takes focus from the
/// popover, which dismisses it, and then delivers the click, which would open
/// it again. A click this soon after a dismissal is that same click.
const REOPEN_GUARD: Duration = Duration::from_millis(300);

pub struct Shell {
    tray: Tray,
    household: Entity<Household>,
    popover: Option<AnyWindowHandle>,
    closed_at: Option<Instant>,
}

impl Shell {
    /// Installs the tray icon and starts reacting to it. The returned entity
    /// owns the icon, so it must be kept for the life of the app.
    pub fn start(cx: &mut App) -> Result<Entity<Self>> {
        let household = Household::start(cx)?;
        let (events_tx, events) = async_channel::unbounded();
        let tray = Tray::install(events_tx)?;

        let shell = cx.new(|_| Self {
            tray,
            household,
            popover: None,
            closed_at: None,
        });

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
                });
                if handled.is_err() {
                    break;
                }
            }
        })
        .detach();

        Ok(shell)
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
        let placement =
            placement::place(anchor, &screens, POPOVER_SIZE).context("no display to open on")?;

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(placement.bounds)),
            display_id: displays.get(placement.screen).map(|display| display.id()),
            // No title bar, taskbar entry or resizing: it is a panel hanging
            // off the tray icon, not a document window.
            titlebar: None,
            kind: WindowKind::PopUp,
            window_decorations: Some(WindowDecorations::Client),
            // Transparent so the view can draw its own rounded corners.
            window_background: WindowBackgroundAppearance::Transparent,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            focus: true,
            show: true,
            ..Default::default()
        };

        let household = self.household.clone();
        let (window, view) = gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| PopoverView::new(household, window, cx))
        })?;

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
