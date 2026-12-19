//! What the user has chosen, and where it is kept between launches.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::{App, Global, WindowAppearance};
use serde::{Deserialize, Serialize};

use crate::autostart;
use crate::media::MediaItem;
use crate::model::{Scene, SpeakerId};
use crate::theme::{Palette, ThemeId};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeId,
    pub backdrop: Backdrop,
    pub layout: Layout,
    /// Whether to start when the user logs in. The system holds the entry
    /// that makes this happen; this records that it was asked for.
    pub start_at_login: bool,
    /// Whether to say so when a room moves on to another track.
    pub notifications: bool,
    /// Whether the playing track's title is shown beside the menu bar icon,
    /// where the system has room for words there.
    pub menu_bar_title: bool,
    /// The speaker whose room keyboard shortcuts and the tray icon act on.
    /// Without one, they act on whichever room is listed first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_room: Option<String>,
    /// How the backdrop was chosen before there were three of them. Read so
    /// an older settings file keeps its meaning; never written.
    #[serde(skip_serializing)]
    solid_background: Option<bool>,
    pub hotkeys: Hotkeys,
    /// The loudest each speaker may be set from Sonibar, by speaker ID.
    /// A speaker that is not listed has no limit.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub volume_limits: BTreeMap<String, u8>,
    /// Saved groupings, in the order they were saved.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<Scene>,
    /// Things to play kept one click away below the room list, in the order
    /// they were pinned.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<MediaItem>,
}

/// The app style, including its Rooms player and navigation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Layout {
    /// Classic, the room cards it replaced, loads as Modern.
    #[default]
    #[serde(alias = "classic")]
    Modern,
    #[serde(alias = "club-mix", alias = "vinyl")]
    Afterglow,
    TapeDeck,
    #[serde(rename = "skin-98")]
    Skin98,
    Synthwave,
    BlueHour,
    Aurora,
}

impl Layout {
    pub const ALL: [Self; 7] = [
        Self::Modern,
        Self::Afterglow,
        Self::TapeDeck,
        Self::Skin98,
        Self::Synthwave,
        Self::BlueHour,
        Self::Aurora,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Modern => "Modern",
            Self::Afterglow => "Afterglow",
            Self::TapeDeck => "Tape Deck",
            Self::Skin98 => "Skin ’98",
            Self::Synthwave => "Synthwave",
            Self::BlueHour => "Blue Hour",
            Self::Aurora => "Aurora",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Modern => "modern",
            Self::Afterglow => "afterglow",
            Self::TapeDeck => "tape-deck",
            Self::Skin98 => "skin-98",
            Self::Synthwave => "synthwave",
            Self::BlueHour => "blue-hour",
            Self::Aurora => "aurora",
        }
    }
}

/// Keyboard shortcuts that work whatever application is in front.
///
/// Each is written as modifiers and a key joined by `+`, such as
/// `ctrl+alt+Space`; an empty one is not registered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub enabled: bool,
    pub play_pause: String,
    pub next: String,
    pub previous: String,
    pub volume_up: String,
    pub volume_down: String,
    /// Set while a shortcut is being chosen in Settings, when none of them
    /// is registered. Never written down.
    #[serde(skip)]
    pub choosing: bool,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            enabled: false,
            play_pause: "ctrl+alt+Space".to_owned(),
            next: "ctrl+alt+ArrowRight".to_owned(),
            previous: "ctrl+alt+ArrowLeft".to_owned(),
            volume_up: "ctrl+alt+ArrowUp".to_owned(),
            volume_down: "ctrl+alt+ArrowDown".to_owned(),
            choosing: false,
        }
    }
}

/// The lowest a volume limit can be set, so a slip cannot silence a room.
pub const LOWEST_VOLUME_LIMIT: u8 = 10;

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
            ..Self::default()
        }
    }

    /// The loudest a speaker may be set; 100 when it has no limit.
    pub fn volume_limit(&self, speaker: &SpeakerId) -> u8 {
        self.volume_limits
            .get(&speaker.0)
            .map_or(100, |limit| (*limit).clamp(LOWEST_VOLUME_LIMIT, 100))
    }

    /// Sets a speaker's volume limit. A limit of 100 is no limit, and is
    /// not kept.
    pub fn set_volume_limit(&mut self, speaker: &SpeakerId, limit: u8) {
        if limit >= 100 {
            self.volume_limits.remove(&speaker.0);
        } else {
            self.volume_limits
                .insert(speaker.0.clone(), limit.max(LOWEST_VOLUME_LIMIT));
        }
    }

    /// Saves a scene, replacing any other with the same name. Saving the
    /// rooms again does not forget what the scene was set to play.
    pub fn save_scene(&mut self, mut scene: Scene) {
        if let Some(at) = self
            .scenes
            .iter()
            .position(|saved| saved.name == scene.name)
        {
            let replaced = self.scenes.remove(at);
            scene.plays = scene.plays.or(replaced.plays);
        }
        self.scenes.push(scene);
    }

    /// Whether something is pinned below the room list.
    pub fn is_pinned(&self, item: &MediaItem) -> bool {
        self.pins.iter().any(|pin| pin.uri == item.uri)
    }

    /// Pins something to play below the room list, or takes it down again.
    pub fn toggle_pin(&mut self, item: &MediaItem) {
        if self.is_pinned(item) {
            self.pins.retain(|pin| pin.uri != item.uri);
        } else {
            self.pins.push(item.clone());
        }
    }

    /// Sets what a saved scene starts playing, or with `None` that it leaves
    /// the music alone.
    pub fn set_scene_plays(&mut self, name: &str, plays: Option<MediaItem>) {
        if let Some(scene) = self.scenes.iter_mut().find(|scene| scene.name == name) {
            scene.plays = plays;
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

    pub fn layout(cx: &App) -> Layout {
        cx.try_global::<Self>()
            .map(|a| a.settings.layout)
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
        let dark = Self::layout(cx) != Layout::Modern || Self::palette(cx).dark;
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
            layout: Layout::Afterglow,
            start_at_login: true,
            ..Settings::new(ThemeId::TokyoNight, Backdrop::Frosted)
        };
        settings.save(&path).expect("settings save");

        assert_eq!(Settings::load(&path), settings);
        assert!(!path.with_extension("toml.tmp").exists());
    }

    #[test]
    fn retired_layout_loads_as_afterglow_without_losing_preferences() {
        for retired in ["club-mix", "vinyl"] {
            let settings: Settings =
                toml::from_str(&format!("layout = '{retired}'\ntheme = 'nord'"))
                    .expect("legacy layout");
            assert_eq!(settings.layout, Layout::Afterglow);
            assert_eq!(settings.theme, ThemeId::Nord);
            assert_eq!(
                toml::Value::try_from(&settings).expect("converted settings")["layout"].as_str(),
                Some("afterglow")
            );
        }
    }

    #[test]
    fn classic_and_missing_layouts_load_as_modern_and_every_layout_round_trips() {
        let old: Settings = toml::from_str("theme = 'nord'").expect("old settings");
        assert_eq!(old.layout, Layout::Modern);
        let classic: Settings =
            toml::from_str("layout = 'classic'\ntheme = 'nord'").expect("classic settings");
        assert_eq!(classic.layout, Layout::Modern);
        assert_eq!(classic.theme, ThemeId::Nord);
        assert_eq!(
            toml::Value::try_from(&classic).expect("converted settings")["layout"].as_str(),
            Some("modern")
        );
        for layout in Layout::ALL {
            let settings: Settings =
                toml::from_str(&format!("layout = '{}'", layout.slug())).expect("layout");
            assert_eq!(settings.layout, layout);
            let saved = toml::to_string(&settings).expect("serialize");
            assert_eq!(
                toml::from_str::<Settings>(&saved).expect("deserialize"),
                settings
            );
        }
    }

    #[test]
    fn scenes_limits_and_shortcuts_survive_a_save_and_load() {
        use crate::model::SceneRoom;

        let path = scratch_file("everything");
        let mut settings = Settings::new(ThemeId::Nord, Backdrop::Solid);
        settings.notifications = true;
        settings.default_room = Some("RINCON_A".into());
        settings.hotkeys.enabled = true;
        settings.hotkeys.next = "cmd+shift+KeyN".into();
        settings.set_volume_limit(&SpeakerId("RINCON_A".into()), 60);
        settings.save_scene(Scene {
            name: "Downstairs".into(),
            rooms: vec![
                SceneRoom {
                    id: "RINCON_A".into(),
                    volume: 20,
                },
                SceneRoom {
                    id: "RINCON_B".into(),
                    volume: 14,
                },
            ],
            plays: None,
        });
        // A scene with something to play, saved before one without.
        settings.save_scene(Scene {
            name: "Breakfast".into(),
            rooms: vec![SceneRoom {
                id: "RINCON_B".into(),
                volume: 18,
            }],
            plays: Some(MediaItem {
                title: "Morning Radio".into(),
                description: Some("TuneIn".into()),
                uri: "x-sonosapi-stream:s1234?sid=254".into(),
                metadata: "<DIDL-Lite><item id=\"F\"/></DIDL-Lite>".into(),
                ..MediaItem::default()
            }),
        });
        settings.save(&path).expect("settings save");

        assert_eq!(Settings::load(&path), settings);
    }

    #[test]
    fn volume_limits_are_kept_within_reason() {
        let mut settings = Settings::default();
        let speaker = SpeakerId("RINCON_A".into());
        assert_eq!(settings.volume_limit(&speaker), 100);

        settings.set_volume_limit(&speaker, 3);
        assert_eq!(settings.volume_limit(&speaker), LOWEST_VOLUME_LIMIT);
        settings.set_volume_limit(&speaker, 55);
        assert_eq!(settings.volume_limit(&speaker), 55);
        // No limit is not written down at all.
        settings.set_volume_limit(&speaker, 100);
        assert!(settings.volume_limits.is_empty());
    }

    #[test]
    fn pins_are_kept_in_order_and_taken_down_again() {
        let item = |title: &str| MediaItem {
            title: title.into(),
            uri: format!("x-test:{title}"),
            ..MediaItem::default()
        };
        let path = scratch_file("pins");
        let mut settings = Settings::default();
        settings.toggle_pin(&item("Radio"));
        settings.toggle_pin(&item("Album"));
        assert!(settings.is_pinned(&item("Radio")));
        settings.save(&path).expect("settings save");
        assert_eq!(Settings::load(&path).pins, [item("Radio"), item("Album")]);

        settings.toggle_pin(&item("Radio"));
        assert_eq!(settings.pins, [item("Album")]);
    }

    #[test]
    fn saving_a_scene_again_replaces_it() {
        let mut settings = Settings::default();
        let scene = |volume| Scene {
            name: "Evening".into(),
            rooms: vec![crate::model::SceneRoom {
                id: "RINCON_A".into(),
                volume,
            }],
            plays: None,
        };
        settings.save_scene(scene(10));
        settings.save_scene(scene(30));
        assert_eq!(settings.scenes, [scene(30)]);

        // What it plays is set apart from its rooms, and outlives them
        // being saved again.
        let radio = MediaItem {
            title: "Radio".into(),
            uri: "x-rincon-mp3radio://example.invalid/stream".into(),
            ..MediaItem::default()
        };
        settings.set_scene_plays("Evening", Some(radio.clone()));
        settings.save_scene(scene(40));
        assert_eq!(settings.scenes[0].plays, Some(radio));
        assert_eq!(settings.scenes[0].rooms[0].volume, 40);
        settings.set_scene_plays("Evening", None);
        assert_eq!(settings.scenes, [scene(40)]);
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
