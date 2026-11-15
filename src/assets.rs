//! Icons embedded in the binary.
//!
//! GPUI Kit's default bundle covers what its own components draw. The media
//! icons this app adds are embedded individually rather than pulling in the
//! whole Lucide catalogue.

use std::borrow::Cow;

use gpui_kit::assets::{Assets, icon_assets};
use gpui_kit::{AssetSource, Result, SharedString};

icon_assets!(
    MediaIcons,
    [
        Pause,
        Play,
        Power,
        RefreshCw,
        SkipBack,
        SkipForward,
        Speaker,
        TriangleAlert,
        Volume2,
        VolumeX,
    ]
);

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = MediaIcons.load(path)? {
            return Ok(Some(bytes));
        }
        Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Assets.list(path)?;
        paths.extend(MediaIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}
