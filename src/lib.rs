//! Sonibar: Sonos controls in the menu bar / system tray.
//!
//! Sonibar is an unofficial, independent project. It is not affiliated with,
//! endorsed by or sponsored by Sonos, Inc.

pub mod alarms;
pub mod announce;
pub mod assets;
pub mod autostart;
pub mod diagram;
pub mod hotkeys;
pub mod household;
pub mod http;
pub mod media;
pub mod model;
pub mod network;
pub mod placement;
pub mod queue;
pub mod recents;
pub mod settings;
pub mod shell;
pub mod sonos;
pub mod sound;
pub mod theme;
pub mod tray;
pub mod ui;
pub mod update;
pub mod xml;

use gpui_kit::{ActivationPolicy, QuitMode};
use tracing_subscriber::EnvFilter;

/// Runs the app until the user quits it.
pub fn run() {
    // Quiet by default; set e.g. `RUST_LOG=sonibar=debug,sonos_sdk=debug` to diagnose.
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")),
        )
        .with_writer(std::io::stderr)
        .init();

    gpui_kit::application()
        .with_assets(assets::AppAssets)
        // The app has no windows most of the time; only "Quit" ends it.
        .with_quit_mode(QuitMode::Explicit)
        .run(|cx| {
            gpui_kit::init(cx);
            settings::Appearance::init(cx);
            // On macOS: no Dock icon and no app menu, just the status item.
            cx.set_activation_policy(ActivationPolicy::Accessory);

            match shell::Shell::start(cx) {
                // The shell owns the tray icon; it lives until the process exits.
                Ok(shell) => std::mem::forget(shell),
                Err(error) => {
                    tracing::error!("failed to start: {error:#}");
                    cx.quit();
                }
            }
        });
}
