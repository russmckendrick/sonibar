//! The system tray / menu bar item.
//!
//! GPUI has no tray API, so each platform uses the mechanism native to it:
//! `NSStatusItem` on macOS and the notification area on Windows (both through
//! `tray-icon`), and the StatusNotifierItem D-Bus protocol on Linux (through
//! `ksni`). Every backend reports the same [`TrayEvent`]s.

use gpui_kit::{Bounds, Pixels};

mod icon;

#[cfg(not(target_os = "linux"))]
#[path = "desktop.rs"]
mod platform;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;

/// The tray icon's position as the platform reported it with the click.
///
/// The units differ per platform (physical pixels on Windows, a click point on
/// Linux), so this is only meaningful to [`Tray::anchor`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrayEvent {
    /// The icon was clicked: show or hide the popover.
    Toggle(Option<IconRect>),
    /// "Quit" was chosen from the icon's menu.
    Quit,
    /// The pointer's wheel was turned over the icon, by this many notches:
    /// positive for up. Only Linux trays report it.
    Scroll(i32),
}

/// Keeps the tray icon alive. Dropping it removes the icon.
pub struct Tray {
    inner: platform::PlatformTray,
}

impl Tray {
    /// Adds the icon to the tray. Must be called on the main thread, after
    /// the application has finished launching.
    pub fn install(events: async_channel::Sender<TrayEvent>) -> anyhow::Result<Self> {
        Ok(Self {
            inner: platform::PlatformTray::install(events)?,
        })
    }

    /// Where the icon is on screen, in GPUI's logical screen coordinates, so
    /// the popover can be placed next to it. `None` when the platform cannot
    /// say (Wayland never reveals it).
    pub fn anchor(&self, reported: Option<IconRect>) -> Option<Bounds<Pixels>> {
        self.inner.anchor(reported)
    }

    /// Shows whether anything is playing, and says what when the pointer
    /// rests on the icon.
    pub fn set_status(&mut self, playing: bool, tooltip: &str) {
        self.inner.set_status(playing, tooltip);
    }

    /// Puts words beside the icon, or with `None` takes them away. Only the
    /// macOS menu bar has room for them; elsewhere this does nothing.
    pub fn set_title(&mut self, title: Option<&str>) {
        self.inner.set_title(title);
    }

    /// Whether [`Tray::set_title`] shows anything on this system.
    pub const SHOWS_TITLE: bool = cfg!(target_os = "macos");
}
