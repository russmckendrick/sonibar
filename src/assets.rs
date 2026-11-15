//! Icons embedded in the binary.
//!
//! The app's own icons are a handful of [Phosphor](https://phosphoricons.com)
//! glyphs (MIT, see `assets/icons/LICENSE-PHOSPHOR`) plus the Sonibar mark.
//! Anything else is looked up in GPUI Kit's default bundle, which covers what
//! its own components draw.

use std::borrow::Cow;

use gpui_kit::assets::{Assets, IconNamed};
use gpui_kit::{AssetSource, Result, SharedString};

macro_rules! app_icons {
    ($($variant:ident => $file:literal,)*) => {
        /// The icons the popover uses.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum AppIcon {
            $($variant,)*
        }

        impl AppIcon {
            const ALL: &'static [Self] = &[$(Self::$variant,)*];

            const fn asset_path(self) -> &'static str {
                match self {
                    $(Self::$variant => concat!("icons/sonibar/", $file, ".svg"),)*
                }
            }

            const fn svg(self) -> &'static [u8] {
                match self {
                    $(Self::$variant => {
                        include_bytes!(concat!("../assets/icons/", $file, ".svg"))
                    })*
                }
            }
        }
    };
}

app_icons! {
    Back => "caret-left",
    Check => "check",
    Link => "link-simple",
    // The Sonibar logo mark; everything else is Phosphor.
    Mark => "sonibar",
    Music => "music-notes",
    Next => "skip-forward",
    Pause => "pause",
    Play => "play",
    Power => "power",
    Previous => "skip-back",
    Refresh => "arrow-clockwise",
    Settings => "gear-six",
    Speaker => "speaker-hifi",
    Volume => "speaker-high",
    VolumeMuted => "speaker-slash",
    Warning => "warning",
}

impl IconNamed for AppIcon {
    fn path(self) -> SharedString {
        self.asset_path().into()
    }
}

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let own = AppIcon::ALL.iter().find(|icon| icon.asset_path() == path);
        match own {
            Some(icon) => Ok(Some(Cow::Borrowed(icon.svg()))),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Assets.list(path)?;
        paths.extend(
            AppIcon::ALL
                .iter()
                .map(|icon| icon.asset_path())
                .filter(|own| own.starts_with(path))
                .map(SharedString::from),
        );
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_loads_as_svg() {
        for icon in AppIcon::ALL {
            let bytes = AppAssets
                .load(icon.asset_path())
                .expect("loading does not fail")
                .unwrap_or_else(|| panic!("{icon:?} is missing"));
            assert!(bytes.starts_with(b"<svg"), "{icon:?} is not an SVG");
        }
    }

    #[test]
    fn own_icons_are_listed_alongside_the_defaults() {
        let listed = AppAssets
            .list("icons/sonibar/")
            .expect("listing does not fail");
        assert_eq!(listed.len(), AppIcon::ALL.len());
    }
}
