//! What the user has chosen, and where it is kept between launches.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::{App, Global, WindowAppearance};
use serde::{Deserialize, Serialize};

use crate::autostart;
use crate::theme::{Palette, ThemeId};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeId,
    pub backdrop: Backdrop,
    /// Whether to start when the user logs in. The system holds the entry
    /// that makes this happen; this records that it was asked for.
    pub start_at_login: bool,
    /// How the backdrop was chosen before there were three of them. Read so
    /// an older settings file keeps its meaning; never written.
    #[serde(skip_serializing)]
    solid_background: Option<bool>,
}

/// How much of the desktop shows through the popover.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Backdrop {
    /// Lightly tinted: the desktop's colours and shapes come through.
    #[default]
    Clear,
    /// Heavily tinted: a hint of the desktop's colour, and steadier contrast.
    Frosted,
    /// Opaque: the theme's own background and nothing else.
    Solid,
}

impl Backdrop {
    pub const ALL: [Self; 3] = [Self::Clear, Self::Frosted, Self::Solid];

    pub fn name(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Frosted => "Frosted",
            Self::Solid => "Solid",
        }
    }

    /// The name used in the settings file and in element IDs.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Frosted => "frosted",
            Self::Solid => "solid",
        }
    }
}

impl Settings {
    pub fn new(theme: ThemeId, backdrop: Backdrop) -> Self {
        Self {
            theme,
            backdrop,
            start_at_login: false,
            solid_background: None,
        }
    }

    /// Carries over a choice made in an older version of the settings file.
    fn migrated(mut self) -> Self {
        if self.solid_background.take() == Some(true) {
            self.backdrop = Backdrop::Solid;
        }
        self
    }

    /// `~/Library/Application Support/sonibar/config.toml` on macOS,
    /// `%APPDATA%\sonibar\config.toml` on Windows, and
    /// `~/.config/sonibar/config.toml` on Linux.
    pub fn path() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("sonibar").join("config.toml"))
    }

    /// Reads the settings file. A missing file is not an error; an unreadable
    /// or invalid one is reported and replaced by the defaults, so a bad edit
    /// cannot stop the app from starting.
    pub fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => toml::from_str::<Self>(&text)
                .map(Self::migrated)
                .unwrap_or_else(|error| {
                    tracing::warn!("ignoring invalid settings in {}: {error}", path.display());
                    Self::default()
                }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                tracing::warn!("could not read {}: {error}", path.display());
                Self::default()
            }
        }
    }

    /// Writes the settings file, by way of a temporary file so a crash
    /// part-way through cannot leave a truncated one behind.
    pub fn save(&self, path: &Path) -> Result<()> {
        let text = toml::to_string_pretty(self).context("could not encode the settings")?;
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)
                .with_context(|| format!("could not create {}", directory.display()))?;
        }
        let temporary = path.with_extension("toml.tmp");
        fs::write(&temporary, text)
            .with_context(|| format!("could not write {}", temporary.display()))?;
        fs::rename(&temporary, path)
            .with_context(|| format!("could not replace {}", path.display()))
    }
}

/// The settings in force, held as a GPUI global so any view can read them
/// and be told when they change.
pub struct Appearance {
    settings: Settings,
    /// Where changes are saved. `None` in tests, which must not touch the
    /// user's real settings.
    path: Option<PathBuf>,
}

impl Global for Appearance {}

impl Appearance {
    /// Loads the saved settings and makes them current.
    pub fn init(cx: &mut App) {
        let path = Settings::path();
        let settings = path.as_deref().map(Settings::load).unwrap_or_default();
        // Registered again each launch, so the entry follows the app if it
        // has been moved since.
        if settings.start_at_login
            && let Err(error) = autostart::set(true)
        {
            tracing::warn!("could not refresh start at login: {error:#}");
        }
        Self::install(settings, path, cx);
    }

    /// Makes the given settings current without reading or writing a file.
    pub fn install(settings: Settings, path: Option<PathBuf>, cx: &mut App) {
        cx.set_global(Self { settings, path });
        Self::sync_components(cx);
    }

    pub fn settings(cx: &App) -> Settings {
        cx.try_global::<Self>()
            .map(|appearance| appearance.settings.clone())
            .unwrap_or_default()
    }

    /// The colours of the current theme.
    pub fn palette(cx: &App) -> Palette {
        Self::settings(cx).theme.palette(system_is_dark(cx))
    }

    /// Turns starting at login on or off, with the system and in the
    /// settings. Nothing is changed if the system refuses.
    pub fn set_start_at_login(cx: &mut App, enabled: bool) -> Result<()> {
        // Without a settings file this is a test, which must not register
        // anything with the system it runs on.
        let persistent = cx
            .try_global::<Self>()
            .is_some_and(|appearance| appearance.path.is_some());
        if persistent {
            autostart::set(enabled)?;
        }
        Self::update(cx, |settings| settings.start_at_login = enabled);
        Ok(())
    }

    /// Changes the settings, saves them, and redraws everything.
    pub fn update(cx: &mut App, change: impl FnOnce(&mut Settings)) {
        if !cx.has_global::<Self>() {
            Self::install(Settings::default(), None, cx);
        }
        let appearance = cx.global_mut::<Self>();
        change(&mut appearance.settings);
        if let Some(path) = &appearance.path
            && let Err(error) = appearance.settings.save(path)
        {
            // The choice still applies for this run; it just will not stick.
            tracing::warn!("could not save settings: {error:#}");
        }
        Self::sync_components(cx);
        cx.refresh_windows();
    }

    /// Keeps GPUI Kit's own components (tooltips, focus rings) on the same
    /// side of light and dark as the chosen theme.
    fn sync_components(cx: &mut App) {
        let dark = Self::palette(cx).dark;
        if cx.theme().is_dark() != dark {
            let mode = if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            };
            Theme::change(mode, None, cx);
        }
    }
}

/// Whether the operating system is in dark mode.
pub fn system_is_dark(cx: &App) -> bool {
    matches!(
        cx.window_appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_file(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("sonibar-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        directory.join("nested").join("config.toml")
    }

    #[test]
    fn settings_survive_a_save_and_load() {
        let path = scratch_file("roundtrip");
        let settings = Settings {
            start_at_login: true,
            ..Settings::new(ThemeId::TokyoNight, Backdrop::Frosted)
        };
        settings.save(&path).expect("settings save");

        assert_eq!(Settings::load(&path), settings);
        assert!(!path.with_extension("toml.tmp").exists());
    }

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let path = scratch_file("missing");
        assert_eq!(Settings::load(&path), Settings::default());
        assert_eq!(Settings::default().theme, ThemeId::System);
    }

    #[test]
    fn missing_keys_fall_back_individually() {
        let settings: Settings = toml::from_str("theme = \"nord\"").expect("valid settings");
        assert_eq!(settings, Settings::new(ThemeId::Nord, Backdrop::Clear));
    }

    #[test]
    fn an_older_solid_background_setting_is_carried_over() {
        let path = scratch_file("legacy");
        fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");

        fs::write(&path, "theme = \"nord\"\nsolid_background = true\n").expect("a file");
        let settings = Settings::load(&path);
        assert_eq!(settings, Settings::new(ThemeId::Nord, Backdrop::Solid));

        // Once saved, only the new key is written.
        settings.save(&path).expect("settings save");
        let written = fs::read_to_string(&path).expect("a file");
        assert!(written.contains("backdrop = \"solid\""));
        assert!(!written.contains("solid_background"));

        fs::write(&path, "solid_background = false\n").expect("a file");
        assert_eq!(Settings::load(&path), Settings::default());
    }

    #[test]
    fn an_unknown_theme_or_broken_file_gives_the_defaults() {
        let path = scratch_file("invalid");
        fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");

        fs::write(&path, "theme = \"no-such-theme\"").expect("a file");
        assert_eq!(Settings::load(&path), Settings::default());

        fs::write(&path, "this is not toml = = =").expect("a file");
        assert_eq!(Settings::load(&path), Settings::default());
    }
}
