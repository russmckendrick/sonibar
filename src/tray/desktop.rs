//! Tray backend for macOS and Windows, built on `tray-icon`.

use anyhow::{Context as _, Result};
use gpui_kit::{Bounds, Pixels};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::{IconRect, TrayEvent, icon};

const QUIT_ID: &str = "quit";

pub struct PlatformTray {
    // Read on macOS to locate the status item; elsewhere it is only held so
    // the icon stays in the tray.
    tray: TrayIcon,
    /// Whether the icon is drawn as playing, so it is only redrawn on change.
    playing: bool,
}

/// The icon's image for a household that is or is not playing.
fn image(playing: bool) -> Result<Icon> {
    // A template image on macOS is recoloured by the system to suit the
    // menu bar. Windows draws the pixels as given, and its taskbar is dark
    // by default, so the glyph is white there.
    let colour = if cfg!(target_os = "macos") {
        [0, 0, 0]
    } else {
        [255, 255, 255]
    };
    let image = icon::render_state(44, colour, playing);
    Icon::from_rgba(image.rgba, image.size, image.size)
        .context("failed to create the tray icon image")
}

impl PlatformTray {
    pub fn install(events: async_channel::Sender<TrayEvent>) -> Result<Self> {
        let menu = Menu::new();
        menu.append(&MenuItem::with_id(QUIT_ID, "Quit Sonibar", true, None))
            .context("failed to build the tray menu")?;

        let icon = image(false)?;

        let builder = TrayIconBuilder::new().with_tooltip("Sonibar");
        #[cfg(target_os = "macos")]
        let builder = builder.with_icon_templated(icon);
        #[cfg(not(target_os = "macos"))]
        let builder = builder.with_icon(icon);

        let tray = builder
            .with_menu(Box::new(menu))
            // Left click opens the popover; the menu is for right click.
            .with_menu_on_left_click(false)
            .build()
            .context("failed to add the tray icon")?;

        // Both handlers run on the main thread inside the platform's event
        // dispatch, so they only forward: the receiving task does the work
        // once GPUI is free to update its state.
        let clicks = events.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                let rect = IconRect {
                    x: rect.position.x,
                    y: rect.position.y,
                    width: f64::from(rect.size.width),
                    height: f64::from(rect.size.height),
                };
                let _ = clicks.try_send(TrayEvent::Toggle(Some(rect)));
            }
        }));
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if event.id() == QUIT_ID {
                let _ = events.try_send(TrayEvent::Quit);
            }
        }));

        Ok(Self {
            tray,
            playing: false,
        })
    }

    pub fn set_title(&mut self, title: Option<&str>) {
        // The notification area on Windows has no room for words.
        if cfg!(target_os = "macos") {
            self.tray.set_title(title);
        }
    }

    pub fn set_status(&mut self, playing: bool, tooltip: &str) {
        if let Err(error) = self.tray.set_tooltip(Some(tooltip)) {
            tracing::debug!("could not set the tray tooltip: {error}");
        }
        if playing == self.playing {
            return;
        }
        self.playing = playing;
        let drawn = image(playing).and_then(|icon| {
            #[cfg(target_os = "macos")]
            let set = self.tray.set_icon_templated(Some(icon));
            #[cfg(not(target_os = "macos"))]
            let set = self.tray.set_icon(Some(icon));
            set.context("failed to change the tray icon")
        });
        if let Err(error) = drawn {
            tracing::debug!("{error:#}");
        }
    }

    /// The status item's frame, read from AppKit in points.
    ///
    /// `tray-icon` reports the rectangle multiplied by the backing scale of
    /// whichever screen the menu bar is on, which cannot be undone without
    /// knowing that scale. AppKit's own frame needs no conversion beyond
    /// flipping the Y axis: AppKit measures up from the bottom of the primary
    /// screen, GPUI measures down from its top.
    #[cfg(target_os = "macos")]
    pub fn anchor(&self, _reported: Option<IconRect>) -> Option<Bounds<Pixels>> {
        use gpui_kit::{point, px, size};
        use objc2::MainThreadMarker;
        use objc2_app_kit::NSScreen;

        let mtm = MainThreadMarker::new()?;
        let frame = self.tray.ns_status_item()?.button(mtm)?.window()?.frame();
        let primary_height = NSScreen::screens(mtm).firstObject()?.frame().size.height;

        Some(Bounds::new(
            point(
                px(frame.origin.x as f32),
                px((primary_height - frame.origin.y - frame.size.height) as f32),
            ),
            size(px(frame.size.width as f32), px(frame.size.height as f32)),
        ))
    }

    /// Converts the icon's physical-pixel rectangle to logical coordinates.
    ///
    /// GPUI expresses each monitor's bounds in that monitor's own logical
    /// pixels, so the rectangle is divided by the DPI scale of the monitor the
    /// icon is on.
    #[cfg(target_os = "windows")]
    pub fn anchor(&self, reported: Option<IconRect>) -> Option<Bounds<Pixels>> {
        use gpui_kit::{point, px, size};
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
        use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

        let rect = reported?;
        let centre = POINT {
            x: (rect.x + rect.width / 2.0) as i32,
            y: (rect.y + rect.height / 2.0) as i32,
        };

        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        // SAFETY: `MonitorFromPoint` takes a point by value and, with
        // `MONITOR_DEFAULTTONEAREST`, always returns a valid monitor handle.
        // `GetDpiForMonitor` writes to the two `u32`s, which outlive the call.
        let result = unsafe {
            let monitor = MonitorFromPoint(centre, MONITOR_DEFAULTTONEAREST);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y)
        };
        let scale = if result == 0 && dpi_x > 0 {
            f64::from(dpi_x) / 96.0
        } else {
            1.0
        };

        Some(Bounds::new(
            point(px((rect.x / scale) as f32), px((rect.y / scale) as f32)),
            size(
                px((rect.width / scale) as f32),
                px((rect.height / scale) as f32),
            ),
        ))
    }
}
