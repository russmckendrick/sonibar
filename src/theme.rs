//! Colour themes.
//!
//! A theme is six colours. Everything the popover draws is derived from them
//! in `ui::glass`, so adding a theme means adding one entry to [`THEMES`].
//!
//! The named themes use the palettes published by their authors; see the
//! README for attribution.

use serde::{Deserialize, Serialize};

/// The colours a theme supplies, as `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    /// The popover's own colour, laid over the blurred desktop.
    pub background: u32,
    /// Raised surfaces: cards and tiles.
    pub surface: u32,
    pub text: u32,
    /// The one colour used to mark what is playing or selected.
    pub accent: u32,
    /// Text and icons drawn on top of the accent.
    pub on_accent: u32,
}

/// Which theme the user picked. Stored in the settings file by its
/// kebab-case name, so variants can be reordered but not renamed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeId {
    /// Neutral greys that follow the operating system's light or dark mode.
    #[default]
    System,
    CatppuccinLatte,
    CatppuccinMocha,
    Dracula,
    GruvboxDark,
    GruvboxLight,
    Nord,
    OneDark,
    RosePine,
    SolarizedDark,
    SolarizedLight,
    TokyoNight,
}

/// Every theme, in the order the settings page lists them.
pub const THEMES: [ThemeId; 12] = [
    ThemeId::System,
    ThemeId::CatppuccinLatte,
    ThemeId::CatppuccinMocha,
    ThemeId::Dracula,
    ThemeId::GruvboxDark,
    ThemeId::GruvboxLight,
    ThemeId::Nord,
    ThemeId::OneDark,
    ThemeId::RosePine,
    ThemeId::SolarizedDark,
    ThemeId::SolarizedLight,
    ThemeId::TokyoNight,
];

const SYSTEM_LIGHT: Palette = Palette {
    dark: false,
    background: 0xF3F3F1,
    surface: 0xFFFFFF,
    text: 0x1D1D1B,
    accent: 0xD4552B,
    on_accent: 0xFFFFFF,
};

const SYSTEM_DARK: Palette = Palette {
    dark: true,
    background: 0x1C1C1E,
    surface: 0x2E2E31,
    text: 0xF2F2F0,
    accent: 0xF0764A,
    on_accent: 0x1C1C1E,
};

// Each app style supplies its display colours and the base material
// that Glass tints with the user's colour theme across all pages.
pub(crate) const SUNSET: Palette = Palette {
    dark: true,
    background: 0x1A1322,
    surface: 0x382C40,
    text: 0xFFF7FA,
    accent: 0xFFA37E,
    on_accent: 0x25132A,
};
pub(crate) const TWILIGHT: Palette = Palette {
    dark: true,
    background: 0x10132E,
    surface: 0x32325A,
    text: 0xFFF9FF,
    accent: 0xBAB8FF,
    on_accent: 0x151135,
};
pub(crate) const AURORA: Palette = Palette {
    dark: true,
    background: 0x061820,
    surface: 0x133946,
    text: 0xEDFCFF,
    accent: 0x60F4CD,
    on_accent: 0x08272D,
};
pub(crate) const LABEL: Palette = Palette {
    dark: false,
    background: 0xF9EACD,
    surface: 0xE6D7BA,
    text: 0x262029,
    accent: 0xA23C23,
    on_accent: 0xFFF4DD,
};
pub(crate) const NEON: Palette = Palette {
    dark: true,
    background: 0x100A26,
    surface: 0x302057,
    text: 0xFFF3FF,
    accent: 0x5DFBFF,
    on_accent: 0x0A1230,
};
pub(crate) const MAGENTA: Palette = Palette {
    accent: 0xFF65CF,
    ..NEON
};
pub(crate) const DECK: Palette = Palette {
    dark: true,
    background: 0x30312F,
    surface: 0x575855,
    text: 0xF6F5EF,
    accent: 0xFF793E,
    on_accent: 0x211713,
};
pub(crate) const STEEL: Palette = Palette {
    dark: true,
    background: 0x262736,
    surface: 0x50546C,
    text: 0xF1F1FC,
    accent: 0xFFBF52,
    on_accent: 0x181927,
};
pub(crate) const PHOSPHOR: Palette = Palette {
    dark: true,
    background: 0x080F11,
    surface: 0x15302A,
    text: 0x72FF80,
    accent: 0x72FF80,
    on_accent: 0x0A1310,
};

impl ThemeId {
    pub fn name(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::CatppuccinLatte => "Catppuccin Latte",
            Self::CatppuccinMocha => "Catppuccin Mocha",
            Self::Dracula => "Dracula",
            Self::GruvboxDark => "Gruvbox Dark",
            Self::GruvboxLight => "Gruvbox Light",
            Self::Nord => "Nord",
            Self::OneDark => "One Dark",
            Self::RosePine => "Rosé Pine",
            Self::SolarizedDark => "Solarized Dark",
            Self::SolarizedLight => "Solarized Light",
            Self::TokyoNight => "Tokyo Night",
        }
    }

    /// The name used in the settings file and in element IDs.
    pub fn slug(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::CatppuccinLatte => "catppuccin-latte",
            Self::CatppuccinMocha => "catppuccin-mocha",
            Self::Dracula => "dracula",
            Self::GruvboxDark => "gruvbox-dark",
            Self::GruvboxLight => "gruvbox-light",
            Self::Nord => "nord",
            Self::OneDark => "one-dark",
            Self::RosePine => "rose-pine",
            Self::SolarizedDark => "solarized-dark",
            Self::SolarizedLight => "solarized-light",
            Self::TokyoNight => "tokyo-night",
        }
    }

    /// The theme's colours. Only [`ThemeId::System`] depends on whether the
    /// operating system is in dark mode.
    pub fn palette(self, system_is_dark: bool) -> Palette {
        match self {
            Self::System if system_is_dark => SYSTEM_DARK,
            Self::System => SYSTEM_LIGHT,
            Self::CatppuccinLatte => Palette {
                dark: false,
                background: 0xEFF1F5,
                surface: 0xDCE0E8,
                text: 0x4C4F69,
                accent: 0x8839EF,
                on_accent: 0xEFF1F5,
            },
            Self::CatppuccinMocha => Palette {
                dark: true,
                background: 0x1E1E2E,
                surface: 0x313244,
                text: 0xCDD6F4,
                accent: 0xCBA6F7,
                on_accent: 0x1E1E2E,
            },
            Self::Dracula => Palette {
                dark: true,
                background: 0x282A36,
                surface: 0x44475A,
                text: 0xF8F8F2,
                accent: 0xBD93F9,
                on_accent: 0x282A36,
            },
            Self::GruvboxDark => Palette {
                dark: true,
                background: 0x282828,
                surface: 0x3C3836,
                text: 0xEBDBB2,
                accent: 0xFE8019,
                on_accent: 0x282828,
            },
            Self::GruvboxLight => Palette {
                dark: false,
                background: 0xFBF1C7,
                surface: 0xEBDBB2,
                text: 0x3C3836,
                accent: 0xD65D0E,
                on_accent: 0xFBF1C7,
            },
            Self::Nord => Palette {
                dark: true,
                background: 0x2E3440,
                surface: 0x3B4252,
                text: 0xECEFF4,
                accent: 0x88C0D0,
                on_accent: 0x2E3440,
            },
            Self::OneDark => Palette {
                dark: true,
                background: 0x282C34,
                surface: 0x353B45,
                text: 0xABB2BF,
                accent: 0x61AFEF,
                on_accent: 0x282C34,
            },
            Self::RosePine => Palette {
                dark: true,
                background: 0x191724,
                surface: 0x26233A,
                text: 0xE0DEF4,
                accent: 0xEBBCBA,
                on_accent: 0x191724,
            },
            Self::SolarizedDark => Palette {
                dark: true,
                background: 0x002B36,
                surface: 0x073642,
                text: 0x93A1A1,
                accent: 0x268BD2,
                on_accent: 0xFDF6E3,
            },
            Self::SolarizedLight => Palette {
                dark: false,
                background: 0xFDF6E3,
                surface: 0xEEE8D5,
                // Solarized's own body text (base00/base01) falls short of
                // 4.5:1 on its surface colour, so the darker base02 is used.
                text: 0x073642,
                accent: 0x268BD2,
                on_accent: 0xFDF6E3,
            },
            Self::TokyoNight => Palette {
                dark: true,
                background: 0x1A1B26,
                surface: 0x24283B,
                text: 0xC0CAF5,
                accent: 0x7AA2F7,
                on_accent: 0x1A1B26,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Relative luminance, per WCAG 2.
    fn luminance(colour: u32) -> f64 {
        let channel = |shift: u32| {
            let value = f64::from((colour >> shift) & 0xFF) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn palettes() -> Vec<(String, Palette)> {
        THEMES
            .into_iter()
            .flat_map(|theme| {
                [false, true].map(|dark| {
                    (
                        format!("{} (system dark: {dark})", theme.name()),
                        theme.palette(dark),
                    )
                })
            })
            .collect()
    }

    #[test]
    fn player_text_and_controls_contrast_with_their_material() {
        for palette in [
            SUNSET, LABEL, NEON, MAGENTA, DECK, STEEL, PHOSPHOR, TWILIGHT, AURORA,
        ] {
            assert!(contrast(palette.text, palette.background) >= 4.5);
            assert!(contrast(palette.on_accent, palette.accent) >= 4.5);
        }
    }

    #[test]
    fn every_theme_is_listed_once_with_unique_names() {
        let slugs: HashSet<_> = THEMES.iter().map(|theme| theme.slug()).collect();
        let names: HashSet<_> = THEMES.iter().map(|theme| theme.name()).collect();
        assert_eq!(slugs.len(), THEMES.len());
        assert_eq!(names.len(), THEMES.len());
    }

    #[test]
    fn slugs_match_the_names_used_in_the_settings_file() {
        for theme in THEMES {
            let stored = toml::Value::try_from(theme).expect("a theme serialises");
            assert_eq!(stored.as_str(), Some(theme.slug()));
        }
    }

    #[test]
    fn only_the_system_theme_follows_the_operating_system() {
        for theme in THEMES {
            let follows = theme.palette(false) != theme.palette(true);
            assert_eq!(follows, theme == ThemeId::System, "{}", theme.name());
        }
    }

    #[test]
    fn dark_flag_matches_the_background() {
        for (name, palette) in palettes() {
            assert_eq!(palette.dark, luminance(palette.background) < 0.2, "{name}");
        }
    }

    #[test]
    fn text_is_readable_on_backgrounds_and_surfaces() {
        // 4.5:1 is the WCAG AA minimum for body text.
        for (name, palette) in palettes() {
            for (what, under) in [
                ("background", palette.background),
                ("surface", palette.surface),
            ] {
                let ratio = contrast(palette.text, under);
                assert!(ratio >= 4.5, "{name}: text on {what} is only {ratio:.2}:1");
            }
        }
    }

    #[test]
    fn accent_buttons_are_readable() {
        // 3:1 is the WCAG minimum for icons and large text.
        for (name, palette) in palettes() {
            let on = contrast(palette.on_accent, palette.accent);
            assert!(on >= 3.0, "{name}: icon on accent is only {on:.2}:1");
            let against = contrast(palette.accent, palette.background);
            assert!(
                against >= 3.0,
                "{name}: accent on background is only {against:.2}:1"
            );
        }
    }
}
