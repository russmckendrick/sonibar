//! Icons embedded in the binary.
//!
//! The app's own icons are a handful of [Phosphor](https://phosphoricons.com)
//! glyphs (MIT, see `assets/icons/LICENSE-PHOSPHOR`) plus the Sonibar mark.
//! Speaker models are drawn with icons from
//! [custom-brand-icons](https://github.com/elax46/custom-brand-icons) (MIT,
//! see `assets/speakers/LICENSE-CUSTOM-BRAND-ICONS`). Anything else is looked
//! up in GPUI Kit's default bundle, which covers what its own components draw.

use std::borrow::Cow;

use gpui_kit::assets::{Assets, IconNamed};
use gpui_kit::{AssetSource, Result, SharedString};

/// Declares an enum of icons embedded from one directory of SVG files.
macro_rules! embedded_icons {
    ($(#[$meta:meta])* $name:ident, $directory:literal, { $($variant:ident => $file:literal,)* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name {
            $($variant,)*
        }

        impl $name {
            const ALL: &'static [Self] = &[$(Self::$variant,)*];

            const fn asset_path(self) -> &'static str {
                match self {
                    $(Self::$variant => {
                        concat!("icons/sonibar/", $directory, "/", $file, ".svg")
                    })*
                }
            }

            const fn svg(self) -> &'static [u8] {
                match self {
                    $(Self::$variant => {
                        include_bytes!(concat!("../assets/", $directory, "/", $file, ".svg"))
                    })*
                }
            }
        }

        impl IconNamed for $name {
            fn path(self) -> SharedString {
                self.asset_path().into()
            }
        }
    };
}

embedded_icons!(
    /// The icons the popover's controls use. `Mark`, `Pin` the reel and the two
    /// `Record…` layers are this project's own; everything else is Phosphor.
    AppIcon,
    "icons",
    {
        Alarm => "alarm",
        Back => "caret-left",
        Check => "check",
        Close => "x",
        Copy => "copy",
        Down => "arrow-down",
        Expand => "caret-down",
        Forward => "caret-right",
        History => "clock-counter-clockwise",
        Library => "books",
        Link => "link-simple",
        Unlink => "link-simple-break",
        List => "list-bullets",
        Map => "tree-structure",
        Mark => "sonibar",
        Media => "playlist",
        Music => "music-notes",
        Network => "wifi-high",
        Next => "skip-forward",
        Pause => "pause",
        Pin => "pin",
        Play => "play",
        Power => "power",
        Previous => "skip-back",
        Queue => "queue",
        Radio => "radio",
        Reel => "reel",
        RecordLabel => "record-label",
        RecordSheen => "record-sheen",
        Refresh => "arrow-clockwise",
        Repeat => "repeat",
        RepeatOne => "repeat-once",
        Scene => "bookmark-simple",
        Search => "magnifying-glass",
        Settings => "gear-six",
        Shuffle => "shuffle",
        Sound => "sliders-horizontal",
        Speaker => "speaker-hifi",
        Television => "television-simple",
        Trash => "trash",
        Up => "arrow-up",
        Volume => "speaker-high",
        VolumeMuted => "speaker-slash",
        Warning => "warning",
    }
);

embedded_icons!(
    /// Drawings of individual speaker models.
    SpeakerIcon,
    "speakers",
    {
        Arc => "arc",
        Beam => "beam",
        BookshelfVertical => "bookshelf-vertical",
        Era100 => "era-100",
        Era300 => "era-300",
        Five => "five",
        Move => "move",
        One => "one",
        Play3 => "play-3",
        Playbar => "playbar",
        Playbase => "playbase",
        Port => "port",
        Ray => "ray",
        Roam => "roam",
        Sub => "sub",
        SubMini => "sub-mini",
    }
);

impl SpeakerIcon {
    /// Picks the drawing for a model name as the speaker reports it, such as
    /// "Sonos Era 100". `None` for models there is no drawing of.
    pub fn for_model(model_name: &str) -> Option<Self> {
        let model = model_name.to_lowercase();
        // More specific names first: "sub mini" before "sub".
        const BY_NAME: [(&str, SpeakerIcon); 19] = [
            ("sub mini", SpeakerIcon::SubMini),
            ("sub", SpeakerIcon::Sub),
            ("era 300", SpeakerIcon::Era300),
            ("era 100", SpeakerIcon::Era100),
            ("arc", SpeakerIcon::Arc),
            ("beam", SpeakerIcon::Beam),
            ("ray", SpeakerIcon::Ray),
            ("playbar", SpeakerIcon::Playbar),
            ("playbase", SpeakerIcon::Playbase),
            ("move", SpeakerIcon::Move),
            ("roam", SpeakerIcon::Roam),
            ("play:5", SpeakerIcon::Five),
            ("five", SpeakerIcon::Five),
            ("play:3", SpeakerIcon::Play3),
            ("play:1", SpeakerIcon::One),
            ("one", SpeakerIcon::One),
            ("port", SpeakerIcon::Port),
            ("connect", SpeakerIcon::Port),
            ("bookshelf", SpeakerIcon::BookshelfVertical),
        ];
        BY_NAME
            .into_iter()
            .find(|(name, _)| model.contains(name))
            .map(|(_, icon)| icon)
    }
}

/// Full-colour illustrations, rasterised once separately from icon masks.
macro_rules! illustration {
    ($name:ident, $file:literal, $format:ident) => {
        pub(crate) fn $name(cx: &gpui_kit::App) -> std::sync::Arc<gpui_kit::RenderImage> {
            use gpui_kit::{Image, ImageFormat};
            use std::sync::{Arc, OnceLock};
            static IMAGE: OnceLock<Arc<gpui_kit::RenderImage>> = OnceLock::new();
            IMAGE
                .get_or_init(|| {
                    Image::from_bytes(
                        ImageFormat::$format,
                        include_bytes!(concat!("../site/players/", $file)).to_vec(),
                    )
                    .to_image_data(cx.svg_renderer())
                    .expect("valid embedded illustration")
                })
                .clone()
        }
    };
}
illustration!(landscape, "afterglow.svg", Svg);
illustration!(cassette, "cassette.svg", Svg);
illustration!(horizon, "synthwave.svg", Svg);
illustration!(dusk, "dusk.svg", Svg);
illustration!(night, "night.svg", Svg);
illustration!(aurora, "aurora.svg", Svg);

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match own_icons().find(|(own, _)| *own == path) {
            Some((_, svg)) => Ok(Some(Cow::Borrowed(svg))),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Assets.list(path)?;
        paths.extend(
            own_icons()
                .map(|(own, _)| own)
                .filter(|own| own.starts_with(path))
                .map(SharedString::from),
        );
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

/// Every embedded icon, as its asset path and SVG source.
fn own_icons() -> impl Iterator<Item = (&'static str, &'static [u8])> {
    let controls = AppIcon::ALL
        .iter()
        .map(|icon| (icon.asset_path(), icon.svg()));
    let speakers = SpeakerIcon::ALL
        .iter()
        .map(|icon| (icon.asset_path(), icon.svg()));
    controls.chain(speakers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_loads_as_svg() {
        for (path, _) in own_icons() {
            let bytes = AppAssets
                .load(path)
                .expect("loading does not fail")
                .unwrap_or_else(|| panic!("{path} is missing"));
            assert!(bytes.starts_with(b"<svg"), "{path} is not an SVG");
        }
    }

    #[test]
    fn own_icons_are_listed_alongside_the_defaults() {
        let listed = AppAssets
            .list("icons/sonibar/")
            .expect("listing does not fail");
        assert_eq!(listed.len(), AppIcon::ALL.len() + SpeakerIcon::ALL.len());
    }

    #[test]
    fn models_map_to_their_drawings() {
        let cases = [
            ("Sonos Arc", Some(SpeakerIcon::Arc)),
            ("Sonos Beam", Some(SpeakerIcon::Beam)),
            ("Sonos Era 300", Some(SpeakerIcon::Era300)),
            ("Sonos Era 100", Some(SpeakerIcon::Era100)),
            ("Sonos Move", Some(SpeakerIcon::Move)),
            ("Sonos One", Some(SpeakerIcon::One)),
            ("Sonos One SL", Some(SpeakerIcon::One)),
            ("Sonos Play:1", Some(SpeakerIcon::One)),
            ("Sonos Play:5", Some(SpeakerIcon::Five)),
            ("Sonos Five", Some(SpeakerIcon::Five)),
            ("Sonos Port", Some(SpeakerIcon::Port)),
            ("Sonos Connect", Some(SpeakerIcon::Port)),
            ("Sonos Sub", Some(SpeakerIcon::Sub)),
            ("Sonos Sub Mini", Some(SpeakerIcon::SubMini)),
            ("Sonos Roam SL", Some(SpeakerIcon::Roam)),
            ("Sonos Boost", None),
            ("", None),
        ];
        for (model, expected) in cases {
            assert_eq!(SpeakerIcon::for_model(model), expected, "{model}");
        }
    }
}
