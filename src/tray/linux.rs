//! Tray backend for Linux, speaking StatusNotifierItem over D-Bus via `ksni`.
//!
//! This works on KDE, and on GNOME, Sway, Hyprland and others through their
//! usual tray support (the AppIndicator extension, waybar, and so on). `ksni`
//! runs its own service thread, so the callbacks below only forward events.

use anyhow::{Context as _, Result};
use gpui_kit::{Bounds, Pixels, point, px, size};
use ksni::blocking::TrayMethods as _;

use super::{IconRect, TrayEvent, icon};

pub struct PlatformTray {
    // Dropping the handle would leave the service running with nothing able
    // to stop it, so it is held for the life of the app.
    handle: ksni::blocking::Handle<Item>,
}

impl PlatformTray {
    pub fn install(events: async_channel::Sender<TrayEvent>) -> Result<Self> {
        let item = Item {
            events,
            playing: false,
            tooltip: "Sonibar".to_owned(),
        };
        let handle = item.spawn().context(
            "failed to register a tray icon; this desktop needs StatusNotifierItem support \
             (on GNOME, install the AppIndicator extension)",
        )?;
        Ok(Self { handle })
    }

    /// A StatusNotifierItem has a title, but trays show it as a tooltip or
    /// not at all, so there is nowhere to put the track.
    pub fn set_title(&mut self, _title: Option<&str>) {}

    pub fn set_status(&mut self, playing: bool, tooltip: &str) {
        let tooltip = tooltip.to_owned();
        // `None` only once the service has shut down, when there is no icon
        // left to change.
        let _ = self.handle.update(move |item: &mut Item| {
            item.playing = playing;
            item.tooltip = tooltip;
        });
    }

    /// X11 trays pass the click position; Wayland ones pass zeroes because
    /// clients are not told where anything is on screen.
    pub fn anchor(&self, reported: Option<IconRect>) -> Option<Bounds<Pixels>> {
        let rect = reported.filter(|rect| rect.x != 0.0 || rect.y != 0.0)?;
        Some(Bounds::new(
            point(px(rect.x as f32), px(rect.y as f32)),
            size(px(rect.width as f32), px(rect.height as f32)),
        ))
    }
}

struct Item {
    events: async_channel::Sender<TrayEvent>,
    playing: bool,
    tooltip: String,
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        env!("CARGO_PKG_NAME").into()
    }

    fn title(&self) -> String {
        "Sonibar".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        // Hosts pick the closest size, so offer the common panel heights.
        [22, 32, 48]
            .into_iter()
            .map(|size| pixmap(size, self.playing))
            .collect()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.tooltip.clone(),
            ..Default::default()
        }
    }

    fn scroll(&mut self, delta: i32, orientation: ksni::Orientation) {
        // Hosts differ in how much one notch is worth, so only its direction
        // is used. Away from the user is up.
        if matches!(orientation, ksni::Orientation::Vertical) && delta != 0 {
            let _ = self.events.try_send(TrayEvent::Scroll(delta.signum()));
        }
    }

    fn activate(&mut self, x: i32, y: i32) {
        let rect = IconRect {
            x: f64::from(x),
            y: f64::from(y),
            width: 0.0,
            height: 0.0,
        };
        let _ = self.events.try_send(TrayEvent::Toggle(Some(rect)));
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;

        vec![
            // Some hosts (notably GNOME's) only ever show the menu and never
            // send `activate`, so the popover must be reachable from here.
            StandardItem {
                label: "Show Sonibar".into(),
                activate: Box::new(|item: &mut Self| {
                    let _ = item.events.try_send(TrayEvent::Toggle(None));
                }),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
            StandardItem {
                label: "Quit Sonibar".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|item: &mut Self| {
                    let _ = item.events.try_send(TrayEvent::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Renders the glyph in the ARGB byte order StatusNotifierItem expects.
fn pixmap(size: u32, playing: bool) -> ksni::Icon {
    let mut data = icon::render_state(size, [255, 255, 255], playing).rgba;
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.rotate_right(1);
    }
    ksni::Icon {
        width: size as i32,
        height: size as i32,
        data,
    }
}
