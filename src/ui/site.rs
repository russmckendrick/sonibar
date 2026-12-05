//! The popover's colours as a stylesheet, for the project's web page.
//!
//! The page in `site/` draws a working model of the popover. Rather than keep
//! a copy of the themes and of how the glass is derived from them, it loads
//! what this module writes, so the two cannot drift apart.
//!
//! The files are committed, so that publishing the page needs no build. After
//! changing a theme or the glass, write them again; a test fails until then:
//!
//! ```bash
//! cargo run --example site-styles
//! ```

use gpui_kit::{Hsla, Rgba};

use super::glass::Glass;
use crate::settings::Backdrop;
use crate::theme::{Palette, THEMES, ThemeId};

/// Every custom property a theme sets, in the order they are written.
const PROPERTIES: [&str; 20] = [
    "--bg",
    "--surface",
    "--text",
    "--text-dim",
    "--text-faint",
    "--tint",
    "--edge",
    "--sheen",
    "--panel",
    "--panel-edge",
    "--control",
    "--control-hover",
    "--control-active",
    "--divider",
    "--shadow",
    "--danger",
    "--accent",
    "--on-accent",
    "--accent-wash",
    "--accent-text",
];

fn hex(colour: u32) -> String {
    format!("#{colour:06x}")
}

fn css(colour: Hsla) -> String {
    let colour: Rgba = colour.into();
    let channel = |value: f32| (value * 255.0).round() as u8;
    let (r, g, b) = (channel(colour.r), channel(colour.g), channel(colour.b));
    if colour.a >= 0.999 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        // Two decimal places are finer than the eye; trailing zeros go.
        let alpha = format!("{:.2}", colour.a);
        let alpha = alpha.trim_end_matches('0').trim_end_matches('.');
        format!("rgb({r} {g} {b} / {alpha})")
    }
}

/// The declarations for one palette on one backdrop, as the app draws it on
/// a desktop that blurs behind windows.
fn declarations(palette: Palette, backdrop: Backdrop) -> String {
    let glass = Glass::resolve(palette, backdrop, true);
    let values = [
        hex(palette.background),
        hex(palette.surface),
        css(glass.text),
        css(glass.text_dim),
        css(glass.text_faint),
        css(glass.tint),
        css(glass.edge),
        css(glass.sheen),
        css(glass.panel),
        css(glass.panel_edge),
        css(glass.control),
        css(glass.control_hover),
        css(glass.control_active),
        css(glass.divider),
        css(glass.shadow),
        css(glass.danger),
        css(glass.accent),
        css(glass.on_accent),
        css(glass.accent_wash),
        css(glass.accent_text),
    ];
    let scheme = if palette.dark { "dark" } else { "light" };
    let mut out = format!("color-scheme: {scheme};");
    for (property, value) in PROPERTIES.iter().zip(values) {
        out.push_str(&format!(" {property}: {value};"));
    }
    out
}

/// The three colours a theme's tile shows in the theme picker.
fn swatch(palette: Palette) -> String {
    format!(
        "--b: {}; --t: {}; --a: {};",
        hex(palette.background),
        hex(palette.text),
        hex(palette.accent)
    )
}

/// The stylesheet: every theme on every backdrop, chosen by the `data-theme`
/// and `data-backdrop` attributes of the root element.
pub fn stylesheet() -> String {
    let mut out = String::from(
        "/* Generated from src/theme.rs and src/ui/glass.rs by\n   \
         `cargo run --example site-styles`. Do not edit. */\n\n",
    );

    // Registered as colours so a change of theme can be animated.
    for property in PROPERTIES {
        out.push_str(&format!(
            "@property {property} {{ syntax: '<color>'; inherits: true; initial-value: transparent; }}\n"
        ));
    }
    let transitions: Vec<String> = PROPERTIES
        .iter()
        .map(|property| format!("{property} .5s ease"))
        .collect();
    out.push_str(&format!(
        "\n:root {{ transition: {}; }}\n\
         @media (prefers-reduced-motion: reduce) {{ :root {{ transition: none; }} }}\n",
        transitions.join(", ")
    ));

    // The System theme with nothing chosen yet, and under any name the page
    // does not know: a theme that has since been removed, say.
    let fallback = Backdrop::default();
    out.push_str(&format!(
        "\n:root {{ {} }}\n\
         @media (prefers-color-scheme: dark) {{ :root {{ {} }} }}\n",
        declarations(ThemeId::System.palette(false), fallback),
        declarations(ThemeId::System.palette(true), fallback),
    ));

    for theme in THEMES {
        out.push_str(&format!("\n/* {} */\n", theme.name()));
        let follows_system = theme.palette(false) != theme.palette(true);
        for backdrop in Backdrop::ALL {
            let selector = format!(
                ":root[data-theme=\"{}\"][data-backdrop=\"{}\"]",
                theme.slug(),
                backdrop.slug()
            );
            out.push_str(&format!(
                "{selector} {{ {} }}\n",
                declarations(theme.palette(false), backdrop)
            ));
            if follows_system {
                out.push_str(&format!(
                    "@media (prefers-color-scheme: dark) {{ {selector} {{ {} }} }}\n",
                    declarations(theme.palette(true), backdrop)
                ));
            }
        }
        let tile = format!("[data-swatch=\"{}\"]", theme.slug());
        out.push_str(&format!("{tile} {{ {} }}\n", swatch(theme.palette(false))));
        if follows_system {
            out.push_str(&format!(
                "@media (prefers-color-scheme: dark) {{ {tile} {{ {} }} }}\n",
                swatch(theme.palette(true))
            ));
        }
    }
    out
}

/// The themes and backdrops by name, in the order the settings page lists
/// them, as a script that sets `window.SONIBAR`.
pub fn script() -> String {
    let quote = |text: &str| format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""));
    let entries = |pairs: Vec<(&str, &str)>| {
        pairs
            .into_iter()
            .map(|(slug, name)| format!("{{ slug: {}, name: {} }}", quote(slug), quote(name)))
            .collect::<Vec<_>>()
            .join(",\n    ")
    };
    format!(
        "// Generated from src/theme.rs and src/settings.rs by\n\
         // `cargo run --example site-styles`. Do not edit.\n\
         window.SONIBAR = {{\n  themes: [\n    {}\n  ],\n  backdrops: [\n    {}\n  ],\n}};\n",
        entries(
            THEMES
                .iter()
                .map(|theme| (theme.slug(), theme.name()))
                .collect()
        ),
        entries(
            Backdrop::ALL
                .iter()
                .map(|backdrop| (backdrop.slug(), backdrop.name()))
                .collect()
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The committed copies in `site/` are what the page is published with.
    #[test]
    fn the_committed_theme_files_are_up_to_date() {
        let site = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("site");
        for (name, expected) in [("theme.css", stylesheet()), ("theme.js", script())] {
            let path = site.join(name);
            let committed = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
                // Git may check the file out with Windows line endings.
                .replace("\r\n", "\n");
            assert!(
                committed == expected,
                "site/{name} is out of date: run `cargo run --example site-styles` and commit the result"
            );
        }
    }

    #[test]
    fn every_theme_and_backdrop_has_a_rule() {
        let sheet = stylesheet();
        for theme in THEMES {
            for backdrop in Backdrop::ALL {
                let selector = format!(
                    ":root[data-theme=\"{}\"][data-backdrop=\"{}\"] {{",
                    theme.slug(),
                    backdrop.slug()
                );
                assert!(sheet.contains(&selector), "no rule for {selector}");
            }
            assert!(sheet.contains(&format!("[data-swatch=\"{}\"]", theme.slug())));
        }
    }

    #[test]
    fn only_the_system_theme_follows_the_operating_system() {
        let sheet = stylesheet();
        // Its three backdrops, its swatch, and the fallback.
        assert_eq!(sheet.matches("prefers-color-scheme: dark").count(), 5);
    }

    #[test]
    fn colours_are_written_as_css() {
        let opaque: Hsla = gpui_kit::rgb(0x1C1C1E).into();
        assert_eq!(css(opaque), "#1c1c1e");
        assert_eq!(
            css(gpui_kit::white().opacity(0.14)),
            "rgb(255 255 255 / 0.14)"
        );
        assert_eq!(css(gpui_kit::black().opacity(0.5)), "rgb(0 0 0 / 0.5)");
    }

    #[test]
    fn the_stylesheet_is_the_same_on_every_platform() {
        // The page shows the blurred-desktop look wherever it is built.
        let palette = ThemeId::Nord.palette(true);
        let blurred = Glass::resolve(palette, Backdrop::Clear, true);
        assert!(declarations(palette, Backdrop::Clear).contains(&css(blurred.tint)));
    }

    #[test]
    fn the_script_lists_every_theme_in_order() {
        let script = script();
        let mut last = 0;
        for theme in THEMES {
            let at = script
                .find(&format!("slug: \"{}\"", theme.slug()))
                .unwrap_or_else(|| panic!("{} is missing", theme.name()));
            assert!(at >= last, "{} is out of order", theme.name());
            last = at;
        }
        assert!(script.contains("name: \"Rosé Pine\""));
    }
}
